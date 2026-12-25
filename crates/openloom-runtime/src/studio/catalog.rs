use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{self, StreamExt};
use openloom_core::{
    estimate_studio_model_fit, match_studio_model_profile, AppError, ExperienceRating,
    HardwareSnapshot, MirrorId, StudioCatalogComponent, StudioCatalogItem, StudioEngineKind,
    StudioModelRecord, StudioModelRole, StudioModelSource, StudioRemoteModelResult,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha1::{Digest, Sha1};
use walkdir::WalkDir;

use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;
use crate::hub::search::{build_repo_files_url, parse_search_repos_json};
use crate::hub::{build_remote_file_url, encode_path_segment, mirror_base_url};
use crate::studio::onnx_runtime::download_stream_to_file_controllable;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

struct CatalogBlueprint {
    id: &'static str,
    display_name: &'static str,
    family: &'static str,
    role: StudioModelRole,
    description_key: &'static str,
    quant_label: &'static str,
    components: Vec<StudioCatalogComponent>,
}

fn catalog_blueprints() -> Vec<CatalogBlueprint> {
    vec![
        CatalogBlueprint {
            id: "qwen-image-2.1-q4",
            display_name: "Qwen-Image-2.1 (GGUF Q4_K)",
            family: "qwen-image-2.1",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage21",
            quant_label: "Q4_K",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "leejet/Qwen-Image-2.1-GGUF".to_string(),
                    remote_path: "qwen_image_2.1-Q4_K.gguf".to_string(),
                    local_filename: "qwen_image_2.1-Q4_K.gguf".to_string(),
                    size_bytes: 4_003 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_795 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                    local_filename: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                    size_bytes: 1_105 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image-2.1".to_string(),
                    remote_path: "vae/qwen_image_2.1_vae_bf16.safetensors".to_string(),
                    local_filename: "qwen_image_2.1_vae_bf16.safetensors".to_string(),
                    size_bytes: 644 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-edit-2511-q4",
            display_name: "Qwen-Image-Edit 2511 (GGUF Q4_K_M)",
            family: "qwen-image-edit-2511",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.qwenImageEdit2511",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/Qwen-Image-Edit-2511-GGUF".to_string(),
                    remote_path: "qwen-image-edit-2511-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-edit-2511-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_248 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-F16.gguf".to_string(),
                    local_filename: "mmproj-F16.gguf".to_string(),
                    size_bytes: 1_350 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-2512-q4",
            display_name: "Qwen-Image 2512 (GGUF Q4_K_M)",
            family: "qwen-image-2512",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage2512",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/Qwen-Image-2512-GGUF".to_string(),
                    remote_path: "qwen-image-2512-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-2512-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_683 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-klein-4b-q4",
            display_name: "FLUX.2 [klein] 4B (GGUF Q4_K_M)",
            family: "flux2-klein-4b",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Klein4b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-klein-4B-GGUF".to_string(),
                    remote_path: "flux-2-klein-4b-Q4_K_M.gguf".to_string(),
                    local_filename: "flux-2-klein-4b-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_484 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                    remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_382 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-klein-9b-q4",
            display_name: "FLUX.2 [klein] 9B (GGUF Q4_K_M)",
            family: "flux2-klein-9b",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Klein9b",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-klein-9B-GGUF".to_string(),
                    remote_path: "flux-2-klein-9b-Q4_K_M.gguf".to_string(),
                    local_filename: "flux-2-klein-9b-Q4_K_M.gguf".to_string(),
                    size_bytes: 5_411 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen3-8B-GGUF".to_string(),
                    remote_path: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_795 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux2-dev-q4",
            display_name: "FLUX.2 [dev] (GGUF Q4_K_S)",
            family: "flux2-dev",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux2Dev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "unsloth/FLUX.2-dev-GGUF".to_string(),
                    remote_path: "flux2-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux2-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 18_873 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF".to_string(),
                    remote_path: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                    local_filename: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                    size_bytes: 13_670 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/flux2-dev".to_string(),
                    remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                    local_filename: "flux2-vae.safetensors".to_string(),
                    size_bytes: 321 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-kontext-dev-q4",
            display_name: "FLUX.1 Kontext [dev] (GGUF Q4_K_S)",
            family: "flux1-kontext-dev",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.flux1KontextDev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/FLUX.1-Kontext-dev-GGUF".to_string(),
                    remote_path: "flux1-kontext-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-kontext-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_482 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-dev-q4",
            display_name: "FLUX.1 [dev] (GGUF Q4_K_S)",
            family: "flux1-dev",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux1Dev",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/FLUX.1-dev-gguf".to_string(),
                    remote_path: "flux1-dev-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-dev-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_491 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "flux1-schnell-q4",
            display_name: "FLUX.1-schnell (GGUF Q4_K_S)",
            family: "flux1-schnell",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.flux1Schnell",
            quant_label: "Q4_K_S",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/FLUX.1-schnell-gguf".to_string(),
                    remote_path: "flux1-schnell-Q4_K_S.gguf".to_string(),
                    local_filename: "flux1-schnell-Q4_K_S.gguf".to_string(),
                    size_bytes: 6_470 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
                StudioCatalogComponent {
                    role: "clip_l".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "clip_l.safetensors".to_string(),
                    local_filename: "clip_l.safetensors".to_string(),
                    size_bytes: 246 * MIB,
                },
                StudioCatalogComponent {
                    role: "t5xxl".to_string(),
                    repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                    remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                    size_bytes: 4_890 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-q4",
            display_name: "Qwen-Image (GGUF Q4_K_M)",
            family: "qwen-image",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.qwenImage",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "city96/Qwen-Image-gguf".to_string(),
                    remote_path: "qwen-image-Q4_K_M.gguf".to_string(),
                    local_filename: "qwen-image-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_800 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "qwen-image-edit-q4",
            display_name: "Qwen-Image-Edit (GGUF Q4_K_M)",
            family: "qwen-image-edit",
            role: StudioModelRole::Edit,
            description_key: "studio.catalog.qwenImageEdit",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "QuantStack/Qwen-Image-Edit-GGUF".to_string(),
                    remote_path: "Qwen_Image_Edit-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen_Image_Edit-Q4_K_M.gguf".to_string(),
                    size_bytes: 12_800 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_680 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm_vision".to_string(),
                    repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                    remote_path: "mmproj-F16.gguf".to_string(),
                    local_filename: "mmproj-F16.gguf".to_string(),
                    size_bytes: 1_350 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                    remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                    local_filename: "qwen_image_vae.safetensors".to_string(),
                    size_bytes: 254 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "z-image-turbo-q4",
            display_name: "Z-Image-Turbo (GGUF Q4_K_M)",
            family: "z-image-turbo",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.zImageTurbo",
            quant_label: "Q4_K_M",
            components: vec![
                StudioCatalogComponent {
                    role: "diffusion".to_string(),
                    repo_id: "jayn7/Z-Image-Turbo-GGUF".to_string(),
                    remote_path: "z_image_turbo-Q4_K_M.gguf".to_string(),
                    local_filename: "z_image_turbo-Q4_K_M.gguf".to_string(),
                    size_bytes: 4_200 * MIB,
                },
                StudioCatalogComponent {
                    role: "llm".to_string(),
                    repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                    remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                    size_bytes: 2_500 * MIB,
                },
                StudioCatalogComponent {
                    role: "vae".to_string(),
                    repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                    remote_path: "ae.safetensors".to_string(),
                    local_filename: "ae.safetensors".to_string(),
                    size_bytes: 335 * MIB,
                },
            ],
        },
        CatalogBlueprint {
            id: "sdxl-turbo-fp16",
            display_name: "SDXL Turbo (FP16)",
            family: "sdxl-turbo",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.sdxlTurbo",
            quant_label: "FP16",
            components: vec![StudioCatalogComponent {
                role: "checkpoint".to_string(),
                repo_id: "stabilityai/sdxl-turbo".to_string(),
                remote_path: "sd_xl_turbo_1.0_fp16.safetensors".to_string(),
                local_filename: "sd_xl_turbo_1.0_fp16.safetensors".to_string(),
                size_bytes: 6_940 * MIB,
            }],
        },
        CatalogBlueprint {
            id: "sdxl-base-1.0",
            display_name: "SDXL 1.0 Base",
            family: "sdxl",
            role: StudioModelRole::T2i,
            description_key: "studio.catalog.sdxlBase",
            quant_label: "FP16",
            components: vec![StudioCatalogComponent {
                role: "checkpoint".to_string(),
                repo_id: "stabilityai/stable-diffusion-xl-base-1.0".to_string(),
                remote_path: "sd_xl_base_1.0.safetensors".to_string(),
                local_filename: "sd_xl_base_1.0.safetensors".to_string(),
                size_bytes: 6_940 * MIB,
            }],
        },
    ]
}

/// Builds the curated Studio model catalog annotated with local hardware fit and install state.
pub fn build_studio_catalog(
    hw: &HardwareSnapshot,
    installed: &[StudioModelRecord],
) -> Vec<StudioCatalogItem> {
    catalog_blueprints()
        .into_iter()
        .map(|bp| {
            let total_size_bytes: u64 = bp.components.iter().map(|c| c.size_bytes).sum();
            let profile = match_studio_model_profile(bp.family);
            let fit = estimate_studio_model_fit(hw, total_size_bytes, bp.role);
            let matched = installed.iter().find(|m| {
                m.family.eq_ignore_ascii_case(bp.family)
                    || m.primary_path.to_ascii_lowercase().contains(
                        &bp.components[0].local_filename.to_ascii_lowercase(),
                    )
            });
            StudioCatalogItem {
                id: bp.id.to_string(),
                display_name: bp.display_name.to_string(),
                family: bp.family.to_string(),
                role: bp.role,
                engine_kind: StudioEngineKind::SdCpp,
                description_key: bp.description_key.to_string(),
                quant_label: Some(bp.quant_label.to_string()),
                total_size_bytes,
                components: bp.components,
                profile,
                fit,
                installed: matched.is_some(),
                installed_model_id: matched.map(|m| m.id.clone()),
            }
        })
        .collect()
}

/// Returns `<managed_models_dir>/studio/shared`, where shared companion files
/// (VAE / text & vision encoders) are stored once and reused across models of the same family.
pub fn shared_companions_dir(managed_models_dir: &Path) -> PathBuf {
    managed_models_dir.join("studio").join("shared")
}

/// Returns the `.part` and `.part.meta.json` paths matching `onnx_runtime.rs`.
pub fn studio_part_paths(dest: &Path) -> (PathBuf, PathBuf) {
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|s| s.to_str()).unwrap_or("bin")
    ));
    let sidecar = PathBuf::from(format!("{}.meta.json", part.display()));
    (part, sidecar)
}

