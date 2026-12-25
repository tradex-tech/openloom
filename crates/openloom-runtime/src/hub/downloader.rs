use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::gguf::parse_gguf_file;
use openloom_core::{
    AppError, DownloadStatus, DownloadTask, MirrorId, ModelSourceType, ScannedModel,
};
use reqwest::header::{ETAG, IF_RANGE, RANGE};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::events::EventSink;
use crate::hub::chunked::{
    build_accelerated_client, download_chunked_to_part, probe_remote_file, ChunkedConfig,
    ChunkedControl, ChunkedOutcome, DEFAULT_CHUNK_SIZE, DEFAULT_DOWNLOAD_CONCURRENCY,
    MULTI_CONN_MIN_BYTES,
};
use crate::hub::{build_remote_file_url, parse_shard_info};
use crate::store::Store;

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);
const FILE_BUF_CAPACITY: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PartSidecar {
    offset: u64,
    etag: Option<String>,
    total_bytes: u64,
    url: String,
    #[serde(default)]
    repo_id: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    mirror: Option<MirrorId>,
    #[serde(default)]
    chunk_size: Option<u64>,
    #[serde(default)]
    completed_chunks: Option<Vec<u32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControlSignal {
    Run,
    Pause,
    Cancel,
}

struct TaskEntry {
    task: DownloadTask,
    control: watch::Sender<ControlSignal>,
    shards: Vec<(String, String)>, // (filename, url)
    hf_token: Option<String>,
    on_complete_store: Option<Store>,
    concurrency: usize,
}

/// Expands a sharded GGUF filename (`*-00001-of-00003.gguf`) into all shard filenames in order.
/// For non-sharded filenames returns a single-element vector.
pub fn expand_shard_filenames(filename: &str) -> Vec<String> {
    let Some((prefix, _idx, total)) = parse_shard_info(filename) else {
        return vec![filename.to_string()];
    };
    if total <= 1 {
        return vec![filename.to_string()];
    }
    let lower = filename.to_ascii_lowercase();
    let suffix_pos = lower.rfind("-of-").unwrap_or(filename.len());
    let digits_total = lower[suffix_pos + 4..]
        .strip_suffix(".gguf")
        .map(|s| s.len())
        .unwrap_or(5);
    let width = digits_total.max(5);
    (1..=total)
        .map(|i| format!("{prefix}-{i:0width$}-of-{total:0width$}.gguf"))
        .collect()
}

fn cleanup_incomplete_shards(dest_path: &Path, shards: &[(String, String)]) {
    let _ = fs::remove_file(part_path_for(dest_path));
    let _ = fs::remove_file(sidecar_path_for(dest_path));
    if let Some(parent) = dest_path.parent() {
        let remove_completed_shards = shards.len() > 1;
        for (shard_name, _) in shards {
            let safe_shard = Path::new(shard_name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
            let shard_dest = parent.join(safe_shard);
            let _ = fs::remove_file(part_path_for(&shard_dest));
            let _ = fs::remove_file(sidecar_path_for(&shard_dest));
            if remove_completed_shards {
                let _ = fs::remove_file(&shard_dest);
            }
        }
    }
}

/// HTTP Range resumable downloader writing asynchronously to `<dest>.part` + sidecar metadata.
#[derive(Clone, Default)]
pub struct DownloadManager {
    tasks: Arc<Mutex<HashMap<String, TaskEntry>>>,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn list_tasks(&self) -> Vec<DownloadTask> {
        self.tasks
            .lock()
            .await
            .values()
            .map(|e| e.task.clone())
            .collect()
    }

    pub async fn get_task(&self, task_id: &str) -> Result<DownloadTask, AppError> {
        self.tasks
            .lock()
            .await
            .get(task_id)
            .map(|e| e.task.clone())
            .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))
    }

    /// Scans `managed_dir` for leftover `.part` + `.part.meta.json` files from prior sessions
    /// and surfaces them as paused resumable tasks.
    pub async fn discover_resumable_tasks(&self, managed_dir: &Path) {
        let Ok(entries) = fs::read_dir(managed_dir) else {
            return;
        };
        let mut guard = self.tasks.lock().await;
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".part.meta.json") {
                continue;
            }
            let Some(sidecar) = read_sidecar(&path) else {
                continue;
            };
            let dest_name = name.trim_end_matches(".part.meta.json");
            let dest_path = managed_dir.join(dest_name);
            let part_path = part_path_for(&dest_path);
            let existing_offset = if sidecar.chunk_size.is_some() {
                sidecar.offset
            } else {
                part_path.metadata().map(|m| m.len()).unwrap_or(sidecar.offset)
            };
            let dest_str = dest_path.to_string_lossy().into_owned();
            if guard.values().any(|e| e.task.dest_path == dest_str) {
                continue;
            }
            let (ctrl_tx, _ctrl_rx) = watch::channel(ControlSignal::Pause);
            let task_id = Uuid::new_v4().to_string();
            let filename = sidecar.filename.unwrap_or_else(|| dest_name.to_string());
            let mirror = sidecar.mirror.unwrap_or(MirrorId::HuggingFace);
            let repo_id = sidecar.repo_id.unwrap_or_default();
            let shards = if !repo_id.is_empty() {
                expand_shard_filenames(&filename)
                    .into_iter()
                    .map(|f| {
                        let u = build_remote_file_url(mirror, &repo_id, &f);
                        (f, u)
                    })
                    .collect()
            } else {
                vec![(filename.clone(), sidecar.url.clone())]
            };

            let task = DownloadTask {
                task_id: task_id.clone(),
                repo_id,
                filename,
                mirror,
                url: sidecar.url,
                dest_path: dest_str,
                downloaded_bytes: existing_offset,
                total_bytes: sidecar.total_bytes,
                speed_bps: 0,
                status: DownloadStatus::Paused,
                error: None,
            };
            guard.insert(
                task_id,
                TaskEntry {
                    task,
                    control: ctrl_tx,
                    shards,
                    hf_token: None,
                    on_complete_store: None,
                    concurrency: DEFAULT_DOWNLOAD_CONCURRENCY,
                },
            );
        }
    }

    pub async fn start_download(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        self.start_download_with_options(
            repo_id,
            filename,
            mirror,
            dest_dir,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_download_with_options(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        let shard_names = expand_shard_filenames(&filename);
        let shards: Vec<(String, String)> = shard_names
            .into_iter()
            .map(|f| {
                let u = build_remote_file_url(mirror, &repo_id, &f);
                (f, u)
            })
            .collect();
        let primary_url = shards
            .first()
            .map(|(_, u)| u.clone())
            .unwrap_or_else(|| build_remote_file_url(mirror, &repo_id, &filename));
        self.start_download_internal(
            repo_id,
            filename,
            mirror,
            primary_url,
            shards,
            dest_dir,
            hf_token,
            on_complete_store,
            concurrency,
            sink,
        )
        .await
    }

    pub async fn start_download_url(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        url: String,
        dest_dir: PathBuf,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        let shards = vec![(filename.clone(), url.clone())];
        self.start_download_internal(
            repo_id,
            filename,
            mirror,
            url,
            shards,
            dest_dir,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            sink,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_download_internal(
        &self,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        url: String,
        shards: Vec<(String, String)>,
        dest_dir: PathBuf,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        sink: Arc<dyn EventSink>,
    ) -> Result<DownloadTask, AppError> {
        fs::create_dir_all(&dest_dir)?;
        let safe_name = Path::new(&filename)
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
        let dest_path = dest_dir.join(safe_name);
        let dest_str = dest_path.to_string_lossy().into_owned();

        // Duplicate-download guard: return existing active/paused task for the same target file.
        if let Some(existing) = self.tasks.lock().await.values().find(|e| {
            e.task.dest_path == dest_str
                && matches!(
                    e.task.status,
                    DownloadStatus::Downloading | DownloadStatus::Paused
                )
        }) {
            return Ok(existing.task.clone());
        }

        let task_id = Uuid::new_v4().to_string();

        let (ctrl_tx, ctrl_rx) = watch::channel(ControlSignal::Run);
        let existing_offset = if let Some(sc) = read_sidecar(&sidecar_path_for(&dest_path)) {
            if sc.chunk_size.is_some() {
                sc.offset
            } else {
                part_path_for(&dest_path)
                    .metadata()
                    .map(|m| m.len())
                    .unwrap_or(sc.offset)
            }
        } else {
            part_path_for(&dest_path)
                .metadata()
                .map(|m| m.len())
                .unwrap_or(0)
        };

        let token_filtered = hf_token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

        let task = DownloadTask {
            task_id: task_id.clone(),
            repo_id,
            filename,
            mirror,
            url,
            dest_path: dest_path.to_string_lossy().into_owned(),
            downloaded_bytes: existing_offset,
            total_bytes: 0,
            speed_bps: 0,
            status: DownloadStatus::Downloading,
            error: None,
        };

        self.tasks.lock().await.insert(
            task_id.clone(),
            TaskEntry {
                task: task.clone(),
                control: ctrl_tx,
                shards,
                hf_token: token_filtered,
                on_complete_store,
                concurrency: concurrency.clamp(1, 12),
            },
        );

        let manager = self.clone();
        let tid = task_id.clone();
        tokio::spawn(async move {
            manager.run_download_loop(tid, ctrl_rx, sink).await;
        });

        Ok(task)
    }

    pub async fn pause_download(&self, task_id: &str) -> Result<(), AppError> {
        let guard = self.tasks.lock().await;
        let entry = guard
            .get(task_id)
            .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
        let _ = entry.control.send(ControlSignal::Pause);
        Ok(())
    }

    pub async fn cancel_download(&self, task_id: &str) -> Result<(), AppError> {
        let guard = self.tasks.lock().await;
        let entry = guard
            .get(task_id)
            .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
        let _ = entry.control.send(ControlSignal::Cancel);
        Ok(())
    }

    /// Removes a download task from the queue, cancelling it if active and cleaning up
    /// leftover `.part` / `.part.meta.json` files for incomplete downloads.
    pub async fn remove_download(&self, task_id: &str) -> Result<(), AppError> {
        let removed = self.tasks.lock().await.remove(task_id);
        let Some(entry) = removed else {
            return Ok(());
        };
        if entry.task.status == DownloadStatus::Downloading {
            let _ = entry.control.send(ControlSignal::Cancel);
        }
        if entry.task.status != DownloadStatus::Completed {
            let primary = PathBuf::from(&entry.task.dest_path);
            cleanup_incomplete_shards(&primary, &entry.shards);
        }
        Ok(())
    }

    pub async fn resume_download(
        &self,
        task_id: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        self.resume_download_with_options(
            task_id,
            None,
            None,
            DEFAULT_DOWNLOAD_CONCURRENCY,
            sink,
        )
        .await
    }

    pub async fn resume_download_with_options(
        &self,
        task_id: &str,
        hf_token: Option<String>,
        on_complete_store: Option<Store>,
        concurrency: usize,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let (ctrl_tx, ctrl_rx) = watch::channel(ControlSignal::Run);
        {
            let mut guard = self.tasks.lock().await;
            let entry = guard
                .get_mut(task_id)
                .ok_or_else(|| AppError::DownloadNotFound(task_id.to_string()))?;
            entry.control = ctrl_tx;
            entry.task.status = DownloadStatus::Downloading;
            entry.task.error = None;
            entry.concurrency = concurrency.clamp(1, 12);
            if let Some(tok) = hf_token {
                let trimmed = tok.trim().to_string();
                if !trimmed.is_empty()
                    && matches!(entry.task.mirror, MirrorId::HuggingFace | MirrorId::HfMirror)
                {
                    entry.hf_token = Some(trimmed);
                }
            }
            if on_complete_store.is_some() {
                entry.on_complete_store = on_complete_store;
            }
        }
        let manager = self.clone();
        let tid = task_id.to_string();
        tokio::spawn(async move {
            manager.run_download_loop(tid, ctrl_rx, sink).await;
        });
        Ok(())
    }

    async fn run_download_loop(
        &self,
        task_id: String,
        mut ctrl_rx: watch::Receiver<ControlSignal>,
        sink: Arc<dyn EventSink>,
    ) {
        let (
            repo_id,
            primary_filename,
            mirror,
            dest_path,
            shards,
            hf_token,
            on_complete_store,
            concurrency,
        ) = {
            let guard = self.tasks.lock().await;
            let Some(entry) = guard.get(&task_id) else {
                return;
            };
            (
                entry.task.repo_id.clone(),
                entry.task.filename.clone(),
                entry.task.mirror,
                PathBuf::from(&entry.task.dest_path),
                entry.shards.clone(),
                entry.hf_token.clone(),
                entry.on_complete_store.clone(),
                entry.concurrency,
            )
        };

        let dest_dir = dest_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let client = match build_accelerated_client() {
            Ok(c) => c,
            Err(e) => {
                self.finish_error(&task_id, e.to_string(), &sink).await;
                return;
            }
        };

        let overall_started = Instant::now();
        let mut completed_prefix_bytes: u64 = 0;
        let mut estimated_total_bytes: u64 = 0;
        let mut downloaded_this_run: u64 = 0;

        for (shard_name, shard_url) in &shards {
            let safe_shard = Path::new(shard_name)
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("model.gguf"));
            let shard_dest = dest_dir.join(safe_shard);
            if shard_dest.exists() && shards.len() > 1 {
                if let Ok(m) = shard_dest.metadata() {
                    completed_prefix_bytes = completed_prefix_bytes.saturating_add(m.len());
                    estimated_total_bytes = estimated_total_bytes.saturating_add(m.len());
                    continue;
                }
            }

            let part_path = part_path_for(&shard_dest);
            let sidecar_path = sidecar_path_for(&shard_dest);
            let sidecar = read_sidecar(&sidecar_path);
            let sidecar_is_legacy_small = sidecar
                .as_ref()
                .is_some_and(|s| {
                    s.chunk_size.is_none()
                        && s.total_bytes > 0
                        && s.total_bytes < MULTI_CONN_MIN_BYTES
                });

            if concurrency > 1 && !sidecar_is_legacy_small {
                if let Ok(probe) =
                    probe_remote_file(&client, shard_url, hf_token.as_deref()).await
                {
                    if probe.supports_range && probe.total_bytes >= MULTI_CONN_MIN_BYTES {
                        let display_total = if shards.len() == 1 {
                            probe.total_bytes
                        } else {
                            completed_prefix_bytes
                                .saturating_add(probe.total_bytes)
                                .max(estimated_total_bytes)
                        };
                        estimated_total_bytes = display_total;

                        let initial_completed = sidecar
                            .as_ref()
                            .filter(|sc| {
                                sc.total_bytes == probe.total_bytes
                                    && sc.chunk_size == Some(DEFAULT_CHUNK_SIZE)
                                    && match (&sc.etag, &probe.etag) {
                                        (Some(a), Some(b)) => a == b,
                                        _ => true,
                                    }
                            })
                            .and_then(|sc| sc.completed_chunks.clone())
                            .unwrap_or_default();

                        let ctrl_rx_poll = ctrl_rx.clone();
                        let mgr_prog = self.clone();
                        let tid_prog = task_id.clone();
                        let sink_prog = Arc::clone(&sink);
                        let sc_path_persist = sidecar_path.clone();
                        let shard_url_persist = shard_url.clone();
                        let repo_id_persist = repo_id.clone();
                        let primary_name_persist = primary_filename.clone();
                        let probe_total = probe.total_bytes;

                        let rt_handle = tokio::runtime::Handle::current();
                        let outcome = download_chunked_to_part(
                            &client,
                            shard_url,
                            &probe,
                            hf_token.as_deref(),
                            &part_path,
                            ChunkedConfig {
                                concurrency,
                                chunk_size: DEFAULT_CHUNK_SIZE,
                                min_size_for_parallel: MULTI_CONN_MIN_BYTES,
                            },
                            &initial_completed,
                            move || match *ctrl_rx_poll.borrow() {
                                ControlSignal::Run => ChunkedControl::Continue,
                                ControlSignal::Pause => ChunkedControl::Pause,
                                ControlSignal::Cancel => ChunkedControl::Cancel,
                            },
                            move |done, _tot, speed| {
                                let mgr = mgr_prog.clone();
                                let tid = tid_prog.clone();
                                let sink = Arc::clone(&sink_prog);
                                let abs_done = completed_prefix_bytes.saturating_add(done);
                                rt_handle.spawn(async move {
                                    mgr.update_status(
                                        &tid,
                                        abs_done,
                                        display_total,
                                        speed,
                                        DownloadStatus::Downloading,
                                        None,
                                        &sink,
                                    )
                                    .await;
                                });
                            },
                            move |done, completed_chunks, etag| {
                                write_sidecar(
                                    &sc_path_persist,
                                    &PartSidecar {
                                        offset: done,
                                        etag,
                                        total_bytes: probe_total,
                                        url: shard_url_persist.clone(),
                                        repo_id: Some(repo_id_persist.clone()),
                                        filename: Some(primary_name_persist.clone()),
                                        mirror: Some(mirror),
                                        chunk_size: Some(DEFAULT_CHUNK_SIZE),
                                        completed_chunks: Some(completed_chunks),
                                    },
                                );
                            },
                        )
                        .await;

                        match outcome {
                            Ok(ChunkedOutcome::Completed { total_bytes }) => {
                                if shard_dest.exists() {
                                    let _ = fs::remove_file(&shard_dest);
                                }
                                if let Err(e) = fs::rename(&part_path, &shard_dest) {
                                    self.finish_error(
                                        &task_id,
                                        format!("Failed finalizing download: {e}"),
                                        &sink,
                                    )
                                    .await;
                                    return;
                                }
                                let _ = fs::remove_file(&sidecar_path);
                                completed_prefix_bytes =
                                    completed_prefix_bytes.saturating_add(total_bytes);
                                continue;
                            }
                            Ok(ChunkedOutcome::Paused {
                                downloaded_bytes, ..
                            }) => {
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes.saturating_add(downloaded_bytes),
                                    display_total,
                                    0,
                                    DownloadStatus::Paused,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            }
                            Ok(ChunkedOutcome::Cancelled) => {
                                cleanup_incomplete_shards(&dest_path, &shards);
                                self.update_status(
                                    &task_id,
                                    completed_prefix_bytes,
                                    display_total,
                                    0,
                                    DownloadStatus::Cancelled,
                                    None,
                                    &sink,
                                )
                                .await;
                                return;
                            }
                            Err(err) => {
                                self.finish_error(&task_id, err.to_string(), &sink).await;
                                return;
                            }
                        }
                    }
                }
            }

            let mut offset = part_path.metadata().map(|m| m.len()).unwrap_or(0);
            let mut etag = sidecar.and_then(|s| s.etag);

            let mut req = client.get(shard_url);
            if let Some(ref tok) = hf_token {
                req = req.bearer_auth(tok);
            }
            if offset > 0 {
                req = req.header(RANGE, format!("bytes={offset}-"));
                if let Some(ref tag) = etag {
                    req = req.header(IF_RANGE, tag);
                }
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    self.finish_error(&task_id, format!("Download request failed: {e}"), &sink)
                        .await;
                    return;
                }
            };

            let status = resp.status();
            let append = match status {
                StatusCode::PARTIAL_CONTENT => true,
                StatusCode::OK => {
                    offset = 0;
                    false
                }
                _ => {
                    self.finish_error(&task_id, format!("Unexpected HTTP status {status}"), &sink)
                        .await;
                    return;
                }
            };

            if let Some(tag) = resp.headers().get(ETAG).and_then(|v| v.to_str().ok()) {
                etag = Some(tag.to_string());
            }
            let content_len = resp.content_length().unwrap_or(0);
            let shard_total = if append && content_len > 0 {
                offset.saturating_add(content_len)
            } else {
                content_len
            };
            let display_total = if shards.len() == 1 {
                shard_total
            } else {
                completed_prefix_bytes
                    .saturating_add(shard_total)
                    .max(estimated_total_bytes)
            };
            estimated_total_bytes = display_total;

            let file_res = if append {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&part_path)
                    .await
            } else {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&part_path)
                    .await
            };
            let raw_file = match file_res {
                Ok(f) => f,
                Err(e) => {
                    self.finish_error(&task_id, e.to_string(), &sink).await;
                    return;
                }
            };
            let mut writer = BufWriter::with_capacity(FILE_BUF_CAPACITY, raw_file);

            write_sidecar(
                &sidecar_path,
                &PartSidecar {
                    offset,
                    etag: etag.clone(),
                    total_bytes: shard_total,
                    url: shard_url.clone(),
                    repo_id: Some(repo_id.clone()),
                    filename: Some(primary_filename.clone()),
                    mirror: Some(mirror),
                    chunk_size: None,
                    completed_chunks: None,
                },
            );
            self.update_status(
                &task_id,
                completed_prefix_bytes.saturating_add(offset),
                display_total,
                0,
                DownloadStatus::Downloading,
                None,
                &sink,
            )
            .await;

            let mut stream = resp.bytes_stream();
            let mut last_emit = Instant::now() - PROGRESS_THROTTLE;

            loop {
                tokio::select! {
                    _ = ctrl_rx.changed() => {
                        let sig = *ctrl_rx.borrow();
                        if sig == ControlSignal::Pause {
                            let _ = writer.flush().await;
                            drop(writer);
                            write_sidecar(&sidecar_path, &PartSidecar {
                                offset,
                                etag: etag.clone(),
                                total_bytes: shard_total,
                                url: shard_url.clone(),
                                repo_id: Some(repo_id.clone()),
                                filename: Some(primary_filename.clone()),
                                mirror: Some(mirror),
                                chunk_size: None,
                                completed_chunks: None,
                            });
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes.saturating_add(offset),
                                display_total,
                                0,
                                DownloadStatus::Paused,
                                None,
                                &sink,
                            ).await;
                            return;
                        } else if sig == ControlSignal::Cancel {
                            drop(writer);
                            cleanup_incomplete_shards(&dest_path, &shards);
                            self.update_status(
                                &task_id,
                                completed_prefix_bytes.saturating_add(offset),
                                display_total,
                                0,
                                DownloadStatus::Cancelled,
                                None,
                                &sink,
                            ).await;
                            return;
                        }
                    }
                    maybe_chunk = stream.next() => {
                        match maybe_chunk {
                            Some(Ok(chunk)) => {
                                if let Err(e) = writer.write_all(&chunk).await {
                                    self.finish_error(&task_id, e.to_string(), &sink).await;
                                    return;
                                }
                                let n = chunk.len() as u64;
                                offset = offset.saturating_add(n);
                                downloaded_this_run = downloaded_this_run.saturating_add(n);
                                let elapsed = overall_started.elapsed().as_secs_f64().max(0.001);
                                let speed_bps = (downloaded_this_run as f64 / elapsed) as u64;
                                if last_emit.elapsed() >= PROGRESS_THROTTLE {
                                    last_emit = Instant::now();
                                    let _ = writer.flush().await;
                                    write_sidecar(&sidecar_path, &PartSidecar {
                                        offset,
                                        etag: etag.clone(),
                                        total_bytes: shard_total,
                                        url: shard_url.clone(),
                                        repo_id: Some(repo_id.clone()),
                                        filename: Some(primary_filename.clone()),
                                        mirror: Some(mirror),
                                        chunk_size: None,
                                        completed_chunks: None,
                                    });
                                    self.update_status(
                                        &task_id,
                                        completed_prefix_bytes.saturating_add(offset),
                                        display_total,
                                        speed_bps,
                                        DownloadStatus::Downloading,
                                        None,
                                        &sink,
                                    ).await;
                                }
                            }
                            Some(Err(e)) => {
                                let _ = writer.flush().await;
                                write_sidecar(&sidecar_path, &PartSidecar {
                                    offset,
                                    etag: etag.clone(),
                                    total_bytes: shard_total,
                                    url: shard_url.clone(),
                                    repo_id: Some(repo_id.clone()),
                                    filename: Some(primary_filename.clone()),
                                    mirror: Some(mirror),
                                    chunk_size: None,
                                    completed_chunks: None,
                                });
                                self.finish_error(&task_id, format!("Stream interrupted: {e}"), &sink).await;
                                return;
                            }
                            None => break,
                        }
                    }
                }
            }

            if let Err(e) = writer.flush().await {
                self.finish_error(&task_id, format!("Flush failed: {e}"), &sink)
                    .await;
                return;
            }
            drop(writer);

            if let Err(e) = fs::rename(&part_path, &shard_dest) {
                self.finish_error(&task_id, format!("Failed finalizing download: {e}"), &sink)
                    .await;
                return;
            }
            let _ = fs::remove_file(&sidecar_path);
            completed_prefix_bytes = completed_prefix_bytes.saturating_add(offset);
        }

        // Auto-index the downloaded model into SQLite when a store handle was provided.
        if let Some(store) = on_complete_store {
            if let Ok(meta) = parse_gguf_file(&dest_path) {
                let display_name = meta
                    .general_name
                    .clone()
                    .unwrap_or_else(|| primary_filename.trim_end_matches(".gguf").to_string());
                let rec = ScannedModel {
                    id: Uuid::new_v4().to_string(),
                    display_name,
                    path: dest_path.to_string_lossy().into_owned(),
                    source_type: ModelSourceType::Downloaded,
                    directory_id: None,
                    metadata: meta,
                };
                if store.upsert_scanned_models(&[rec]).is_ok() {
                    sink.emit_json("hub://models-updated", json!({ "taskId": task_id }));
                }
            }
        }

        self.update_status(
            &task_id,
            completed_prefix_bytes,
            estimated_total_bytes.max(completed_prefix_bytes),
            0,
            DownloadStatus::Completed,
            None,
            &sink,
        )
        .await;
    }

    async fn finish_error(&self, task_id: &str, err: String, sink: &Arc<dyn EventSink>) {
        let (dl, tot) = {
            let guard = self.tasks.lock().await;
            guard
                .get(task_id)
                .map(|e| (e.task.downloaded_bytes, e.task.total_bytes))
                .unwrap_or((0, 0))
        };
        self.update_status(task_id, dl, tot, 0, DownloadStatus::Error, Some(err), sink)
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn update_status(
        &self,
        task_id: &str,
        downloaded_bytes: u64,
        total_bytes: u64,
        speed_bps: u64,
        status: DownloadStatus,
        error: Option<String>,
        sink: &Arc<dyn EventSink>,
    ) {
        {
            let mut guard = self.tasks.lock().await;
            if let Some(entry) = guard.get_mut(task_id) {
                entry.task.downloaded_bytes = downloaded_bytes;
                entry.task.total_bytes = total_bytes;
                entry.task.speed_bps = speed_bps;
                entry.task.status = status;
                entry.task.error = error;
            }
        }
        sink.emit_json(
            "hub://download-progress",
            json!({
                "taskId": task_id,
                "downloadedBytes": downloaded_bytes,
                "totalBytes": total_bytes,
                "speedBps": speed_bps,
                "status": status,
            }),
        );
    }
}

