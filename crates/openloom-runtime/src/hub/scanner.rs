use std::fs;
use std::path::{Path, PathBuf};

use openloom_core::gguf::parse_gguf_file;
use openloom_core::{ModelSourceType, ScanSummary, ScannedModel};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use walkdir::WalkDir;

use crate::hub::is_non_first_shard;

fn compute_model_id(path: &Path) -> String {
    let norm = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    hex::encode(Sha1::digest(norm.as_bytes()))
}

/// Read-only scan of a user-specified directory for `.gguf` models (skips non-first shards).
pub fn scan_custom_directory(
    root: &Path,
    directory_id: Option<&str>,
    source_type: ModelSourceType,
) -> (Vec<ScannedModel>, usize, Vec<String>) {
    let mut models = Vec::new();
    let mut skipped = 0usize;
    let mut errors = Vec::new();

    if !root.exists() {
        return (models, skipped, errors);
    }

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !file_name.to_ascii_lowercase().ends_with(".gguf") {
            continue;
        }
        if is_non_first_shard(file_name) {
            skipped += 1;
            continue;
        }
        match parse_gguf_file(path) {
            Ok(meta) => {
                let display_name = meta
                    .general_name
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        file_name
                            .strip_suffix(".gguf")
                            .unwrap_or(file_name)
                            .to_string()
                    });
                models.push(ScannedModel {
                    id: compute_model_id(path),
                    display_name,
                    path: path.to_string_lossy().into_owned(),
                    source_type,
                    directory_id: directory_id.map(|s| s.to_string()),
                    metadata: meta,
                });
            }
            Err(err) => {
                errors.push(format!("{}: {}", path.display(), err));
            }
        }
    }

    (models, skipped, errors)
}

#[derive(Debug, Deserialize)]
struct OllamaManifest {
    #[serde(default)]
    layers: Vec<OllamaLayer>,
}

#[derive(Debug, Deserialize)]
struct OllamaLayer {
    #[serde(rename = "mediaType")]
    media_type: String,
    digest: String,
}

/// Resolves default Ollama models directory (`OLLAMA_MODELS` env var or `%USERPROFILE%\.ollama\models`).
pub fn resolve_ollama_dir() -> Option<PathBuf> {
    if let Ok(env_dir) = std::env::var("OLLAMA_MODELS") {
        let p = PathBuf::from(env_dir);
        if p.exists() {
            return Some(p);
        }
    }
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let p = PathBuf::from(home).join(".ollama").join("models");
    p.exists().then_some(p)
}

/// Read-only scan of Ollama's `manifests/` + `blobs/` repository.
pub fn scan_ollama_models(root_override: Option<&Path>) -> (Vec<ScannedModel>, usize, Vec<String>) {
    let mut models = Vec::new();
    let mut skipped = 0usize;
    let errors = Vec::new();

    let Some(root) = root_override
        .map(PathBuf::from)
        .or_else(resolve_ollama_dir)
    else {
        return (models, skipped, errors);
    };

    let manifests_dir = root.join("manifests");
    let blobs_dir = root.join("blobs");
    if !manifests_dir.exists() || !blobs_dir.exists() {
        return (models, skipped, errors);
    }

    for entry in WalkDir::new(&manifests_dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let manifest_path = entry.path();
        let Ok(raw) = fs::read_to_string(manifest_path) else {
            skipped += 1;
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<OllamaManifest>(&raw) else {
            skipped += 1;
            continue;
        };
        let Some(model_layer) = manifest
            .layers
            .iter()
            .find(|l| l.media_type == "application/vnd.ollama.image.model")
        else {
            skipped += 1;
            continue;
        };

        let blob_name = model_layer.digest.replace(':', "-");
        let blob_path = blobs_dir.join(&blob_name);
        if !blob_path.exists() {
            skipped += 1;
            continue;
        }

        match parse_gguf_file(&blob_path) {
            Ok(meta) => {
                let display_name = ollama_display_name(&manifests_dir, manifest_path);
                models.push(ScannedModel {
                    id: compute_model_id(&blob_path),
                    display_name,
                    path: blob_path.to_string_lossy().into_owned(),
                    source_type: ModelSourceType::Ollama,
                    directory_id: None,
                    metadata: meta,
                });
            }
            Err(_) => {
                // Non-GGUF blob — silently skip
                skipped += 1;
            }
        }
    }

    (models, skipped, errors)
}

fn ollama_display_name(manifests_dir: &Path, manifest_path: &Path) -> String {
    let rel = manifest_path
        .strip_prefix(manifests_dir)
        .unwrap_or(manifest_path);
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.len() >= 2 {
        let model = &parts[parts.len() - 2];
        let tag = &parts[parts.len() - 1];
        format!("{model}:{tag}")
    } else {
        parts.join("/")
    }
}

/// Resolves default LM Studio model directories.
pub fn resolve_lmstudio_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) else {
        return dirs;
    };
    let home_path = PathBuf::from(home);
    for candidate in [
        home_path.join(".lmstudio").join("models"),
        home_path.join(".cache").join("lm-studio").join("models"),
    ] {
        if candidate.exists() {
            dirs.push(candidate);
        }
    }
    dirs
}