/// Returns companion filenames required by a catalog blueprint (empty if unknown).
pub fn catalog_companion_filenames(catalog_id: &str) -> Vec<String> {
    catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .map(|bp| {
            bp.components
                .into_iter()
                .filter(|c| c.role != "diffusion" && c.role != "checkpoint")
                .map(|c| c.local_filename)
                .collect()
        })
        .unwrap_or_default()
}

/// Returns companion filenames required by a remote Studio model file.
pub fn remote_companion_filenames(repo_id: &str, filename: &str) -> Vec<String> {
    let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let profile = match_studio_model_profile(&format!("{repo_id}/{basename}"));
    if profile.family.to_ascii_lowercase().contains("sdxl") {
        return Vec::new();
    }
    shared_companions_for_family(&profile.family)
        .into_iter()
        .map(|c| c.local_filename)
        .collect()
}

fn cleanup_studio_targets(
    primary_dest: &Path,
    companion_dir: &Path,
    companion_filenames: &[String],
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    // Clean primary temp files and primary incomplete file if not installed.
    let (p_part, p_sc) = studio_part_paths(primary_dest);
    let _ = fs::remove_file(&p_part);
    let _ = fs::remove_file(&p_sc);
    let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();
    let primary_installed = installed_models
        .iter()
        .any(|m| m.primary_path.to_ascii_lowercase() == primary_str);
    if !primary_installed {
        let _ = fs::remove_file(primary_dest);
        if let Some(parent) = primary_dest.parent() {
            let _ = fs::remove_dir(parent); // succeeds only when directory is empty
        }
    }

    // Clean shared companion temp files, and delete downloaded shared companions
    // if neither any installed model nor any other active/paused download needs them.
    for cname in companion_filenames {
        let c_dest = companion_dir.join(cname);
        let (c_part, c_sc) = studio_part_paths(&c_dest);
        let _ = fs::remove_file(&c_part);
        let _ = fs::remove_file(&c_sc);
        let cname_lower = cname.to_ascii_lowercase();
        let used_by_installed = installed_models.iter().any(|m| {
            m.components_json
                .to_ascii_lowercase()
                .contains(&cname_lower)
        });
        let used_by_other = other_active_filenames.contains(&cname_lower);
        if !used_by_installed && !used_by_other {
            let _ = fs::remove_file(&c_dest);
        }
    }
}

/// Removes `.part`, `.part.meta.json`, incomplete primary file, and unreferenced shared
/// companions for a cancelled or removed Studio catalog download.
pub fn cleanup_incomplete_catalog_download(
    managed_models_dir: &Path,
    catalog_id: &str,
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    let Some(bp) = catalog_blueprints().into_iter().find(|b| b.id == catalog_id) else {
        return;
    };
    let target_dir = managed_models_dir.join("studio").join(bp.id);
    let shared_dir = shared_companions_dir(managed_models_dir);
    let Some(primary_comp) = bp
        .components
        .iter()
        .find(|c| c.role == "diffusion" || c.role == "checkpoint")
    else {
        return;
    };
    let primary_dest = target_dir.join(&primary_comp.local_filename);
    let companions: Vec<String> = bp
        .components
        .iter()
        .filter(|c| c.role != "diffusion" && c.role != "checkpoint")
        .map(|c| c.local_filename.clone())
        .collect();
    cleanup_studio_targets(
        &primary_dest,
        &shared_dir,
        &companions,
        installed_models,
        other_active_filenames,
    );
}

/// Removes `.part`, `.part.meta.json`, incomplete primary file, and unreferenced shared
/// companions for a cancelled or removed remote Studio download.
pub fn cleanup_incomplete_remote_download(
    managed_models_dir: &Path,
    repo_id: &str,
    filename: &str,
    installed_models: &[StudioModelRecord],
    other_active_filenames: &HashSet<String>,
) {
    let basename = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let target_dir = managed_models_dir
        .join("studio")
        .join("remote")
        .join(sanitize_repo_dir(repo_id));
    let manifest_path = target_dir.join(REMOTE_MANIFEST_FILENAME);
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(m) = serde_json::from_str::<RemoteDownloadManifest>(&raw) {
            if m.filename == filename {
                let _ = fs::remove_file(&manifest_path);
            }
        }
    }
    let shared_dir = shared_companions_dir(managed_models_dir);
    let primary_dest = target_dir.join(basename);
    let companions = remote_companion_filenames(repo_id, filename);
    cleanup_studio_targets(
        &primary_dest,
        &shared_dir,
        &companions,
        installed_models,
        other_active_filenames,
    );
}

const REMOTE_MANIFEST_FILENAME: &str = ".openloom_remote.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteDownloadManifest {
    repo_id: String,
    filename: String,
    mirror: MirrorId,
}

#[derive(Debug, Deserialize)]
struct StudioPartSidecarMeta {
    total_bytes: u64,
    chunk_size: u64,
    completed_chunks: Vec<u32>,
}