fn part_path_for(dest: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", dest.display()))
}

fn sidecar_path_for(dest: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part.meta.json", dest.display()))
}

fn read_sidecar(path: &Path) -> Option<PartSidecar> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_sidecar(path: &Path, sidecar: &PartSidecar) {
    if let Ok(json) = serde_json::to_string(sidecar) {
        let _ = fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn expands_sharded_gguf_filenames_in_order() {
        assert_eq!(
            expand_shard_filenames("Qwen3-70B-Q4_K_M-00001-of-00003.gguf"),
            vec![
                "Qwen3-70B-Q4_K_M-00001-of-00003.gguf",
                "Qwen3-70B-Q4_K_M-00002-of-00003.gguf",
                "Qwen3-70B-Q4_K_M-00003-of-00003.gguf",
            ]
        );
        assert_eq!(
            expand_shard_filenames("single-model.gguf"),
            vec!["single-model.gguf"]
        );
    }

    #[tokio::test]
    async fn resumes_from_existing_part_offset_via_http_range() {
        let dir = std::env::temp_dir().join(format!("openloom_dl_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let payload: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let initial_part = payload[..4000].to_vec();
        let dest = dir.join("model.gguf");
        fs::write(part_path_for(&dest), &initial_part).unwrap();
        write_sidecar(
            &sidecar_path_for(&dest),
            &PartSidecar {
                offset: 4000,
                etag: Some("\"etag-v1\"".to_string()),
                total_bytes: payload.len() as u64,
                url: "placeholder".to_string(),
                repo_id: None,
                filename: None,
                mirror: None,
                chunk_size: None,
                completed_chunks: None,
            },
        );

        let observed_offset = Arc::new(AtomicU64::new(u64::MAX));
        let obs_clone = observed_offset.clone();
        let data = Arc::new(payload.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let start = req
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                .and_then(|l| l.split("bytes=").nth(1))
                .and_then(|r| r.split('-').next())
                .and_then(|s| s.trim().parse::<usize>().ok())
                .unwrap_or(0);
            obs_clone.store(start as u64, Ordering::SeqCst);

            let slice = &data[start..];
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\nETag: \"etag-v1\"\r\nConnection: close\r\n\r\n",
                data.len() - 1,
                data.len(),
                slice.len()
            );
            sock.write_all(header.as_bytes()).await.unwrap();
            sock.write_all(slice).await.unwrap();
        });

        let sink = Arc::new(RecordingEventSink::new());
        let mgr = DownloadManager::new();
        let task = mgr
            .start_download_url(
                "org/repo".to_string(),
                "model.gguf".to_string(),
                MirrorId::HuggingFace,
                format!("http://{addr}/model.gguf"),
                dir.clone(),
                sink.clone(),
            )
            .await
            .unwrap();

        // Wait for completion
        let mut completed = false;
        for _ in 0..50 {
            let t = mgr.get_task(&task.task_id).await.unwrap();
            if t.status == DownloadStatus::Completed {
                completed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(completed, "download should complete");
        assert_eq!(observed_offset.load(Ordering::SeqCst), 4000);
        assert_eq!(fs::read(&dest).unwrap(), payload);
        assert!(!part_path_for(&dest).exists());
        assert!(!sidecar_path_for(&dest).exists());
        assert!(!sink.events_named("hub://download-progress").is_empty());

        let _ = srv.await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn remove_download_cleans_task_and_partial_files() {
        let dir = std::env::temp_dir().join(format!("openloom_rm_dl_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("model.gguf");
        let part = part_path_for(&dest);
        let sidecar = sidecar_path_for(&dest);
        fs::write(&part, b"partial-bytes").unwrap();
        fs::write(
            &sidecar,
            serde_json::to_string(&PartSidecar {
                offset: 13,
                etag: None,
                total_bytes: 100,
                url: "http://example.invalid/model.gguf".to_string(),
                repo_id: Some("org/repo".to_string()),
                filename: Some("model.gguf".to_string()),
                mirror: Some(MirrorId::HuggingFace),
                chunk_size: None,
                completed_chunks: None,
            })
            .unwrap(),
        )
        .unwrap();

        let mgr = DownloadManager::new();
        mgr.discover_resumable_tasks(&dir).await;
        let tasks = mgr.list_tasks().await;
        assert_eq!(tasks.len(), 1);
        let tid = tasks[0].task_id.clone();

        mgr.remove_download(&tid).await.unwrap();
        assert!(mgr.list_tasks().await.is_empty());
        assert!(!part.exists());
        assert!(!sidecar.exists());
        // Idempotent second removal
        mgr.remove_download(&tid).await.unwrap();

        // Multi-shard incomplete download cleanup + duplicate-download guard
        let shard1 = dir.join("big-00001-of-00002.gguf");
        let shard2 = dir.join("big-00002-of-00002.gguf");
        let shard2_part = part_path_for(&shard2);
        let shard2_sc = sidecar_path_for(&shard2);
        fs::write(&shard1, b"finished-shard-1").unwrap();
        fs::write(&shard2_part, b"partial-shard-2").unwrap();
        fs::write(&shard2_sc, b"{}").unwrap();
        cleanup_incomplete_shards(
            &shard1,
            &[
                ("big-00001-of-00002.gguf".to_string(), "http://a".to_string()),
                ("big-00002-of-00002.gguf".to_string(), "http://b".to_string()),
            ],
        );
        assert!(!shard1.exists(), "completed shard 1 must be removed when multi-shard download is cancelled");
        assert!(!shard2_part.exists());
        assert!(!shard2_sc.exists());

        // Duplicate-download guard returns existing paused task instead of creating a second one
        let sink = Arc::new(RecordingEventSink::new());
        fs::write(&part, b"partial").unwrap();
        fs::write(
            &sidecar,
            serde_json::to_string(&PartSidecar {
                offset: 7,
                etag: None,
                total_bytes: 100,
                url: "http://example.invalid/model.gguf".to_string(),
                repo_id: Some("org/repo".to_string()),
                filename: Some("model.gguf".to_string()),
                mirror: Some(MirrorId::HuggingFace),
                chunk_size: None,
                completed_chunks: None,
            })
            .unwrap(),
        )
        .unwrap();
        mgr.discover_resumable_tasks(&dir).await;
        let existing_id = mgr.list_tasks().await[0].task_id.clone();
        let dup = mgr
            .start_download_url(
                "org/repo".to_string(),
                "model.gguf".to_string(),
                MirrorId::HuggingFace,
                "http://example.invalid/model.gguf".to_string(),
                dir.clone(),
                sink,
            )
            .await
            .unwrap();
        assert_eq!(dup.task_id, existing_id);
        assert_eq!(mgr.list_tasks().await.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
