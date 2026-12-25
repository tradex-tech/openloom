use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use openloom_core::fit::{estimate_remote_fit, pick_best_quant_for_repo};
use openloom_core::quant::extract_quant_label;
use openloom_core::studio::estimate_studio_model_fit;
use openloom_core::{
    AppError, HardwareSnapshot, MirrorId, ModelRecord, RankedImageItem, RankedLlmItem,
    RankingsDatasetRaw, RankingsSnapshot, RemoteModelResult, StudioModelRecord,
};

use crate::store::resolve_managed_models_dir;

const BUNDLED_RANKINGS_JSON: &str = include_str!("../../../../data/rankings.json");
const REMOTE_RANKINGS_URL: &str =
    "https://raw.githubusercontent.com/tradex-tech/openloom/main/data/rankings.json";
const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

fn resolve_cache_path() -> PathBuf {
    let base = resolve_managed_models_dir()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("rankings_cache.json")
}

fn parse_dataset(json_str: &str) -> Result<RankingsDatasetRaw, AppError> {
    serde_json::from_str(json_str)
        .map_err(|e| AppError::Internal(format!("Invalid rankings dataset JSON: {e}")))
}

fn is_cache_fresh(path: &PathBuf) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < CACHE_TTL)
        .unwrap_or(false)
}

async fn fetch_remote_dataset() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("OpenLoom/0.2.2")
        .build()
        .ok()?;
    let resp = client.get(REMOTE_RANKINGS_URL).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    // Validate JSON parses cleanly before caching.
    parse_dataset(&body).ok()?;
    Some(body)
}

fn match_installed_llm(model_id: &str, variants: &[RemoteModelResult], installed: &[ModelRecord]) -> Option<String> {
    let needle = model_id.to_ascii_lowercase();
    for m in installed {
        let m_path = m.path.to_ascii_lowercase();
        let m_name = m.display_name.to_ascii_lowercase();
        for v in variants {
            let fname = v
                .filename
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&v.filename)
                .to_ascii_lowercase();
            if !fname.is_empty() && (m_path.ends_with(&fname) || m_name.contains(&needle)) {
                return Some(m.id.clone());
            }
        }
        if m_name == needle || m_name.replace('_', "-").contains(&needle) {
            return Some(m.id.clone());
        }
    }
    None
}

fn match_installed_image(
    catalog_id: Option<&str>,
    item_id: &str,
    installed: &[StudioModelRecord],
) -> bool {
    let key = catalog_id.unwrap_or(item_id).to_ascii_lowercase();
    let family_prefix = key
        .trim_end_matches("-q4")
        .trim_end_matches("-fp16");
    installed.iter().any(|m| {
        let fam = m.family.to_ascii_lowercase();
        let disp = m.display_name.to_ascii_lowercase();
        if fam.eq_ignore_ascii_case(family_prefix) || m.id.eq_ignore_ascii_case(&key) {
            return true;
        }
        (fam == "default" || fam == "custom") && disp.contains(family_prefix)
    })
}

