use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloom_core::fit::compute_hardware_budget;
use openloom_core::{
    AppError, BackendKind, EngineKind, EngineReleaseInfo, HardwareSnapshot, StudioEngineStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::engine::job::ChildJobGuard;
use crate::engine::manager::resolve_engines_dir;
use crate::events::EventSink;
use crate::studio::onnx_runtime::download_stream_to_file;

const SDCPP_RELEASES_URL: &str =
    "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases?per_page=10";
const META_FILENAME: &str = "sdcpp_meta.json";
const PROGRESS_THROTTLE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SdCppMeta {
    version: String,
    backend: BackendKind,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\engines\sd.cpp`.
pub fn resolve_sdcpp_dir() -> PathBuf {
    resolve_engines_dir().join("sd.cpp")
}

/// Recursively locates `sd-cli.exe` / `sd-cli` (falling back to `sd.exe` / `sd`).
pub fn find_sdcpp_binary(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let mut fallback: Option<PathBuf> = None;
    for entry in WalkDir::new(dir).max_depth(4).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "sd-cli.exe" || name == "sd-cli" {
            return Some(entry.into_path());
        }
        if fallback.is_none() && (name == "sd.exe" || name == "sd") {
            fallback = Some(entry.into_path());
        }
    }
    fallback
}

/// Reads installed `stable-diffusion.cpp` status from `install_dir`.
pub fn get_sdcpp_status(install_dir: &Path) -> StudioEngineStatus {
    let bin = find_sdcpp_binary(install_dir);
    let meta = fs::read_to_string(install_dir.join(META_FILENAME))
        .ok()
        .and_then(|s| serde_json::from_str::<SdCppMeta>(&s).ok());
    StudioEngineStatus {
        kind: "sd.cpp".to_string(),
        installed: bin.is_some(),
        version: meta.as_ref().map(|m| m.version.clone()),
        backend: meta.as_ref().map(|m| m.backend),
        binary_path: bin.map(|p| p.to_string_lossy().into_owned()),
    }
}

/// Parses GitHub Releases JSON from `leejet/stable-diffusion.cpp` into Windows x64 entries.
pub fn parse_sdcpp_releases_json(json_str: &str) -> Result<Vec<EngineReleaseInfo>, AppError> {
    let releases: Vec<GithubRelease> = serde_json::from_str(json_str)
        .map_err(|e| AppError::Network(format!("Failed to parse sd.cpp releases JSON: {e}")))?;

    let mut out = Vec::new();
    for rel in releases {
        if rel.draft {
            continue;
        }
        for asset in rel.assets {
            let Some(backend) = classify_windows_sdcpp_asset(&asset.name) else {
                continue;
            };
            let sha256 = asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_ascii_lowercase());
            let backend_str = match backend {
                BackendKind::Vulkan => "vulkan",
                BackendKind::Cuda => "cuda",
                BackendKind::Cpu => "cpu",
            };
            out.push(EngineReleaseInfo {
                release_id: format!("sd.cpp:{}:{backend_str}", rel.tag_name),
                kind: EngineKind::SdCpp,
                version: rel.tag_name.clone(),
                backend,
                asset_name: asset.name,
                download_url: asset.browser_download_url,
                size_bytes: asset.size,
                sha256,
                published_at: rel.published_at.clone(),
            });
        }
    }
    Ok(out)
}

fn classify_windows_sdcpp_asset(name: &str) -> Option<BackendKind> {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".zip") || !lower.contains("win") || !lower.contains("x64") {
        return None;
    }
    if lower.contains("cudart") {
        return None;
    }
    if lower.contains("vulkan") {
        Some(BackendKind::Vulkan)
    } else if lower.contains("cuda") {
        Some(BackendKind::Cuda)
    } else if lower.contains("avx2") || lower.contains("cpu") || lower.contains("noavx") {
        Some(BackendKind::Cpu)
    } else {
        None
    }
}

/// Safely extracts a `sd.cpp` zip archive (zip-slip guarded) and writes `sdcpp_meta.json`.
pub fn import_sdcpp_zip(
    install_dir: &Path,
    zip_path: &Path,
    backend: BackendKind,
    version: &str,
) -> Result<StudioEngineStatus, AppError> {
    fs::create_dir_all(install_dir)?;
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid sd.cpp zip: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(e.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let rel: PathBuf = enclosed
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = install_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
            out.flush()?;
        }
    }

    if find_sdcpp_binary(install_dir).is_none() {
        return Err(AppError::ArchiveInvalid(
            "Archive did not contain sd-cli.exe or sd.exe".to_string(),
        ));
    }

    let meta = SdCppMeta {
        version: version.to_string(),
        backend,
    };
    fs::write(
        install_dir.join(META_FILENAME),
        serde_json::to_string_pretty(&meta).unwrap_or_else(|_| "{}".to_string()),
    )?;
    Ok(get_sdcpp_status(install_dir))
}

/// Fetches the latest matching `stable-diffusion.cpp` release from GitHub and installs it.
pub async fn install_sdcpp_release(
    install_dir: &Path,
    backend: BackendKind,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioEngineStatus, AppError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("OpenLoom/0.2")
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let resp = client
        .get(SDCPP_RELEASES_URL)
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Failed fetching sd.cpp releases: {e}")))?;
    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub API returned HTTP {} for sd.cpp releases",
            resp.status()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;
    let releases = parse_sdcpp_releases_json(&body)?;

    let picked = releases
        .iter()
        .find(|r| r.backend == backend)
        .or_else(|| releases.iter().find(|r| r.backend == BackendKind::Vulkan))
        .or_else(|| releases.first())
        .ok_or_else(|| {
            AppError::EngineNotFound("No compatible Windows x64 sd.cpp release found".to_string())
        })?;

    fs::create_dir_all(install_dir)?;
    let tmp_zip = install_dir.join("_sdcpp_download.zip");
    download_stream_to_file(
        &picked.download_url,
        &tmp_zip,
        None,
        job_id,
        "downloading_sdcpp",
        sink,
    )
    .await?;

    if let Some(expected) = &picked.sha256 {
        let actual = compute_sha256(&tmp_zip)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&tmp_zip);
            return Err(AppError::ChecksumMismatch(format!(
                "sd.cpp SHA-256 mismatch (expected {expected}, got {actual})"
            )));
        }
    }

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "extracting",
            "currentStep": 1,
            "totalSteps": 1,
            "percent": 90.0,
        }),
    );

    let result = import_sdcpp_zip(install_dir, &tmp_zip, picked.backend, &picked.version);
    let _ = fs::remove_file(&tmp_zip);
    result
}

fn compute_sha256(path: &Path) -> Result<String, AppError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[derive(Debug, Clone, Default)]
pub struct SdCppInvocation {
    pub primary_path: PathBuf,
    pub is_modular_diffusion: bool,
    pub vae_path: Option<PathBuf>,
    pub clip_l_path: Option<PathBuf>,
    pub t5xxl_path: Option<PathBuf>,
    pub llm_path: Option<PathBuf>,
    pub llm_vision_path: Option<PathBuf>,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg_scale: f32,
    pub sampler: Option<String>,
    pub seed: Option<i64>,
    pub init_image: Option<PathBuf>,
    pub strength: Option<f32>,
    pub mask_image: Option<PathBuf>,
    pub reference_images: Vec<PathBuf>,
    pub output_path: PathBuf,
    pub flash_attention: bool,
    pub offload_to_cpu: bool,
}

/// Returns `true` when `sd-cli` should pass `--offload-to-cpu` for LLM-encoded models.
/// Only offloads when hardware is unknown, CPU-only, or the model plus working headroom
/// exceeds the machine's safe GPU acceleration pool (so compact models like `Z-Image-Turbo`
/// stay fully GPU-accelerated on 16 GiB+ Arc/iGPU UMA).
pub fn should_offload_to_cpu(
    has_llm_encoder: bool,
    total_model_bytes: u64,
    hw: Option<&HardwareSnapshot>,
) -> bool {
    if !has_llm_encoder {
        return false;
    }
    let Some(hw) = hw else {
        return true;
    };
    let budget = compute_hardware_budget(hw);
    if budget.safe_gpu_bytes == 0 {
        return true;
    }
    const WORKING_HEADROOM: u64 = 2_560 * 1024 * 1024; // 2.5 GiB for activations & VAE decode
    total_model_bytes.saturating_add(WORKING_HEADROOM) > budget.safe_gpu_bytes
}

/// Pure CLI argument builder for `sd-cli` supporting SDXL, FLUX, Z-Image, Qwen-Image,
/// Qwen-Image-Edit, Img2Img, Inpainting, and Outpainting.
pub fn build_sdcpp_args(inv: &SdCppInvocation) -> Vec<String> {
    let mut args = Vec::new();

    if inv.is_modular_diffusion {
        args.push("--diffusion-model".to_string());
    } else {
        args.push("-m".to_string());
    }
    args.push(inv.primary_path.to_string_lossy().into_owned());

    if let Some(p) = &inv.vae_path {
        args.push("--vae".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.clip_l_path {
        args.push("--clip_l".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.t5xxl_path {
        args.push("--t5xxl".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_path {
        args.push("--llm".to_string());
        args.push(p.to_string_lossy().into_owned());
    }
    if let Some(p) = &inv.llm_vision_path {
        args.push("--llm_vision".to_string());
        args.push(p.to_string_lossy().into_owned());
    }

    args.push("-p".to_string());
    args.push(inv.prompt.clone());

    if let Some(neg) = inv.negative_prompt.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        args.push("-n".to_string());
        args.push(neg.to_string());
    }

    args.push("-W".to_string());
    args.push(inv.width.max(64).to_string());
    args.push("-H".to_string());
    args.push(inv.height.max(64).to_string());

    args.push("--steps".to_string());
    args.push(inv.steps.max(1).to_string());
    args.push("--cfg-scale".to_string());
    args.push(format!("{:.2}", inv.cfg_scale));

    if let Some(s) = inv.sampler.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "none") {
        args.push("--sampling-method".to_string());
        args.push(s.to_string());
    }

    if let Some(seed) = inv.seed {
        args.push("-s".to_string());
        args.push(seed.to_string());
    }

    if let Some(img) = &inv.init_image {
        args.push("-i".to_string());
        args.push(img.to_string_lossy().into_owned());
        if let Some(st) = inv.strength {
            args.push("--strength".to_string());
            args.push(format!("{:.2}", st.clamp(0.05, 1.0)));
        }
    }

    if let Some(mask) = &inv.mask_image {
        args.push("--mask".to_string());
        args.push(mask.to_string_lossy().into_owned());
    }

    for r in &inv.reference_images {
        args.push("-r".to_string());
        args.push(r.to_string_lossy().into_owned());
    }

    if inv.flash_attention {
        args.push("--diffusion-fa".to_string());
    }

    if inv.offload_to_cpu {
        args.push("--offload-to-cpu".to_string());
    }

    args.push("-o".to_string());
    args.push(inv.output_path.to_string_lossy().into_owned());
    args
}

/// Parses step progress lines emitted by `sd-cli` (e.g. `| 5/20 - 1.2s/it`, `step 5/20`, `5/20 [`).
pub fn parse_sdcpp_progress_line(line: &str) -> Option<(u32, u32)> {
    let bytes = line.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b != b'/' {
            continue;
        }
        // Scan left for digits.
        let mut l = idx;
        while l > 0 && bytes[l - 1].is_ascii_digit() {
            l -= 1;
        }
        // Scan right for digits.
        let mut r = idx + 1;
        while r < bytes.len() && bytes[r].is_ascii_digit() {
            r += 1;
        }
        if l == idx || r == idx + 1 {
            continue;
        }
        let cur: u32 = line[l..idx].parse().ok()?;
        let tot: u32 = line[idx + 1..r].parse().ok()?;
        if tot == 0 || cur > tot || tot > 1000 {
            continue;
        }
        // Ensure separator resembles a progress indicator rather than a date/path.
        let before = line[..l].trim_end();
        let after = line[r..].trim_start();
        let looks_progress = before.ends_with('|')
            || before.to_ascii_lowercase().ends_with("step")
            || before.to_ascii_lowercase().ends_with("steps")
            || after.starts_with('[')
            || after.starts_with('-')
            || after.contains("it/s")
            || after.contains("s/it");
        if looks_progress {
            return Some((cur, tot));
        }
    }
    None
}

/// Classifies non-step `sd-cli` console output into user-facing job phases.
pub fn detect_sdcpp_phase(line: &str) -> Option<&'static str> {
    let lower = line.to_ascii_lowercase();
    if lower.contains("decode_first_stage")
        || lower.contains("vae decode")
        || lower.contains("decoding latent")
        || lower.contains("sampling completed")
    {
        Some("decoding_vae")
    } else if lower.contains("loading model")
        || lower.contains("loading tensors")
        || lower.contains("loading diffusion")
        || lower.contains("loading llm")
        || lower.contains("loading vae")
        || lower.contains("loading clip")
    {
        Some("loading_model")
    } else {
        None
    }
}

/// Streams a raw stdout/stderr pipe splitting on both `\r` and `\n` so tqdm-style
/// carriage-return progress bars emitted by `sd-cli` update live instead of stalling.
async fn stream_sdcpp_pipe<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    sink: Arc<dyn EventSink>,
    job_id: String,
    batch_item_index: usize,
    batch_item_total: usize,
    log_buf: Arc<tokio::sync::Mutex<Vec<String>>>,
) {
    let mut chunk = [0u8; 4096];
    let mut pending: Vec<u8> = Vec::with_capacity(512);
    let mut last_emit = Instant::now() - PROGRESS_THROTTLE;
    let mut last_step: Option<u32> = None;
    let mut saw_step = false;
    let mut last_phase: Option<&'static str> = None;

    let process_segment = |seg: &str,
                           last_emit: &mut Instant,
                           last_step: &mut Option<u32>,
                           saw_step: &mut bool,
                           last_phase: &mut Option<&'static str>| {
        if let Some((cur, tot)) = parse_sdcpp_progress_line(seg) {
            *saw_step = true;
            let step_changed = *last_step != Some(cur);
            if step_changed || last_emit.elapsed() >= PROGRESS_THROTTLE || cur == tot {
                *last_step = Some(cur);
                *last_emit = Instant::now();
                let item_frac = cur as f64 / tot as f64;
                let overall_pct = ((batch_item_index.saturating_sub(1) as f64 + item_frac)
                    / batch_item_total.max(1) as f64)
                    * 82.0
                    + 10.0;
                let phase = if cur == tot {
                    "decoding_vae"
                } else {
                    "generating"
                };
                *last_phase = Some(phase);
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": job_id,
                        "phase": phase,
                        "currentStep": cur,
                        "totalSteps": tot,
                        "percent": overall_pct.clamp(10.0, 95.0),
                        "itemIndex": batch_item_index,
                        "itemTotal": batch_item_total,
                    }),
                );
            }
            return true;
        }
        if let Some(phase) = detect_sdcpp_phase(seg) {
            if phase == "loading_model" && !*saw_step && *last_phase != Some("loading_model") {
                *last_phase = Some("loading_model");
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": job_id,
                        "phase": "loading_model",
                        "currentStep": 0,
                        "totalSteps": 0,
                        "percent": 6.0,
                        "itemIndex": batch_item_index,
                        "itemTotal": batch_item_total,
                    }),
                );
            } else if phase == "decoding_vae" && *last_phase != Some("decoding_vae") {
                *last_phase = Some("decoding_vae");
                sink.emit_json(
                    "studio://job-progress",
                    json!({
                        "jobId": job_id,
                        "phase": "decoding_vae",
                        "currentStep": last_step.unwrap_or(0),
                        "totalSteps": last_step.unwrap_or(0),
                        "percent": 95.0,
                        "itemIndex": batch_item_index,
                        "itemTotal": batch_item_total,
                    }),
                );
            }
        }
        false
    };

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => {
                for &b in &chunk[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !pending.is_empty() {
                            let seg = String::from_utf8_lossy(&pending).trim().to_string();
                            pending.clear();
                            if !seg.is_empty() {
                                let is_progress = process_segment(
                                    &seg,
                                    &mut last_emit,
                                    &mut last_step,
                                    &mut saw_step,
                                    &mut last_phase,
                                );
                                if !is_progress {
                                    let mut g = log_buf.lock().await;
                                    g.push(seg);
                                    if g.len() > 20 {
                                        g.remove(0);
                                    }
                                }
                            }
                        }
                    } else if pending.len() < 4096 {
                        pending.push(b);
                    }
                }
            }
            Err(_) => break,
        }
    }

    if !pending.is_empty() {
        let seg = String::from_utf8_lossy(&pending).trim().to_string();
        if !seg.is_empty() {
            let is_progress = process_segment(
                &seg,
                &mut last_emit,
                &mut last_step,
                &mut saw_step,
                &mut last_phase,
            );
            if !is_progress {
                let mut g = log_buf.lock().await;
                g.push(seg);
                if g.len() > 20 {
                    g.remove(0);
                }
            }
        }
    }
}

/// Runs `sd-cli` asynchronously, streaming parsed step progress and guarding child lifetime
/// via Windows `ChildJobGuard`.
pub async fn run_sdcpp_cli(
    binary_path: &Path,
    inv: &SdCppInvocation,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    batch_item_index: usize,
    batch_item_total: usize,
    sink: &Arc<dyn EventSink>,
) -> Result<(), AppError> {
    let args = build_sdcpp_args(inv);
    let mut cmd = Command::new(binary_path);
    cmd.args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(dir) = binary_path.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed spawning sd-cli: {e}")))?;
    let _job_guard = child.id().and_then(ChildJobGuard::attach);

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "loading_model",
            "currentStep": 0,
            "totalSteps": inv.steps,
            "percent": 5.0,
            "itemIndex": batch_item_index,
            "itemTotal": batch_item_total,
        }),
    );

    let last_stderr = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));

    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(stream_sdcpp_pipe(
            stdout,
            Arc::clone(sink),
            job_id.to_string(),
            batch_item_index,
            batch_item_total,
            Arc::clone(&last_stderr),
        ));
    }

    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(stream_sdcpp_pipe(
            stderr,
            Arc::clone(sink),
            job_id.to_string(),
            batch_item_index,
            batch_item_total,
            Arc::clone(&last_stderr),
        ));
    }

    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = fs::remove_file(&inv.output_path);
            return Err(AppError::Internal("Cancelled".to_string()));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(&inv.output_path);
                    let tail = last_stderr.lock().await.join(" | ");
                    return Err(AppError::EngineStartFailed(format!(
                        "sd-cli exited with status {status}: {tail}"
                    )));
                }
                break;
            }
            Ok(None) => tokio::time::sleep(Duration::from_millis(120)).await,
            Err(e) => {
                let _ = child.kill().await;
                return Err(AppError::EngineStartFailed(e.to_string()));
            }
        }
    }

    if !inv.output_path.exists() {
        return Err(AppError::EngineStartFailed(
            "sd-cli finished without creating output image".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn parses_sdcpp_github_releases_for_vulkan_cuda_cpu() {
        let raw = r#"[
            {
                "tag_name": "master-1234",
                "published_at": "2026-12-01T00:00:00Z",
                "draft": false,
                "assets": [
                    { "name": "sd-master-1234-bin-win-vulkan-x64.zip", "browser_download_url": "https://example.com/vk.zip", "size": 2000, "digest": "sha256:abcd" },
                    { "name": "sd-master-1234-bin-win-cuda12-x64.zip", "browser_download_url": "https://example.com/cu.zip", "size": 3000 },
                    { "name": "cudart-sd-bin-win-cu12-x64.zip", "browser_download_url": "https://example.com/rt.zip", "size": 5000 },
                    { "name": "sd-master-1234-bin-win-avx2-x64.zip", "browser_download_url": "https://example.com/cpu.zip", "size": 1500 }
                ]
            }
        ]"#;
        let list = parse_sdcpp_releases_json(raw).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].backend, BackendKind::Vulkan);
        assert_eq!(list[0].sha256.as_deref(), Some("abcd"));
        assert_eq!(list[1].backend, BackendKind::Cuda);
        assert_eq!(list[2].backend, BackendKind::Cpu);
    }

    #[test]
    fn imports_offline_sdcpp_zip_safely() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_sdcpp_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let zip_path = tmp.join("sd.zip");
        let install_dir = tmp.join("install");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(file);
            let bin_name = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };
            zw.start_file(bin_name, SimpleFileOptions::default()).unwrap();
            zw.write_all(b"fake-sd-cli").unwrap();
            zw.finish().unwrap();
        }

        let st = import_sdcpp_zip(&install_dir, &zip_path, BackendKind::Vulkan, "master-1").unwrap();
        assert!(st.installed);
        assert_eq!(st.backend, Some(BackendKind::Vulkan));
        assert_eq!(st.version.as_deref(), Some("master-1"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn builds_args_for_sdxl_flux_qwen_edit_and_i2i() {
        let inv = SdCppInvocation {
            primary_path: PathBuf::from("C:/m/qwen-edit.gguf"),
            is_modular_diffusion: true,
            vae_path: Some(PathBuf::from("C:/m/vae.safetensors")),
            llm_path: Some(PathBuf::from("C:/m/qwen2.5-vl.gguf")),
            llm_vision_path: Some(PathBuf::from("C:/m/mmproj.gguf")),
            prompt: "change coat to beige".to_string(),
            negative_prompt: None,
            width: 1024,
            height: 1024,
            steps: 20,
            cfg_scale: 4.0,
            sampler: Some("euler".to_string()),
            seed: Some(42),
            init_image: Some(PathBuf::from("C:/in.png")),
            strength: Some(0.75),
            mask_image: Some(PathBuf::from("C:/mask.png")),
            reference_images: vec![PathBuf::from("C:/ref.png")],
            output_path: PathBuf::from("C:/out.png"),
            flash_attention: true,
            offload_to_cpu: true,
            ..Default::default()
        };
        let args = build_sdcpp_args(&inv);
        assert!(args.contains(&"--diffusion-model".to_string()));
        assert!(args.contains(&"--llm".to_string()));
        assert!(args.contains(&"--llm_vision".to_string()));
        assert!(args.contains(&"--mask".to_string()));
        assert!(args.contains(&"-r".to_string()));
        assert!(args.contains(&"--diffusion-fa".to_string()));
        assert!(args.contains(&"--offload-to-cpu".to_string()));
        assert!(!args.contains(&"-n".to_string()));
    }

    #[test]
    fn parses_step_progress_lines() {
        assert_eq!(parse_sdcpp_progress_line("  |========  | 12/20 - 1.25s/it"), Some((12, 20)));
        assert_eq!(parse_sdcpp_progress_line("step 3/4 [### ]"), Some((3, 4)));
        assert_eq!(parse_sdcpp_progress_line("C:/foo/2026/12/24/bar.png"), None);
        assert_eq!(detect_sdcpp_phase("[INFO] loading diffusion model from ..."), Some("loading_model"));
        assert_eq!(detect_sdcpp_phase("[INFO] sampling completed, taking 12.3s"), Some("decoding_vae"));
        assert_eq!(detect_sdcpp_phase("[INFO] decode_first_stage completed"), Some("decoding_vae"));
    }

    #[test]
    fn smart_offload_keeps_compact_llm_models_on_arc_igpu() {
        use openloom_core::GpuAdapter;
        const GIB: u64 = 1024 * 1024 * 1024;
        let arc_hw = HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Ultra 9".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 18 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
        };
        assert!(!should_offload_to_cpu(true, 6_500 * 1024 * 1024, Some(&arc_hw)));
        assert!(should_offload_to_cpu(true, 18 * GIB, Some(&arc_hw)));
        assert!(!should_offload_to_cpu(false, 18 * GIB, Some(&arc_hw)));
    }

    #[tokio::test]
    async fn streams_carriage_return_progress_segments_in_real_time() {
        struct CollectingSink(std::sync::Mutex<Vec<serde_json::Value>>);
        impl EventSink for CollectingSink {
            fn emit_json(&self, _event: &str, payload: serde_json::Value) {
                self.0.lock().unwrap().push(payload);
            }
        }
        let sink = Arc::new(CollectingSink(std::sync::Mutex::new(Vec::new())));
        let sink_dyn: Arc<dyn EventSink> = sink.clone();
        let data = b"[INFO] loading model weights\n  |==  | 1/8 - 1.0s/it\r  |====| 4/8 - 1.0s/it\r  |====| 8/8 - 1.0s/it\r[INFO] decode_first_stage\n";
        let log_buf = Arc::new(tokio::sync::Mutex::new(Vec::new()));
        stream_sdcpp_pipe(&data[..], sink_dyn, "j1".to_string(), 1, 1, log_buf).await;

        let events = sink.0.lock().unwrap();
        let steps: Vec<u64> = events
            .iter()
            .filter_map(|v| v.get("currentStep").and_then(|s| s.as_u64()))
            .collect();
        assert!(steps.contains(&1), "events: {events:?}");
        assert!(steps.contains(&4), "events: {events:?}");
        assert!(steps.contains(&8), "events: {events:?}");
        assert!(events.iter().any(|v| v.get("phase").and_then(|p| p.as_str()) == Some("loading_model")));
        assert!(events.iter().any(|v| v.get("phase").and_then(|p| p.as_str()) == Some("decoding_vae")));
    }
}
