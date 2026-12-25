use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::{AppError, MirrorId};
use ort::environment::Environment;
use ort::session::Session;
use serde_json::json;
use tokio::io::{AsyncWriteExt, BufWriter};
use zip::ZipArchive;

use crate::engine::manager::resolve_engines_dir;
use crate::events::EventSink;
use crate::hub::build_remote_file_url;

const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);
const ORT_DIRECTML_NUGET_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg";
const DIRECTML_NUGET_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg";
const ORT_CPU_WIN_URL: &str =
    "https://github.com/microsoft/onnxruntime/releases/download/v1.24.4/onnxruntime-win-x64-1.24.4.zip";

static ORT_ENV: OnceLock<Environment> = OnceLock::new();

/// Resolves `%LOCALAPPDATA%\OpenLoom\engines\onnx`.
pub fn resolve_onnx_dir() -> PathBuf {
    resolve_engines_dir().join("onnx")
}

pub fn onnx_dylib_filename() -> &'static str {
    #[cfg(windows)]
    {
        "onnxruntime.dll"
    }
    #[cfg(target_os = "macos")]
    {
        "libonnxruntime.dylib"
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        "libonnxruntime.so"
    }
}

/// Ensures `onnxruntime.dll` (DirectML on Windows, with CPU fallback) exists under `onnx_dir`.
pub async fn ensure_onnx_dylib(
    onnx_dir: &Path,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    fs::create_dir_all(onnx_dir)?;
    let dylib_path = onnx_dir.join(onnx_dylib_filename());
    if dylib_path.exists() {
        return Ok(dylib_path);
    }

    #[cfg(windows)]
    {
        let tmp_dir = onnx_dir.join("_tmp_ort");
        fs::create_dir_all(&tmp_dir)?;
        let nupkg_path = tmp_dir.join("ort_dml.zip");

        let dml_res = download_stream_to_file(
            ORT_DIRECTML_NUGET_URL,
            &nupkg_path,
            None,
            job_id,
            "downloading_runtime",
            sink,
        )
        .await;

        if dml_res.is_ok() {
            let _ = extract_matching_dlls(
                &nupkg_path,
                "runtimes/win-x64/native/",
                onnx_dir,
            );
            let _ = fs::remove_file(&nupkg_path);

            let dml_dll = onnx_dir.join("DirectML.dll");
            if !dml_dll.exists() {
                let dml_pkg = tmp_dir.join("directml.zip");
                if download_stream_to_file(
                    DIRECTML_NUGET_URL,
                    &dml_pkg,
                    None,
                    job_id,
                    "downloading_directml",
                    sink,
                )
                .await
                .is_ok()
                {
                    let _ = extract_matching_dlls(&dml_pkg, "bin/x64-win/", onnx_dir);
                    let _ = fs::remove_file(&dml_pkg);
                }
            }
        }

        if !dylib_path.exists() {
            let cpu_zip = tmp_dir.join("ort_cpu.zip");
            download_stream_to_file(
                ORT_CPU_WIN_URL,
                &cpu_zip,
                None,
                job_id,
                "downloading_runtime_cpu",
                sink,
            )
            .await?;
            extract_matching_dlls(&cpu_zip, "/lib/", onnx_dir)?;
            let _ = fs::remove_file(&cpu_zip);
        }
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    if !dylib_path.exists() {
        return Err(AppError::EngineNotFound(format!(
            "ONNX Runtime library missing at {}. Install or place {} there.",
            dylib_path.display(),
            onnx_dylib_filename()
        )));
    }

    Ok(dylib_path)
}

/// Initializes the global `ort` environment dynamically once per process.
pub fn ensure_onnx_initialized(dylib_path: &Path) -> Result<&'static Environment, AppError> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = ort::init_from(dylib_path.to_string_lossy().as_ref())
        .map_err(|e| AppError::EngineStartFailed(format!("Failed loading ONNX Runtime DLL: {e}")))?
        .with_name("openloom-studio")
        .with_telemetry(false)
        .build()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed initializing ONNX Runtime: {e}")))?;
    let _ = ORT_ENV.set(env);
    ORT_ENV
        .get()
        .ok_or_else(|| AppError::Internal("ONNX environment missing after init".to_string()))
}

/// Opens an ONNX `Session`, preferring DirectML on Windows and falling back to CPU.
pub fn create_session(model_path: &Path) -> Result<Session, AppError> {
    let env = ORT_ENV
        .get()
        .ok_or_else(|| AppError::EngineStartFailed("ONNX Runtime not initialized".to_string()))?;
    #[cfg(windows)]
    {
        match Session::builder(env) {
            Ok(builder) => match builder
                .with_execution_providers([ort::ep::DirectML::default().build()])
            {
                Ok(mut builder) => match builder.commit_from_file(model_path) {
                    Ok(session) => {
                        tracing::info!(
                            "ONNX session initialized with DirectML for {}",
                            model_path.display()
                        );
                        return Ok(session);
                    }
                    Err(e) => {
                        tracing::warn!(
                            "DirectML session commit failed for {}, falling back to CPU: {e}",
                            model_path.display()
                        );
                    }
                },
                Err(e) => {
                    tracing::warn!(
                        "DirectML EP registration failed, falling back to CPU: {e}"
                    );
                }
            },
            Err(e) => {
                tracing::warn!("ONNX DirectML Session::builder failed, falling back to CPU: {e}");
            }
        }
    }

    create_cpu_session(model_path)
}