/// Describes an unfinished Studio model download discovered on disk at startup.
#[derive(Debug, Clone)]
pub struct ResumableStudioDownload {
    pub catalog_id: Option<String>,
    pub repo_id: String,
    pub filename: Option<String>,
    pub display_name: String,
    pub mirror: MirrorId,
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

/// Returns `(downloaded_bytes, total_bytes)` if a `.part` or `.part.meta.json` exists for `dest`.
fn read_studio_part_info(dest: &Path) -> Option<(u64, u64)> {
    let (part, sidecar) = studio_part_paths(dest);
    if !part.exists() && !sidecar.exists() {
        return None;
    }
    if let Ok(raw) = fs::read_to_string(&sidecar) {
        if let Ok(meta) = serde_json::from_str::<StudioPartSidecarMeta>(&raw) {
            let mut seen = HashSet::new();
            let mut done = 0u64;
            for idx in meta.completed_chunks {
                if !seen.insert(idx) {
                    continue;
                }
                let start = (idx as u64).saturating_mul(meta.chunk_size);
                if start < meta.total_bytes {
                    let end = start.saturating_add(meta.chunk_size).min(meta.total_bytes);
                    done = done.saturating_add(end.saturating_sub(start));
                }
            }
            return Some((done, meta.total_bytes));
        }
    }
    let len = fs::metadata(&part).ok().map(|m| m.len())?;
    Some((len, 0))
}

#[cfg(test)]
fn read_studio_part_bytes(dest: &Path) -> Option<u64> {
    read_studio_part_info(dest).map(|(dl, _)| dl)
}

/// Discovers unfinished Studio catalog and remote downloads on disk so the Download Queue
/// can restore them as `Paused` after an app restart.
pub fn discover_resumable_studio_downloads(
    managed_models_dir: &Path,
    installed_models: &[StudioModelRecord],
    default_mirror: MirrorId,
) -> Vec<ResumableStudioDownload> {
    let mut found = Vec::new();
    let shared_dir = shared_companions_dir(managed_models_dir);

    // 1. Scan curated catalog blueprints under `<managed>/studio/<bp.id>/`.
    for bp in catalog_blueprints() {
        let Some(primary_comp) = bp
            .components
            .iter()
            .find(|c| c.role == "diffusion" || c.role == "checkpoint")
        else {
            continue;
        };
        let target_dir = managed_models_dir.join("studio").join(bp.id);
        let primary_dest = target_dir.join(&primary_comp.local_filename);
        let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();

        let already_installed = installed_models.iter().any(|m| {
            m.primary_path.to_ascii_lowercase() == primary_str
                || m.family.eq_ignore_ascii_case(bp.family)
        });
        if already_installed {
            continue;
        }

        let primary_part = read_studio_part_info(&primary_dest);
        if !primary_dest.exists() && primary_part.is_none() {
            continue;
        }

        let total_files = bp.components.len() as u32;
        let mut completed_files = 0u32;
        let mut downloaded_bytes = 0u64;
        let mut total_bytes = 0u64;
        let mut current_file = String::new();

        for comp in &bp.components {
            let is_primary = comp.role == "diffusion" || comp.role == "checkpoint";
            if is_primary {
                if primary_dest.exists() {
                    let sz = fs::metadata(&primary_dest)
                        .map(|m| m.len())
                        .unwrap_or(comp.size_bytes);
                    completed_files += 1;
                    downloaded_bytes = downloaded_bytes.saturating_add(sz);
                    total_bytes = total_bytes.saturating_add(sz);
                } else if let Some((dl, tot)) = primary_part {
                    downloaded_bytes = downloaded_bytes.saturating_add(dl);
                    total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                } else {
                    total_bytes = total_bytes.saturating_add(comp.size_bytes);
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                }
            } else if let Some(existing) =
                find_existing_companion(managed_models_dir, &comp.local_filename)
            {
                let sz = fs::metadata(&existing)
                    .map(|m| m.len())
                    .unwrap_or(comp.size_bytes);
                completed_files += 1;
                downloaded_bytes = downloaded_bytes.saturating_add(sz);
                total_bytes = total_bytes.saturating_add(sz);
            } else {
                let c_dest = shared_dir.join(&comp.local_filename);
                if let Some((dl, tot)) = read_studio_part_info(&c_dest) {
                    downloaded_bytes = downloaded_bytes.saturating_add(dl);
                    total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                } else {
                    total_bytes = total_bytes.saturating_add(comp.size_bytes);
                }
                if current_file.is_empty() {
                    current_file = comp.local_filename.clone();
                }
            }
        }

        if current_file.is_empty() {
            current_file = primary_comp.local_filename.clone();
        }
        total_bytes = total_bytes.max(downloaded_bytes);

        found.push(ResumableStudioDownload {
            catalog_id: Some(bp.id.to_string()),
            repo_id: bp.id.to_string(),
            filename: None,
            display_name: bp.display_name.to_string(),
            mirror: default_mirror,
            current_file,
            completed_files,
            total_files,
            downloaded_bytes,
            total_bytes,
        });
    }

    // 2. Scan remote downloads under `<managed>/studio/remote/*/.openloom_remote.json`.
    let remote_root = managed_models_dir.join("studio").join("remote");
    if let Ok(entries) = fs::read_dir(remote_root) {
        for ent in entries.flatten() {
            let dir = ent.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest_path = dir.join(REMOTE_MANIFEST_FILENAME);
            let Ok(raw) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<RemoteDownloadManifest>(&raw) else {
                continue;
            };
            let basename = manifest
                .filename
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&manifest.filename);
            if basename.is_empty() {
                continue;
            }
            let primary_dest = dir.join(basename);
            let primary_str = primary_dest.to_string_lossy().to_ascii_lowercase();
            let already_installed = installed_models
                .iter()
                .any(|m| m.primary_path.to_ascii_lowercase() == primary_str);
            if already_installed {
                continue;
            }

            let primary_part = read_studio_part_info(&primary_dest);
            if !primary_dest.exists() && primary_part.is_none() {
                continue;
            }

            let profile = match_studio_model_profile(&format!("{}/{basename}", manifest.repo_id));
            let companions = if profile.family.to_ascii_lowercase().contains("sdxl") {
                Vec::new()
            } else {
                shared_companions_for_family(&profile.family)
            };

            let total_files = 1 + companions.len() as u32;
            let mut completed_files = 0u32;
            let mut downloaded_bytes = 0u64;
            let mut total_bytes = 0u64;
            let mut current_file = String::new();

            if primary_dest.exists() {
                let sz = fs::metadata(&primary_dest).map(|m| m.len()).unwrap_or(0);
                completed_files += 1;
                downloaded_bytes = downloaded_bytes.saturating_add(sz);
                total_bytes = total_bytes.saturating_add(sz);
            } else if let Some((dl, tot)) = primary_part {
                downloaded_bytes = downloaded_bytes.saturating_add(dl);
                total_bytes = total_bytes.saturating_add(tot);
                current_file = basename.to_string();
            }

            for comp in &companions {
                if let Some(existing) =
                    find_existing_companion(managed_models_dir, &comp.local_filename)
                {
                    let sz = fs::metadata(&existing)
                        .map(|m| m.len())
                        .unwrap_or(comp.size_bytes);
                    completed_files += 1;
                    downloaded_bytes = downloaded_bytes.saturating_add(sz);
                    total_bytes = total_bytes.saturating_add(sz);
                } else {
                    let c_dest = shared_dir.join(&comp.local_filename);
                    if let Some((dl, tot)) = read_studio_part_info(&c_dest) {
                        downloaded_bytes = downloaded_bytes.saturating_add(dl);
                        total_bytes = total_bytes.saturating_add(tot.max(comp.size_bytes));
                    } else {
                        total_bytes = total_bytes.saturating_add(comp.size_bytes);
                    }
                    if current_file.is_empty() {
                        current_file = comp.local_filename.clone();
                    }
                }
            }

            if current_file.is_empty() {
                current_file = basename.to_string();
            }
            total_bytes = total_bytes.max(downloaded_bytes);

            let display_name = basename.to_string();
            found.push(ResumableStudioDownload {
                catalog_id: None,
                repo_id: manifest.repo_id,
                filename: Some(manifest.filename),
                display_name,
                mirror: manifest.mirror,
                current_file,
                completed_files,
                total_files,
                downloaded_bytes,
                total_bytes,
            });
        }
    }

