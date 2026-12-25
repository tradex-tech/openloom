use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use image::imageops::{self, FilterType};
use image::{ImageFormat, ImageReader};
use openloom_core::AppError;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::process::Command;
use zip::ZipArchive;

use crate::engine::job::ChildJobGuard;
use crate::engine::manager::resolve_engines_dir;
use crate::events::EventSink;
use crate::studio::onnx_runtime::download_stream_to_file;

const REALESRGAN_WINDOWS_ZIP_URL: &str =
    "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpscalePreset {
    Photo,
    Anime,
    Fast,
}

impl UpscalePreset {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "anime" => UpscalePreset::Anime,
            "fast" => UpscalePreset::Fast,
            _ => UpscalePreset::Photo,
        }
    }

    pub fn model_name(self) -> &'static str {
        match self {
            UpscalePreset::Photo => "realesrgan-x4plus",
            UpscalePreset::Anime => "realesrgan-x4plus-anime",
            UpscalePreset::Fast => "realesr-animevideov3",
        }
    }

    /// `realesr-animevideov3` ships native x2/x4 weights; the x4plus variants
    /// run at native 4x and are cleanly downscaled to exact 2x in Rust when requested.
    pub fn supports_native_scale(self, scale: u8) -> bool {
        match self {
            UpscalePreset::Fast => scale == 2 || scale == 4,
            UpscalePreset::Photo | UpscalePreset::Anime => scale == 4,
        }
    }
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\engines\realesrgan`.
pub fn resolve_realesrgan_dir() -> PathBuf {
    resolve_engines_dir().join("realesrgan")
}

pub fn realesrgan_binary_name() -> &'static str {
    #[cfg(windows)]
    {
        "realesrgan-ncnn-vulkan.exe"
    }
    #[cfg(not(windows))]
    {
        "realesrgan-ncnn-vulkan"
    }
}

/// Pure argument builder for `realesrgan-ncnn-vulkan`.
pub fn build_upscale_args(
    input_path: &Path,
    output_path: &Path,
    requested_scale: u8,
    preset: UpscalePreset,
    models_dir: &Path,
) -> (Vec<String>, bool) {
    let target_scale = if requested_scale <= 2 { 2 } else { 4 };
    let (native_scale, needs_downscale_to_2x) = if preset.supports_native_scale(target_scale) {
        (target_scale, false)
    } else {
        (4, target_scale == 2)
    };
    let args = vec![
        "-i".to_string(),
        input_path.to_string_lossy().into_owned(),
        "-o".to_string(),
        output_path.to_string_lossy().into_owned(),
        "-s".to_string(),
        native_scale.to_string(),
        "-n".to_string(),
        preset.model_name().to_string(),
        "-m".to_string(),
        models_dir.to_string_lossy().into_owned(),
        "-f".to_string(),
        "png".to_string(),
    ];
    (args, needs_downscale_to_2x)
}

/// Safely extracts a Real-ESRGAN zip archive (zip-slip protected) into `install_dir`.
pub fn import_realesrgan_zip(install_dir: &Path, zip_path: &Path) -> Result<PathBuf, AppError> {
    fs::create_dir_all(install_dir)?;
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid Real-ESRGAN zip: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(e.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        // Strip leading single folder wrapper if present inside zip.
        let mut comps: Vec<Component<'_>> = enclosed.components().collect();
        if comps.len() > 1 {
            if let Component::Normal(first) = comps[0] {
                if first.to_string_lossy().to_ascii_lowercase().starts_with("realesrgan") {
                    comps.remove(0);
                }
            }
        }
        let rel: PathBuf = comps.into_iter().collect();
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

    let bin = install_dir.join(realesrgan_binary_name());
    if !bin.exists() {
        return Err(AppError::ArchiveInvalid(format!(
            "Archive did not contain {}",
            realesrgan_binary_name()
        )));
    }
    Ok(bin)
}

/// Ensures `realesrgan-ncnn-vulkan` is installed under `install_dir`.
pub async fn ensure_realesrgan_installed(
    install_dir: &Path,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<PathBuf, AppError> {
    fs::create_dir_all(install_dir)?;
    let bin = install_dir.join(realesrgan_binary_name());
    if bin.exists() && install_dir.join("models").exists() {
        return Ok(bin);
    }

    let zip_path = install_dir.join("_realesrgan.zip");
    download_stream_to_file(
        REALESRGAN_WINDOWS_ZIP_URL,
        &zip_path,
        None,
        job_id,
        "downloading_upscaler",
        sink,
    )
    .await?;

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

    let extracted = import_realesrgan_zip(install_dir, &zip_path);
    let _ = fs::remove_file(&zip_path);
    extracted
}

/// Runs 2x/4x AI upscaling via `realesrgan-ncnn-vulkan`, bound to Windows `ChildJobGuard`.
#[allow(clippy::too_many_arguments)]
pub async fn run_upscale_image(
    install_dir: &Path,
    input_path: &Path,
    output_path: &Path,
    scale: u8,
    preset: UpscalePreset,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<(u32, u32), AppError> {
    let bin = ensure_realesrgan_installed(install_dir, job_id, sink).await?;
    let models_dir = install_dir.join("models");
    let (args, needs_downscale_to_2x) =
        build_upscale_args(input_path, output_path, scale, preset, &models_dir);

    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "running",
            "currentStep": 1,
            "totalSteps": 2,
            "percent": 50.0,
        }),
    );

    let mut cmd = Command::new(&bin);
    cmd.args(&args)
        .current_dir(install_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::EngineStartFailed(format!("Failed spawning Real-ESRGAN: {e}")))?;
    let _job_guard = child.id().and_then(ChildJobGuard::attach);

    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill().await;
            let _ = fs::remove_file(output_path);
            return Err(AppError::Internal("Cancelled".to_string()));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(output_path);
                    return Err(AppError::EngineStartFailed(format!(
                        "Real-ESRGAN exited with status {status}"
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

    let img = ImageReader::open(output_path)
        .map_err(|e| AppError::Io(format!("Upscaled output missing: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .to_rgba8();

    if needs_downscale_to_2x {
        let orig_dims = ImageReader::open(input_path)
            .map_err(|e| AppError::Io(e.to_string()))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?
            .into_dimensions()
            .map_err(|e| AppError::InvalidArgument(e.to_string()))?;
        let target_w = orig_dims.0.saturating_mul(2).max(1);
        let target_h = orig_dims.1.saturating_mul(2).max(1);
        let resized = imageops::resize(&img, target_w, target_h, FilterType::Lanczos3);
        resized
            .save_with_format(output_path, ImageFormat::Png)
            .map_err(|e| AppError::Io(e.to_string()))?;
        Ok((target_w, target_h))
    } else {
        Ok((img.width(), img.height()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn build_upscale_args_handles_native_and_downscaled_2x() {
        let inp = Path::new("C:/in.png");
        let out = Path::new("C:/out.png");
        let models = Path::new("C:/models");

        let (args_photo_2x, downscale) =
            build_upscale_args(inp, out, 2, UpscalePreset::Photo, models);
        assert!(downscale);
        assert!(args_photo_2x.contains(&"4".to_string()));
        assert!(args_photo_2x.contains(&"realesrgan-x4plus".to_string()));

        let (args_fast_2x, downscale_fast) =
            build_upscale_args(inp, out, 2, UpscalePreset::Fast, models);
        assert!(!downscale_fast);
        assert!(args_fast_2x.contains(&"2".to_string()));
        assert!(args_fast_2x.contains(&"realesr-animevideov3".to_string()));

        let (args_anime_4x, downscale_anime) =
            build_upscale_args(inp, out, 4, UpscalePreset::Anime, models);
        assert!(!downscale_anime);
        assert!(args_anime_4x.contains(&"realesrgan-x4plus-anime".to_string()));
    }

    #[test]
    fn imports_offline_realesrgan_zip_safely() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_esrgan_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let zip_path = tmp.join("realesrgan.zip");
        let install_dir = tmp.join("install");

        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zw.start_file(
                format!("realesrgan-ncnn-vulkan-20220424-windows/{}", realesrgan_binary_name()),
                opts,
            )
            .unwrap();
            zw.write_all(b"fake-bin").unwrap();
            zw.start_file(
                "realesrgan-ncnn-vulkan-20220424-windows/models/realesrgan-x4plus.param",
                opts,
            )
            .unwrap();
            zw.write_all(b"param").unwrap();
            zw.finish().unwrap();
        }

        let bin = import_realesrgan_zip(&install_dir, &zip_path).unwrap();
        assert!(bin.exists());
        assert!(install_dir.join("models/realesrgan-x4plus.param").exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
