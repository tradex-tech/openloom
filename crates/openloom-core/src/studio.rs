use serde::{Deserialize, Serialize};

use crate::fit::compute_hardware_budget;
use crate::planner::GIB;
use crate::types::{BackendKind, DownloadStatus, ExperienceRating, HardwareSnapshot, MirrorId};

const DIFFUSION_OVERHEAD_BYTES: u64 = 2 * GIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioMediaType {
    Image,
    Video,
}

impl StudioMediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioMediaType::Image => "image",
            StudioMediaType::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "video" => StudioMediaType::Video,
            _ => StudioMediaType::Image,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioModelRole {
    T2i,
    Edit,
    Inpaint,
    BgRemove,
    Erase,
    Upscale,
    Video,
}

impl StudioModelRole {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioModelRole::T2i => "t2i",
            StudioModelRole::Edit => "edit",
            StudioModelRole::Inpaint => "inpaint",
            StudioModelRole::BgRemove => "bg_remove",
            StudioModelRole::Erase => "erase",
            StudioModelRole::Upscale => "upscale",
            StudioModelRole::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "edit" => StudioModelRole::Edit,
            "inpaint" => StudioModelRole::Inpaint,
            "bg_remove" => StudioModelRole::BgRemove,
            "erase" => StudioModelRole::Erase,
            "upscale" => StudioModelRole::Upscale,
            "video" => StudioModelRole::Video,
            _ => StudioModelRole::T2i,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
pub enum StudioEngineKind {
    #[serde(rename = "sd.cpp")]
    SdCpp,
    #[serde(rename = "onnx")]
    Onnx,
    #[serde(rename = "realesrgan")]
    RealEsrgan,
}

impl StudioEngineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioEngineKind::SdCpp => "sd.cpp",
            StudioEngineKind::Onnx => "onnx",
            StudioEngineKind::RealEsrgan => "realesrgan",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "onnx" => StudioEngineKind::Onnx,
            "realesrgan" => StudioEngineKind::RealEsrgan,
            _ => StudioEngineKind::SdCpp,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioModelSource {
    Downloaded,
    Custom,
    Imported,
}

impl StudioModelSource {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioModelSource::Downloaded => "downloaded",
            StudioModelSource::Custom => "custom",
            StudioModelSource::Imported => "imported",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "downloaded" => StudioModelSource::Downloaded,
            "imported" => StudioModelSource::Imported,
            _ => StudioModelSource::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioOperation {
    Import,
    T2i,
    I2i,
    Edit,
    Inpaint,
    Erase,
    Outpaint,
    BgRemove,
    Upscale,
    QuickEdit,
    Video,
}

impl StudioOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            StudioOperation::Import => "import",
            StudioOperation::T2i => "t2i",
            StudioOperation::I2i => "i2i",
            StudioOperation::Edit => "edit",
            StudioOperation::Inpaint => "inpaint",
            StudioOperation::Erase => "erase",
            StudioOperation::Outpaint => "outpaint",
            StudioOperation::BgRemove => "bg_remove",
            StudioOperation::Upscale => "upscale",
            StudioOperation::QuickEdit => "quick_edit",
            StudioOperation::Video => "video",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "import" => StudioOperation::Import,
            "t2i" => StudioOperation::T2i,
            "i2i" => StudioOperation::I2i,
            "edit" => StudioOperation::Edit,
            "inpaint" => StudioOperation::Inpaint,
            "erase" => StudioOperation::Erase,
            "outpaint" => StudioOperation::Outpaint,
            "bg_remove" => StudioOperation::BgRemove,
            "upscale" => StudioOperation::Upscale,
            "quick_edit" => StudioOperation::QuickEdit,
            "video" => StudioOperation::Video,
            _ => StudioOperation::Import,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioQualityPreset {
    Fast,
    Balanced,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCollection {
    pub id: String,
    pub name: String,
    pub folder_name: String,
    pub sort_order: i64,
    pub asset_count: u64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioModelRecord {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub source_type: StudioModelSource,
    pub primary_path: String,
    pub components_json: String,
    pub total_size_bytes: u64,
    pub quant_label: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioAsset {
    pub id: String,
    pub collection_id: Option<String>,
    pub media_type: StudioMediaType,
    pub root_asset_id: String,
    pub parent_asset_id: Option<String>,
    pub version_index: i64,
    pub operation: StudioOperation,
    pub file_path: String,
    pub thumb_path: Option<String>,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: Option<i64>,
    pub file_size_bytes: u64,
    pub model_id: Option<String>,
    pub prompt: Option<String>,
    pub enhanced_prompt: Option<String>,
    pub negative_prompt: Option<String>,
    pub params_json: String,
    pub elapsed_ms: Option<i64>,
    pub is_favorite: bool,
    pub tags: Vec<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct OutpaintSpec {
    pub target_width: u32,
    pub target_height: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub overlap_px: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioGenerateRequest {
    pub model_id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub reference_asset_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub sampler: Option<String>,
    pub seed: Option<i64>,
    pub batch_count: Option<u32>,
    pub denoise_strength: Option<f32>,
    pub collection_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioEditRequest {
    pub asset_id: String,
    pub model_id: String,
    pub prompt: String,
    pub negative_prompt: Option<String>,
    pub reference_asset_id: Option<String>,
    pub mask_base64: Option<String>,
    pub outpaint: Option<OutpaintSpec>,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f32>,
    pub denoise_strength: Option<f32>,
    pub seed: Option<i64>,
    pub feather_px: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct QuickEditOps {
    pub crop_x: Option<u32>,
    pub crop_y: Option<u32>,
    pub crop_width: Option<u32>,
    pub crop_height: Option<u32>,
    pub resize_width: Option<u32>,
    pub resize_height: Option<u32>,
    pub bg_fill_hex: Option<String>,
    pub output_format: Option<String>,
    pub quality: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioModelProfile {
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub default_steps: u32,
    pub default_cfg: f32,
    pub default_width: u32,
    pub default_height: u32,
    pub supports_negative_prompt: bool,
    pub default_sampler: String,
    pub recommended_vram_gb: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioHardwareFit {
    pub rating: ExperienceRating,
    pub estimated_seconds: Option<u32>,
    pub warning_code: Option<String>,
    pub recommended_quant: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum StudioPromptMode {
    T2i,
    Edit,
    Outpaint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCatalogComponent {
    pub role: String, // "diffusion" | "checkpoint" | "vae" | "clip_l" | "t5xxl" | "llm" | "llm_vision"
    pub repo_id: String,
    pub remote_path: String,
    pub local_filename: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioCatalogItem {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub role: StudioModelRole,
    pub engine_kind: StudioEngineKind,
    pub description_key: String,
    pub quant_label: Option<String>,
    pub total_size_bytes: u64,
    pub components: Vec<StudioCatalogComponent>,
    pub profile: StudioModelProfile,
    pub fit: StudioHardwareFit,
    pub installed: bool,
    pub installed_model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioRemoteModelResult {
    pub repo_id: String,
    pub filename: String,
    pub size_bytes: u64,
    pub quant_label: Option<String>,
    pub downloads: u64,
    pub mirror: MirrorId,
    pub family: String,
    pub role: StudioModelRole,
    pub fit: StudioHardwareFit,
    pub is_best_for_hardware: bool,
    pub auto_pair_mode: String, // "self_contained" | "auto_paired" | "manual_required"
    pub missing_companion_bytes: u64,
    pub companion_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioDownloadTask {
    pub job_id: String,
    pub display_name: String,
    pub repo_id: String,
    pub status: DownloadStatus,
    pub phase: String,
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct StudioEngineStatus {
    pub kind: String,
    pub installed: bool,
    pub version: Option<String>,
    pub backend: Option<BackendKind>,
    pub binary_path: Option<String>,
}

/// Returns golden default parameters for a Studio model family or filename.
pub fn match_studio_model_profile(family_or_name: &str) -> StudioModelProfile {
    let key = family_or_name.to_ascii_lowercase();

    if key.contains("qwen-image-2.1") || key.contains("qwen_image_2.1") {
        return StudioModelProfile {
            family: "qwen-image-2.1".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 6.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
        };
    }

    if key.contains("qwen-image-edit-2511") || key.contains("qwen_image_edit_2511") {
        return StudioModelProfile {
            family: "qwen-image-edit-2511".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 2.5,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
        };
    }

    if key.contains("qwen-image-edit") || key.contains("qwen_image_edit") {
        return StudioModelProfile {
            family: "qwen-image-edit".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
        };
    }

    if key.contains("qwen-image-2512") || key.contains("qwen_image_2512") {
        return StudioModelProfile {
            family: "qwen-image-2512".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
        };
    }

    if key.contains("qwen-image") || key.contains("qwen_image") {
        return StudioModelProfile {
            family: "qwen-image".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 4.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 12,
        };
    }

    if key.contains("flux2-klein-4b")
        || key.contains("flux-2-klein-4b")
        || key.contains("flux2_klein_4b")
    {
        return StudioModelProfile {
            family: "flux2-klein-4b".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 6,
        };
    }

    if key.contains("flux2-klein-9b")
        || key.contains("flux-2-klein-9b")
        || key.contains("flux2_klein_9b")
    {
        return StudioModelProfile {
            family: "flux2-klein-9b".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
        };
    }

    if key.contains("flux2-dev") || key.contains("flux-2-dev") || key.contains("flux2_dev") {
        return StudioModelProfile {
            family: "flux2-dev".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 24,
        };
    }

    if key.contains("kontext") {
        return StudioModelProfile {
            family: "flux1-kontext-dev".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
        };
    }

    if key.contains("flux") && key.contains("schnell") {
        return StudioModelProfile {
            family: "flux1-schnell".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
        };
    }

    if key.contains("flux1-dev")
        || key.contains("flux1_dev")
        || key.contains("flux-1-dev")
        || key.contains("flux.1-dev")
    {
        return StudioModelProfile {
            family: "flux1-dev".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 20,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 10,
        };
    }

    if key.contains("z-image-turbo") || key.contains("z_image_turbo") {
        return StudioModelProfile {
            family: "z-image-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 8,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler".to_string(),
            recommended_vram_gb: 8,
        };
    }

    if key.contains("sdxl") && key.contains("turbo") {
        return StudioModelProfile {
            family: "sdxl-turbo".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 4,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "euler_a".to_string(),
            recommended_vram_gb: 6,
        };
    }

    if key.contains("sdxl") {
        return StudioModelProfile {
            family: "sdxl".to_string(),
            role: StudioModelRole::T2i,
            engine_kind: StudioEngineKind::SdCpp,
            default_steps: 25,
            default_cfg: 6.5,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: true,
            default_sampler: "euler_a".to_string(),
            recommended_vram_gb: 8,
        };
    }

    if key.contains("rmbg") || key.contains("birefnet") {
        return StudioModelProfile {
            family: if key.contains("birefnet") {
                "birefnet"
            } else {
                "rmbg-1.4"
            }
            .to_string(),
            role: StudioModelRole::BgRemove,
            engine_kind: StudioEngineKind::Onnx,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
        };
    }

    if key.contains("lama") {
        return StudioModelProfile {
            family: "lama".to_string(),
            role: StudioModelRole::Erase,
            engine_kind: StudioEngineKind::Onnx,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 512,
            default_height: 512,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
        };
    }

    if key.contains("realesrgan") || key.contains("esrgan") {
        return StudioModelProfile {
            family: "realesrgan".to_string(),
            role: StudioModelRole::Upscale,
            engine_kind: StudioEngineKind::RealEsrgan,
            default_steps: 1,
            default_cfg: 1.0,
            default_width: 1024,
            default_height: 1024,
            supports_negative_prompt: false,
            default_sampler: "none".to_string(),
            recommended_vram_gb: 2,
        };
    }

    StudioModelProfile {
        family: "default".to_string(),
        role: StudioModelRole::T2i,
        engine_kind: StudioEngineKind::SdCpp,
        default_steps: 20,
        default_cfg: 4.0,
        default_width: 1024,
        default_height: 1024,
        supports_negative_prompt: true,
        default_sampler: "euler".to_string(),
        recommended_vram_gb: 8,
    }
}

/// Estimates hardware compatibility and honest generation time for a Studio model.
pub fn estimate_studio_model_fit(
    hw: &HardwareSnapshot,
    model_size_bytes: u64,
    role: StudioModelRole,
) -> StudioHardwareFit {
    let budget = compute_hardware_budget(hw);
    let primary_gpu = hw.selected_gpu_index.and_then(|idx| hw.gpus.get(idx));
    let is_dgpu = primary_gpu.is_some_and(|g| !g.is_integrated && !g.is_software_adapter);
    let dgpu_vram = if is_dgpu {
        primary_gpu.map_or(0, |g| g.dedicated_vram_bytes)
    } else {
        0
    };

    // Lightweight ONNX & Real-ESRGAN utilities run quickly on almost all modern PCs.
    if matches!(
        role,
        StudioModelRole::BgRemove | StudioModelRole::Erase | StudioModelRole::Upscale
    ) {
        if hw.free_ram_bytes >= 4 * GIB {
            let est = match role {
                StudioModelRole::Erase => 1,
                StudioModelRole::BgRemove => 2,
                StudioModelRole::Upscale => 4,
                _ => 2,
            };
            return StudioHardwareFit {
                rating: ExperienceRating::Fast,
                estimated_seconds: Some(est),
                warning_code: None,
                recommended_quant: None,
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::UsableSlow,
            estimated_seconds: Some(8),
            warning_code: Some("WARN_LOW_MEMORY".to_string()),
            recommended_quant: None,
        };
    }

    // Video generation uses the 3-tier honest rule (warn, never hard-lock).
    if role == StudioModelRole::Video {
        if budget.recommended_backend == BackendKind::Cpu || hw.total_ram_bytes < 16 * GIB {
            return StudioHardwareFit {
                rating: ExperienceRating::NotRecommended,
                estimated_seconds: Some(600),
                warning_code: Some("WARN_VIDEO_LOW_HARDWARE".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        if is_dgpu && dgpu_vram >= 16 * GIB {
            return StudioHardwareFit {
                rating: ExperienceRating::Smooth,
                estimated_seconds: Some(45),
                warning_code: None,
                recommended_quant: None,
            };
        }
        if (budget.is_unified_memory && hw.total_ram_bytes >= 28 * GIB)
            || (is_dgpu && dgpu_vram >= 8 * GIB)
        {
            return StudioHardwareFit {
                rating: ExperienceRating::UsableSlow,
                estimated_seconds: Some(240),
                warning_code: Some("WARN_VIDEO_USE_QUANTIZED_1B_2B".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::NotRecommended,
            estimated_seconds: Some(600),
            warning_code: Some("WARN_VIDEO_LOW_HARDWARE".to_string()),
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    // Image diffusion (t2i / edit / inpaint).
    let needed = model_size_bytes.saturating_add(DIFFUSION_OVERHEAD_BYTES);
    let total_budget = if budget.is_unified_memory {
        budget.safe_ram_bytes
    } else {
        budget.safe_gpu_bytes.saturating_add(budget.safe_ram_bytes)
    };

    if budget.recommended_backend == BackendKind::Cpu {
        if needed <= budget.safe_ram_bytes {
            return StudioHardwareFit {
                rating: ExperienceRating::UsableSlow,
                estimated_seconds: Some(120),
                warning_code: Some("WARN_CPU_ONLY_SLOW".to_string()),
                recommended_quant: Some("Q4_K_M".to_string()),
            };
        }
        return StudioHardwareFit {
            rating: ExperienceRating::NotRecommended,
            estimated_seconds: None,
            warning_code: Some("WARN_LOW_MEMORY".to_string()),
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    if needed <= budget.safe_gpu_bytes {
        let est = if is_dgpu {
            ((model_size_bytes / GIB).max(2) as u32) * 2
        } else {
            // Unified memory iGPU (e.g., Intel Arc 32GB).
            ((model_size_bytes / GIB).max(2) as u32) * 5
        };
        return StudioHardwareFit {
            rating: ExperienceRating::Fast,
            estimated_seconds: Some(est.max(4)),
            warning_code: None,
            recommended_quant: None,
        };
    }

    if needed <= total_budget {
        let est = if budget.is_unified_memory {
            ((model_size_bytes / GIB).max(2) as u32) * 8
        } else {
            ((model_size_bytes / GIB).max(2) as u32) * 10
        };
        let warning_code = if primary_gpu.is_some_and(|g| {
            g.vendor_id == 0x8086
                && g.is_integrated
                && g.shared_system_memory_bytes as f64 <= hw.total_ram_bytes as f64 * 0.55
        }) {
            Some("HINT_INTEL_SHARED_MEM_OVERRIDE".to_string())
        } else {
            None
        };
        return StudioHardwareFit {
            rating: ExperienceRating::Smooth,
            estimated_seconds: Some(est),
            warning_code,
            recommended_quant: Some("Q4_K_M".to_string()),
        };
    }

    StudioHardwareFit {
        rating: ExperienceRating::NotRecommended,
        estimated_seconds: None,
        warning_code: Some("WARN_LOW_MEMORY".to_string()),
        recommended_quant: Some("Q4_K_M".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::GpuAdapter;

    fn intel_arc_32gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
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

    fn rtx_4090() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "AMD Ryzen 9".to_string(),
            physical_cores: 16,
            p_core_count: 16,
            logical_cores: 32,
            total_ram_bytes: 64 * GIB,
            free_ram_bytes: 48 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4090".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x2684,
                dedicated_vram_bytes: 24 * GIB,
                shared_system_memory_bytes: 32 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
        }
    }

    fn rtx_4060_laptop() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel Core i7".to_string(),
            physical_cores: 14,
            p_core_count: 6,
            logical_cores: 20,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 10 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "NVIDIA GeForce RTX 4060 Laptop".to_string(),
                vendor_id: 0x10DE,
                device_id: 0x28A0,
                dedicated_vram_bytes: 8 * GIB,
                shared_system_memory_bytes: 8 * GIB,
                is_integrated: false,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Cuda, BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Cuda,
            captured_at_ms: 0,
        }
    }

    fn cpu_only_16gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Generic CPU".to_string(),
            physical_cores: 8,
            p_core_count: 8,
            logical_cores: 16,
            total_ram_bytes: 16 * GIB,
            free_ram_bytes: 10 * GIB,
            gpus: vec![],
            selected_gpu_index: None,
            available_backends: vec![BackendKind::Cpu],
            recommended_backend: BackendKind::Cpu,
            captured_at_ms: 0,
        }
    }

    #[test]
    fn profile_matching_covers_all_studio_families() {
        let flux = match_studio_model_profile("flux1-schnell-Q4_K_M.gguf");
        assert_eq!(flux.family, "flux1-schnell");
        assert_eq!(flux.default_steps, 4);
        assert!((flux.default_cfg - 1.0).abs() < 0.01);
        assert!(!flux.supports_negative_prompt);

        let qwen_t2i = match_studio_model_profile("Qwen-Image-Q4_K_M.gguf");
        assert_eq!(qwen_t2i.family, "qwen-image");
        assert_eq!(qwen_t2i.role, StudioModelRole::T2i);
        assert_eq!(qwen_t2i.default_steps, 20);
        assert!(!qwen_t2i.supports_negative_prompt);

        let qwen_edit = match_studio_model_profile("Qwen-Image-Edit-2509-Q4_K_M.gguf");
        assert_eq!(qwen_edit.family, "qwen-image-edit");
        assert_eq!(qwen_edit.role, StudioModelRole::Edit);
        assert_eq!(qwen_edit.default_steps, 20);
        assert!((qwen_edit.default_cfg - 4.0).abs() < 0.01);
        assert!(!qwen_edit.supports_negative_prompt);

        let qwen21 = match_studio_model_profile("qwen_image_2.1-Q4_K.gguf");
        assert_eq!(qwen21.family, "qwen-image-2.1");
        assert_eq!(qwen21.role, StudioModelRole::T2i);
        assert!((qwen21.default_cfg - 6.0).abs() < 0.01);

        let qwen_edit_2511 = match_studio_model_profile("qwen-image-edit-2511-Q4_K_M.gguf");
        assert_eq!(qwen_edit_2511.family, "qwen-image-edit-2511");
        assert_eq!(qwen_edit_2511.role, StudioModelRole::Edit);
        assert!((qwen_edit_2511.default_cfg - 2.5).abs() < 0.01);

        let qwen_2512 = match_studio_model_profile("qwen-image-2512-Q4_K_M.gguf");
        assert_eq!(qwen_2512.family, "qwen-image-2512");
        assert_eq!(qwen_2512.role, StudioModelRole::T2i);

        let f2_4b = match_studio_model_profile("flux-2-klein-4b-Q4_K_M.gguf");
        assert_eq!(f2_4b.family, "flux2-klein-4b");
        assert_eq!(f2_4b.default_steps, 4);
        assert_eq!(f2_4b.recommended_vram_gb, 6);

        let f2_9b = match_studio_model_profile("flux-2-klein-9b-Q4_K_M.gguf");
        assert_eq!(f2_9b.family, "flux2-klein-9b");
        assert_eq!(f2_9b.default_steps, 4);

        let f2_dev = match_studio_model_profile("flux2-dev-Q4_K_S.gguf");
        assert_eq!(f2_dev.family, "flux2-dev");
        assert_eq!(f2_dev.default_steps, 20);
        assert_eq!(f2_dev.recommended_vram_gb, 24);

        let kontext = match_studio_model_profile("flux1-kontext-dev-Q4_K_S.gguf");
        assert_eq!(kontext.family, "flux1-kontext-dev");
        assert_eq!(kontext.role, StudioModelRole::Edit);

        let f1_dev = match_studio_model_profile("flux1-dev-Q4_K_S.gguf");
        assert_eq!(f1_dev.family, "flux1-dev");
        assert_eq!(f1_dev.role, StudioModelRole::T2i);
        assert_eq!(f1_dev.default_steps, 20);

        let z_turbo = match_studio_model_profile("Z-Image-Turbo-Q4_K_M.gguf");
        assert_eq!(z_turbo.family, "z-image-turbo");
        assert_eq!(z_turbo.default_steps, 8);

        let sdxl_turbo = match_studio_model_profile("sdxl-turbo.safetensors");
        assert_eq!(sdxl_turbo.family, "sdxl-turbo");
        assert_eq!(sdxl_turbo.default_steps, 4);
        assert!(!sdxl_turbo.supports_negative_prompt);

        let sdxl = match_studio_model_profile("sdxl-base-1.0.safetensors");
        assert_eq!(sdxl.family, "sdxl");
        assert_eq!(sdxl.default_steps, 25);
        assert!(sdxl.supports_negative_prompt);

        let rmbg = match_studio_model_profile("rmbg-1.4.onnx");
        assert_eq!(rmbg.role, StudioModelRole::BgRemove);
        assert_eq!(rmbg.engine_kind, StudioEngineKind::Onnx);

        let lama = match_studio_model_profile("lama_fp32.onnx");
        assert_eq!(lama.role, StudioModelRole::Erase);
        assert_eq!(lama.engine_kind, StudioEngineKind::Onnx);

        let esr = match_studio_model_profile("realesrgan-x4plus");
        assert_eq!(esr.role, StudioModelRole::Upscale);
        assert_eq!(esr.engine_kind, StudioEngineKind::RealEsrgan);
    }

    #[test]
    fn studio_fit_rates_lightweight_image_and_video_models() {
        let arc = intel_arc_32gb();
        let d4090 = rtx_4090();
        let d4060 = rtx_4060_laptop();
        let cpu = cpu_only_16gb();

        // Lightweight tools run fast on all profiles with >= 4 GiB free RAM.
        assert_eq!(
            estimate_studio_model_fit(&cpu, 200 * 1024 * 1024, StudioModelRole::BgRemove).rating,
            ExperienceRating::Fast
        );
        assert_eq!(
            estimate_studio_model_fit(&arc, 200 * 1024 * 1024, StudioModelRole::Erase).rating,
            ExperienceRating::Fast
        );

        // Image diffusion: 7 GiB fits in Intel Arc safe_gpu (~14.5 GiB).
        let img_fit_arc = estimate_studio_model_fit(&arc, 7 * GIB, StudioModelRole::T2i);
        assert_eq!(img_fit_arc.rating, ExperienceRating::Fast);

        // Huge 24 GiB image model does not fit in Intel Arc 22 GiB free RAM.
        let huge_arc = estimate_studio_model_fit(&arc, 24 * GIB, StudioModelRole::T2i);
        assert_eq!(huge_arc.rating, ExperienceRating::NotRecommended);

        // 3-tier honest video compatibility.
        let vid_4090 = estimate_studio_model_fit(&d4090, 8 * GIB, StudioModelRole::Video);
        assert_eq!(vid_4090.rating, ExperienceRating::Smooth);
        assert!(vid_4090.warning_code.is_none());

        let vid_arc = estimate_studio_model_fit(&arc, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_arc.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            vid_arc.warning_code.as_deref(),
            Some("WARN_VIDEO_USE_QUANTIZED_1B_2B")
        );

        let vid_4060 = estimate_studio_model_fit(&d4060, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_4060.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            vid_4060.warning_code.as_deref(),
            Some("WARN_VIDEO_USE_QUANTIZED_1B_2B")
        );

        let vid_cpu = estimate_studio_model_fit(&cpu, 4 * GIB, StudioModelRole::Video);
        assert_eq!(vid_cpu.rating, ExperienceRating::NotRecommended);
        assert_eq!(
            vid_cpu.warning_code.as_deref(),
            Some("WARN_VIDEO_LOW_HARDWARE")
        );
    }
}
