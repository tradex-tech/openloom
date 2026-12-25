use std::path::Path;
use std::sync::Arc;

use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use openloom_core::{AppError, MirrorId};
use ort::value::Tensor;
use serde_json::json;

use crate::events::EventSink;
use crate::studio::onnx_runtime::{
    create_session, ensure_onnx_dylib, ensure_onnx_initialized, ensure_onnx_model,
};

pub const RMBG_REPO_ID: &str = "briaai/RMBG-1.4";
pub const RMBG_REMOTE_PATH: &str = "onnx/model.onnx";
pub const RMBG_LOCAL_FILENAME: &str = "rmbg-1.4.onnx";
pub const RMBG_INPUT_SIZE: u32 = 1024;

/// Converts an RGBA image to a normalized NCHW `[1, 3, 1024, 1024]` tensor in `[-0.5, 0.5]`.
pub fn preprocess_rmbg(img: &RgbaImage) -> Vec<f32> {
    let resized = if img.width() != RMBG_INPUT_SIZE || img.height() != RMBG_INPUT_SIZE {
        imageops::resize(img, RMBG_INPUT_SIZE, RMBG_INPUT_SIZE, FilterType::Triangle)
    } else {
        img.clone()
    };

    let hw = (RMBG_INPUT_SIZE * RMBG_INPUT_SIZE) as usize;
    let mut tensor = vec![0.0f32; 3 * hw];
    for y in 0..RMBG_INPUT_SIZE {
        for x in 0..RMBG_INPUT_SIZE {
            let px = resized.get_pixel(x, y);
            let idx = (y * RMBG_INPUT_SIZE + x) as usize;
            tensor[idx] = (px[0] as f32 / 255.0) - 0.5;
            tensor[hw + idx] = (px[1] as f32 / 255.0) - 0.5;
            tensor[2 * hw + idx] = (px[2] as f32 / 255.0) - 0.5;
        }
    }
    tensor
}

/// Applies the raw RMBG output saliency mask to the original image's alpha channel,
/// preserving original RGB pixels untouched.
pub fn postprocess_rmbg(
    original: &RgbaImage,
    raw_mask: &[f32],
    mask_w: u32,
    mask_h: u32,
) -> RgbaImage {
    let expected = (mask_w * mask_h) as usize;
    if raw_mask.len() < expected || expected == 0 {
        return original.clone();
    }

    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in &raw_mask[..expected] {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    let span = (max_v - min_v).max(1e-6);

    let alpha_small = image::GrayImage::from_fn(mask_w, mask_h, |x, y| {
        let v = raw_mask[(y * mask_w + x) as usize];
        let norm = ((v - min_v) / span * 255.0).round().clamp(0.0, 255.0) as u8;
        image::Luma([norm])
    });

    let alpha_full = if mask_w != original.width() || mask_h != original.height() {
        imageops::resize(
            &alpha_small,
            original.width(),
            original.height(),
            FilterType::Triangle,
        )
    } else {
        alpha_small
    };

    RgbaImage::from_fn(original.width(), original.height(), |x, y| {
        let orig = original.get_pixel(x, y);
        let a = alpha_full.get_pixel(x, y)[0];
        Rgba([orig[0], orig[1], orig[2], a])
    })
}

/// Runs one-click background removal (`RMBG-1.4` ONNX) with DirectML / CPU fallback.
pub async fn run_remove_background(
    onnx_dir: &Path,
    source: &RgbaImage,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<RgbaImage, AppError> {
    let dylib_path = ensure_onnx_dylib(onnx_dir, job_id, sink).await?;
    let model_path = ensure_onnx_model(
        onnx_dir,
        RMBG_LOCAL_FILENAME,
        RMBG_REPO_ID,
        RMBG_REMOTE_PATH,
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
    tokio::task::spawn_blocking(move || {
        ensure_onnx_initialized(&dylib_path)?;
        let mut session = create_session(&model_path)?;
        let input_data = preprocess_rmbg(&src);
        let input_tensor = Tensor::from_array((
            [1usize, 3, RMBG_INPUT_SIZE as usize, RMBG_INPUT_SIZE as usize],
            input_data,
        ))
        .map_err(|e| AppError::Internal(format!("Failed building RMBG input tensor: {e}")))?;

        let outputs = session
            .run(ort::inputs![input_tensor])
            .map_err(|e| AppError::EngineStartFailed(format!("RMBG inference failed: {e}")))?;

        let (shape, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| AppError::Internal(format!("Failed reading RMBG output tensor: {e}")))?;

        let (mask_h, mask_w) = if shape.len() >= 4 {
            (shape[2].max(1) as u32, shape[3].max(1) as u32)
        } else if shape.len() == 3 {
            (shape[1].max(1) as u32, shape[2].max(1) as u32)
        } else {
            (RMBG_INPUT_SIZE, RMBG_INPUT_SIZE)
        };

        Ok(postprocess_rmbg(&src, data, mask_w, mask_h))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Background removal task panicked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocess_rmbg_produces_normalized_nchw_tensor() {
        let img = RgbaImage::from_pixel(64, 64, Rgba([0, 128, 255, 255]));
        let tensor = preprocess_rmbg(&img);
        let hw = (RMBG_INPUT_SIZE * RMBG_INPUT_SIZE) as usize;
        assert_eq!(tensor.len(), 3 * hw);
        assert!((tensor[0] - (-0.5)).abs() < 0.01);
        assert!((tensor[hw] - 0.002).abs() < 0.02);
        assert!((tensor[2 * hw] - 0.5).abs() < 0.01);
    }

    #[test]
    fn postprocess_rmbg_replaces_alpha_and_preserves_rgb() {
        let orig = RgbaImage::from_pixel(4, 4, Rgba([12, 34, 56, 255]));
        let raw_mask = vec![
            0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 1.0, 1.0,
        ];
        let out = postprocess_rmbg(&orig, &raw_mask, 4, 4);
        assert_eq!(out.get_pixel(0, 0), &Rgba([12, 34, 56, 0]));
        assert_eq!(out.get_pixel(3, 0), &Rgba([12, 34, 56, 255]));
    }
}
