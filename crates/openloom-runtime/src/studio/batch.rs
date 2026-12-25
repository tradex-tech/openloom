use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::ImageReader;
use openloom_core::{
    AppError, BackendKind, DownloadStatus, HardwareSnapshot, MirrorId, QuickEditOps, StudioAsset,
    StudioCatalogItem, StudioCollection, StudioDownloadTask, StudioEditRequest, StudioEngineStatus,
    StudioGenerateRequest, StudioMediaType, StudioModelRecord, StudioModelRole, StudioOperation,
    StudioPromptMode, StudioRemoteModelResult,
};
use serde_json::json;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;
use crate::store::studio::StudioAssetFilter;
use crate::store::{resolve_default_studio_root, resolve_managed_models_dir, Store};
use crate::studio::catalog::{
    build_studio_catalog, catalog_companion_filenames, catalog_display_name,
    cleanup_incomplete_catalog_download, cleanup_incomplete_remote_download,
    discover_resumable_studio_downloads, download_catalog_model, download_remote_studio_model,
    remote_companion_filenames, scan_local_studio_models, search_remote_studio_models,
    StudioFileProgress,
};
use crate::studio::edit::run_edit_image;
use crate::studio::generate::run_generate_image;
use crate::studio::image_ops::{apply_quick_edit, decode_mask_base64, encode_image_bytes};
use crate::studio::onnx_bg::run_remove_background;
use crate::studio::onnx_erase::run_erase_object;
use crate::studio::onnx_runtime::{ensure_onnx_dylib, resolve_onnx_dir};
use crate::studio::prompt_enhance::enhance_studio_prompt;
use crate::studio::sdcpp::{
    get_sdcpp_status, import_sdcpp_zip as import_sdcpp_zip_impl, install_sdcpp_release,
    resolve_sdcpp_dir,
};
use crate::studio::storage::StudioStorage;
use crate::studio::upscale::{
    ensure_realesrgan_installed, resolve_realesrgan_dir, run_upscale_image, UpscalePreset,
};

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone)]
enum StudioDownloadSpec {
    Catalog {
        catalog_id: String,
        mirror: MirrorId,
    },
    Remote {
        repo_id: String,
        filename: String,
        mirror: MirrorId,
    },
}

/// High-level coordinator for Studio assets, collections, instant editing tools, and batch queues.
#[derive(Clone)]
pub struct StudioService {
    active_jobs: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    active_pauses: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    download_tasks: Arc<std::sync::Mutex<HashMap<String, StudioDownloadTask>>>,
    download_specs: Arc<std::sync::Mutex<HashMap<String, StudioDownloadSpec>>>,
}

impl Default for StudioService {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioService {
    pub fn new() -> Self {
        Self {
            active_jobs: Arc::new(Mutex::new(HashMap::new())),
            active_pauses: Arc::new(Mutex::new(HashMap::new())),
            download_tasks: Arc::new(std::sync::Mutex::new(HashMap::new())),
            download_specs: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    pub fn list_download_tasks(&self) -> Vec<StudioDownloadTask> {
        self.download_tasks
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Scans managed Studio directories for unfinished `.part` downloads and restores them
    /// into the Download Queue as `Paused` tasks so users can resume or remove them after restart.
    pub fn discover_resumable_downloads(&self, managed_dir: &Path, store: &Store) {
        let installed = store.list_studio_models(None).unwrap_or_default();
        let default_mirror = self.default_mirror(store);
        let resumable = discover_resumable_studio_downloads(managed_dir, &installed, default_mirror);
        for item in resumable {
            let spec = if let Some(catalog_id) = item.catalog_id {
                StudioDownloadSpec::Catalog {
                    catalog_id,
                    mirror: item.mirror,
                }
            } else if let Some(filename) = item.filename {
                StudioDownloadSpec::Remote {
                    repo_id: item.repo_id.clone(),
                    filename,
                    mirror: item.mirror,
                }
            } else {
                continue;
            };
            if self.find_existing_download_job(&spec).is_some() {
                continue;
            }
            let job_id = Uuid::new_v4().to_string();
            let task = StudioDownloadTask {
                job_id: job_id.clone(),
                display_name: item.display_name,
                repo_id: item.repo_id,
                status: DownloadStatus::Paused,
                phase: "paused".to_string(),
                current_file: item.current_file,
                completed_files: item.completed_files,
                total_files: item.total_files,
                downloaded_bytes: item.downloaded_bytes,
                total_bytes: item.total_bytes,
                speed_bps: 0,
                error: None,
            };
            if let Ok(mut specs) = self.download_specs.lock() {
                specs.insert(job_id.clone(), spec);
            }
            if let Ok(mut tasks) = self.download_tasks.lock() {
                tasks.insert(job_id, task);
            }
        }
    }

    fn update_download_task(&self, task: StudioDownloadTask, sink: &Arc<dyn EventSink>) {
        if let Ok(mut map) = self.download_tasks.lock() {
            map.insert(task.job_id.clone(), task.clone());
        }
        sink.emit_json(
            "studio://download-progress",
            serde_json::to_value(&task).unwrap_or_else(|_| json!({})),
        );
    }

    fn transition_download_state(
        &self,
        job_id: &str,
        status: DownloadStatus,
        phase: &str,
        error: Option<String>,
        sink: &Arc<dyn EventSink>,
    ) {
        let updated = self.download_tasks.lock().ok().and_then(|mut map| {
            let entry = map.get_mut(job_id)?;
            entry.status = status;
            entry.phase = phase.to_string();
            entry.speed_bps = 0;
            entry.error = error;
            Some(entry.clone())
        });
        if let Some(task) = updated {
            sink.emit_json(
                "studio://download-progress",
                serde_json::to_value(&task).unwrap_or_else(|_| json!({})),
            );
        }
    }

    pub fn studio_root(&self, store: &Store) -> PathBuf {
        store
            .get_setting("studio_root")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(PathBuf::from))
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(resolve_default_studio_root)
    }

    pub fn default_mirror(&self, store: &Store) -> MirrorId {
        match store
            .get_setting("default_mirror")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .as_deref()
        {
            Some("hf-mirror") => MirrorId::HfMirror,
            Some("modelscope") => MirrorId::ModelScope,
            _ => MirrorId::HuggingFace,
        }
    }

    pub fn hf_token(&self, store: &Store) -> Option<String> {
        store
            .get_setting("hf_token")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.trim().is_empty())
    }

    pub fn default_feather_px(&self, store: &Store) -> u32 {
        store
            .get_setting("studio_default_feather_px")
            .ok()
            .flatten()
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or(16)
    }

    pub async fn register_job(&self) -> (String, Arc<AtomicBool>) {
        let id = Uuid::new_v4().to_string();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_jobs
            .lock()
            .await
            .insert(id.clone(), Arc::clone(&cancel));
        (id, cancel)
    }

    pub async fn cancel_job(&self, job_id: &str) -> bool {
        if let Some(flag) = self.active_jobs.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
        false
    }

    pub async fn finish_job(&self, job_id: &str) {
        self.active_jobs.lock().await.remove(job_id);
        self.active_pauses.lock().await.remove(job_id);
    }

    pub async fn pause_download(&self, job_id: &str, sink: &Arc<dyn EventSink>) -> bool {
        let paused = if let Some(flag) = self.active_pauses.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        };
        if paused {
            self.transition_download_state(job_id, DownloadStatus::Paused, "paused", None, sink);
        }
        paused
    }