/// Evaluates raw rankings locally against the machine's live hardware snapshot.
pub fn evaluate_rankings(
    raw: RankingsDatasetRaw,
    source_mode: &str,
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    installed_llm: &[ModelRecord],
    installed_studio: &[StudioModelRecord],
) -> RankingsSnapshot {
    let llm = raw
        .llm
        .into_iter()
        .map(|entry| {
            if !entry.is_open_weight || entry.variants.is_empty() {
                return RankedLlmItem {
                    id: entry.id,
                    name: entry.name,
                    provider: entry.provider,
                    params_label: entry.params_label,
                    is_open_weight: entry.is_open_weight,
                    is_moe: entry.is_moe,
                    is_new: entry.is_new,
                    overall_score: entry.overall_score,
                    coding_score: entry.coding_score,
                    reasoning_score: entry.reasoning_score,
                    source_note: entry.source_note,
                    best_variant: None,
                    variants: Vec::new(),
                    installed_model_id: None,
                };
            }

            let mut scored: Vec<RemoteModelResult> = entry
                .variants
                .into_iter()
                .map(|v| {
                    let fit = estimate_remote_fit(hw, &v.filename, v.size_bytes);
                    let quant_label = extract_quant_label(&v.filename, None);
                    RemoteModelResult {
                        repo_id: v.repo_id,
                        filename: v.filename,
                        size_bytes: v.size_bytes,
                        shard_count: v.shard_count.max(1),
                        quant_label,
                        quant_quality_tier: fit.quant_tier,
                        downloads: 0,
                        mirror,
                        fit,
                        is_best_for_hardware: false,
                    }
                })
                .collect();

            pick_best_quant_for_repo(hw, &mut scored);

            let best_variant = scored
                .iter()
                .find(|v| v.is_best_for_hardware)
                .cloned()
                .or_else(|| {
                    scored
                        .iter()
                        .max_by(|a, b| {
                            a.fit
                                .fit_score
                                .cmp(&b.fit.fit_score)
                                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                        })
                        .cloned()
                });

            let installed_model_id = match_installed_llm(&entry.id, &scored, installed_llm);

            RankedLlmItem {
                id: entry.id,
                name: entry.name,
                provider: entry.provider,
                params_label: entry.params_label,
                is_open_weight: entry.is_open_weight,
                is_moe: entry.is_moe,
                is_new: entry.is_new,
                overall_score: entry.overall_score,
                coding_score: entry.coding_score,
                reasoning_score: entry.reasoning_score,
                source_note: entry.source_note,
                best_variant,
                variants: scored,
                installed_model_id,
            }
        })
        .collect();

    let image = raw
        .image
        .into_iter()
        .map(|entry| {
            let fit = if entry.is_open_weight && entry.size_bytes > 0 {
                Some(estimate_studio_model_fit(hw, entry.size_bytes, entry.role))
            } else {
                None
            };
            let installed = entry.is_open_weight
                && match_installed_image(entry.catalog_id.as_deref(), &entry.id, installed_studio);
            RankedImageItem {
                id: entry.id,
                name: entry.name,
                provider: entry.provider,
                is_open_weight: entry.is_open_weight,
                is_new: entry.is_new,
                overall_score: entry.overall_score,
                t2i_score: entry.t2i_score,
                edit_score: entry.edit_score,
                source_note: entry.source_note,
                catalog_id: entry.catalog_id,
                repo_id: entry.repo_id,
                filename: entry.filename,
                size_bytes: entry.size_bytes,
                role: entry.role,
                fit,
                installed,
            }
        })
        .collect();

    RankingsSnapshot {
        updated_at: raw.updated_at,
        source_mode: source_mode.to_string(),
        sources: raw.sources,
        llm,
        image,
    }
}

