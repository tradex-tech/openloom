use std::collections::BTreeMap;

use futures_util::stream::{self, StreamExt};
use openloom_core::fit::{estimate_remote_fit, pick_best_quant_for_repo};
use openloom_core::quant::extract_quant_label;
use openloom_core::{
    AppError, ExperienceRating, HardwareSnapshot, MirrorId, QuantQualityTier, RemoteModelResult,
};
use serde::Deserialize;

use crate::hub::{encode_path_segment, mirror_base_url, parse_shard_info};

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub query: String,
    pub mirror: MirrorId,
    pub limit: usize,
    pub only_fitting: bool,
    pub hide_degraded: bool,
    pub hf_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RawRepoFile {
    pub filename: String,
    pub size_bytes: u64,
}

/// Builds the search API URL for the selected mirror.
/// NEVER includes any hardware specs in outbound requests.
pub fn build_search_url(mirror: MirrorId, query: &str, limit: usize) -> String {
    let q = encode_path_segment(query.trim());
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!("{base}/api/models?search={q}&filter=gguf&sort=downloads&direction=-1&limit={limit}")
        }
        MirrorId::ModelScope => format!("{base}/api/v1/dolphin/models"),
    }
}

/// Builds the JSON request body for ModelScope's Dolphin search endpoint (`PUT /api/v1/dolphin/models`).
/// NEVER includes any hardware specs.
pub fn build_modelscope_search_body(query: &str, limit: usize) -> serde_json::Value {
    serde_json::json!({
        "PageSize": limit,
        "PageNumber": 1,
        "SortBy": "Default",
        "Target": "",
        "Criterion": [{
            "category": "libraries",
            "predicate": "contains",
            "values": ["gguf"],
        }],
        "Name": query.trim(),
    })
}

/// Builds the per-repo file listing API URL for the selected mirror.
pub fn build_repo_files_url(mirror: MirrorId, repo_id: &str) -> String {
    let base = mirror_base_url(mirror);
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!("{base}/api/models/{repo_id}/tree/main?recursive=true")
        }
        MirrorId::ModelScope => {
            format!("{base}/api/v1/models/{repo_id}/repo/files?Revision=master&Recursive=True")
        }
    }
}