    found
}

/// Returns the verified shared companion components required for a known Studio model family.
pub fn shared_companions_for_family(family: &str) -> Vec<StudioCatalogComponent> {
    let key = family.to_ascii_lowercase();
    if key.contains("qwen-image-2.1") || key.contains("qwen_image_2.1") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                remote_path: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3VL-8B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_795 * MIB,
            },
            StudioCatalogComponent {
                role: "llm_vision".to_string(),
                repo_id: "Qwen/Qwen3-VL-8B-Instruct-GGUF".to_string(),
                remote_path: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                local_filename: "mmproj-Qwen3VL-8B-Instruct-F16.gguf".to_string(),
                size_bytes: 1_105 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image-2.1".to_string(),
                remote_path: "vae/qwen_image_2.1_vae_bf16.safetensors".to_string(),
                local_filename: "qwen_image_2.1_vae_bf16.safetensors".to_string(),
                size_bytes: 644 * MIB,
            },
        ]
    } else if key.contains("qwen-image-edit") || key.contains("qwen_image_edit") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_680 * MIB,
            },
            StudioCatalogComponent {
                role: "llm_vision".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "mmproj-F16.gguf".to_string(),
                local_filename: "mmproj-F16.gguf".to_string(),
                size_bytes: 1_350 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                local_filename: "qwen_image_vae.safetensors".to_string(),
                size_bytes: 254 * MIB,
            },
        ]
    } else if key.contains("qwen-image") || key.contains("qwen_image") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen2.5-VL-7B-Instruct-GGUF".to_string(),
                remote_path: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".to_string(),
                size_bytes: 4_680 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/Qwen-Image_ComfyUI".to_string(),
                remote_path: "split_files/vae/qwen_image_vae.safetensors".to_string(),
                local_filename: "qwen_image_vae.safetensors".to_string(),
                size_bytes: 254 * MIB,
            },
        ]
    } else if key.contains("z-image") || key.contains("z_image") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                size_bytes: 2_500 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                remote_path: "ae.safetensors".to_string(),
                local_filename: "ae.safetensors".to_string(),
                size_bytes: 335 * MIB,
            },
        ]
    } else if key.contains("flux2-klein-4b")
        || key.contains("flux-2-klein-4b")
        || key.contains("flux2_klein_4b")
    {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "Qwen/Qwen3-4B-GGUF".to_string(),
                remote_path: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-4B-Q4_K_M.gguf".to_string(),
                size_bytes: 2_382 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux2-klein-9b")
        || key.contains("flux-2-klein-9b")
        || key.contains("flux2_klein_9b")
    {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Qwen3-8B-GGUF".to_string(),
                remote_path: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                local_filename: "Qwen3-8B-Q4_K_M.gguf".to_string(),
                size_bytes: 4_795 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-klein-4B".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux2-dev") || key.contains("flux-2-dev") || key.contains("flux2_dev") {
        vec![
            StudioCatalogComponent {
                role: "llm".to_string(),
                repo_id: "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF".to_string(),
                remote_path: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                local_filename: "Mistral-Small-3.2-24B-Instruct-2506-Q4_K_M.gguf".to_string(),
                size_bytes: 13_670 * MIB,
            },
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "Comfy-Org/flux2-dev".to_string(),
                remote_path: "split_files/vae/flux2-vae.safetensors".to_string(),
                local_filename: "flux2-vae.safetensors".to_string(),
                size_bytes: 321 * MIB,
            },
        ]
    } else if key.contains("flux") {
        vec![
            StudioCatalogComponent {
                role: "vae".to_string(),
                repo_id: "second-state/FLUX.1-schnell-GGUF".to_string(),
                remote_path: "ae.safetensors".to_string(),
                local_filename: "ae.safetensors".to_string(),
                size_bytes: 335 * MIB,
            },
            StudioCatalogComponent {
                role: "clip_l".to_string(),
                repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                remote_path: "clip_l.safetensors".to_string(),
                local_filename: "clip_l.safetensors".to_string(),
                size_bytes: 246 * MIB,
            },
            StudioCatalogComponent {
                role: "t5xxl".to_string(),
                repo_id: "comfyanonymous/flux_text_encoders".to_string(),
                remote_path: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                local_filename: "t5xxl_fp8_e4m3fn.safetensors".to_string(),
                size_bytes: 4_890 * MIB,
            },
        ]
    } else {
        Vec::new()
    }
}

/// Looks up an already-downloaded shared companion in `studio/shared/` or legacy `studio/<id>/`.
fn find_existing_companion(managed_models_dir: &Path, local_filename: &str) -> Option<PathBuf> {
    let shared_path = shared_companions_dir(managed_models_dir).join(local_filename);
    if shared_path.exists() {
        return Some(shared_path);
    }
    let studio_dir = managed_models_dir.join("studio");
    if let Ok(rd) = fs::read_dir(studio_dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let candidate = p.join(local_filename);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn companion_pairing_info(
    managed_models_dir: &Path,
    family: &str,
    filename: &str,
) -> (String, u32, u64) {
    let lower_fam = family.to_ascii_lowercase();
    let lower_file = filename.to_ascii_lowercase();
    if lower_fam.contains("sdxl") || lower_fam == "sd15" || lower_fam == "sd" {
        return ("self_contained".to_string(), 0, 0);
    }
    let companions = shared_companions_for_family(family);
    if !companions.is_empty() {
        let missing_bytes: u64 = companions
            .iter()
            .filter(|c| find_existing_companion(managed_models_dir, &c.local_filename).is_none())
            .map(|c| c.size_bytes)
            .sum();
        return (
            "auto_paired".to_string(),
            companions.len() as u32,
            missing_bytes,
        );
    }
    if lower_file.ends_with(".safetensors") {
        ("self_contained".to_string(), 0, 0)
    } else {
        ("manual_required".to_string(), 0, 0)
    }
}

/// Progress snapshot emitted for each file during Studio model download.
#[derive(Debug, Clone)]
pub struct StudioFileProgress {
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
}

/// Looks up a curated catalog item's display name for task tracking.
pub fn catalog_display_name(catalog_id: &str) -> String {
    catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .map(|b| b.display_name.to_string())
        .unwrap_or_else(|| catalog_id.to_string())
}

/// Downloads all components for a curated Studio catalog item, storing shared companions
/// once under `<managed_dir>/studio/shared/` for reuse across models of the same family.
#[allow(clippy::too_many_arguments)]
pub async fn download_catalog_model<F>(
    managed_models_dir: &Path,
    catalog_id: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    cancel: &Arc<AtomicBool>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<StudioModelRecord, AppError>
where
    F: FnMut(StudioFileProgress) + Send + Sync + 'static,
{
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));
    let bp = catalog_blueprints()
        .into_iter()
        .find(|b| b.id == catalog_id)
        .ok_or_else(|| AppError::NotFound(format!("Unknown Studio catalog item: {catalog_id}")))?;

    let target_dir = managed_models_dir.join("studio").join(bp.id);
    let shared_dir = shared_companions_dir(managed_models_dir);
    fs::create_dir_all(&target_dir)?;
    fs::create_dir_all(&shared_dir)?;

    let total_files = bp.components.len() as u32;
    let total_planned_bytes: u64 = bp.components.iter().map(|c| c.size_bytes).sum();
    let mut cumulative_done = 0u64;
    let mut primary_path: Option<PathBuf> = None;
    let mut components_map: HashMap<String, String> = HashMap::new();
    let mut total_bytes = 0u64;
    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };

    for (idx, comp) in bp.components.iter().enumerate() {
        let is_primary = comp.role == "diffusion" || comp.role == "checkpoint";
        let dest = if is_primary {
            target_dir.join(&comp.local_filename)
        } else if let Some(existing) = find_existing_companion(managed_models_dir, &comp.local_filename) {
            existing
        } else {
            shared_dir.join(&comp.local_filename)
        };

        if !dest.exists() {
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(AppError::Internal("Download cancelled".to_string()));
            }
            if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
                return Err(AppError::Internal("Download paused".to_string()));
            }
            let url = build_remote_file_url(mirror, &comp.repo_id, &comp.remote_path);
            let done_before = cumulative_done;
            let file_label = comp.local_filename.clone();
            let cb_shared = Arc::clone(&on_progress_shared);
            download_stream_to_file_controllable(
                &url,
                &dest,
                auth,
                job_id,
                "downloading_model",
                Some(cancel),
                pause,
                concurrency,
                sink,
                move |dl, _tot, speed| {
                    if let Ok(mut cb) = cb_shared.lock() {
                        cb(StudioFileProgress {
                            current_file: file_label.clone(),
                            completed_files: idx as u32,
                            total_files,
                            downloaded_bytes: done_before.saturating_add(dl),
                            total_bytes: total_planned_bytes.max(done_before.saturating_add(dl)),
                            speed_bps: speed,
                        });
                    }
                },
            )
            .await?;
        }
        let sz = fs::metadata(&dest).map(|m| m.len()).unwrap_or(comp.size_bytes);
        cumulative_done = cumulative_done.saturating_add(sz);
        total_bytes += sz;
        if is_primary {
            primary_path = Some(dest.clone());
            components_map.insert("is_modular".to_string(), (comp.role == "diffusion").to_string());
        } else {
            components_map.insert(comp.role.clone(), dest.to_string_lossy().into_owned());
        }
    }

    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(StudioFileProgress {
            current_file: bp
                .components
                .last()
                .map(|c| c.local_filename.clone())
                .unwrap_or_default(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: total_bytes,
            total_bytes,
            speed_bps: 0,
        });
    }

    let primary = primary_path.ok_or_else(|| {
        AppError::Internal("Catalog blueprint missing primary diffusion/checkpoint file".to_string())
    })?;
    let primary_str = primary.to_string_lossy().into_owned();
    let record = StudioModelRecord {
        id: sha1_id(&primary_str),
        display_name: bp.display_name.to_string(),
        family: bp.family.to_string(),
        role: bp.role,
        engine_kind: StudioEngineKind::SdCpp,
        source_type: StudioModelSource::Downloaded,
        primary_path: primary_str,
        components_json: serde_json::to_string(&components_map).unwrap_or_else(|_| "{}".to_string()),
        total_size_bytes: total_bytes.max(GIB / 10),
        quant_label: Some(bp.quant_label.to_string()),
        created_at_ms: current_timestamp_ms(),
    };
    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "done",
            "currentStep": bp.components.len(),
            "totalSteps": bp.components.len(),
            "percent": 100.0,
        }),
    );
    Ok(record)
}

