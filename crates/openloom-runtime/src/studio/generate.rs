use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use openloom_core::{
    match_studio_model_profile, AppError, StudioAsset, StudioGenerateRequest, StudioOperation,
};
use serde_json::json;
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::create_hardware_probe;
use crate::store::Store;
use crate::studio::batch::StudioService;
use crate::studio::sdcpp::{
    find_sdcpp_binary, install_sdcpp_release, resolve_sdcpp_dir, run_sdcpp_cli,
    should_offload_to_cpu, SdCppInvocation,
};

/// Parses component paths stored in `StudioModelRecord.components_json`.
pub fn parse_components_map(components_json: &str) -> HashMap<String, String> {
    serde_json::from_str::<HashMap<String, String>>(components_json).unwrap_or_default()
}

/// Runs Text-to-Image or Image-to-Image generation via `stable-diffusion.cpp`.
/// Acquires the heavy Studio VRAM slot (gracefully unloading idle `llama-server` when enabled).
pub async fn run_generate_image(
    studio: &StudioService,
    store: &Store,
    runtime: &RuntimeController,
    req: &StudioGenerateRequest,
    cancel: &Arc<AtomicBool>,
    job_id: &str,
    sink: &Arc<dyn EventSink>,
) -> Result<Vec<StudioAsset>, AppError> {
    let prompt = req.prompt.trim();
    if prompt.is_empty() {
        return Err(AppError::InvalidArgument("Prompt cannot be empty".to_string()));
    }

    let models = store.list_studio_models(None)?;
    let model = models
        .iter()
        .find(|m| m.id == req.model_id || m.family == req.model_id)
        .or_else(|| models.iter().find(|m| m.role == openloom_core::StudioModelRole::T2i))
        .ok_or_else(|| {
            AppError::NotFound(
                "No Studio image generation model installed. Open Models -> Image to download one."
                    .to_string(),
            )
        })?
        .clone();

    let auto_unload = store
        .get_setting("studio_auto_unload_llm")
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let _heavy_slot = runtime
        .acquire_heavy_studio_slot(auto_unload, Arc::clone(sink))
        .await?;

    let sdcpp_dir = resolve_sdcpp_dir();
    let binary = match find_sdcpp_binary(&sdcpp_dir) {
        Some(b) => b,
        None => {
            let hw = create_hardware_probe().snapshot().await?;
            let status =
                install_sdcpp_release(&sdcpp_dir, hw.recommended_backend, job_id, sink).await?;
            PathBuf::from(status.binary_path.ok_or_else(|| {
                AppError::EngineNotFound("sd-cli binary missing after install".to_string())
            })?)
        }
    };

    let profile = match_studio_model_profile(&model.family);
    let comp = parse_components_map(&model.components_json);
    let is_modular = comp
        .get("is_modular")
        .map(|v| v == "true")
        .unwrap_or_else(|| model.primary_path.to_ascii_lowercase().ends_with(".gguf"));

    let hw_snap = create_hardware_probe().snapshot().await.ok();
    let offload_to_cpu = should_offload_to_cpu(
        comp.contains_key("llm"),
        model.total_size_bytes,
        hw_snap.as_ref(),
    );

    let steps = req.steps.unwrap_or(profile.default_steps).max(1);
    let cfg_scale = req.cfg_scale.unwrap_or(profile.default_cfg);
    let sampler = req
        .sampler
        .clone()
        .unwrap_or_else(|| profile.default_sampler.clone());
    let width = if req.width >= 64 {
        req.width
    } else {
        profile.default_width
    };
    let height = if req.height >= 64 {
        req.height
    } else {
        profile.default_height
    };
    let batch_count = req.batch_count.unwrap_or(1).clamp(1, 4);
    let base_seed = req.seed.unwrap_or_else(|| {
        (Uuid::new_v4().as_u128() % 2_147_483_647) as i64
    });

    let ref_asset = req
        .reference_asset_id
        .as_deref()
        .and_then(|id| store.get_studio_asset(id).ok());
    let init_image = ref_asset.as_ref().map(|a| PathBuf::from(&a.file_path));
    let operation = if init_image.is_some() {
        StudioOperation::I2i
    } else {
        StudioOperation::T2i
    };

    let mut created_assets = Vec::new();
    for idx in 0..batch_count {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Internal("Cancelled".to_string()));
        }
        let item_start = Instant::now();
        let seed = base_seed.saturating_add(idx as i64);
        let tmp_out =
            std::env::temp_dir().join(format!("openloom_gen_{}.png", Uuid::new_v4().simple()));

        let inv = SdCppInvocation {
            primary_path: PathBuf::from(&model.primary_path),
            is_modular_diffusion: is_modular,
            vae_path: comp.get("vae").map(PathBuf::from),
            clip_l_path: comp.get("clip_l").map(PathBuf::from),
            t5xxl_path: comp.get("t5xxl").map(PathBuf::from),
            llm_path: comp.get("llm").map(PathBuf::from),
            llm_vision_path: comp.get("llm_vision").map(PathBuf::from),
            prompt: prompt.to_string(),
            negative_prompt: if profile.supports_negative_prompt {
                req.negative_prompt.clone()
            } else {
                None
            },
            width,
            height,
            steps,
            cfg_scale,
            sampler: Some(sampler.clone()),
            seed: Some(seed),
            init_image: init_image.clone(),
            strength: init_image.as_ref().map(|_| req.denoise_strength.unwrap_or(0.75)),
            mask_image: None,
            reference_images: vec![],
            output_path: tmp_out.clone(),
            flash_attention: true,
            offload_to_cpu,
        };

        run_sdcpp_cli(
            &binary,
            &inv,
            cancel,
            job_id,
            (idx + 1) as usize,
            batch_count as usize,
            sink,
        )
        .await?;

        let bytes = fs::read(&tmp_out)?;
        let _ = fs::remove_file(&tmp_out);

        let params_json = json!({
            "modelId": model.id,
            "family": model.family,
            "seed": seed,
            "steps": steps,
            "cfg": cfg_scale,
            "sampler": sampler,
            "denoiseStrength": req.denoise_strength,
        })
        .to_string();

        let asset = studio.save_new_asset(
            store,
            req.collection_id.as_deref(),
            ref_asset.as_ref(),
            operation,
            &bytes,
            "png",
            Some(model.id.clone()),
            Some(prompt.to_string()),
            None,
            req.negative_prompt.clone(),
            &params_json,
            Some(item_start.elapsed().as_millis() as i64),
        )?;
        created_assets.push(asset);
    }

    Ok(created_assets)
}
