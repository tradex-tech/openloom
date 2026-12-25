use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use image::imageops::{self, FilterType};
use image::{GrayImage, Rgba, RgbaImage};
use openloom_core::{AppError, MirrorId};
use ort::value::Tensor;
use serde_json::json;

use crate::events::EventSink;
use crate::studio::image_ops::{composite_roi_feathered, compute_mask_roi};
use crate::studio::onnx_runtime::{
    create_cpu_session, create_session, ensure_onnx_dylib, ensure_onnx_initialized,
    ensure_onnx_model,
};

pub const LAMA_REPO_ID: &str = "Carve/LaMa-ONNX";
pub const LAMA_REMOTE_PATH: &str = "lama_fp32.onnx";
pub const LAMA_LOCAL_FILENAME: &str = "lama_fp32.onnx";
pub const LAMA_INPUT_SIZE: u32 = 512;

// On Intel Arc / Windows DirectML, LaMa's FFC `MatMul_5` node fails with
// E_INVALIDARG (0x80070057) at runtime; remember that per-process so repeat
// erases skip the wasted DirectML session compilation overhead.
static LAMA_SKIP_DIRECTML: AtomicBool = AtomicBool::new(false);

/// Converts ROI image + mask into LaMa NCHW tensors:
/// `image`: `[1, 3, 512, 512]` in `[0.0, 1.0]`
/// `mask`:  `[1, 1, 512, 512]` binary `{0.0, 1.0}`
pub fn preprocess_lama(roi: &RgbaImage, roi_mask: &GrayImage) -> (Vec<f32>, Vec<f32>) {
    let img_r = if roi.width() != LAMA_INPUT_SIZE || roi.height() != LAMA_INPUT_SIZE {
        imageops::resize(roi, LAMA_INPUT_SIZE, LAMA_INPUT_SIZE, FilterType::Triangle)
    } else {
        roi.clone()
    };
    let mask_r = if roi_mask.width() != LAMA_INPUT_SIZE || roi_mask.height() != LAMA_INPUT_SIZE {
        imageops::resize(roi_mask, LAMA_INPUT_SIZE, LAMA_INPUT_SIZE, FilterType::Nearest)
    } else {
        roi_mask.clone()
    };

    let hw = (LAMA_INPUT_SIZE * LAMA_INPUT_SIZE) as usize;
    let mut img_t = vec![0.0f32; 3 * hw];
    let mut mask_t = vec![0.0f32; hw];

    for y in 0..LAMA_INPUT_SIZE {
        for x in 0..LAMA_INPUT_SIZE {
            let idx = (y * LAMA_INPUT_SIZE + x) as usize;
            let px = img_r.get_pixel(x, y);
            img_t[idx] = px[0] as f32 / 255.0;
            img_t[hw + idx] = px[1] as f32 / 255.0;
            img_t[2 * hw + idx] = px[2] as f32 / 255.0;
            mask_t[idx] = if mask_r.get_pixel(x, y)[0] > 127 {
                1.0
            } else {
                0.0
            };
        }
    }
    (img_t, mask_t)
}

/// Converts LaMa NCHW RGB output tensor into an opaque `RgbaImage`.
/// Automatically handles both `[0..1]` and `[0..255]` output value ranges.
pub fn postprocess_lama(raw_rgb: &[f32], out_w: u32, out_h: u32) -> RgbaImage {
    let hw = (out_w * out_h) as usize;
    if raw_rgb.len() < 3 * hw || hw == 0 {
        return RgbaImage::new(out_w.max(1), out_h.max(1));
    }

    let max_val = raw_rgb[..3 * hw]
        .iter()
        .copied()
        .fold(0.0f32, f32::max);
    let scale = if max_val <= 1.5 { 255.0 } else { 1.0 };

    RgbaImage::from_fn(out_w, out_h, |x, y| {
        let idx = (y * out_w + x) as usize;
        let r = (raw_rgb[idx] * scale).round().clamp(0.0, 255.0) as u8;
        let g = (raw_rgb[hw + idx] * scale).round().clamp(0.0, 255.0) as u8;
        let b = (raw_rgb[2 * hw + idx] * scale).round().clamp(0.0, 255.0) as u8;
        Rgba([r, g, b, 255])
    })
}