/// Loads rankings with 24h zero-telemetry static JSON cache and bundled offline fallback.
pub async fn load_evaluated_rankings(
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    force_refresh: bool,
    installed_llm: &[ModelRecord],
    installed_studio: &[StudioModelRecord],
) -> Result<RankingsSnapshot, AppError> {
    let cache_path = resolve_cache_path();

    let (raw, mode) = if !force_refresh && is_cache_fresh(&cache_path) {
        if let Ok(cached) = fs::read_to_string(&cache_path) {
            if let Ok(parsed) = parse_dataset(&cached) {
                (parsed, "cache")
            } else {
                (parse_dataset(BUNDLED_RANKINGS_JSON)?, "bundled")
            }
        } else {
            (parse_dataset(BUNDLED_RANKINGS_JSON)?, "bundled")
        }
    } else if let Some(remote_json) = fetch_remote_dataset().await {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&cache_path, &remote_json);
        (parse_dataset(&remote_json)?, "remote")
    } else if let Ok(cached) = fs::read_to_string(&cache_path) {
        if let Ok(parsed) = parse_dataset(&cached) {
            (parsed, "cache")
        } else {
            (parse_dataset(BUNDLED_RANKINGS_JSON)?, "bundled")
        }
    } else {
        (parse_dataset(BUNDLED_RANKINGS_JSON)?, "bundled")
    };

    Ok(evaluate_rankings(
        raw,
        mode,
        hw,
        mirror,
        installed_llm,
        installed_studio,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::planner::GIB;
    use openloom_core::{
        BackendKind, ExperienceRating, GgufMetadata, GpuAdapter, ModelSourceType, QuantQualityTier,
    };

    fn hw_arc_32gb(free_gib: u64) -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: free_gib * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU (16GB)".to_string(),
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

    fn mock_installed_llm(id: &str, filename: &str) -> ModelRecord {
        ModelRecord {
            id: id.to_string(),
            display_name: "Qwen3-8B".to_string(),
            path: format!("C:/models/{filename}"),
            source_type: ModelSourceType::Downloaded,
            directory_id: None,
            architecture: Some("qwen3".to_string()),
            quant_label: Some("Q4_K_M".to_string()),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            file_size_bytes: 5_027_784_512,
            shard_count: 1,
            is_moe: false,
            block_count: Some(36),
            expert_count: None,
            max_context_len: Some(8192),
            metadata: Some(GgufMetadata {
                file_path: format!("C:/models/{filename}"),
                general_name: Some("Qwen3-8B".to_string()),
                architecture: "qwen3".to_string(),
                file_type: None,
                quant_label: "Q4_K_M".to_string(),
                quant_quality_tier: QuantQualityTier::BalancedRecommended,
                gguf_version: 3,
                tensor_count: 1,
                metadata_kv_count: 1,
                block_count: 36,
                context_length: 8192,
                embedding_length: 4096,
                head_count: Some(32),
                head_count_kv: Some(8),
                key_length: None,
                value_length: None,
                expert_count: None,
                expert_used_count: None,
                is_moe: false,
                total_file_bytes: 5_027_784_512,
                shard_count: 1,
                non_expert_bytes: 5_027_784_512,
                expert_bytes_total: 0,
                embedding_and_output_bytes: 0,
                per_layer_expert_bytes: 0,
                per_layer_total_bytes: 0,
            }),
            last_used_at: None,
            created_at: 0,
        }
    }

    #[test]
    fn bundled_rankings_parse_and_evaluate_for_intel_arc_32gb() {
        let raw = parse_dataset(BUNDLED_RANKINGS_JSON).expect("bundled rankings.json must parse");
        assert!(raw.llm.len() >= 18, "expected >= 18 LLM items, got {}", raw.llm.len());
        assert!(raw.image.len() >= 6, "expected >= 6 image items, got {}", raw.image.len());
        assert!(!raw.sources.is_empty());

        // Dynamically pick a real open-weight LLM entry to test installed matching
        let sample_open = raw
            .llm
            .iter()
            .find(|i| i.is_open_weight && !i.variants.is_empty())
            .expect("at least one open-weight LLM");
        let sample_id = sample_open.id.clone();
        let sample_filename = sample_open.variants[0]
            .filename
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&sample_open.variants[0].filename)
            .to_string();

        let hw = hw_arc_32gb(22);
        let installed = vec![mock_installed_llm("local-sample-llm", &sample_filename)];
        let snap = evaluate_rankings(raw, "bundled", &hw, MirrorId::HuggingFace, &installed, &[]);

        // Closed-source baselines: at least 3, valid Elo range, no downloadable variant
        let closed_llms: Vec<_> = snap.llm.iter().filter(|i| !i.is_open_weight).collect();
        assert!(closed_llms.len() >= 3, "expected >= 3 closed LLM baselines");
        for c in &closed_llms {
            assert!(c.best_variant.is_none());
            assert!(c.overall_score >= 1300.0, "unexpected low closed Elo for {}: {}", c.name, c.overall_score);
        }

        // Open-weight LLMs: at least 15 with valid Elo and best_variant resolved
        let open_llms: Vec<_> = snap.llm.iter().filter(|i| i.is_open_weight).collect();
        assert!(open_llms.len() >= 15, "expected >= 15 open-weight LLMs");
        for o in &open_llms {
            assert!(o.overall_score >= 1000.0, "unexpected low open Elo for {}: {}", o.name, o.overall_score);
            assert!(o.best_variant.is_some(), "missing best_variant for {}", o.name);
        }

        // At least one open-weight model rates Fast on 32 GB / 22 GiB free RAM
        assert!(
            open_llms.iter().any(|o| {
                o.best_variant
                    .as_ref()
                    .map(|v| v.fit.rating == ExperienceRating::Fast)
                    .unwrap_or(false)
            }),
            "expected at least one Fast LLM on 32 GB / 22 GiB free RAM"
        );

        // Local installed match works dynamically
        let matched = snap.llm.iter().find(|i| i.id == sample_id).unwrap();
        assert_eq!(matched.installed_model_id.as_deref(), Some("local-sample-llm"));

        // Image models: >= 3 closed baselines and >= 3 open-weight with hardware fit
        let closed_images: Vec<_> = snap.image.iter().filter(|i| !i.is_open_weight).collect();
        let open_images: Vec<_> = snap.image.iter().filter(|i| i.is_open_weight).collect();
        assert!(closed_images.len() >= 3, "expected >= 3 closed image baselines");
        assert!(open_images.len() >= 10, "expected >= 10 open-weight image models, got {}", open_images.len());
        for img in &open_images {
            assert!(img.fit.is_some(), "missing hardware fit for {}", img.name);
        }
    }
}