const DIFFUSION_KEYWORDS: &[&str] = &[
    "flux",
    "qwen-image",
    "qwen_image",
    "z-image",
    "z_image",
    "sdxl",
    "sd_xl",
    "sd3",
    "sd15",
    "dreamshaper",
    "juggernaut",
    "pony",
    "animagine",
    "inpaint",
    "kontext",
];

const AUXILIARY_KEYWORDS: &[&str] = &[
    "mmproj",
    "vae",
    "clip_l",
    "clip-l",
    "t5xxl",
    "t5-xxl",
    "imatrix",
    "projector",
];

/// Read-only zero-copy scan for local `.gguf` and `.safetensors` image/diffusion models
/// (compatible with ComfyUI / WebUI folders).
pub fn scan_local_studio_models(dir: &Path) -> Result<Vec<StudioModelRecord>, AppError> {
    if !dir.exists() {
        return Err(AppError::NotFound(format!("Directory does not exist: {}", dir.display())));
    }

    let mut found = Vec::new();
    for entry in WalkDir::new(dir).max_depth(5).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext != "gguf" && ext != "safetensors" {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let lower = name.to_ascii_lowercase();

        if lower == "ae.safetensors"
            || AUXILIARY_KEYWORDS.iter().any(|k| lower.contains(k))
            || contains_lora_token(&path.to_string_lossy())
        {
            continue;
        }
        if !DIFFUSION_KEYWORDS.iter().any(|k| lower.contains(k)) {
            continue;
        }

        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let profile = match_studio_model_profile(&name);
        let path_str = path.to_string_lossy().into_owned();
        let is_modular = ext == "gguf"
            || lower.contains("flux")
            || lower.contains("qwen")
            || lower.contains("z-image")
            || lower.contains("z_image");

        let mut components_map: HashMap<String, String> = HashMap::new();
        components_map.insert("is_modular".to_string(), is_modular.to_string());
        discover_sibling_components(path, &mut components_map);

        let quant_label = extract_quant_label(&name);
        found.push(StudioModelRecord {
            id: sha1_id(&path_str),
            display_name: path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&name)
                .to_string(),
            family: profile.family,
            role: profile.role,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Custom,
            primary_path: path_str,
            components_json: serde_json::to_string(&components_map)
                .unwrap_or_else(|_| "{}".to_string()),
            total_size_bytes: size_bytes,
            quant_label,
            created_at_ms: current_timestamp_ms(),
        });
    }

    Ok(found)
}

fn discover_sibling_components(primary: &Path, map: &mut HashMap<String, String>) {
    let Some(parent) = primary.parent() else {
        return;
    };
    let mut dirs = vec![parent.to_path_buf()];
    if let Some(grand) = parent.parent() {
        for sub in ["vae", "text_encoders", "clip"] {
            let p = grand.join(sub);
            if p.exists() {
                dirs.push(p);
            }
        }
    }
    for d in dirs {
        let Ok(rd) = fs::read_dir(&d) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let lower = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let ps = p.to_string_lossy().into_owned();
            if !map.contains_key("vae") && (lower == "ae.safetensors" || lower.contains("vae")) {
                map.insert("vae".to_string(), ps);
            } else if !map.contains_key("clip_l") && lower.contains("clip_l") {
                map.insert("clip_l".to_string(), ps);
            } else if !map.contains_key("t5xxl") && lower.contains("t5xxl") {
                map.insert("t5xxl".to_string(), ps);
            } else if !map.contains_key("llm_vision") && lower.contains("mmproj") {
                map.insert("llm_vision".to_string(), ps);
            } else if !map.contains_key("llm")
                && (lower.contains("qwen2.5-vl") || lower.contains("qwen3-vl"))
            {
                map.insert("llm".to_string(), ps);
            }
        }
    }
}

