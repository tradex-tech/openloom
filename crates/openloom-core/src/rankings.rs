use serde::{Deserialize, Serialize};

use crate::studio::{StudioHardwareFit, StudioModelRole};
use crate::types::RemoteModelResult;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RankingSource {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedQuantVariant {
    pub repo_id: String,
    pub filename: String,
    pub size_bytes: u64,
    #[serde(default = "default_shard_count")]
    pub shard_count: u32,
}

fn default_shard_count() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedLlmRaw {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub params_label: String,
    pub is_open_weight: bool,
    pub is_moe: bool,
    #[serde(default)]
    pub is_new: bool,
    pub overall_score: f32,
    #[serde(default)]
    pub coding_score: Option<f32>,
    #[serde(default)]
    pub reasoning_score: Option<f32>,
    pub source_note: String,
    #[serde(default)]
    pub variants: Vec<RankedQuantVariant>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankedImageRaw {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub is_open_weight: bool,
    #[serde(default)]
    pub is_new: bool,
    pub overall_score: f32,
    #[serde(default)]
    pub t2i_score: Option<f32>,
    #[serde(default)]
    pub edit_score: Option<f32>,
    pub source_note: String,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub repo_id: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub size_bytes: u64,
    pub role: StudioModelRole,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RankingsDatasetRaw {
    pub version: u32,
    pub updated_at: String,
    pub sources: Vec<RankingSource>,
    pub llm: Vec<RankedLlmRaw>,
    pub image: Vec<RankedImageRaw>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RankedLlmItem {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub params_label: String,
    pub is_open_weight: bool,
    pub is_moe: bool,
    pub is_new: bool,
    pub overall_score: f32,
    pub coding_score: Option<f32>,
    pub reasoning_score: Option<f32>,
    pub source_note: String,
    pub best_variant: Option<RemoteModelResult>,
    pub variants: Vec<RemoteModelResult>,
    pub installed_model_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RankedImageItem {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub is_open_weight: bool,
    pub is_new: bool,
    pub overall_score: f32,
    pub t2i_score: Option<f32>,
    pub edit_score: Option<f32>,
    pub source_note: String,
    pub catalog_id: Option<String>,
    pub repo_id: Option<String>,
    pub filename: Option<String>,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub size_bytes: u64,
    pub role: StudioModelRole,
    pub fit: Option<StudioHardwareFit>,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct RankingsSnapshot {
    pub updated_at: String,
    pub source_mode: String,
    pub sources: Vec<RankingSource>,
    pub llm: Vec<RankedLlmItem>,
    pub image: Vec<RankedImageItem>,
}
