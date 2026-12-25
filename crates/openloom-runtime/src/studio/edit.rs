use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use image::imageops;
use image::{ImageFormat, ImageReader, RgbaImage};
use openloom_core::{
    match_studio_model_profile, AppError, OutpaintSpec, StudioAsset, StudioEditRequest,
    StudioModelRecord, StudioModelRole, StudioOperation,
};
use serde_json::json;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::create_hardware_probe;
use crate::store::Store;
use crate::studio::batch::StudioService;
use crate::studio::generate::parse_components_map;
use crate::studio::image_ops::{
    composite_roi_feathered, compute_mask_roi, decode_mask_base64, encode_image_bytes,
    prepare_outpaint_canvas, restore_outpaint_center,
};
use crate::studio::sdcpp::{
    find_sdcpp_binary, install_sdcpp_release, resolve_sdcpp_dir, run_sdcpp_cli,
    should_offload_to_cpu, SdCppInvocation,
};

pub const AUTO_OUTPAINT_PROMPT: &str =
    "seamless natural continuation of the surrounding scene, matching lighting, perspective, colors, and textures";

pub fn is_instruction_edit_model(model: &StudioModelRecord) -> bool {
    let fam = model.family.to_ascii_lowercase();
    model.role == StudioModelRole::Edit
        || fam.contains("qwen-image-edit")
        || fam.contains("qwen_image_edit")
        || fam.contains("qwen-image-2.1")
        || fam.contains("qwen_image_2.1")
        || fam.contains("flux2")
        || fam.contains("flux-2")
        || fam.contains("kontext")
}

pub fn align_dim(value: u32, multiple: u32) -> u32 {
    let m = multiple.max(1);
    let rounded = ((value + m / 2) / m) * m;
    rounded.clamp(64, 2048)
}

/// Pure builder constructing the exact `sd-cli` invocation for full-image instruction edits,
/// masked ROI local editing, and AI outpainting.
#[allow(clippy::too_many_arguments)]
pub fn build_edit_invocation(
    model: &StudioModelRecord,
    prompt: &str,
    negative_prompt: Option<String>,
    input_path: PathBuf,
    mask_path: Option<PathBuf>,
    second_ref_path: Option<PathBuf>,
    output_path: PathBuf,
    width: u32,
    height: u32,
    steps: u32,
    cfg_scale: f32,
    denoise_strength: f32,
    seed: i64,
) -> SdCppInvocation {
    let profile = match_studio_model_profile(&model.family);
    let comp = parse_components_map(&model.components_json);
    let is_modular = comp
        .get("is_modular")
        .map(|v| v == "true")
        .unwrap_or_else(|| model.primary_path.to_ascii_lowercase().ends_with(".gguf"));

    let use_instruction_ref = is_instruction_edit_model(model) && mask_path.is_none();

    let mut reference_images = Vec::new();
    let init_image = if use_instruction_ref {
        reference_images.push(input_path);
        None
    } else {
        Some(input_path)
    };
    if let Some(r2) = second_ref_path {
        reference_images.push(r2);
    }

    SdCppInvocation {
        primary_path: PathBuf::from(&model.primary_path),
        is_modular_diffusion: is_modular,
        vae_path: comp.get("vae").map(PathBuf::from),
        clip_l_path: comp.get("clip_l").map(PathBuf::from),
        t5xxl_path: comp.get("t5xxl").map(PathBuf::from),
        llm_path: comp.get("llm").map(PathBuf::from),
        llm_vision_path: comp.get("llm_vision").map(PathBuf::from),
        prompt: prompt.to_string(),
        negative_prompt: if profile.supports_negative_prompt {
            negative_prompt
        } else {
            None
        },
        width: align_dim(width, 16),
        height: align_dim(height, 16),
        steps: steps.max(1),
        cfg_scale,
        sampler: Some(profile.default_sampler),
        seed: Some(seed),
        strength: init_image.as_ref().map(|_| denoise_strength.clamp(0.05, 1.0)),
        init_image,
        mask_image: mask_path,
        reference_images,
        output_path,
        flash_attention: true,
        offload_to_cpu: comp.contains_key("llm"),
    }
}