    pub async fn resume_download(
        &self,
        store: Store,
        job_id: String,
        sink: Arc<dyn EventSink>,
    ) -> Result<(), AppError> {
        let spec = self
            .download_specs
            .lock()
            .ok()
            .and_then(|m| m.get(&job_id).cloned())
            .ok_or_else(|| AppError::DownloadNotFound(job_id.clone()))?;

        if self.active_jobs.lock().await.contains_key(&job_id) {
            return Ok(());
        }

        let (display_name, repo_id) = match &spec {
            StudioDownloadSpec::Catalog { catalog_id, .. } => {
                (catalog_display_name(catalog_id), catalog_id.clone())
            }
            StudioDownloadSpec::Remote {
                repo_id, filename, ..
            } => (
                filename
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(filename)
                    .to_string(),
                repo_id.clone(),
            ),
        };

        let existing = self
            .download_tasks
            .lock()
            .ok()
            .and_then(|m| m.get(&job_id).cloned());
        let resumed_task = StudioDownloadTask {
            job_id: job_id.clone(),
            display_name,
            repo_id,
            status: DownloadStatus::Downloading,
            phase: "downloading_model".to_string(),
            current_file: existing
                .as_ref()
                .map(|t| t.current_file.clone())
                .unwrap_or_default(),
            completed_files: existing.as_ref().map(|t| t.completed_files).unwrap_or(0),
            total_files: existing.as_ref().map(|t| t.total_files).unwrap_or(1),
            downloaded_bytes: existing.as_ref().map(|t| t.downloaded_bytes).unwrap_or(0),
            total_bytes: existing.as_ref().map(|t| t.total_bytes).unwrap_or(0),
            speed_bps: 0,
            error: None,
        };
        self.update_download_task(resumed_task, &sink);
        self.spawn_studio_download_job(job_id, store, spec, sink)
            .await;
        Ok(())
    }