/// Opens a CPU-only ONNX `Session` (used as fallback when a model's operators fail on DirectML,
/// such as LaMa Fast Fourier Convolution `MatMul` nodes).
pub fn create_cpu_session(model_path: &Path) -> Result<Session, AppError> {
    let env = ORT_ENV
        .get()
        .ok_or_else(|| AppError::EngineStartFailed("ONNX Runtime not initialized".to_string()))?;
    Session::builder(env)
        .map_err(|e| AppError::EngineStartFailed(format!("ONNX session builder error: {e}")))?
        .commit_from_file(model_path)
        .map_err(|e| AppError::EngineStartFailed(format!("Failed loading ONNX model: {e}")))
}

/// Ensures an ONNX weight file is present under `onnx_dir`, downloading it on demand.
#[allow(clippy::too_many_arguments)]
pub async fn ensure_onnx_model(
    onnx_dir: &Path,
    local_filename: &str,
    repo_id: &str,
    remote_path: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    fs::create_dir_all(onnx_dir)?;
    let target = onnx_dir.join(local_filename);
    if target.exists() {
        return Ok(target);
    }

    let url = build_remote_file_url(mirror, repo_id, remote_path);
    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    download_stream_to_file(&url, &target, auth, job_id, "downloading_model", sink).await?;
    Ok(target)
}