fn contains_token_any(text: &str, tokens: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    for &token in tokens {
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

fn contains_versioned_token_any(text: &str, tokens: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for &token in tokens {
        for (idx, _) in lower.match_indices(token) {
            let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
            if !before_ok {
                continue;
            }
            let mut end = idx + token.len();
            if end < bytes.len() && bytes[end] == b'v' {
                let mut v_end = end + 1;
                let mut saw_digit = false;
                while v_end < bytes.len() && bytes[v_end].is_ascii_digit() {
                    saw_digit = true;
                    v_end += 1;
                }
                if saw_digit {
                    end = v_end;
                }
            } else {
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
            }
            let after_ok = end >= bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if after_ok {
                return true;
            }
        }
    }
    false
}

/// Returns true if a GGUF path is a non-standalone auxiliary file (LoRA adapter,
/// speculative-decoding drafter like `dflash` / `dflash2` / `draft` / `eagle` / `medusa`,
/// `mtp` head, `engram` table, weight `patch`, or `DenseOnly` stub).
pub fn contains_auxiliary_token(path: &str) -> bool {
    contains_token_any(
        path,
        &[
            "lora",
            "loras",
            "adapter",
            "engram",
            "patch",
            "patches",
            "denseonly",
            "dense_only",
            "dense-only",
        ],
    ) || contains_versioned_token_any(path, &["dflash", "mtp", "draft", "eagle", "medusa"])
}

fn is_auxiliary_drafter_repo(repo_id: &str) -> bool {
    contains_versioned_token_any(repo_id, &["dflash", "mtp", "eagle", "medusa"])
}

fn is_selectable_gguf(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return false;
    }
    if contains_auxiliary_token(&lower) {
        return false;
    }
    let basename = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    !(basename.contains("mmproj")
        || basename.contains("imatrix")
        || basename.contains("projector")
        || basename.contains("clip-model")
        || basename.contains("clip_model")
        || basename.starts_with("vocab-")
        || basename.starts_with("vocab_"))
}

/// Returns true if a repo ID or filename clearly belongs to an image/video diffusion
/// model rather than a text LLM, keeping `LLM -> Discover` focused.
pub fn is_likely_diffusion_model(repo_id: &str, filename: &str) -> bool {
    let combined = format!("{repo_id}/{filename}").to_ascii_lowercase();
    const DIFFUSION_MARKERS: &[&str] = &[
        "flux1-",
        "flux.1",
        "flux-",
        "qwen-image",
        "qwen_image",
        "z-image",
        "z_image",
        "sdxl",
        "sd_xl",
        "stable-diffusion",
        "sd3.5",
        "wan2.",
        "wan-2",
        "ltx-video",
        "hunyuanvideo",
        "kontext",
        "chroma-",
        "hidream",
    ];
    DIFFUSION_MARKERS.iter().any(|m| combined.contains(m))
}

#[derive(Debug, Deserialize)]
struct HfModelEntry {
    id: String,
    #[serde(default)]
    downloads: u64,
}

#[derive(Debug, Deserialize)]
struct HfTreeEntry {
    #[serde(rename = "type", default)]
    kind: String,
    path: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct ModelScopeSearchResp {
    #[serde(rename = "Data")]
    data: Option<ModelScopeData>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeData {
    #[serde(rename = "Model")]
    model: Option<ModelScopeModelContainer>,
    #[serde(rename = "Models", default)]
    models: Vec<ModelScopeModel>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeModelContainer {
    #[serde(rename = "Models", default)]
    models: Vec<ModelScopeModel>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeModel {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Downloads", default)]
    downloads: u64,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFilesResp {
    #[serde(rename = "Data")]
    data: Option<ModelScopeFilesData>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFilesData {
    #[serde(rename = "Files", default)]
    files: Vec<ModelScopeFile>,
}

#[derive(Debug, Deserialize)]
struct ModelScopeFile {
    #[serde(rename = "Path", default)]
    path: String,
    #[serde(rename = "Size", default)]
    size: u64,
    #[serde(rename = "Type", default)]
    kind: String,
}

/// Parses search results JSON for any supported mirror into `(repo_id, downloads)`.
pub fn parse_search_repos_json(mirror: MirrorId, json_str: &str) -> Result<Vec<(String, u64)>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfModelEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF search JSON: {e}")))?;
            Ok(entries.into_iter().map(|e| (e.id, e.downloads)).collect())
        }
        MirrorId::ModelScope => {
            let resp: ModelScopeSearchResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope search JSON: {e}"))
            })?;
            let models = resp
                .data
                .map(|d| d.model.map(|m| m.models).unwrap_or(d.models))
                .unwrap_or_default();
            Ok(models
                .into_iter()
                .filter(|m| !m.path.is_empty() && !m.name.is_empty())
                .map(|m| (format!("{}/{}", m.path, m.name), m.downloads))
                .collect())
        }
    }
}

/// Parses repo file list JSON into `.gguf` raw file entries.
pub fn parse_repo_files_json(mirror: MirrorId, json_str: &str) -> Result<Vec<RawRepoFile>, AppError> {
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            let entries: Vec<HfTreeEntry> = serde_json::from_str(json_str)
                .map_err(|e| AppError::Network(format!("Failed parsing HF tree JSON: {e}")))?;
            Ok(entries
                .into_iter()
                .filter(|e| e.kind == "file" && is_selectable_gguf(&e.path))
                .map(|e| RawRepoFile {
                    filename: e.path,
                    size_bytes: e.size,
                })
                .collect())
        }
        MirrorId::ModelScope => {
            let resp: ModelScopeFilesResp = serde_json::from_str(json_str).map_err(|e| {
                AppError::Network(format!("Failed parsing ModelScope files JSON: {e}"))
            })?;
            let files = resp.data.map(|d| d.files).unwrap_or_default();
            Ok(files
                .into_iter()
                .filter(|f| f.kind != "tree" && is_selectable_gguf(&f.path))
                .map(|f| RawRepoFile {
                    filename: f.path,
                    size_bytes: f.size,
                })
                .collect())
        }
    }
}

const MIN_STANDALONE_LLM_GGUF_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB

/// Groups multi-shard GGUF files (`*-00001-of-0000N.gguf`) by prefix, summing byte sizes.
/// Drops incomplete shard sets where fewer than `N` shards are present.
pub fn group_sharded_files(files: Vec<RawRepoFile>) -> Vec<(String, u64, u32)> {
    let mut grouped: BTreeMap<String, (Option<String>, u64, u32, u32)> = BTreeMap::new();
    let mut singles = Vec::new();

    for f in files {
        if !f.filename.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        if let Some((prefix, idx, total)) = parse_shard_info(&f.filename) {
            let entry = grouped
                .entry(prefix.to_string())
                .or_insert_with(|| (None, 0, total, 0));
            entry.1 = entry.1.saturating_add(f.size_bytes);
            entry.2 = entry.2.max(total);
            entry.3 = entry.3.saturating_add(1);
            if idx == 1 || entry.0.is_none() {
                entry.0 = Some(f.filename);
            }
        } else {
            singles.push((f.filename, f.size_bytes, 1));
        }
    }

    for (_, (first_name, total_bytes, shard_count, found_count)) in grouped {
        if found_count >= shard_count {
            if let Some(name) = first_name {
                singles.push((name, total_bytes, shard_count));
            }
        }
    }
    singles
}

/// Builds locally scored `RemoteModelResult` list for a single repo, pins best quant, applies filters.
pub fn build_scored_repo_results(
    hw: &HardwareSnapshot,
    mirror: MirrorId,
    repo_id: &str,
    downloads: u64,
    raw_files: Vec<RawRepoFile>,
    only_fitting: bool,
    hide_degraded: bool,
) -> Vec<RemoteModelResult> {
    let grouped = group_sharded_files(raw_files);
    let mut items: Vec<RemoteModelResult> = grouped
        .into_iter()
        .filter(|(filename, size_bytes, _)| {
            *size_bytes >= MIN_STANDALONE_LLM_GGUF_BYTES
                && !is_likely_diffusion_model(repo_id, filename)
        })
        .map(|(filename, size_bytes, shard_count)| {
            let fit = estimate_remote_fit(hw, &filename, size_bytes);
            let quant_label = extract_quant_label(&filename, None);
            RemoteModelResult {
                repo_id: repo_id.to_string(),
                filename,
                size_bytes,
                shard_count,
                quant_label,
                quant_quality_tier: fit.quant_tier,
                downloads,
                mirror,
                fit,
                is_best_for_hardware: false,
            }
        })
        .collect();

    pick_best_quant_for_repo(hw, &mut items);

    items.retain(|item| {
        if hide_degraded && item.fit.quant_tier == QuantQualityTier::DegradedWarning {
            return false;
        }
        if only_fitting
            && !matches!(
                item.fit.rating,
                ExperienceRating::Fast | ExperienceRating::Smooth
            )
        {
            return false;
        }
        true
    });

    items.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score))
            .then_with(|| a.size_bytes.cmp(&b.size_bytes))
    });
    items
}