    fn other_active_companion_filenames(&self, exclude_job_id: &str) -> HashSet<String> {
        let mut out = HashSet::new();
        let active_ids: HashSet<String> = self
            .download_tasks
            .lock()
            .ok()
            .map(|m| {
                m.iter()
                    .filter(|(id, t)| {
                        id.as_str() != exclude_job_id
                            && matches!(
                                t.status,
                                DownloadStatus::Downloading | DownloadStatus::Paused
                            )
                    })
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if let Ok(specs) = self.download_specs.lock() {
            for id in active_ids {
                let Some(spec) = specs.get(&id) else {
                    continue;
                };
                let names = match spec {
                    StudioDownloadSpec::Catalog { catalog_id, .. } => {
                        catalog_companion_filenames(catalog_id)
                    }
                    StudioDownloadSpec::Remote {
                        repo_id, filename, ..
                    } => remote_companion_filenames(repo_id, filename),
                };
                for n in names {
                    out.insert(n.to_ascii_lowercase());
                }
            }
        }
        out
    }

    fn cleanup_spec_files(&self, store: &Store, job_id: &str, spec: &StudioDownloadSpec) {
        let managed = store
            .get_managed_models_dir()
            .unwrap_or_else(|_| resolve_managed_models_dir());
        let installed = store.list_studio_models(None).unwrap_or_default();
        let other_active = self.other_active_companion_filenames(job_id);
        match spec {
            StudioDownloadSpec::Catalog { catalog_id, .. } => {
                cleanup_incomplete_catalog_download(&managed, catalog_id, &installed, &other_active);
            }
            StudioDownloadSpec::Remote {
                repo_id, filename, ..
            } => {
                cleanup_incomplete_remote_download(
                    &managed,
                    repo_id,
                    filename,
                    &installed,
                    &other_active,
                );
            }
        }
    }

    pub async fn remove_download(&self, store: &Store, job_id: &str) -> Result<(), AppError> {
        let was_active = if let Some(flag) = self.active_jobs.lock().await.get(job_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        };
        self.active_pauses.lock().await.remove(job_id);
        let prev_status = self
            .download_tasks
            .lock()
            .ok()
            .and_then(|mut map| map.remove(job_id))
            .map(|t| t.status);
        let spec = self
            .download_specs
            .lock()
            .ok()
            .and_then(|mut map| map.remove(job_id));
        if !was_active && prev_status != Some(DownloadStatus::Completed) {
            if let Some(sp) = spec {
                self.cleanup_spec_files(store, job_id, &sp);
            }
        }
        Ok(())
    }

    async fn spawn_studio_download_job(
        &self,
        job_id: String,
        store: Store,
        spec: StudioDownloadSpec,
        sink: Arc<dyn EventSink>,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        let pause = Arc::new(AtomicBool::new(false));
        self.active_jobs
            .lock()
            .await
            .insert(job_id.clone(), Arc::clone(&cancel));
        self.active_pauses
            .lock()
            .await
            .insert(job_id.clone(), Arc::clone(&pause));

        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let managed = store
                .get_managed_models_dir()
                .unwrap_or_else(|_| resolve_managed_models_dir());
            let token = svc.hf_token(&store);
            let (display_name, repo_id) = match &spec {
                StudioDownloadSpec::Catalog { catalog_id, .. } => {
                    (catalog_display_name(catalog_id), catalog_id.clone())
                }
                StudioDownloadSpec::Remote {
                    repo_id, filename, ..
                } => (
                    filename
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(filename)
                        .to_string(),
                    repo_id.clone(),
                ),
            };

            let svc_p = svc.clone();
            let jid_p = jid.clone();
            let name_p = display_name.clone();
            let repo_p = repo_id.clone();
            let sink_p = sink.clone();
            let on_progress = move |fp: StudioFileProgress| {
                svc_p.update_download_task(
                    StudioDownloadTask {
                        job_id: jid_p.clone(),
                        display_name: name_p.clone(),
                        repo_id: repo_p.clone(),
                        status: DownloadStatus::Downloading,
                        phase: if fp.completed_files > 0 {
                            "downloading_companion".to_string()
                        } else {
                            "downloading_model".to_string()
                        },
                        current_file: fp.current_file,
                        completed_files: fp.completed_files,
                        total_files: fp.total_files,
                        downloaded_bytes: fp.downloaded_bytes,
                        total_bytes: fp.total_bytes,
                        speed_bps: fp.speed_bps,
                        error: None,
                    },
                    &sink_p,
                );
            };

            let res = match &spec {
                StudioDownloadSpec::Catalog { catalog_id, mirror } => {
                    download_catalog_model(
                        &managed,
                        catalog_id,
                        *mirror,
                        token.as_deref(),
                        &jid,
                        &cancel,
                        Some(&pause),
                        store.get_download_concurrency(),
                        &sink,
                        on_progress,
                    )
                    .await
                }
                StudioDownloadSpec::Remote {
                    repo_id: r_id,
                    filename,
                    mirror,
                } => {
                    download_remote_studio_model(
                        &managed,
                        r_id,
                        filename,
                        *mirror,
                        token.as_deref(),
                        &jid,
                        &cancel,
                        Some(&pause),
                        store.get_download_concurrency(),
                        &sink,
                        on_progress,
                    )
                    .await
                }
            };

            match res {
                Ok(record) => {
                    let _ = store.upsert_studio_model(&record);
                    svc.update_download_task(
                        StudioDownloadTask {
                            job_id: jid.clone(),
                            display_name,
                            repo_id,
                            status: DownloadStatus::Completed,
                            phase: "done".to_string(),
                            current_file: record.display_name.clone(),
                            completed_files: 1,
                            total_files: 1,
                            downloaded_bytes: record.total_size_bytes,
                            total_bytes: record.total_size_bytes,
                            speed_bps: 0,
                            error: None,
                        },
                        &sink,
                    );
                    sink.emit_json("studio://assets-updated", json!({ "modelId": record.id }));
                    sink.emit_json("studio://job-done", json!({ "jobId": jid, "assets": [] }));
                }
                Err(err) => {
                    let is_cancelled = cancel.load(Ordering::SeqCst);
                    let is_paused = pause.load(Ordering::SeqCst);
                    if is_cancelled {
                        svc.cleanup_spec_files(&store, &jid, &spec);
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Cancelled,
                            "cancelled",
                            None,
                            &sink,
                        );
                    } else if is_paused {
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Paused,
                            "paused",
                            None,
                            &sink,
                        );
                    } else {
                        let msg = err.to_payload().message;
                        svc.transition_download_state(
                            &jid,
                            DownloadStatus::Error,
                            "error",
                            Some(msg),
                            &sink,
                        );
                        sink.emit_json(
                            "studio://job-error",
                            json!({ "jobId": jid, "error": err.to_payload() }),
                        );
                    }
                }
            }
            svc.finish_job(&jid).await;
        });
    }

    // ── Collections & Physical Folders ───────────────────────────────────────

    pub fn list_collections(&self, store: &Store) -> Result<Vec<StudioCollection>, AppError> {
        store.list_studio_collections()
    }

    pub fn create_collection(&self, store: &Store, name: &str) -> Result<StudioCollection, AppError> {
        let root = self.studio_root(store);
        StudioStorage::ensure_layout(&root)?;
        let folder = StudioStorage::sanitize_folder_name(name);
        fs::create_dir_all(root.join(&folder))?;
        store.create_studio_collection(name, &folder)
    }

    pub fn rename_collection(
        &self,
        store: &Store,
        collection_id: &str,
        new_name: &str,
    ) -> Result<StudioCollection, AppError> {
        let root = self.studio_root(store);
        let existing = store.get_studio_collection(collection_id)?;
        let new_folder = StudioStorage::sanitize_folder_name(new_name);
        if existing.folder_name != new_folder {
            StudioStorage::rename_collection_dir(&root, &existing.folder_name, &new_folder)?;
        }
        match store.rename_studio_collection(collection_id, new_name, &new_folder) {
            Ok(updated) => {
                // Keep stored file paths consistent with renamed physical folder.
                if existing.folder_name != new_folder {
                    let old_prefix = root.join(&existing.folder_name);
                    let new_prefix = root.join(&new_folder);
                    if let Ok(assets) = store.list_studio_assets(&StudioAssetFilter {
                        collection_id: Some(collection_id.to_string()),
                        ..Default::default()
                    }) {
                        for asset in assets {
                            let cur = PathBuf::from(&asset.file_path);
                            if let Ok(rel) = cur.strip_prefix(&old_prefix) {
                                let updated_path = new_prefix.join(rel);
                                let _ = store.move_studio_asset(
                                    &asset.id,
                                    Some(collection_id),
                                    &updated_path.to_string_lossy(),
                                );
                            }
                        }
                    }
                }
                Ok(updated)
            }
            Err(e) => {
                if existing.folder_name != new_folder {
                    let _ = StudioStorage::rename_collection_dir(&root, &new_folder, &existing.folder_name);
                }
                Err(e)
            }
        }
    }

    pub fn delete_collection(
        &self,
        store: &Store,
        collection_id: &str,
        move_to_inbox: bool,
    ) -> Result<(), AppError> {
        let root = self.studio_root(store);
        let col = store.get_studio_collection(collection_id)?;
        if move_to_inbox {
            let assets = store.list_studio_assets(&StudioAssetFilter {
                collection_id: Some(collection_id.to_string()),
                ..Default::default()
            })?;
            for asset in assets {
                let cur = PathBuf::from(&asset.file_path);
                if cur.exists() {
                    if let Ok(dest) = StudioStorage::move_asset_file(&cur, &root, None) {
                        let _ = store.move_studio_asset(&asset.id, None, &dest.to_string_lossy());
                    }
                }
            }
            let dir = root.join(&col.folder_name);
            let _ = fs::remove_dir(&dir); // only removes if empty
        }
        store.delete_studio_collection(collection_id)
    }

    // ── Assets ───────────────────────────────────────────────────────────────

    pub fn list_assets(
        &self,
        store: &Store,
        filter: &StudioAssetFilter,
    ) -> Result<Vec<StudioAsset>, AppError> {
        store.list_studio_assets(filter)
    }

    pub fn get_lineage(&self, store: &Store, root_asset_id: &str) -> Result<Vec<StudioAsset>, AppError> {
        store.get_studio_lineage(root_asset_id)
    }

    pub fn move_asset(
        &self,
        store: &Store,
        asset_id: &str,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let asset = store.get_studio_asset(asset_id)?;
        let target_folder = match collection_id {
            Some(cid) => Some(store.get_studio_collection(cid)?.folder_name),
            None => None,
        };
        let old_path = PathBuf::from(&asset.file_path);
        let new_path = StudioStorage::move_asset_file(&old_path, &root, target_folder.as_deref())?;
        match store.move_studio_asset(asset_id, collection_id, &new_path.to_string_lossy()) {
            Ok(updated) => Ok(updated),
            Err(e) => {
                // Roll back physical move if DB update fails.
                let old_folder = asset
                    .collection_id
                    .as_deref()
                    .and_then(|cid| store.get_studio_collection(cid).ok())
                    .map(|c| c.folder_name);
                let _ = StudioStorage::move_asset_file(&new_path, &root, old_folder.as_deref());
                Err(e)
            }
        }
    }

    pub fn import_image_path(
        &self,
        store: &Store,
        source_path: &Path,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let bytes = fs::read(source_path)?;
        let ext = source_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png");
        self.save_new_asset(
            store,
            collection_id,
            None,
            StudioOperation::Import,
            &bytes,
            ext,
            None,
            None,
            None,
            None,
            "{}",
            None,
        )
    }

    pub fn import_image_bytes(
        &self,
        store: &Store,
        bytes_base64: &str,
        mime_type: Option<&str>,
        collection_id: Option<&str>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let folder = collection_id
            .and_then(|cid| store.get_studio_collection(cid).ok())
            .map(|c| c.folder_name);
        let id = Uuid::new_v4().to_string();
        let saved = StudioStorage::import_image_from_base64(
            &root,
            folder.as_deref(),
            &id,
            bytes_base64,
            mime_type,
        )?;
        let asset = StudioAsset {
            id: id.clone(),
            collection_id: collection_id.map(str::to_string),
            media_type: StudioMediaType::Image,
            root_asset_id: id,
            parent_asset_id: None,
            version_index: 1,
            operation: StudioOperation::Import,
            file_path: saved.file_path.to_string_lossy().into_owned(),
            thumb_path: Some(saved.thumb_path.to_string_lossy().into_owned()),
            mime_type: saved.mime_type,
            width: saved.width,
            height: saved.height,
            duration_ms: None,
            file_size_bytes: saved.file_size_bytes,
            model_id: None,
            prompt: None,
            enhanced_prompt: None,
            negative_prompt: None,
            params_json: "{}".to_string(),
            elapsed_ms: None,
            is_favorite: false,
            tags: vec![],
            created_at_ms: current_timestamp_ms(),
        };
        store.insert_studio_asset(&asset)?;
        Ok(asset)
    }

    pub fn export_asset(
        &self,
        store: &Store,
        asset_id: &str,
        target_path: &Path,
        format: Option<&str>,
        quality: Option<u8>,
    ) -> Result<(), AppError> {
        let asset = store.get_studio_asset(asset_id)?;
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let fmt = format
            .or_else(|| target_path.extension().and_then(|s| s.to_str()))
            .unwrap_or("png")
            .to_ascii_lowercase();
        let img = ImageReader::open(&asset.file_path)
            .map_err(|e| AppError::Io(e.to_string()))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .decode()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .to_rgba8();
        let (bytes, _) = encode_image_bytes(&img, &fmt, quality.unwrap_or(92).clamp(1, 100))?;
        fs::write(target_path, bytes)?;
        Ok(())
    }

    pub fn delete_asset(
        &self,
        store: &Store,
        asset_id: &str,
        delete_file: bool,
    ) -> Result<(), AppError> {
        let asset = store.get_studio_asset(asset_id)?;
        store.delete_studio_asset(asset_id)?;
        if delete_file {
            let _ = fs::remove_file(&asset.file_path);
            if let Some(tp) = asset.thumb_path {
                let _ = fs::remove_file(tp);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_new_asset(
        &self,
        store: &Store,
        collection_id: Option<&str>,
        parent: Option<&StudioAsset>,
        operation: StudioOperation,
        bytes: &[u8],
        ext: &str,
        model_id: Option<String>,
        prompt: Option<String>,
        enhanced_prompt: Option<String>,
        negative_prompt: Option<String>,
        params_json: &str,
        elapsed_ms: Option<i64>,
    ) -> Result<StudioAsset, AppError> {
        let root = self.studio_root(store);
        let folder = collection_id
            .and_then(|cid| store.get_studio_collection(cid).ok())
            .map(|c| c.folder_name);
        let id = Uuid::new_v4().to_string();
        let saved =
            StudioStorage::save_image_bytes(&root, folder.as_deref(), &id, operation, bytes, ext)?;

        let (root_asset_id, parent_asset_id, version_index) = match parent {
            Some(p) => (
                p.root_asset_id.clone(),
                Some(p.id.clone()),
                store.next_studio_version_index(&p.root_asset_id)?,
            ),
            None => (id.clone(), None, 1),
        };

        let asset = StudioAsset {
            id,
            collection_id: collection_id.map(str::to_string),
            media_type: StudioMediaType::Image,
            root_asset_id,
            parent_asset_id,
            version_index,
            operation,
            file_path: saved.file_path.to_string_lossy().into_owned(),
            thumb_path: Some(saved.thumb_path.to_string_lossy().into_owned()),
            mime_type: saved.mime_type,
            width: saved.width,
            height: saved.height,
            duration_ms: None,
            file_size_bytes: saved.file_size_bytes,
            model_id,
            prompt,
            enhanced_prompt,
            negative_prompt,
            params_json: params_json.to_string(),
            elapsed_ms,
            is_favorite: false,
            tags: vec![],
            created_at_ms: current_timestamp_ms(),
        };
        store.insert_studio_asset(&asset)?;
        Ok(asset)
    }

    // ── Instant Edit Tools ───────────────────────────────────────────────────

    pub fn run_quick_edit(
        &self,
        store: &Store,
        asset_id: &str,
        ops: &QuickEditOps,
        sink: &Arc<dyn EventSink>,
    ) -> Result<StudioAsset, AppError> {
        let start = Instant::now();
        let parent = store.get_studio_asset(asset_id)?;
        let img = ImageReader::open(&parent.file_path)
            .map_err(|e| AppError::Io(e.to_string()))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .decode()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .to_rgba8();

        let (bytes, ext, _w, _h) = apply_quick_edit(&img, ops)?;
        let params_json = serde_json::to_string(ops).unwrap_or_else(|_| "{}".to_string());
        let asset = self.save_new_asset(
            store,
            parent.collection_id.as_deref(),
            Some(&parent),
            StudioOperation::QuickEdit,
            &bytes,
            &ext,
            None,
            None,
            None,
            None,
            &params_json,
            Some(start.elapsed().as_millis() as i64),
        )?;
        sink.emit_json(
            "studio://assets-updated",
            json!({ "collectionId": asset.collection_id, "rootAssetId": asset.root_asset_id }),
        );
        Ok(asset)
    }

    pub async fn start_remove_background(
        &self,
        store: Store,
        asset_id: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let src = ImageReader::open(&parent.file_path)
                    .map_err(|e| AppError::Io(e.to_string()))?
                    .with_guessed_format()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .decode()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .to_rgba8();
                let mirror = svc.default_mirror(&store);
                let token = svc.hf_token(&store);
                let onnx_dir = resolve_onnx_dir();
                let out_img =
                    run_remove_background(&onnx_dir, &src, mirror, token.as_deref(), &jid, &sink)
                        .await?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Internal("Cancelled".to_string()));
                }
                let (bytes, _) = encode_image_bytes(&out_img, "png", 100)?;
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::BgRemove,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    r#"{"model":"rmbg-1.4"}"#,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    pub async fn start_erase_object(
        &self,
        store: Store,
        asset_id: String,
        mask_base64: String,
        feather_px: Option<u32>,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let src = ImageReader::open(&parent.file_path)
                    .map_err(|e| AppError::Io(e.to_string()))?
                    .with_guessed_format()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .decode()
                    .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                    .to_rgba8();
                let mask = decode_mask_base64(&mask_base64, src.width(), src.height())?;
                let feather = feather_px.unwrap_or_else(|| svc.default_feather_px(&store));
                let mirror = svc.default_mirror(&store);
                let token = svc.hf_token(&store);
                let onnx_dir = resolve_onnx_dir();
                let out_img = run_erase_object(
                    &onnx_dir,
                    &src,
                    &mask,
                    feather,
                    mirror,
                    token.as_deref(),
                    &jid,
                    &sink,
                )
                .await?;
                if cancel.load(Ordering::SeqCst) {
                    return Err(AppError::Internal("Cancelled".to_string()));
                }
                let (bytes, _) = encode_image_bytes(&out_img, "png", 100)?;
                let params_json = json!({ "model": "lama", "featherPx": feather }).to_string();
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::Erase,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    &params_json,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    pub async fn start_upscale_image(
        &self,
        store: Store,
        asset_id: String,
        scale: u8,
        preset_str: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let start = Instant::now();
            let result: Result<StudioAsset, AppError> = async {
                let parent = store.get_studio_asset(&asset_id)?;
                let preset = UpscalePreset::from_str_lossy(&preset_str);
                let tmp_out = std::env::temp_dir()
                    .join(format!("openloom_upscale_{}.png", Uuid::new_v4().simple()));
                let install_dir = resolve_realesrgan_dir();
                let res = run_upscale_image(
                    &install_dir,
                    Path::new(&parent.file_path),
                    &tmp_out,
                    scale,
                    preset,
                    &cancel,
                    &jid,
                    &sink,
                )
                .await;
                if let Err(e) = res {
                    let _ = fs::remove_file(&tmp_out);
                    return Err(e);
                }
                let bytes = fs::read(&tmp_out)?;
                let _ = fs::remove_file(&tmp_out);
                let params_json =
                    json!({ "scale": scale, "preset": preset.model_name() }).to_string();
                svc.save_new_asset(
                    &store,
                    parent.collection_id.as_deref(),
                    Some(&parent),
                    StudioOperation::Upscale,
                    &bytes,
                    "png",
                    None,
                    None,
                    None,
                    None,
                    &params_json,
                    Some(start.elapsed().as_millis() as i64),
                )
            }
            .await;

            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, result);
        });

        job_id
    }

    /// Runs a sequential batch job (`bg_remove` or `upscale`) across multiple image files.
    /// Individual file errors are skipped cleanly without aborting remaining items.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_batch(
        &self,
        store: Store,
        paths: Vec<String>,
        tool: String,
        output_dir: String,
        scale: u8,
        preset_str: String,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (batch_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let bid = batch_id.clone();

        tokio::spawn(async move {
            let out_root = PathBuf::from(&output_dir);
            let _ = fs::create_dir_all(&out_root);
            let total = paths.len();
            let mirror = svc.default_mirror(&store);
            let token = svc.hf_token(&store);
            let preset = UpscalePreset::from_str_lossy(&preset_str);
            let mut last_emit = Instant::now() - PROGRESS_THROTTLE;
            let mut succeeded = 0usize;

            for (idx, p_str) in paths.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    sink.emit_json(
                        "studio://job-error",
                        json!({
                            "jobId": bid,
                            "error": AppError::Internal("Cancelled".to_string()).to_payload(),
                        }),
                    );
                    svc.finish_job(&bid).await;
                    return;
                }

                if last_emit.elapsed() >= PROGRESS_THROTTLE || idx == 0 {
                    last_emit = Instant::now();
                    let pct = if total > 0 {
                        idx as f64 / total as f64 * 100.0
                    } else {
                        100.0
                    };
                    sink.emit_json(
                        "studio://job-progress",
                        json!({
                            "jobId": bid,
                            "batchId": bid,
                            "phase": "batch_processing",
                            "itemIndex": idx + 1,
                            "itemTotal": total,
                            "currentStep": idx + 1,
                            "totalSteps": total,
                            "percent": pct,
                        }),
                    );
                }

                let src_path = PathBuf::from(p_str);
                let stem = src_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image");
                let target_path = out_root.join(format!("{stem}_{tool}.png"));

                let item_ok = if tool == "upscale" {
                    run_upscale_image(
                        &resolve_realesrgan_dir(),
                        &src_path,
                        &target_path,
                        scale,
                        preset,
                        &cancel,
                        &bid,
                        &sink,
                    )
                    .await
                    .is_ok()
                } else {
                    match ImageReader::open(&src_path)
                        .ok()
                        .and_then(|r| r.with_guessed_format().ok())
                        .and_then(|r| r.decode().ok())
                    {
                        Some(dyn_img) => {
                            let rgba = dyn_img.to_rgba8();
                            match run_remove_background(
                                &resolve_onnx_dir(),
                                &rgba,
                                mirror,
                                token.as_deref(),
                                &bid,
                                &sink,
                            )
                            .await
                            {
                                Ok(out_img) => {
                                    if let Ok((bytes, _)) = encode_image_bytes(&out_img, "png", 100)
                                    {
                                        fs::write(&target_path, bytes).is_ok()
                                    } else {
                                        false
                                    }
                                }
                                Err(_) => false,
                            }
                        }
                        None => false,
                    }
                };

                if item_ok {
                    succeeded += 1;
                }
            }

            svc.finish_job(&bid).await;
            sink.emit_json(
                "studio://job-progress",
                json!({
                    "jobId": bid,
                    "batchId": bid,
                    "phase": "done",
                    "itemIndex": total,
                    "itemTotal": total,
                    "currentStep": succeeded,
                    "totalSteps": total,
                    "percent": 100.0,
                }),
            );
            sink.emit_json("studio://job-done", json!({ "jobId": bid, "assets": [] }));
        });

        batch_id
    }

    pub async fn install_tool_runtime(
        &self,
        engine_kind: &str,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        let (job_id, _) = self.register_job().await;
        let res = match engine_kind {
            "realesrgan" => {
                let p = ensure_realesrgan_installed(&resolve_realesrgan_dir(), &job_id, &sink).await?;
                Ok(p.to_string_lossy().into_owned())
            }
            "onnx" => {
                let p = ensure_onnx_dylib(&resolve_onnx_dir(), &job_id, &sink).await?;
                Ok(p.to_string_lossy().into_owned())
            }
            other => Err(AppError::EngineUnsupported(format!(
                "Tool runtime not yet available in Sprint D1: {other}"
            ))),
        };
        self.finish_job(&job_id).await;
        res
    }

    // ── Models, Catalog, sd.cpp Engine & Generation (Sprint D3) ──────────────

    pub fn list_models(
        &self,
        store: &Store,
        role: Option<StudioModelRole>,
    ) -> Result<Vec<StudioModelRecord>, AppError> {
        store.list_studio_models(role)
    }

    pub fn get_catalog(
        &self,
        store: &Store,
        hw: &HardwareSnapshot,
    ) -> Result<Vec<StudioCatalogItem>, AppError> {
        let installed = store.list_studio_models(None)?;
        Ok(build_studio_catalog(hw, &installed))
    }

    pub fn scan_local_models(
        &self,
        store: &Store,
        directory_path: &Path,
    ) -> Result<Vec<StudioModelRecord>, AppError> {
        let found = scan_local_studio_models(directory_path)?;
        for rec in &found {
            store.upsert_studio_model(rec)?;
        }
        Ok(found)
    }

    pub fn delete_model(&self, store: &Store, model_id: &str) -> Result<(), AppError> {
        store.delete_studio_model(model_id)
    }

    pub fn get_sdcpp_engine_status(&self) -> StudioEngineStatus {
        get_sdcpp_status(&resolve_sdcpp_dir())
    }

    pub async fn install_sdcpp_engine(
        &self,
        backend: BackendKind,
        sink: Arc<dyn EventSink>,
    ) -> Result<StudioEngineStatus, AppError> {
        let (job_id, _) = self.register_job().await;
        let res = install_sdcpp_release(&resolve_sdcpp_dir(), backend, &job_id, &sink).await;
        self.finish_job(&job_id).await;
        res
    }

    pub fn import_sdcpp_zip(
        &self,
        zip_path: &Path,
        backend: BackendKind,
    ) -> Result<StudioEngineStatus, AppError> {
        import_sdcpp_zip_impl(&resolve_sdcpp_dir(), zip_path, backend, "offline-import")
    }

    fn find_existing_download_job(&self, match_spec: &StudioDownloadSpec) -> Option<String> {
        let tasks = self.download_tasks.lock().ok()?;
        let specs = self.download_specs.lock().ok()?;
        for (id, spec) in specs.iter() {
            let Some(task) = tasks.get(id) else {
                continue;
            };
            if !matches!(
                task.status,
                DownloadStatus::Downloading | DownloadStatus::Paused
            ) {
                continue;
            }
            let same = match (spec, match_spec) {
                (
                    StudioDownloadSpec::Catalog { catalog_id: a, .. },
                    StudioDownloadSpec::Catalog { catalog_id: b, .. },
                ) => a == b,
                (
                    StudioDownloadSpec::Remote {
                        repo_id: ra,
                        filename: fa,
                        ..
                    },
                    StudioDownloadSpec::Remote {
                        repo_id: rb,
                        filename: fb,
                        ..
                    },
                ) => ra == rb && fa == fb,
                _ => false,
            };
            if same {
                return Some(id.clone());
            }
        }
        None
    }

    pub async fn start_download_catalog_model(
        &self,
        store: Store,
        catalog_id: String,
        mirror: MirrorId,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let spec = StudioDownloadSpec::Catalog {
            catalog_id: catalog_id.clone(),
            mirror,
        };
        if let Some(existing_id) = self.find_existing_download_job(&spec) {
            return existing_id;
        }
        let jid = Uuid::new_v4().to_string();
        let display_name = catalog_display_name(&catalog_id);
        if let Ok(mut map) = self.download_specs.lock() {
            map.insert(jid.clone(), spec.clone());
        }
        let initial = StudioDownloadTask {
            job_id: jid.clone(),
            display_name: display_name.clone(),
            repo_id: catalog_id,
            status: DownloadStatus::Downloading,
            phase: "downloading_model".to_string(),
            current_file: display_name,
            completed_files: 0,
            total_files: 1,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            error: None,
        };
        self.update_download_task(initial, &sink);
        self.spawn_studio_download_job(jid.clone(), store, spec, sink)
            .await;
        jid
    }

    pub async fn search_remote_models(
        &self,
        store: &Store,
        hw: &HardwareSnapshot,
        query: &str,
        mirror: MirrorId,
        limit: usize,
        only_fitting: bool,
    ) -> Result<Vec<StudioRemoteModelResult>, AppError> {
        let managed = store
            .get_managed_models_dir()
            .unwrap_or_else(|_| resolve_managed_models_dir());
        let token = self.hf_token(store);
        search_remote_studio_models(
            hw,
            &managed,
            query,
            mirror,
            limit,
            only_fitting,
            token.as_deref(),
        )
        .await
    }

    pub async fn start_download_remote_model(
        &self,
        store: Store,
        repo_id: String,
        filename: String,
        mirror: MirrorId,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let spec = StudioDownloadSpec::Remote {
            repo_id: repo_id.clone(),
            filename: filename.clone(),
            mirror,
        };
        if let Some(existing_id) = self.find_existing_download_job(&spec) {
            return existing_id;
        }
        let jid = Uuid::new_v4().to_string();
        let display_name = filename
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&filename)
            .to_string();
        if let Ok(mut map) = self.download_specs.lock() {
            map.insert(jid.clone(), spec.clone());
        }
        self.update_download_task(
            StudioDownloadTask {
                job_id: jid.clone(),
                display_name: display_name.clone(),
                repo_id,
                status: DownloadStatus::Downloading,
                phase: "downloading_model".to_string(),
                current_file: display_name,
                completed_files: 0,
                total_files: 1,
                downloaded_bytes: 0,
                total_bytes: 0,
                speed_bps: 0,
                error: None,
            },
            &sink,
        );
        self.spawn_studio_download_job(jid.clone(), store, spec, sink)
            .await;
        jid
    }

    pub async fn enhance_prompt(
        &self,
        store: &Store,
        runtime: &RuntimeController,
        raw_prompt: &str,
        mode: StudioPromptMode,
        target_family: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        enhance_studio_prompt(store, runtime, raw_prompt, mode, target_family, sink).await
    }

    pub async fn start_generate_image(
        &self,
        store: Store,
        runtime: RuntimeController,
        req: StudioGenerateRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let res = run_generate_image(&svc, &store, &runtime, &req, &cancel, &jid, &sink).await;
            svc.finish_job(&jid).await;
            match res {
                Ok(assets) => {
                    if let Some(first) = assets.first() {
                        sink.emit_json(
                            "studio://assets-updated",
                            json!({
                                "collectionId": first.collection_id,
                                "rootAssetId": first.root_asset_id,
                            }),
                        );
                    }
                    sink.emit_json("studio://job-done", json!({ "jobId": jid, "assets": assets }));
                }
                Err(err) => {
                    sink.emit_json(
                        "studio://job-error",
                        json!({ "jobId": jid, "error": err.to_payload() }),
                    );
                }
            }
        });

        job_id
    }

    pub async fn start_edit_image(
        &self,
        store: Store,
        runtime: RuntimeController,
        req: StudioEditRequest,
        sink: Arc<dyn EventSink>,
    ) -> String {
        let (job_id, cancel) = self.register_job().await;
        let svc = self.clone();
        let jid = job_id.clone();

        tokio::spawn(async move {
            let res = run_edit_image(&svc, &store, &runtime, &req, &cancel, &jid, &sink).await;
            svc.finish_job(&jid).await;
            emit_job_outcome(&sink, &jid, res);
        });

        job_id
    }
}