fn contains_lora_token(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    for token in ["lora", "loras", "adapter"] {
        for (idx, _) in lower.match_indices(token) {
            let before_ok = idx == 0 || !lower.as_bytes()[idx - 1].is_ascii_alphanumeric();
            let after = idx + token.len();
            let after_ok =
                after >= lower.len() || !lower.as_bytes()[after].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

fn extract_quant_label(filename: &str) -> Option<String> {
    let label = openloom_core::quant::extract_quant_label(filename, None);
    if label == "UNKNOWN" {
        None
    } else {
        Some(label)
    }
}

fn sha1_id(normalized: &str) -> String {
    let mut h = Sha1::new();
    h.update(normalized.as_bytes());
    hex::encode(h.finalize())
}

// ── Remote Image & Edit Model Search + Download ──────────────────────────────

const MIN_STUDIO_MODEL_BYTES: u64 = 200 * MIB;

const STUDIO_AUX_KEYWORDS: &[&str] = &[
    "mmproj",
    "vae",
    "clip_l",
    "clip-l",
    "t5xxl",
    "t5-xxl",
    "text_encoder",
    "text-encoder",
    "tokenizer",
    "imatrix",
    "projector",
    "ae.safetensors",
];

#[derive(Debug, Deserialize)]
struct HfStudioTreeEntry {
    #[serde(rename = "type", default)]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct MsStudioFilesResp {
    #[serde(rename = "Data")]
    data: Option<MsStudioFilesData>,
}

#[derive(Debug, Deserialize)]
struct MsStudioFilesData {
    #[serde(rename = "Files", default)]
    files: Vec<MsStudioFile>,
}

#[derive(Debug, Deserialize)]
struct MsStudioFile {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Size", default)]
    size: u64,
    #[serde(rename = "Type", default)]
    kind: String,
}

/// Builds the remote search URL for image/edit diffusion models (no hardware info sent outbound).
pub fn build_studio_search_url(mirror: MirrorId, query: &str, limit: usize) -> String {
    let q = encode_path_segment(query.trim());
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!("{base}/api/models?search={q}&sort=downloads&direction=-1&limit={limit}")
        }
        MirrorId::ModelScope => format!("{base}/api/v1/dolphin/models"),
    }
}

/// Builds the ModelScope search body without restricting to LLM-only tags.
pub fn build_studio_modelscope_body(query: &str, limit: usize) -> serde_json::Value {
    json!({
        "PageSize": limit,
        "PageNumber": 1,
        "SortBy": "Default",
        "Target": "",
        "Criterion": [],
        "Name": query.trim(),
    })
}

fn is_selectable_studio_file(path: &str, size_bytes: u64) -> bool {
    if size_bytes < MIN_STUDIO_MODEL_BYTES {
        return false;
    }
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".gguf") && !lower.ends_with(".safetensors") {
        return false;
    }
    let basename = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    !STUDIO_AUX_KEYWORDS.iter().any(|k| basename.contains(k)) && !contains_lora_token(&lower)
}

/// Parses repo file listings into selectable Studio `.gguf` / `.safetensors` candidates.
pub fn parse_studio_repo_files_json(
    mirror: MirrorId,
    json_str: &str,
) -> Result<Vec<(String, u64)>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfStudioTreeEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF tree JSON: {e}")))?;
            Ok(entries
                .into_iter()
                .filter(|e| e.kind == "file" && is_selectable_studio_file(&e.path, e.size))
                .map(|e| (e.path, e.size))
                .collect())
        }
        MirrorId::ModelScope => {
            let resp: MsStudioFilesResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope files JSON: {e}"))
            })?;
            let files = resp.data.map(|d| d.files).unwrap_or_default();
            Ok(files
                .into_iter()
                .filter(|f| f.kind != "tree" && is_selectable_studio_file(&f.path, f.size))
                .map(|f| (f.path, f.size))
                .collect())
        }
    }
}

/// Maps common Chinese keywords and bare family names into high-signal diffusion search queries.
pub fn normalize_studio_search_query(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();

    // Common Traditional & Simplified Chinese intent mappings.
    if trimmed.contains("千問改圖")
        || trimmed.contains("千问改图")
        || trimmed.contains("千問修圖")
        || trimmed.contains("千问修图")
        || trimmed.contains("改圖")
        || trimmed.contains("改图")
        || trimmed.contains("修圖")
        || trimmed.contains("修图")
    {
        return "Qwen-Image-Edit GGUF".to_string();
    }
    if trimmed.contains("千問生圖")
        || trimmed.contains("千问生图")
        || trimmed.contains("千問")
        || trimmed.contains("千问")
        || trimmed.contains("海報")
        || trimmed.contains("海报")
    {
        return "Qwen-Image GGUF".to_string();
    }
    if trimmed.contains("極速") || trimmed.contains("极速") || trimmed.contains("文生圖") || trimmed.contains("文生图") {
        return "FLUX.1-schnell GGUF".to_string();
    }
    if trimmed.contains("輕量") || trimmed.contains("轻量") || trimmed.contains("核顯") || trimmed.contains("核显") {
        return "Z-Image-Turbo GGUF".to_string();
    }
    if trimmed.contains("動漫") || trimmed.contains("动漫") {
        return "animagine sdxl".to_string();
    }
    if lower == "image" || lower == "img" || lower == "t2i" {
        return "FLUX.1-schnell GGUF".to_string();
    }

    // For modular diffusion families, bias toward GGUF repos unless user already specified format.
    let mentions_format = lower.contains("gguf") || lower.contains("safetensors") || lower.contains("fp16");
    let mentions_modular_family = lower.contains("flux") || lower.contains("qwen-image") || lower.contains("qwen_image") || lower.contains("z-image") || lower.contains("z_image");
    if mentions_modular_family && !mentions_format {
        format!("{trimmed} GGUF")
    } else {
        trimmed.to_string()
    }
}

fn rating_rank(r: ExperienceRating) -> u8 {
    match r {
        ExperienceRating::Fast => 3,
        ExperienceRating::Smooth => 2,
        ExperienceRating::UsableSlow => 1,
        ExperienceRating::NotRecommended => 0,
    }
}

fn quant_rank(q: Option<&str>) -> u8 {
    match q.unwrap_or("").to_ascii_uppercase().as_str() {
        "Q4_K_M" => 6,
        "Q4_K_S" | "Q4_0" => 5,
        "Q5_K_M" | "FP8" => 4,
        "Q8_0" | "FP16" => 3,
        "Q6_K" | "BF16" => 2,
        "Q3_K_M" | "Q4_1" => 1,
        _ => 0,
    }
}

/// Scores candidate files from a single repo against local hardware, annotating shared
/// companion auto-pairing status and pinning exactly one `is_best_for_hardware` variant.
pub fn build_scored_studio_repo_results(
    hw: &HardwareSnapshot,
    managed_models_dir: &Path,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    files: Vec<(String, u64)>,
    only_fitting: bool,
) -> Vec<StudioRemoteModelResult> {
    let mut items: Vec<StudioRemoteModelResult> = files
        .into_iter()
        .map(|(filename, size_bytes)| {
            let profile = match_studio_model_profile(&format!("{repo_id}/{filename}"));
            let (auto_pair_mode, companion_count, missing_companion_bytes) =
                companion_pairing_info(managed_models_dir, &profile.family, &filename);
            let fit = estimate_studio_model_fit(hw, size_bytes + missing_companion_bytes.min(size_bytes / 2), profile.role);
            let quant_label = extract_quant_label(&filename);
            StudioRemoteModelResult {
                repo_id: repo_id.to_string(),
                filename,
                size_bytes,
                quant_label,
                downloads,
                mirror,
                family: profile.family,
                role: profile.role,
                fit,
                is_best_for_hardware: false,
                auto_pair_mode,
                missing_companion_bytes,
                companion_count,
            }
        })
        .collect();

    if only_fitting {
        items.retain(|i| {
            matches!(
                i.fit.rating,
                ExperienceRating::Fast | ExperienceRating::Smooth
            )
        });
    }

    if let Some((best_idx, _)) = items.iter().enumerate().max_by(|(_, a), (_, b)| {
        rating_rank(a.fit.rating)
            .cmp(&rating_rank(b.fit.rating))
            .then_with(|| quant_rank(a.quant_label.as_deref()).cmp(&quant_rank(b.quant_label.as_deref())))
            .then_with(|| b.size_bytes.cmp(&a.size_bytes))
    }) {
        items[best_idx].is_best_for_hardware = true;
    }

    items.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| rating_rank(b.fit.rating).cmp(&rating_rank(a.fit.rating)))
            .then_with(|| quant_rank(b.quant_label.as_deref()).cmp(&quant_rank(a.quant_label.as_deref())))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    items
}