/// Live fit-aware remote search across HuggingFace / `hf-mirror` / ModelScope.
/// Hardware specs NEVER leave the local machine.
pub async fn search_remote_models(
    hw: &HardwareSnapshot,
    opts: &SearchOptions,
) -> Result<Vec<RemoteModelResult>, AppError> {
    let client = reqwest::Client::builder()
        .user_agent("OpenLoom/0.1")
        .pool_max_idle_per_host(6)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let token = opts
        .hf_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(opts.mirror, MirrorId::HuggingFace | MirrorId::HfMirror));

    let limit = opts.limit.clamp(1, 20);
    let search_url = build_search_url(opts.mirror, &opts.query, limit);
    let search_req = if opts.mirror == MirrorId::ModelScope {
        client
            .put(&search_url)
            .json(&build_modelscope_search_body(&opts.query, limit))
    } else {
        let mut req = client.get(&search_url);
        if let Some(tok) = token {
            req = req.bearer_auth(tok);
        }
        req
    };
    let body = search_req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Search request failed: {e}")))?
        .error_for_status()
        .map_err(|e| AppError::Network(format!("Search returned error: {e}")))?
        .text()
        .await
        .map_err(|e| AppError::Network(e.to_string()))?;

    let repos = parse_search_repos_json(opts.mirror, &body)?;
    let mirror = opts.mirror;
    let only_fitting = opts.only_fitting;
    let hide_degraded = opts.hide_degraded;
    let token_owned = token.map(str::to_string);

    let per_repo: Vec<Vec<RemoteModelResult>> = stream::iter(
        repos
            .into_iter()
            .filter(|(repo_id, _)| {
                !is_likely_diffusion_model(repo_id, "") && !is_auxiliary_drafter_repo(repo_id)
            })
            .take(limit),
    )
        .map(|(repo_id, downloads)| {
            let client = client.clone();
            let token_owned = token_owned.clone();
            async move {
                let files_url = build_repo_files_url(mirror, &repo_id);
                let mut req = client.get(&files_url);
                if let Some(ref tok) = token_owned {
                    req = req.bearer_auth(tok);
                }
                let Ok(resp) = req.send().await else {
                    return Vec::new();
                };
                if !resp.status().is_success() {
                    return Vec::new();
                }
                let Ok(files_body) = resp.text().await else {
                    return Vec::new();
                };
                let Ok(raw_files) = parse_repo_files_json(mirror, &files_body) else {
                    return Vec::new();
                };
                build_scored_repo_results(
                    hw,
                    mirror,
                    &repo_id,
                    downloads,
                    raw_files,
                    only_fitting,
                    hide_degraded,
                )
            }
        })
        .buffer_unordered(6)
        .collect()
        .await;

    let mut results: Vec<RemoteModelResult> = per_repo.into_iter().flatten().collect();

    results.sort_by(|a, b| {
        b.is_best_for_hardware
            .cmp(&a.is_best_for_hardware)
            .then_with(|| b.fit.fit_score.cmp(&a.fit.fit_score))
            .then_with(|| b.downloads.cmp(&a.downloads))
    });
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::planner::GIB;
    use openloom_core::{BackendKind, GpuAdapter};

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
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
    fn builds_clean_urls_for_all_three_mirrors_without_hw_info() {
        let hf = build_search_url(MirrorId::HuggingFace, "qwen 3", 10);
        let hfm = build_search_url(MirrorId::HfMirror, "qwen 3", 10);
        let ms = build_search_url(MirrorId::ModelScope, "qwen 3", 10);

        assert!(hf.starts_with("https://huggingface.co/api/models?"));
        assert!(hfm.starts_with("https://hf-mirror.com/api/models?"));
        assert_eq!(ms, "https://modelscope.cn/api/v1/dolphin/models");
        let ms_body = build_modelscope_search_body("qwen 3", 10).to_string();
        for payload in [&hf, &hfm, &ms, &ms_body] {
            assert!(!payload.contains("vram"));
            assert!(!payload.contains("ram"));
            assert!(!payload.contains("gpu"));
        }
    }

    #[test]
    fn groups_shards_scores_pins_best_and_filters() {
        let hw = sample_hw();
        let raw = vec![
            RawRepoFile {
                filename: "Qwen3-14B-Q2_K.gguf".to_string(),
                size_bytes: 5_500_000_000,
            },
            RawRepoFile {
                filename: "Qwen3-14B-UD-Q4_K_M.gguf".to_string(),
                size_bytes: 9_200_000_000,
            },
            RawRepoFile {
                filename: "Qwen3-70B-Q4_K_M-00001-of-00002.gguf".to_string(),
                size_bytes: 21_000_000_000,
            },
            RawRepoFile {
                filename: "Qwen3-70B-Q4_K_M-00002-of-00002.gguf".to_string(),
                size_bytes: 21_000_000_000,
            },
        ];

        // Unfiltered: shard group summed to 42 GB (shard_count = 2)
        let all = build_scored_repo_results(&hw, MirrorId::HuggingFace, "org/repo", 500, raw.clone(), false, false);
        assert_eq!(all.len(), 3);
        assert!(all[0].is_best_for_hardware);
        assert_eq!(all[0].filename, "Qwen3-14B-UD-Q4_K_M.gguf");
        let sharded = all.iter().find(|r| r.shard_count == 2).unwrap();
        assert_eq!(sharded.size_bytes, 42_000_000_000);
        assert_eq!(sharded.fit.rating, ExperienceRating::NotRecommended);

        // Filtered: only fitting + hide degraded
        let filtered = build_scored_repo_results(&hw, MirrorId::HuggingFace, "org/repo", 500, raw, true, true);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].filename, "Qwen3-14B-UD-Q4_K_M.gguf");
    }

    #[test]
    fn parses_hf_and_modelscope_json() {
        let hf_repos = parse_search_repos_json(
            MirrorId::HuggingFace,
            r#"[{"id":"unsloth/Qwen3-8B-GGUF","downloads":1234}]"#,
        )
        .unwrap();
        assert_eq!(hf_repos, vec![("unsloth/Qwen3-8B-GGUF".to_string(), 1234)]);

        let hf_files = parse_repo_files_json(
            MirrorId::HfMirror,
            r#"[{"type":"file","path":"Q4_K_M/Qwen3-8B-Q4_K_M.gguf","size":5000},{"type":"file","path":"mmproj-BF16.gguf","size":900},{"type":"file","path":"Qwen2.5-VL-7B-mmproj-f16.gguf","size":1200},{"type":"file","path":"imatrix.gguf","size":200},{"type":"file","path":"vocab-llama.gguf","size":150},{"type":"file","path":"README.md","size":100}]"#,
        )
        .unwrap();
        assert_eq!(hf_files.len(), 1);
        assert_eq!(hf_files[0].filename, "Q4_K_M/Qwen3-8B-Q4_K_M.gguf");
        assert!(
            build_repo_files_url(MirrorId::HuggingFace, "unsloth/Qwen3-8B-GGUF")
                .ends_with("?recursive=true")
        );

        let ms_repos = parse_search_repos_json(
            MirrorId::ModelScope,
            r#"{"Code":200,"Data":{"Model":{"Models":[{"Path":"unsloth","Name":"Qwen3.5-4B-GGUF","Downloads":162398}]}}}"#,
        )
        .unwrap();
        assert_eq!(
            ms_repos,
            vec![("unsloth/Qwen3.5-4B-GGUF".to_string(), 162398)]
        );

        let ms_repos_legacy = parse_search_repos_json(
            MirrorId::ModelScope,
            r#"{"Data":{"Models":[{"Path":"Qwen","Name":"Qwen3-8B-GGUF","Downloads":42}]}}"#,
        )
        .unwrap();
        assert_eq!(ms_repos_legacy, vec![("Qwen/Qwen3-8B-GGUF".to_string(), 42)]);

        let ms_files = parse_repo_files_json(
            MirrorId::ModelScope,
            r#"{"Data":{"Files":[{"Path":"model.gguf","Size":123,"Type":"blob"},{"Path":"nested/mmproj-f16.gguf","Size":50,"Type":"blob"},{"Path":"dir","Size":0,"Type":"tree"}]}}"#,
        )
        .unwrap();
        assert_eq!(ms_files.len(), 1);
    }

    #[test]
    fn filters_diffusion_repos_from_llm_search() {
        assert!(!is_likely_diffusion_model("Qwen/Qwen3-8B-GGUF", "Qwen3-8B-Q4_K_M.gguf"));
        assert!(is_likely_diffusion_model("city96/FLUX.1-schnell-gguf", "flux1-schnell-Q4_K_S.gguf"));
        assert!(is_likely_diffusion_model("QuantStack/Qwen-Image-Edit-GGUF", "Qwen_Image_Edit-Q4_K_M.gguf"));
        assert!(is_likely_diffusion_model("jayn7/Z-Image-Turbo-GGUF", "z_image_turbo-Q4_K_M.gguf"));

        let hw = sample_hw();
        let kept = build_scored_repo_results(
            &hw,
            MirrorId::HuggingFace,
            "city96/FLUX.1-schnell-gguf",
            1000,
            vec![RawRepoFile {
                filename: "flux1-schnell-Q4_K_S.gguf".to_string(),
                size_bytes: 6 * 1024 * 1024 * 1024,
            }],
            false,
            false,
        );
        assert!(kept.is_empty());
    }

    #[test]
    fn filters_standalone_lora_and_adapter_gguf_files() {
        assert!(!is_selectable_gguf("foo-lora-Q8_0.gguf"));
        assert!(!is_selectable_gguf("loras/style-Q4_K_M.gguf"));
        assert!(!is_selectable_gguf("my_adapter_q4_k.gguf"));
        assert!(is_selectable_gguf("floral-story-Q4_K.gguf"));
        assert!(is_selectable_gguf("Qwen3-8B-Q4_K_M.gguf"));
    }

    #[test]
    fn filters_speculative_drafter_and_mtp_head_gguf_files() {
        assert!(!is_selectable_gguf("mtp-Qwen4-35B-A3B-Uncensored-Q8_0.gguf"));
        assert!(!is_selectable_gguf("dflash-Muse-Glimmer-1.5-30B-Q8_0.gguf"));
        assert!(!is_selectable_gguf("model-draft-Q4_K_M.gguf"));
        assert!(!is_selectable_gguf("eagle-head-Q8_0.gguf"));
        assert!(!is_selectable_gguf("medusa-Q8_0.gguf"));
        assert!(is_auxiliary_drafter_repo("org/Muse-Glimmer-dflash-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Qwen4-mtp-GGUF"));
        assert!(!is_auxiliary_drafter_repo("Qwen/Qwen3-8B-GGUF"));
        assert!(is_selectable_gguf("granite-3b-code-instruct-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("Hermes-3-Llama-3.1-8B-Q4_K_M.gguf"));
    }

    #[test]
    fn filters_qwen4_versioned_drafters_engram_patches_stubs_and_incomplete_shards() {
        assert!(!is_selectable_gguf("dflash2/Qwen4-35B-A3B-Dflash2-Q8_0.gguf"));
        assert!(!is_selectable_gguf("engram/Qwen4-35B-A3B-engram-IQ4_NL.gguf"));
        assert!(!is_selectable_gguf(
            "patch-unsloth/patch-unsloth-all/Huihui-Qwen4-35B-A3B-patch-all-5.gguf"
        ));
        assert!(!is_selectable_gguf("Qwen4-35B-A3B-Heretic-V2-DenseOnly.gguf"));
        assert!(is_selectable_gguf("Qwen4-35B-A3B-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("Qwen3-8B-Q4_K_M.gguf"));
        assert!(is_selectable_gguf("granite-3b-code-instruct-Q4_K_M.gguf"));

        // Versioned drafter repos
        assert!(is_auxiliary_drafter_repo("org/Qwen4-dflash2-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Model-eagle3-GGUF"));
        assert!(is_auxiliary_drafter_repo("org/Model-dflashv2-GGUF"));
        assert!(!is_auxiliary_drafter_repo("dealignai/Qwen4-35B-A3B-UNCENSORED-GGUF"));

        // Tiny stub (< 50 MiB) dropped during repo scoring
        let hw = sample_hw();
        let tiny_filtered = build_scored_repo_results(
            &hw,
            MirrorId::HuggingFace,
            "org/repo",
            100,
            vec![
                RawRepoFile {
                    filename: "Qwen4-35B-A3B-tiny-stub.gguf".to_string(),
                    size_bytes: 1_365_504,
                },
                RawRepoFile {
                    filename: "Qwen4-35B-A3B-Q4_K_M.gguf".to_string(),
                    size_bytes: 36_000_000_000,
                },
            ],
            false,
            false,
        );
        assert_eq!(tiny_filtered.len(), 1);
        assert_eq!(tiny_filtered[0].filename, "Qwen4-35B-A3B-Q4_K_M.gguf");

        // Incomplete shard set dropped; complete 2-of-2 set preserved
        let shards = group_sharded_files(vec![
            RawRepoFile {
                filename: "ISTA-DASLab/Qwen4-35B-A3B-GSQ-RCO-IQ3_S-00001-of-00002.gguf".to_string(),
                size_bytes: 16_613_949_728,
            },
            RawRepoFile {
                filename: "unsloth/UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M-00001-of-00002.gguf".to_string(),
                size_bytes: 23_664_328_800,
            },
            RawRepoFile {
                filename: "unsloth/UD-Q4_K_M/Qwen4-35B-A3B-UD-Q4_K_M-00002-of-00002.gguf".to_string(),
                size_bytes: 11_520_258_240,
            },
        ]);
        assert_eq!(shards.len(), 1);
        assert_eq!(shards[0].2, 2);
        assert!(shards[0].0.contains("UD-Q4_K_M"));
    }

    #[tokio::test]
    #[ignore = "Live ModelScope search + L2 Pre-Flight check"]
    async fn live_modelscope_search_and_preflight() {
        let hw = sample_hw();
        let opts = SearchOptions {
            query: "Qwen2.5-0.5B-Instruct-GGUF".to_string(),
            mirror: MirrorId::ModelScope,
            limit: 5,
            only_fitting: false,
            hide_degraded: true,
            hf_token: None,
        };
        let results = search_remote_models(&hw, &opts)
            .await
            .expect("ModelScope live search should succeed");
        assert!(!results.is_empty(), "expected non-empty ModelScope GGUF results");
        let pick = results
            .iter()
            .find(|r| r.filename.to_ascii_lowercase().contains("q4_k_m"))
            .unwrap_or(&results[0]);
        println!(
            "ModelScope pick: {}/{} | size={} | rating={:?} | best={}",
            pick.repo_id, pick.filename, pick.size_bytes, pick.fit.rating, pick.is_best_for_hardware
        );

        let pf = crate::hub::preflight::preflight_remote_gguf(
            &hw,
            &pick.repo_id,
            &pick.filename,
            MirrorId::ModelScope,
            pick.size_bytes,
            pick.shard_count,
        )
        .await;
        println!(
            "ModelScope preflight: exact_header={} | bytes_fetched={} | reason={:?}",
            pf.exact_header, pf.bytes_fetched, pf.fallback_reason
        );
        assert!(pf.exact_header, "expected exact GGUF header from ModelScope Range");
    }
}