pub async fn download_stream_to_file(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    download_stream_to_file_tracked(url, dest, bearer_token, job_id, phase, None, sink, |_, _, _| {})
        .await
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_tracked<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    download_stream_to_file_accelerated(
        url,
        dest,
        bearer_token,
        job_id,
        phase,
        cancel,
        crate::hub::chunked::DEFAULT_DOWNLOAD_CONCURRENCY,
        sink,
        on_progress,
    )
    .await
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StudioPartSidecar {
    total_bytes: u64,
    chunk_size: u64,
    etag: Option<String>,
    completed_chunks: Vec<u32>,
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_accelerated<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    download_stream_to_file_controllable(
        url,
        dest,
        bearer_token,
        job_id,
        phase,
        cancel,
        None,
        concurrency,
        sink,
        on_progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn download_stream_to_file_controllable<F>(
    url: &str,
    dest: &Path,
    bearer_token: Option<&str>,
    job_id: &str,
    phase: &str,
    cancel: Option<&Arc<AtomicBool>>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<(), AppError>
where
    F: FnMut(u64, u64, u64) + Send + Sync + 'static,
{
    use crate::hub::chunked::{
        build_accelerated_client, download_chunked_to_part, probe_remote_file, ChunkedConfig,
        ChunkedControl, ChunkedOutcome, DEFAULT_CHUNK_SIZE, MULTI_CONN_MIN_BYTES,
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    let sidecar_path = PathBuf::from(format!("{}.meta.json", part.display()));
    let file_name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model")
        .to_string();

    let client = build_accelerated_client()?;
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));

    if concurrency > 1 {
        if let Ok(probe) = probe_remote_file(&client, url, bearer_token).await {
            if probe.supports_range && probe.total_bytes >= MULTI_CONN_MIN_BYTES {
                let existing_sidecar: Option<StudioPartSidecar> = fs::read_to_string(&sidecar_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok());
                let initial_completed = existing_sidecar
                    .filter(|sc| {
                        sc.total_bytes == probe.total_bytes
                            && sc.chunk_size == DEFAULT_CHUNK_SIZE
                            && match (&sc.etag, &probe.etag) {
                                (Some(a), Some(b)) => a == b,
                                _ => true,
                            }
                    })
                    .map(|sc| sc.completed_chunks)
                    .unwrap_or_default();

                let cancel_poll = cancel.cloned();
                let pause_poll = pause.cloned();
                let on_prog_cb = Arc::clone(&on_progress_shared);
                let sink_cb = Arc::clone(sink);
                let jid_cb = job_id.to_string();
                let phase_cb = phase.to_string();
                let fname_cb = file_name.clone();
                let sc_path_cb = sidecar_path.clone();
                let probe_total = probe.total_bytes;

                let outcome = download_chunked_to_part(
                    &client,
                    url,
                    &probe,
                    bearer_token,
                    &part,
                    ChunkedConfig {
                        concurrency: concurrency.clamp(1, 12),
                        chunk_size: DEFAULT_CHUNK_SIZE,
                        min_size_for_parallel: MULTI_CONN_MIN_BYTES,
                    },
                    &initial_completed,
                    move || {
                        if cancel_poll
                            .as_ref()
                            .is_some_and(|c| c.load(Ordering::SeqCst))
                        {
                            ChunkedControl::Cancel
                        } else if pause_poll
                            .as_ref()
                            .is_some_and(|p| p.load(Ordering::SeqCst))
                        {
                            ChunkedControl::Pause
                        } else {
                            ChunkedControl::Continue
                        }
                    },
                    move |dl, tot, speed| {
                        if let Ok(mut cb) = on_prog_cb.lock() {
                            cb(dl, tot, speed);
                        }
                        let pct = if tot > 0 {
                            (dl as f64 / tot as f64 * 100.0).min(99.0)
                        } else {
                            0.0
                        };
                        sink_cb.emit_json(
                            "studio://job-progress",
                            json!({
                                "jobId": jid_cb,
                                "phase": phase_cb,
                                "fileName": fname_cb,
                                "downloadedBytes": dl,
                                "totalBytes": tot,
                                "speedBps": speed,
                                "currentStep": dl,
                                "totalSteps": tot,
                                "percent": pct,
                            }),
                        );
                    },
                    move |_done, completed_chunks, etag| {
                        let sc = StudioPartSidecar {
                            total_bytes: probe_total,
                            chunk_size: DEFAULT_CHUNK_SIZE,
                            etag,
                            completed_chunks,
                        };
                        if let Ok(raw) = serde_json::to_string(&sc) {
                            let _ = fs::write(&sc_path_cb, raw);
                        }
                    },
                )
                .await;

                match outcome {
                    Ok(ChunkedOutcome::Completed { .. }) => {
                        if dest.exists() {
                            let _ = fs::remove_file(dest);
                        }
                        fs::rename(&part, dest)?;
                        let _ = fs::remove_file(&sidecar_path);
                        return Ok(());
                    }
                    Ok(ChunkedOutcome::Cancelled) => {
                        let _ = fs::remove_file(&part);
                        let _ = fs::remove_file(&sidecar_path);
                        return Err(AppError::Internal("Download cancelled".to_string()));
                    }
                    Ok(ChunkedOutcome::Paused { .. }) => {
                        return Err(AppError::Internal("Download paused".to_string()));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }

    let mut req = client.get(url);
    if let Some(tok) = bearer_token.filter(|s| !s.trim().is_empty()) {
        req = req.bearer_auth(tok.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Download failed for {url}: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "HTTP {} downloading {url}",
            resp.status()
        )));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut downloaded = 0u64;
    let file = tokio::fs::File::create(&part).await?;
    let mut writer = BufWriter::with_capacity(256 * 1024, file);
    let mut stream = resp.bytes_stream();
    let started = Instant::now();
    let mut last_emit = started - PROGRESS_THROTTLE;

    while let Some(chunk_res) = stream.next().await {
        if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
            drop(writer);
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&sidecar_path);
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(Ordering::SeqCst)) {
            drop(writer);
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let chunk = chunk_res.map_err(|e| AppError::Network(e.to_string()))?;
        writer.write_all(&chunk).await?;
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= PROGRESS_THROTTLE {
            last_emit = Instant::now();
            let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
            let speed_bps = (downloaded as f64 / elapsed_secs) as u64;
            let pct = if total > 0 {
                (downloaded as f64 / total as f64 * 100.0).min(99.0)
            } else {
                0.0
            };
            if let Ok(mut cb) = on_progress_shared.lock() {
                cb(downloaded, total, speed_bps);
            }
            sink.emit_json(
                "studio://job-progress",
                json!({
                    "jobId": job_id,
                    "phase": phase,
                    "fileName": file_name,
                    "downloadedBytes": downloaded,
                    "totalBytes": total,
                    "speedBps": speed_bps,
                    "currentStep": downloaded,
                    "totalSteps": total,
                    "percent": pct,
                }),
            );
        }
    }
    writer.flush().await?;
    drop(writer);

    let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
    let speed_bps = (downloaded as f64 / elapsed_secs) as u64;
    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(downloaded, total.max(downloaded), speed_bps);
    }

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part, dest)?;
    Ok(())
}

#[cfg(windows)]
fn extract_matching_dlls(zip_path: &Path, path_fragment: &str, out_dir: &Path) -> Result<(), AppError> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid zip archive: {e}")))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(e.to_string()))?;
        let name = entry.name().replace('\\', "/");
        let lower = name.to_ascii_lowercase();
        if !lower.contains(&path_fragment.to_ascii_lowercase()) || !lower.ends_with(".dll") {
            continue;
        }
        let Some(fname) = Path::new(&name).file_name() else {
            continue;
        };
        let target = out_dir.join(fname);
        let mut out = File::create(&target)?;
        std::io::copy(&mut entry, &mut out)?;
        out.flush()?;
    }
    Ok(())
}