/// Live online search for image/edit diffusion models across HuggingFace / `hf-mirror` / ModelScope.
/// Hardware specs NEVER leave the local machine.
#[allow(clippy::too_many_arguments)]
pub async fn search_remote_studio_models(
    hw: &HardwareSnapshot,
    managed_models_dir: &Path,
    query: &str,
    mirror: MirrorId,
    limit: usize,
    only_fitting: bool,
    hf_token: Option<&str>,
) -> Result<Vec<StudioRemoteModelResult>, AppError> {
    let normalized = normalize_studio_search_query(query);
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("OpenLoom/0.2")
        .pool_max_idle_per_host(6)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let token = hf_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

    let cap = limit.clamp(1, 15);
    let url = build_studio_search_url(mirror, &normalized, cap);
    let req = if mirror == MirrorId::ModelScope {
        client
            .put(&url)
            .json(&build_studio_modelscope_body(&normalized, cap))
    } else {
        let mut r = client.get(&url);
        if let Some(tok) = token {
            r = r.bearer_auth(tok);
        }
        r
    };

    let body = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Studio model search failed: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::Network(format!("Studio model search returned error: {e}")))?
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    let repos = parse_search_repos_json(mirror, &body)?;
    let token_owned = token.map(str::to_string);
    let managed_owned = managed_models_dir.to_path_buf();

    let per_repo: Vec<Vec<StudioRemoteModelResult>> = stream::iter(repos.into_iter().take(cap))
        .map(|(repo_id, downloads)| {
            let client = client.clone();
            let token_owned = token_owned.clone();
            let managed_owned = managed_owned.clone();
            async move {
                let files_url = build_repo_files_url(mirror, &repo_id);
                let mut r = client.get(&files_url);
                if let Some(ref tok) = token_owned {
                    r = r.bearer_auth(tok);
                }
                let Ok(resp) = r.send().await else {
                    return Vec::new();
                };
                if !resp.status().is_success() {
                    return Vec::new();
                }
                let Ok(files_body) = resp.text().await else {
                    return Vec::new();
                };
                let Ok(files) = parse_studio_repo_files_json(mirror, &files_body) else {
                    return Vec::new();
                };
                build_scored_studio_repo_results(
                    hw,
                    &managed_owned,
                    mirror,
                    &repo_id,
                    downloads,
                    files,
                    only_fitting,
                )
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;

    let mut out: Vec<StudioRemoteModelResult> = per_repo.into_iter().flatten().collect();
    out.sort_by(|a, b| {
        b.downloads
            .cmp(&a.downloads)
            .then_with(|| b.is_best_for_hardware.cmp(&a.is_best_for_hardware))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    Ok(out)
}

fn sanitize_repo_dir(repo_id: &str) -> String {
    repo_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Downloads a remote image/edit model file into `<managed_dir>/studio/remote/<repo>/<file>`
/// and automatically downloads any missing shared companion files (stored once under
/// `<managed_dir>/studio/shared/`) for known families so the model works out of the box.
#[allow(clippy::too_many_arguments)]
pub async fn download_remote_studio_model<F>(
    managed_models_dir: &Path,
    repo_id: &str,
    filename: &str,
    mirror: MirrorId,
    hf_token: Option<&str>,
    job_id: &str,
    cancel: &Arc<AtomicBool>,
    pause: Option<&Arc<AtomicBool>>,
    concurrency: usize,
    sink: &Arc<dyn EventSink>,
    on_progress: F,
) -> Result<StudioModelRecord, AppError>
where
    F: FnMut(StudioFileProgress) + Send + Sync + 'static,
{
    let on_progress_shared = Arc::new(std::sync::Mutex::new(on_progress));
    let basename = filename
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::InvalidArgument("Invalid remote model filename".to_string()))?;
    let target_dir = managed_models_dir
        .join("studio")
        .join("remote")
        .join(sanitize_repo_dir(repo_id));
    let shared_dir = shared_companions_dir(managed_models_dir);
    fs::create_dir_all(&target_dir)?;
    fs::create_dir_all(&shared_dir)?;

    let manifest_path = target_dir.join(REMOTE_MANIFEST_FILENAME);
    if let Ok(manifest_json) = serde_json::to_string(&RemoteDownloadManifest {
        repo_id: repo_id.to_string(),
        filename: filename.to_string(),
        mirror,
    }) {
        let _ = fs::write(&manifest_path, manifest_json);
    }

    let profile = match_studio_model_profile(&format!("{repo_id}/{basename}"));
    let companions = if profile.family.to_ascii_lowercase().contains("sdxl") {
        Vec::new()
    } else {
        shared_companions_for_family(&profile.family)
    };
    let missing_companions: Vec<StudioCatalogComponent> = companions
        .iter()
        .filter(|c| find_existing_companion(managed_models_dir, &c.local_filename).is_none())
        .cloned()
        .collect();

    let auth = if mirror == MirrorId::ModelScope {
        None
    } else {
        hf_token
    };
    let dest = target_dir.join(basename);
    let total_files = 1 + missing_companions.len() as u32;
    let total_est_bytes: u64 = missing_companions.iter().map(|c| c.size_bytes).sum();
    let mut cumulative_done = 0u64;

    if !dest.exists() {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let url = build_remote_file_url(mirror, repo_id, filename);
        let label = basename.to_string();
        let cb_shared = Arc::clone(&on_progress_shared);
        download_stream_to_file_controllable(
            &url,
            &dest,
            auth,
            job_id,
            "downloading_model",
            Some(cancel),
            pause,
            concurrency,
            sink,
            move |dl, tot, speed| {
                if let Ok(mut cb) = cb_shared.lock() {
                    cb(StudioFileProgress {
                        current_file: label.clone(),
                        completed_files: 0,
                        total_files,
                        downloaded_bytes: dl,
                        total_bytes: tot.saturating_add(total_est_bytes),
                        speed_bps: speed,
                    });
                }
            },
        )
        .await?;
    }

    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    cumulative_done = cumulative_done.saturating_add(size_bytes);
    let total_planned = size_bytes.saturating_add(total_est_bytes);

    let dest_str = dest.to_string_lossy().into_owned();
    let lower = basename.to_ascii_lowercase();
    let is_modular = lower.ends_with(".gguf")
        || lower.contains("flux")
        || lower.contains("qwen")
        || lower.contains("z-image")
        || lower.contains("z_image");

    let mut components_map: HashMap<String, String> = HashMap::new();
    components_map.insert("is_modular".to_string(), is_modular.to_string());

    let mut missing_idx = 0u32;
    for comp in &companions {
        if let Some(existing) = find_existing_companion(managed_models_dir, &comp.local_filename) {
            components_map.insert(comp.role.clone(), existing.to_string_lossy().into_owned());
            continue;
        }
        missing_idx += 1;
        let comp_dest = shared_dir.join(&comp.local_filename);
        let url = build_remote_file_url(mirror, &comp.repo_id, &comp.remote_path);
        let label = comp.local_filename.clone();
        let done_before = cumulative_done;
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(AppError::Internal("Download cancelled".to_string()));
        }
        if pause.is_some_and(|p| p.load(std::sync::atomic::Ordering::SeqCst)) {
            return Err(AppError::Internal("Download paused".to_string()));
        }
        let cb_shared = Arc::clone(&on_progress_shared);
        download_stream_to_file_controllable(
            &url,
            &comp_dest,
            auth,
            job_id,
            "downloading_companion",
            Some(cancel),
            pause,
            concurrency,
            sink,
            move |dl, _tot, speed| {
                if let Ok(mut cb) = cb_shared.lock() {
                    cb(StudioFileProgress {
                        current_file: label.clone(),
                        completed_files: missing_idx,
                        total_files,
                        downloaded_bytes: done_before.saturating_add(dl),
                        total_bytes: total_planned.max(done_before.saturating_add(dl)),
                        speed_bps: speed,
                    });
                }
            },
        )
        .await?;
        let csz = fs::metadata(&comp_dest).map(|m| m.len()).unwrap_or(comp.size_bytes);
        cumulative_done = cumulative_done.saturating_add(csz);
        components_map.insert(comp.role.clone(), comp_dest.to_string_lossy().into_owned());
    }

    discover_sibling_components(&dest, &mut components_map);

    if let Ok(mut cb) = on_progress_shared.lock() {
        cb(StudioFileProgress {
            current_file: basename.to_string(),
            completed_files: total_files,
            total_files,
            downloaded_bytes: cumulative_done,
            total_bytes: cumulative_done,
            speed_bps: 0,
        });
    }

    let record = StudioModelRecord {
        id: sha1_id(&dest_str),
        display_name: dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(basename)
            .to_string(),
        family: profile.family,
        role: profile.role,
        engine_kind: StudioEngineKind::SdCpp,
        source_type: StudioModelSource::Downloaded,
        primary_path: dest_str,
        components_json: serde_json::to_string(&components_map).unwrap_or_else(|_| "{}".to_string()),
        total_size_bytes: size_bytes.max(GIB / 10),
        quant_label: extract_quant_label(basename),
        created_at_ms: current_timestamp_ms(),
    };
    let _ = fs::remove_file(&manifest_path);
    sink.emit_json(
        "studio://job-progress",
        json!({
            "jobId": job_id,
            "phase": "done",
            "currentStep": total_files,
            "totalSteps": total_files,
            "percent": 100.0,
        }),
    );
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::{BackendKind, GpuAdapter};

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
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
                dedicated_vram_bytes: 128 * MIB,
                shared_system_memory_bytes: 16 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
        }
    }

    #[test]
    fn catalog_computes_hardware_fit_and_marks_installed() {
        let hw = sample_hw();
        let installed = vec![StudioModelRecord {
            id: "m1".to_string(),
            display_name: "SDXL Turbo".to_string(),
            family: "sdxl-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/m/sd_xl_turbo_1.0_fp16.safetensors".to_string(),
            components_json: "{}".to_string(),
            total_size_bytes: 7 * GIB,
            quant_label: Some("FP16".to_string()),
            created_at_ms: 0,
        }];
        let items = build_studio_catalog(&hw, &installed);
        assert!(items.len() >= 5);
        let turbo = items.iter().find(|i| i.id == "sdxl-turbo-fp16").unwrap();
        assert!(turbo.installed);
        assert_eq!(turbo.installed_model_id.as_deref(), Some("m1"));
    }

    #[test]
    fn scanner_discovers_diffusion_models_and_skips_auxiliary_files() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_studio_scan_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(tmp.join("diffusion_models")).unwrap();
        fs::create_dir_all(tmp.join("vae")).unwrap();

        fs::write(tmp.join("diffusion_models/flux1-schnell-Q4_K_M.gguf"), b"123").unwrap();
        fs::write(tmp.join("diffusion_models/mmproj-F16.gguf"), b"skip").unwrap();
        fs::write(tmp.join("vae/ae.safetensors"), b"vae").unwrap();

        let found = scan_local_studio_models(&tmp).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].family, "flux1-schnell");
        assert_eq!(found[0].quant_label.as_deref(), Some("Q4_K_M"));
        assert!(found[0].components_json.contains("ae.safetensors"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn studio_remote_file_parser_filters_auxiliary_and_scores_fit() {
        let json = r#"[
            {"type":"file","path":"flux1-schnell-Q4_K_S.gguf","size":6783943712},
            {"type":"file","path":"flux1-schnell-Q8_0.gguf","size":12700000000},
            {"type":"file","path":"ae.safetensors","size":335000000},
            {"type":"file","path":"t5xxl_fp8_e4m3fn.safetensors","size":4890000000},
            {"type":"file","path":"README.md","size":1200}
        ]"#;
        let files = parse_studio_repo_files_json(MirrorId::HuggingFace, json).unwrap();
        assert_eq!(files.len(), 2);

        let hw = sample_hw();
        let tmp = std::env::temp_dir().join(format!(
            "openloom_studio_cat_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let scored = build_scored_studio_repo_results(
            &hw,
            &tmp,
            MirrorId::HuggingFace,
            "city96/FLUX.1-schnell-gguf",
            99999,
            files,
            false,
        );
        assert_eq!(scored.len(), 2);
        assert!(scored[0].is_best_for_hardware);
        assert!(!scored[1].is_best_for_hardware);
        assert_eq!(scored[0].family, "flux1-schnell");
        assert_eq!(scored[0].auto_pair_mode, "auto_paired");
        assert_eq!(scored[0].companion_count, 3);
        assert!(scored[0].missing_companion_bytes > 0);
        assert_eq!(normalize_studio_search_query("千問改圖"), "Qwen-Image-Edit GGUF");
        assert_eq!(normalize_studio_search_query("flux"), "flux GGUF");
        assert_eq!(shared_companions_for_family("sdxl-turbo").len(), 0);
        assert!(build_studio_search_url(MirrorId::HuggingFace, "flux schnell", 8)
            .contains("search=flux%20schnell"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn cleanup_incomplete_catalog_removes_temp_and_unreferenced_companions() {
        let managed = std::env::temp_dir().join(format!(
            "openloom_studio_cleanup_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let target_dir = managed.join("studio").join("flux2-klein-4b-q4");
        let shared_dir = shared_companions_dir(&managed);
        fs::create_dir_all(&target_dir).unwrap();
        fs::create_dir_all(&shared_dir).unwrap();

        let primary = target_dir.join("flux-2-klein-4b-Q4_K_M.gguf");
        let (p_part, p_sc) = studio_part_paths(&primary);
        let qwen4b = shared_dir.join("Qwen3-4B-Q4_K_M.gguf"); // referenced by installed z-image
        let flux2_vae = shared_dir.join("flux2-vae.safetensors"); // unreferenced!
        let (v_part, v_sc) = studio_part_paths(&flux2_vae);

        fs::write(&p_part, b"part").unwrap();
        fs::write(&p_sc, b"{}").unwrap();
        fs::write(&qwen4b, b"shared-keep").unwrap();
        fs::write(&flux2_vae, b"shared-drop").unwrap();
        fs::write(&v_part, b"vpart").unwrap();
        fs::write(&v_sc, b"{}").unwrap();

        let installed = vec![StudioModelRecord {
            id: "z".to_string(),
            display_name: "Z-Image-Turbo".to_string(),
            family: "z-image-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: managed
                .join("studio/z-image-turbo-q4/z_image_turbo-Q4_K_M.gguf")
                .to_string_lossy()
                .into_owned(),
            components_json: serde_json::json!({ "llm": qwen4b.to_string_lossy() }).to_string(),
            total_size_bytes: 1,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 0,
        }];

        cleanup_incomplete_catalog_download(
            &managed,
            "flux2-klein-4b-q4",
            &installed,
            &HashSet::new(),
        );
        assert!(!p_part.exists());
        assert!(!p_sc.exists());
        assert!(!target_dir.exists(), "empty model dir should be removed");
        assert!(!v_part.exists());
        assert!(!v_sc.exists());
        assert!(!flux2_vae.exists(), "unreferenced shared companion must be removed");
        assert!(qwen4b.exists(), "shared companion used by installed model must stay");

        let _ = fs::remove_dir_all(&managed);
    }

    #[test]
    fn read_studio_part_bytes_parses_sidecar_chunks() {
        let tmp = std::env::temp_dir().join(format!(
            "openloom_studio_part_meta_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp).unwrap();
        let dest = tmp.join("z_image_turbo-Q4_K_M.gguf");
        let (part, sidecar) = studio_part_paths(&dest);
        let chunk = 16 * MIB;
        fs::write(&part, b"placeholder").unwrap();
        fs::write(
            &sidecar,
            serde_json::json!({
                "total_bytes": 10 * chunk,
                "chunk_size": chunk,
                "etag": null,
                "completed_chunks": [0, 1, 2, 2],
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(read_studio_part_bytes(&dest), Some(3 * chunk));
        let _ = fs::remove_dir_all(&tmp);
    }
}