fn select_edit_model(
    models: &[StudioModelRecord],
    requested_id: &str,
    prefer_edit: bool,
) -> Result<StudioModelRecord, AppError> {
    if !requested_id.trim().is_empty() {
        if let Some(m) = models
            .iter()
            .find(|m| m.id == requested_id || m.family.eq_ignore_ascii_case(requested_id))
        {
            return Ok(m.clone());
        }
    }
    if prefer_edit {
        if let Some(m) = models.iter().find(|m| is_instruction_edit_model(m)) {
            return Ok(m.clone());
        }
    }
    if let Some(m) = models.iter().find(|m| m.role == StudioModelRole::Inpaint) {
        return Ok(m.clone());
    }
    if let Some(m) = models.iter().find(|m| m.role == StudioModelRole::T2i) {
        return Ok(m.clone());
    }
    Err(AppError::NotFound(
        "No compatible Studio edit/generation model installed. Open Models -> Image to download one."
            .to_string(),
    ))
}

/// Runs unified Studio AI editing:
/// - Branch A (`req.outpaint = Some`): AI Outpainting with center original subject protection
/// - Branch B (`req.mask_base64 = Some`): ROI-cropped masked local editing + Gaussian feathering
/// - Branch C (neither): Full-image instruction edit (`Qwen-Image-Edit`) or Img2Img
pub async fn run_edit_image(
    studio: &StudioService,
    store: &Store,
    runtime: &RuntimeController,
    req: &StudioEditRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<StudioAsset, AppError> {
    let start = Instant::now();
    let parent = store.get_studio_asset(&req.asset_id)?;
    let orig_rgba = ImageReader::open(&parent.file_path)
        .map_err(|e| AppError::Io(format!("Failed opening source image: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(e.to_string()))?
        .to_rgba8();

    let is_outpaint = req.outpaint.is_some();
    let is_masked = req
        .mask_base64
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    let prompt = if is_outpaint && req.prompt.trim().is_empty() {
        AUTO_OUTPAINT_PROMPT.to_string()
    } else if req.prompt.trim().is_empty() {
        return Err(AppError::InvalidArgument(
            "Enter an edit instruction or use one-click Erase with an empty prompt.".to_string(),
        ));
    } else {
        req.prompt.trim().to_string()
    };

    let models = store.list_studio_models(None)?;
    let model = select_edit_model(&models, &req.model_id, !is_outpaint)?;
    let profile = match_studio_model_profile(&model.family);

    let auto_unload = store
        .get_setting("studio_auto_unload_llm")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let _heavy_slot = runtime
        .acquire_heavy_studio_slot(auto_unload, Arc::clone(sink))
        .await?;

    let hw_snap = create_hardware_probe().snapshot().await.ok();
    let sdcpp_dir = resolve_sdcpp_dir();
    let binary = match find_sdcpp_binary(&sdcpp_dir) {
        Some(b) => b,
        None => {
            let hw = match &hw_snap {
                Some(h) => h.clone(),
                None => create_hardware_probe().snapshot().await?,
            };
            let status =
                install_sdcpp_release(&sdcpp_dir, hw.recommended_backend, job_id, sink).await?;
            PathBuf::from(status.binary_path.ok_or_else(|| {
                AppError::EngineNotFound("sd-cli binary missing after install".to_string())
            })?)
        }
    };

    let steps = req.steps.unwrap_or(profile.default_steps).max(1);
    let cfg_scale = req.cfg_scale.unwrap_or(profile.default_cfg);
    let denoise = req.denoise_strength.unwrap_or(0.85);
    let feather_px = req
        .feather_px
        .unwrap_or_else(|| studio.default_feather_px(store));
    let seed = req
        .seed
        .unwrap_or_else(|| (Uuid::new_v4().as_u128() % 2_147_483_647) as i64);

    let second_ref = req
        .reference_asset_id
        .as_deref()
        .and_then(|id| store.get_studio_asset(id).ok())
        .map(|a| PathBuf::from(a.file_path));

    let tmp_dir = std::env::temp_dir().join(format!("openloom_edit_{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&tmp_dir)?;
    let tmp_out = tmp_dir.join("out.png");

    let run_res: Result<(RgbaImage, StudioOperation, serde_json::Value), AppError> = async {
        if let Some(spec) = req.outpaint {
            let aligned_spec = OutpaintSpec {
                target_width: align_dim(spec.target_width, 16),
                target_height: align_dim(spec.target_height, 16),
                offset_x: spec.offset_x,
                offset_y: spec.offset_y,
                overlap_px: spec.overlap_px,
            };
            let (canvas, mask) = prepare_outpaint_canvas(&orig_rgba, &aligned_spec)?;
            let canvas_path = tmp_dir.join("outpaint_canvas.png");
            let mask_path = tmp_dir.join("outpaint_mask.png");
            canvas
                .save_with_format(&canvas_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;
            mask.save_with_format(&mask_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;

            let mut inv = build_edit_invocation(
                &model,
                &prompt,
                req.negative_prompt.clone(),
                canvas_path,
                Some(mask_path),
                second_ref.clone(),
                tmp_out.clone(),
                aligned_spec.target_width,
                aligned_spec.target_height,
                steps,
                cfg_scale,
                1.0,
                seed,
            );
            inv.offload_to_cpu = should_offload_to_cpu(
                inv.llm_path.is_some(),
                model.total_size_bytes,
                hw_snap.as_ref(),
            );
            run_sdcpp_cli(&binary, &inv, cancel, job_id, 1, 1, sink).await?;

            let gen_rgba = ImageReader::open(&tmp_out)
                .map_err(|e| AppError::Io(e.to_string()))?
                .with_guessed_format()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .decode()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .to_rgba8();
            let final_img = restore_outpaint_center(&orig_rgba, &gen_rgba, &aligned_spec);
            let params = json!({
                "modelId": model.id,
                "family": model.family,
                "seed": seed,
                "steps": steps,
                "cfg": cfg_scale,
                "outpaint": aligned_spec,
            });
            Ok((final_img, StudioOperation::Outpaint, params))
        } else if is_masked {
            let mask_b64 = req.mask_base64.as_deref().unwrap_or("");
            let full_mask = decode_mask_base64(mask_b64, orig_rgba.width(), orig_rgba.height())?;
            let Some(roi) = compute_mask_roi(&full_mask, 0.35, 64) else {
                return Err(AppError::InvalidArgument(
                    "Selection mask is empty; brush over an area to edit.".to_string(),
                ));
            };

            let roi_img =
                imageops::crop_imm(&orig_rgba, roi.x, roi.y, roi.width, roi.height).to_image();
            let roi_mask =
                imageops::crop_imm(&full_mask, roi.x, roi.y, roi.width, roi.height).to_image();
            let roi_img_path = tmp_dir.join("roi_in.png");
            let roi_mask_path = tmp_dir.join("roi_mask.png");
            roi_img
                .save_with_format(&roi_img_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;
            roi_mask
                .save_with_format(&roi_mask_path, ImageFormat::Png)
                .map_err(|e| AppError::Io(e.to_string()))?;

            let mut inv = build_edit_invocation(
                &model,
                &prompt,
                req.negative_prompt.clone(),
                roi_img_path,
                Some(roi_mask_path),
                second_ref.clone(),
                tmp_out.clone(),
                roi.width,
                roi.height,
                steps,
                cfg_scale,
                denoise,
                seed,
            );
            inv.offload_to_cpu = should_offload_to_cpu(
                inv.llm_path.is_some(),
                model.total_size_bytes,
                hw_snap.as_ref(),
            );
            run_sdcpp_cli(&binary, &inv, cancel, job_id, 1, 1, sink).await?;

            let edited_roi = ImageReader::open(&tmp_out)
                .map_err(|e| AppError::Io(e.to_string()))?
                .with_guessed_format()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .decode()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .to_rgba8();
            let composited =
                composite_roi_feathered(&orig_rgba, &edited_roi, &full_mask, roi, feather_px);
            let params = json!({
                "modelId": model.id,
                "family": model.family,
                "seed": seed,
                "steps": steps,
                "cfg": cfg_scale,
                "denoiseStrength": denoise,
                "featherPx": feather_px,
            });
            Ok((composited, StudioOperation::Inpaint, params))
        } else {
            let mut inv = build_edit_invocation(
                &model,
                &prompt,
                req.negative_prompt.clone(),
                PathBuf::from(&parent.file_path),
                None,
                second_ref.clone(),
                tmp_out.clone(),
                orig_rgba.width(),
                orig_rgba.height(),
                steps,
                cfg_scale,
                denoise,
                seed,
            );
            inv.offload_to_cpu = should_offload_to_cpu(
                inv.llm_path.is_some(),
                model.total_size_bytes,
                hw_snap.as_ref(),
            );
            run_sdcpp_cli(&binary, &inv, cancel, job_id, 1, 1, sink).await?;

            let out_rgba = ImageReader::open(&tmp_out)
                .map_err(|e| AppError::Io(e.to_string()))?
                .with_guessed_format()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .decode()
                .map_err(|e| AppError::InvalidArgument(e.to_string()))?
                .to_rgba8();
            let params = json!({
                "modelId": model.id,
                "family": model.family,
                "seed": seed,
                "steps": steps,
                "cfg": cfg_scale,
                "denoiseStrength": denoise,
            });
            Ok((out_rgba, StudioOperation::Edit, params))
        }
    }
    .await;

    let _ = fs::remove_dir_all(&tmp_dir);
    let (final_rgba, operation, params_val) = run_res?;
    let (bytes, _) = encode_image_bytes(&final_rgba, "png", 100)?;
    studio.save_new_asset(
        store,
        parent.collection_id.as_deref(),
        Some(&parent),
        operation,
        &bytes,
        "png",
        Some(model.id),
        Some(prompt),
        None,
        req.negative_prompt.clone(),
        &params_val.to_string(),
        Some(start.elapsed().as_millis() as i64),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use image::{GrayImage, Luma, Rgba};
    use openloom_core::{QuickEditOps, StudioEngineKind, StudioModelSource};

    fn fake_qwen_edit_model() -> StudioModelRecord {
        StudioModelRecord {
            id: "qe1".to_string(),
            display_name: "Qwen-Image-Edit".to_string(),
            family: "qwen-image-edit".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/qwen_edit.gguf".to_string(),
            components_json: r#"{"is_modular":"true","llm":"C:/m/qwen2.5-vl.gguf","llm_vision":"C:/m/mmproj.gguf","vae":"C:/m/qwen_vae.safetensors"}"#.to_string(),
            total_size_bytes: 12_000_000_000,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 0,
        }
    }

    #[test]
    fn builds_qwen_image_edit_dual_ref_and_outpaint_invocations() {
        let model = fake_qwen_edit_model();
        let inv = build_edit_invocation(
            &model,
            "把招牌字改成躍創科技",
            None,
            PathBuf::from("C:/in.png"),
            None,
            Some(PathBuf::from("C:/style.png")),
            PathBuf::from("C:/out.png"),
            1024,
            1024,
            20,
            4.0,
            0.8,
            7,
        );
        assert!(inv.is_modular_diffusion);
        assert!(inv.init_image.is_none());
        assert_eq!(inv.reference_images.len(), 2);
        assert!(inv.llm_path.is_some());
        assert!(inv.llm_vision_path.is_some());
        assert!(inv.vae_path.is_some());

        let out_inv = build_edit_invocation(
            &model,
            AUTO_OUTPAINT_PROMPT,
            None,
            PathBuf::from("C:/canvas.png"),
            Some(PathBuf::from("C:/mask.png")),
            None,
            PathBuf::from("C:/out2.png"),
            1340,
            770,
            20,
            4.0,
            1.0,
            9,
        );
        assert!(out_inv.init_image.is_some());
        assert!(out_inv.mask_image.is_some());
        assert_eq!(out_inv.width % 16, 0);
        assert_eq!(out_inv.height % 16, 0);
    }

    #[test]
    fn non_destructive_branching_lineage_e2e_preserves_pixels_and_files() {
        let root = std::env::temp_dir().join(format!(
            "openloom_lineage_e2e_{}",
            Uuid::new_v4().simple()
        ));
        let store = Store::open_in_memory().unwrap();
        store
            .set_setting("studio_root", &json!(root.to_string_lossy()))
            .unwrap();
        let studio = StudioService::new();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        let col = studio.create_collection(&store, "活動海報").unwrap();

        // V1: T2I base image (200x200).
        let v1_img = RgbaImage::from_fn(200, 200, |x, y| Rgba([x as u8, y as u8, 80, 255]));
        let (v1_bytes, _) = encode_image_bytes(&v1_img, "png", 100).unwrap();
        let v1 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                None,
                StudioOperation::T2i,
                &v1_bytes,
                "png",
                None,
                Some("coffee poster".to_string()),
                None,
                None,
                "{}",
                Some(1500),
            )
            .unwrap();

        // V2: Masked Inpaint on center box [80..120, 80..120]; outer pixels must stay bit-for-bit identical.
        let mut mask = GrayImage::new(200, 200);
        for y in 80..120 {
            for x in 80..120 {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
        let roi = compute_mask_roi(&mask, 0.25, 16).unwrap();
        let edited_roi = RgbaImage::from_pixel(roi.width, roi.height, Rgba([240, 20, 20, 255]));
        let v2_img = composite_roi_feathered(&v1_img, &edited_roi, &mask, roi, 8);
        assert_eq!(v2_img.get_pixel(5, 5), v1_img.get_pixel(5, 5));
        let (v2_bytes, _) = encode_image_bytes(&v2_img, "png", 100).unwrap();
        let v2 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v1),
                StudioOperation::Inpaint,
                &v2_bytes,
                "png",
                None,
                Some("change cup".to_string()),
                None,
                None,
                "{}",
                Some(900),
            )
            .unwrap();

        // V3: Outpaint to 16:9 (352x200) preserving inner subject exactly.
        let spec = OutpaintSpec {
            target_width: 352,
            target_height: 200,
            offset_x: 76,
            offset_y: 0,
            overlap_px: 16,
        };
        let (canvas, _m) = prepare_outpaint_canvas(&v2_img, &spec).unwrap();
        let v3_img = restore_outpaint_center(&v2_img, &canvas, &spec);
        assert_eq!(v3_img.dimensions(), (352, 200));
        assert_eq!(
            v3_img.get_pixel(spec.offset_x + 100, 100),
            v2_img.get_pixel(100, 100)
        );
        let (v3_bytes, _) = encode_image_bytes(&v3_img, "png", 100).unwrap();
        let v3 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v2),
                StudioOperation::Outpaint,
                &v3_bytes,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                Some(1800),
            )
            .unwrap();

        // V4: QuickEdit from V3.
        let v4 = studio
            .run_quick_edit(
                &store,
                &v3.id,
                &QuickEditOps {
                    crop_x: None,
                    crop_y: None,
                    crop_width: None,
                    crop_height: None,
                    resize_width: Some(176),
                    resize_height: Some(100),
                    bg_fill_hex: None,
                    output_format: Some("png".to_string()),
                    quality: Some(90),
                },
                &sink,
            )
            .unwrap();

        // V5: Branch directly from V2 (simulated cutout branch).
        let v5 = studio
            .save_new_asset(
                &store,
                Some(&col.id),
                Some(&v2),
                StudioOperation::BgRemove,
                &v2_bytes,
                "png",
                None,
                None,
                None,
                None,
                "{}",
                Some(500),
            )
            .unwrap();

        let lineage = studio.get_lineage(&store, &v1.id).unwrap();
        assert_eq!(lineage.len(), 5);
        assert_eq!(lineage[0].version_index, 1);
        assert_eq!(lineage[3].id, v4.id);
        assert_eq!(lineage[4].id, v5.id);
        assert_eq!(lineage[4].parent_asset_id.as_deref(), Some(v2.id.as_str()));
        for item in &lineage {
            assert!(std::path::Path::new(&item.file_path).exists());
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dual_role_instruction_edit_families_are_recognized() {
        for (fam, role) in [
            ("qwen-image-2.1", StudioModelRole::T2i),
            ("qwen-image-edit-2511", StudioModelRole::Edit),
            ("flux2-klein-4b", StudioModelRole::T2i),
            ("flux2-klein-9b", StudioModelRole::T2i),
            ("flux2-dev", StudioModelRole::T2i),
            ("flux1-kontext-dev", StudioModelRole::Edit),
        ] {
            let rec = StudioModelRecord {
                id: fam.to_string(),
                display_name: fam.to_string(),
                family: fam.to_string(),
                role,
                engine_kind: openloom_core::StudioEngineKind::SdCpp,
                source_type: openloom_core::StudioModelSource::Downloaded,
                primary_path: format!("C:/m/{fam}.gguf"),
                components_json: "{}".to_string(),
                total_size_bytes: 1,
                quant_label: Some("Q4_K_M".to_string()),
                created_at_ms: 0,
            };
            assert!(is_instruction_edit_model(&rec), "expected {fam} to support instruction edit");
        }
    }
}