/// Runs fast LaMa object erasure on the masked ROI and composites the result back onto
/// the full-resolution image with Gaussian feathering (untouched pixels remain exact).
#[allow(clippy::too_many_arguments)]
pub async fn run_erase_object(
    onnx_dir: &Path,
    source: &RgbaImage,
    full_mask: &GrayImage,
    feather_px: u32,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<RgbaImage, AppError> {
    let Some(roi) = compute_mask_roi(full_mask, 0.35, 16) else {
        return Err(AppError::InvalidArgument(
            "Selection mask is empty; brush over an area to erase".to_string(),
        ));
    };

    let dylib_path = ensure_onnx_dylib(onnx_dir, job_id, sink).await?;
    let model_path = ensure_onnx_model(
        onnx_dir,
        LAMA_LOCAL_FILENAME,
        LAMA_REPO_ID,
        LAMA_REMOTE_PATH,
        mirror,
        hf_token,
        job_id,
        sink,
    )
    .await?;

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

    let src = source.clone();
    let mask = full_mask.clone();
    tokio::task::spawn_blocking(move || {
        let roi_img = imageops::crop_imm(&src, roi.x, roi.y, roi.width, roi.height).to_image();
        let roi_mask = imageops::crop_imm(&mask, roi.x, roi.y, roi.width, roi.height).to_image();

        ensure_onnx_initialized(&dylib_path)?;
        let (img_vec, mask_vec) = preprocess_lama(&roi_img, &roi_mask);

        let run_once = |session: &mut ort::session::Session,
                        iv: Vec<f32>,
                        mv: Vec<f32>|
         -> Result<(u32, u32, Vec<f32>), AppError> {
            let img_tensor = Tensor::from_array((
                [1usize, 3, LAMA_INPUT_SIZE as usize, LAMA_INPUT_SIZE as usize],
                iv,
            ))
            .map_err(|e| AppError::Internal(format!("Failed building LaMa image tensor: {e}")))?;
            let mask_tensor = Tensor::from_array((
                [1usize, 1, LAMA_INPUT_SIZE as usize, LAMA_INPUT_SIZE as usize],
                mv,
            ))
            .map_err(|e| AppError::Internal(format!("Failed building LaMa mask tensor: {e}")))?;

            let outputs = session
                .run(ort::inputs![
                    "image" => img_tensor,
                    "mask" => mask_tensor,
                ])
                .map_err(|e| AppError::EngineStartFailed(format!("LaMa inference failed: {e}")))?;

            let (shape, data) = outputs[0]
                .try_extract_tensor::<f32>()
                .map_err(|e| {
                    AppError::Internal(format!("Failed reading LaMa output tensor: {e}"))
                })?;

            let (out_h, out_w) = if shape.len() >= 4 {
                (shape[2].max(1) as u32, shape[3].max(1) as u32)
            } else {
                (LAMA_INPUT_SIZE, LAMA_INPUT_SIZE)
            };
            Ok((out_w, out_h, data.to_vec()))
        };

        let (out_w, out_h, data_vec) = if LAMA_SKIP_DIRECTML.load(Ordering::Relaxed) {
            let mut cpu_session = create_cpu_session(&model_path)?;
            run_once(&mut cpu_session, img_vec, mask_vec)?
        } else {
            let mut session = create_session(&model_path)?;
            match run_once(&mut session, img_vec.clone(), mask_vec.clone()) {
                Ok(res) => res,
                Err(dml_err) => {
                    LAMA_SKIP_DIRECTML.store(true, Ordering::Relaxed);
                    tracing::warn!(
                        "LaMa DirectML inference failed ({dml_err}); retrying on CPU and caching fallback for this session"
                    );
                    let mut cpu_session = create_cpu_session(&model_path)?;
                    run_once(&mut cpu_session, img_vec, mask_vec)?
                }
            }
        };

        let edited_roi = postprocess_lama(&data_vec, out_w, out_h);
        Ok(composite_roi_feathered(&src, &edited_roi, &mask, roi, feather_px))
    })
    .await
    .map_err(|e| AppError::Internal(format!("LaMa erase task panicked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn preprocess_lama_builds_normalized_image_and_binary_mask() {
        let roi = RgbaImage::from_pixel(32, 32, Rgba([255, 0, 128, 255]));
        let mut mask = GrayImage::new(32, 32);
        mask.put_pixel(16, 16, Luma([200]));
        mask.put_pixel(0, 0, Luma([50]));

        let (img_t, mask_t) = preprocess_lama(&roi, &mask);
        let hw = (LAMA_INPUT_SIZE * LAMA_INPUT_SIZE) as usize;
        assert_eq!(img_t.len(), 3 * hw);
        assert_eq!(mask_t.len(), hw);
        assert!((img_t[0] - 1.0).abs() < 0.001);
        assert!((img_t[hw] - 0.0).abs() < 0.001);
        assert!(mask_t.iter().all(|&v| v == 0.0 || v == 1.0));
        assert!(mask_t.iter().any(|&v| v == 1.0));
    }

    #[test]
    fn postprocess_lama_handles_unit_and_byte_ranges() {
        let unit = vec![0.0, 1.0, 0.5, 0.25, 0.0, 1.0, 1.0, 0.0, 0.0, 0.5, 0.25, 0.75];
        let out_u = postprocess_lama(&unit, 2, 2);
        assert_eq!(out_u.get_pixel(0, 0), &Rgba([0, 0, 0, 255]));
        assert_eq!(out_u.get_pixel(1, 0), &Rgba([255, 255, 128, 255]));

        let bytes = vec![10.0, 200.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 110.0, 120.0];
        let out_b = postprocess_lama(&bytes, 2, 2);
        assert_eq!(out_b.get_pixel(0, 0), &Rgba([10, 50, 90, 255]));
        assert_eq!(out_b.get_pixel(1, 0), &Rgba([200, 60, 100, 255]));
    }
}