/// Read-only scan of LM Studio model directories.
pub fn scan_lmstudio_models(
    root_override: Option<&Path>,
) -> (Vec<ScannedModel>, usize, Vec<String>) {
    let dirs: Vec<PathBuf> = match root_override {
        Some(p) => vec![p.to_path_buf()],
        None => resolve_lmstudio_dirs(),
    };
    let mut models = Vec::new();
    let mut skipped = 0usize;
    let mut errors = Vec::new();
    for dir in dirs {
        let (m, s, e) = scan_custom_directory(&dir, None, ModelSourceType::LmStudio);
        models.extend(m);
        skipped += s;
        errors.extend(e);
    }
    (models, skipped, errors)
}

/// Aggregates custom directories plus optional read-only Ollama / LM Studio auto-detection.
pub fn scan_all_models(custom_dirs: &[(String, PathBuf)], detect_external: bool) -> ScanSummary {
    let mut models = Vec::new();
    let mut custom_count = 0usize;
    let mut ollama_count = 0usize;
    let mut lmstudio_count = 0usize;
    let mut skipped_count = 0usize;
    let mut errors = Vec::new();

    for (dir_id, path) in custom_dirs {
        let (m, s, e) = scan_custom_directory(path, Some(dir_id), ModelSourceType::Custom);
        custom_count += m.len();
        models.extend(m);
        skipped_count += s;
        errors.extend(e);
    }

    if detect_external {
        let (om, os, oe) = scan_ollama_models(None);
        ollama_count = om.len();
        models.extend(om);
        skipped_count += os;
        errors.extend(oe);

        let (lm, ls, le) = scan_lmstudio_models(None);
        lmstudio_count = lm.len();
        models.extend(lm);
        skipped_count += ls;
        errors.extend(le);
    }

    ScanSummary {
        models,
        custom_count,
        ollama_count,
        lmstudio_count,
        skipped_count,
        errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_gguf_bytes(name: &str) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes()); // v3
        buf.extend_from_slice(&0u64.to_le_bytes()); // tensor_count
        buf.extend_from_slice(&2u64.to_le_bytes()); // kv_count
        for (k, v) in [("general.architecture", "qwen3"), ("general.name", name)] {
            buf.extend_from_slice(&(k.len() as u64).to_le_bytes());
            buf.extend_from_slice(k.as_bytes());
            buf.extend_from_slice(&8u32.to_le_bytes());
            buf.extend_from_slice(&(v.len() as u64).to_le_bytes());
            buf.extend_from_slice(v.as_bytes());
        }
        buf
    }

    #[test]
    fn scans_custom_sharded_ollama_and_lmstudio_read_only() {
        let base = std::env::temp_dir().join(format!("openloom_scan_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);

        // 1. Custom directory with single + 2-shard GGUF
        let custom = base.join("custom");
        fs::create_dir_all(&custom).unwrap();
        let single = custom.join("Qwen3-8B-Q4_K_M.gguf");
        let s1 = custom.join("Big-00001-of-00002.gguf");
        let s2 = custom.join("Big-00002-of-00002.gguf");
        fs::write(&single, synthetic_gguf_bytes("Qwen3-8B")).unwrap();
        fs::write(&s1, synthetic_gguf_bytes("Big-Model")).unwrap();
        fs::write(&s2, synthetic_gguf_bytes("Big-Model")).unwrap();
        let s1_orig = fs::read(&s1).unwrap();

        let (c_models, c_skip, c_errs) =
            scan_custom_directory(&custom, Some("dir-1"), ModelSourceType::Custom);
        assert!(c_errs.is_empty());
        assert_eq!(c_models.len(), 2); // single + shard 1 (shard 2 skipped)
        assert_eq!(c_skip, 1);
        assert_eq!(fs::read(&s1).unwrap(), s1_orig); // strictly read-only

        // 2. Ollama layout (1 valid GGUF blob + 1 non-GGUF blob ignored)
        let ollama = base.join("ollama");
        let man_dir = ollama.join("manifests/registry.ollama.ai/library/qwen3");
        let bad_dir = ollama.join("manifests/registry.ollama.ai/library/bad");
        let blobs = ollama.join("blobs");
        fs::create_dir_all(&man_dir).unwrap();
        fs::create_dir_all(&bad_dir).unwrap();
        fs::create_dir_all(&blobs).unwrap();

        fs::write(blobs.join("sha256-good"), synthetic_gguf_bytes("Ollama-Qwen3")).unwrap();
        fs::write(blobs.join("sha256-notgguf"), b"NOT_A_GGUF_FILE").unwrap();
        fs::write(
            man_dir.join("8b"),
            r#"{"layers":[{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:good"}]}"#,
        )
        .unwrap();
        fs::write(
            bad_dir.join("latest"),
            r#"{"layers":[{"mediaType":"application/vnd.ollama.image.model","digest":"sha256:notgguf"}]}"#,
        )
        .unwrap();

        let (o_models, o_skip, _) = scan_ollama_models(Some(&ollama));
        assert_eq!(o_models.len(), 1);
        assert_eq!(o_models[0].display_name, "qwen3:8b");
        assert_eq!(o_models[0].source_type, ModelSourceType::Ollama);
        assert_eq!(o_skip, 1);

        // 3. LM Studio layout
        let lms = base.join("lmstudio/publisher/repo");
        fs::create_dir_all(&lms).unwrap();
        fs::write(
            lms.join("Gemma-3-4B-Q4_K_M.gguf"),
            synthetic_gguf_bytes("Gemma-3-4B"),
        )
        .unwrap();
        let (l_models, _, _) = scan_lmstudio_models(Some(&base.join("lmstudio")));
        assert_eq!(l_models.len(), 1);
        assert_eq!(l_models[0].source_type, ModelSourceType::LmStudio);

        let _ = fs::remove_dir_all(&base);
    }
}