fn emit_job_outcome(sink: &Arc<dyn EventSink>, job_id: &str, result: Result<StudioAsset, AppError>) {
    match result {
        Ok(asset) => {
            sink.emit_json(
                "studio://assets-updated",
                json!({
                    "collectionId": asset.collection_id,
                    "rootAssetId": asset.root_asset_id,
                }),
            );
            sink.emit_json("studio://job-done", json!({ "jobId": job_id, "assets": [asset] }));
        }
        Err(err) => {
            sink.emit_json(
                "studio://job-error",
                json!({ "jobId": job_id, "error": err.to_payload() }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use image::{Rgba, RgbaImage};
    use serde_json::json;

    #[tokio::test]
    async fn studio_service_collections_assets_quick_edit_and_cancel() {
        let root = std::env::temp_dir().join(format!(
            "openloom_studio_svc_test_{}",
            Uuid::new_v4().simple()
        ));
        let store = Store::open_in_memory().unwrap();
        store.set_setting("studio_root", &json!(root.to_string_lossy())).unwrap();
        let svc = StudioService::new();
        let _ = tracing_subscriber::fmt()
            .with_env_filter("info")
            .with_test_writer()
            .try_init();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);

        // Job registration and cancellation flag.
        let (jid, flag) = svc.register_job().await;
        assert!(!flag.load(Ordering::SeqCst));
        assert!(svc.cancel_job(&jid).await);
        assert!(flag.load(Ordering::SeqCst));
        svc.finish_job(&jid).await;
        assert!(!svc.cancel_job(&jid).await);

        // Collection create -> import -> quick edit -> rename -> move -> delete to inbox.
        let col = svc.create_collection(&store, "新品海報").unwrap();
        assert!(root.join("新品海報").exists());

        let img = RgbaImage::from_pixel(100, 100, Rgba([40, 80, 120, 255]));
        let (png, _) = encode_image_bytes(&img, "png", 100).unwrap();
        let v1 = svc
            .save_new_asset(
                &store,
                Some(&col.id),
                None,
                StudioOperation::Import,
                &png,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                None,
            )
            .unwrap();

        let v2 = svc
            .run_quick_edit(
                &store,
                &v1.id,
                &QuickEditOps {
                    crop_x: None,
                    crop_y: None,
                    crop_width: None,
                    crop_height: None,
                    resize_width: Some(50),
                    resize_height: Some(50),
                    bg_fill_hex: None,
                    output_format: Some("png".to_string()),
                    quality: Some(90),
                },
                &sink,
            )
            .unwrap();
        assert_eq!(v2.root_asset_id, v1.id);
        assert_eq!(v2.version_index, 2);
        assert_eq!((v2.width, v2.height), (50, 50));

        let renamed = svc.rename_collection(&store, &col.id, "簡報素材").unwrap();
        assert_eq!(renamed.folder_name, "簡報素材");
        assert!(PathBuf::from(store.get_studio_asset(&v1.id).unwrap().file_path).exists());

        svc.delete_collection(&store, &col.id, true).unwrap();
        let after = store.get_studio_asset(&v1.id).unwrap();
        assert!(after.collection_id.is_none());
        assert!(PathBuf::from(&after.file_path).exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    #[ignore = "Live Intel Arc 140T E2E test: downloads ONNX/Real-ESRGAN/sd.cpp into %LOCALAPPDATA%\\OpenLoom\\engines and runs real GPU inference"]
    async fn live_intel_arc_studio_e2e() {
        use crate::engine::ActiveProcessSlot;
        use crate::studio::sdcpp::find_sdcpp_binary;
        use crate::studio::upscale::ensure_realesrgan_installed;
        use image::GrayImage;

        let _ = tracing_subscriber::fmt()
            .with_env_filter("info")
            .with_test_writer()
            .try_init();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        let onnx_dir = resolve_onnx_dir();
        let esrgan_dir = resolve_realesrgan_dir();
        let sdcpp_dir = resolve_sdcpp_dir();

        println!("=== [1/5] LIVE ONNX + DirectML + RMBG-1.4 ===");
        let src_512 = RgbaImage::from_fn(512, 512, |x, y| {
            let dx = x as i32 - 256;
            let dy = y as i32 - 256;
            if dx * dx + dy * dy <= 110 * 110 {
                Rgba([220, 60, 50, 255])
            } else {
                Rgba([240, 240, 240, 255])
            }
        });
        let t0 = Instant::now();
        let bg_out = run_remove_background(
            &onnx_dir,
            &src_512,
            MirrorId::HuggingFace,
            None,
            "live-rmbg",
            &sink,
        )
        .await
        .expect("RMBG-1.4 live run failed");
        let bg_ms = t0.elapsed().as_millis();
        assert_eq!(bg_out.dimensions(), (512, 512));
        let center_a = bg_out.get_pixel(256, 256)[3];
        let corner_a = bg_out.get_pixel(10, 10)[3];
        println!("RMBG-1.4 OK: elapsed={bg_ms}ms center_alpha={center_a} corner_alpha={corner_a}");
        assert!(center_a > 200 || corner_a < 50, "unexpected alpha center={center_a} corner={corner_a}");

        println!("=== [2/5] LIVE ONNX + LaMa-ONNX ===");
        let mut mask = GrayImage::new(512, 512);
        for y in 210..300 {
            for x in 210..300 {
                mask.put_pixel(x, y, image::Luma([255]));
            }
        }
        let t1 = Instant::now();
        let erase_out = run_erase_object(
            &onnx_dir,
            &src_512,
            &mask,
            16,
            MirrorId::HuggingFace,
            None,
            "live-lama",
            &sink,
        )
        .await
        .expect("LaMa-ONNX live run failed");
        let erase_ms = t1.elapsed().as_millis();
        assert_eq!(erase_out.dimensions(), (512, 512));
        // Unmasked corner pixels must remain bit-for-bit identical.
        assert_eq!(erase_out.get_pixel(10, 10), src_512.get_pixel(10, 10));
        assert_eq!(erase_out.get_pixel(500, 500), src_512.get_pixel(500, 500));
        let center_changed = erase_out.get_pixel(256, 256) != src_512.get_pixel(256, 256);
        println!("LaMa-ONNX OK: elapsed={erase_ms}ms center_changed={center_changed} corner_exact=true");
        assert!(center_changed, "expected masked center pixel to change after LaMa erase");

        println!("=== [3/5] LIVE Real-ESRGAN Vulkan 2x ===");
        let tmp_dir = std::env::temp_dir().join(format!(
            "openloom_live_e2e_{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp_dir).unwrap();
        let src_256 = RgbaImage::from_fn(256, 256, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 180, 255])
        });
        let esr_in = tmp_dir.join("in_256.png");
        let esr_out = tmp_dir.join("out_512.png");
        src_256.save(&esr_in).unwrap();
        let _esr_bin = ensure_realesrgan_installed(&esrgan_dir, "live-esrgan-install", &sink)
            .await
            .expect("Real-ESRGAN install failed");
        let cancel = Arc::new(AtomicBool::new(false));
        let t2 = Instant::now();
        run_upscale_image(
            &esrgan_dir,
            &esr_in,
            &esr_out,
            2,
            UpscalePreset::Photo,
            &cancel,
            "live-esrgan",
            &sink,
        )
        .await
        .expect("Real-ESRGAN upscale failed");
        let esr_ms = t2.elapsed().as_millis();
        let up_img = ImageReader::open(&esr_out).unwrap().decode().unwrap();
        println!("Real-ESRGAN 2x OK: elapsed={esr_ms}ms dims={}x{}", up_img.width(), up_img.height());
        assert_eq!((up_img.width(), up_img.height()), (512, 512));

        println!("=== [4/5] LIVE stable-diffusion.cpp Vulkan install + CLI flag audit ===");
        let t3 = Instant::now();
        let status = install_sdcpp_release(&sdcpp_dir, BackendKind::Vulkan, "live-sdcpp", &sink)
            .await
            .expect("sd.cpp Vulkan install failed");
        let sd_ms = t3.elapsed().as_millis();
        println!(
            "sd.cpp OK: elapsed={sd_ms}ms installed={} version={:?} backend={:?} bin={:?}",
            status.installed, status.version, status.backend, status.binary_path
        );
        let sd_bin = find_sdcpp_binary(&sdcpp_dir).expect("sd-cli binary missing");
        let help_out = std::process::Command::new(&sd_bin)
            .arg("--help")
            .output()
            .expect("failed running sd-cli --help");
        let help_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&help_out.stdout),
            String::from_utf8_lossy(&help_out.stderr)
        );
        let flags = [
            "-m,",
            "--diffusion-model",
            "--vae",
            "--clip_l",
            "--t5xxl",
            "--llm",
            "--llm_vision",
            "-p,",
            "-n,",
            "-W,",
            "-H,",
            "--steps",
            "--cfg-scale",
            "--sampling-method",
            "-s,",
            "-o,",
            "-i,",
            "--strength",
            "--mask",
            "-r,",
            "--diffusion-fa",
            "--offload-to-cpu",
            "--clip-on-cpu",
            "--vae-tiling",
        ];
        for flag in flags {
            let needle = flag.trim_end_matches(',');
            let ok = help_text.contains(needle);
            println!("  FLAG {needle}: {}", if ok { "OK" } else { "MISSING" });
        }

        println!("=== [5/5] LIVE Local LLM Prompt Enhance + VRAM Mutual Exclusion ===");
        let real_db = crate::store::resolve_db_path();
        if real_db.exists() {
            let db_copy = tmp_dir.join("openloom_copy.db");
            fs::copy(&real_db, &db_copy).unwrap();
            for suffix in ["-wal", "-shm"] {
                let sidecar = PathBuf::from(format!("{}{suffix}", real_db.display()));
                if sidecar.exists() {
                    let _ = fs::copy(&sidecar, format!("{}{suffix}", db_copy.display()));
                }
            }
            let store = Store::open(&db_copy).expect("failed opening copied DB");
            let slot = ActiveProcessSlot::new();
            let runtime = RuntimeController::new(slot);
            let t4 = Instant::now();
            let enhanced = enhance_studio_prompt(
                &store,
                &runtime,
                "一隻戴墨鏡的柴犬在東京街頭",
                StudioPromptMode::T2i,
                Some("flux1-schnell"),
                sink.clone(),
            )
            .await;
            let llm_ms = t4.elapsed().as_millis();
            match enhanced {
                Ok(text) => {
                    println!("LLM Enhance OK: elapsed={llm_ms}ms output={text:?}");
                    assert!(!text.trim().is_empty());
                }
                Err(e) => {
                    panic!("LLM Enhance FAILED: {e}");
                }
            }
            let _guard = runtime
                .acquire_heavy_studio_slot(true, sink.clone())
                .await
                .expect("acquire_heavy_studio_slot failed");
            tokio::time::sleep(Duration::from_millis(500)).await;
            let running_after = runtime.is_running().await;
            println!("VRAM Mutual Exclusion OK: running_after_slot={running_after}");
            assert!(!running_after, "expected llama-server to stop after acquiring heavy Studio slot");
        } else {
            println!("Skipped [5/5]: real DB not found at {}", real_db.display());
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[tokio::test]
    async fn discover_resumable_hydrates_paused_studio_download_and_removes_cleanly() {
        use crate::studio::catalog::studio_part_paths;

        let tmp = std::env::temp_dir().join(format!(
            "openloom_studio_resume_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let managed = tmp.join("models");
        let db_path = tmp.join("test.db");
        let store = Store::open(&db_path).unwrap();
        let _ = store.set_setting("managed_models_dir", &json!(managed.to_string_lossy()));

        let model_dir = managed.join("studio").join("z-image-turbo-q4");
        fs::create_dir_all(&model_dir).unwrap();
        let primary = model_dir.join("z_image_turbo-Q4_K_M.gguf");
        let (part, sidecar) = studio_part_paths(&primary);
        let chunk = 16 * 1024 * 1024u64;
        fs::write(&part, b"partial-bytes").unwrap();
        fs::write(
            &sidecar,
            json!({
                "total_bytes": 20 * chunk,
                "chunk_size": chunk,
                "etag": null,
                "completed_chunks": [0, 1, 2],
            })
            .to_string(),
        )
        .unwrap();

        let svc = StudioService::new();
        svc.discover_resumable_downloads(&managed, &store);
        let tasks = svc.list_download_tasks();
        assert_eq!(tasks.len(), 1);
        let task = &tasks[0];
        assert_eq!(task.status, DownloadStatus::Paused);
        assert_eq!(task.repo_id, "z-image-turbo-q4");
        assert_eq!(task.downloaded_bytes, 3 * chunk);

        // Calling discover again must be idempotent (dedup guard).
        svc.discover_resumable_downloads(&managed, &store);
        assert_eq!(svc.list_download_tasks().len(), 1);

        // Removing the hydrated task must delete .part, .part.meta.json, and empty model dir.
        svc.remove_download(&store, &task.job_id).await.unwrap();
        assert!(svc.list_download_tasks().is_empty());
        assert!(!part.exists());
        assert!(!sidecar.exists());
        assert!(!model_dir.exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
