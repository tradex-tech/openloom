use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use futures_util::StreamExt;
use openloom_core::{AppError, BackendKind, EngineKind, EngineRecord, EngineReleaseInfo};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::events::EventSink;
use crate::hardware::current_timestamp_ms;

const GITHUB_RELEASES_URL: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=10";
const MANIFEST_FILENAME: &str = "engines.json";

/// Resolves the default engine installation directory (`%LOCALAPPDATA%\OpenLoom\engines`).
pub fn resolve_engines_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data)
                .join("OpenLoom")
                .join("engines");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("openloom").join("engines");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("openloom")
                .join("engines");
        }
    }
    std::env::temp_dir().join("openloom").join("engines")
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    published_at: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// Parses GitHub Releases JSON into Windows x64 `EngineReleaseInfo` entries.
pub fn parse_llama_cpp_releases_json(json_str: &str) -> Result<Vec<EngineReleaseInfo>, AppError> {
    let releases: Vec<GithubRelease> = serde_json::from_str(json_str)
        .map_err(|e| AppError::Network(format!("Failed to parse GitHub releases JSON: {e}")))?;

    let mut out = Vec::new();
    for rel in releases {
        // llama.cpp publishes all standard `bXXXXX` rolling builds with `prerelease: true`
        if rel.draft {
            continue;
        }
        for asset in rel.assets {
            let Some(backend) = classify_windows_llamacpp_asset(&asset.name) else {
                continue;
            };
            let sha256 = asset
                .digest
                .as_deref()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(|s| s.to_ascii_lowercase());
            let backend_str = match backend {
                BackendKind::Vulkan => "vulkan",
                BackendKind::Cuda => "cuda",
                BackendKind::Cpu => "cpu",
            };
            out.push(EngineReleaseInfo {
                release_id: format!("llama.cpp:{}:{backend_str}", rel.tag_name),
                kind: EngineKind::LlamaCpp,
                version: rel.tag_name.clone(),
                backend,
                asset_name: asset.name,
                download_url: asset.browser_download_url,
                size_bytes: asset.size,
                sha256,
                published_at: rel.published_at.clone(),
            });
        }
    }
    Ok(out)
}

fn classify_windows_llamacpp_asset(name: &str) -> Option<BackendKind> {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".zip") || !lower.contains("win") || !lower.contains("x64") {
        return None;
    }
    // Exclude CUDA runtime DLL bundles.
    if lower.contains("cudart-") {
        return None;
    }
    if lower.contains("vulkan") {
        Some(BackendKind::Vulkan)
    } else if lower.contains("cuda") {
        Some(BackendKind::Cuda)
    } else if lower.contains("cpu") || lower.contains("avx2") {
        Some(BackendKind::Cpu)
    } else {
        None
    }
}

/// Manages hot-pluggable engine binaries, SHA-256 verification, version switching, and offline `.zip` import.
pub struct EngineManager {
    root_dir: PathBuf,
}

impl EngineManager {
    pub fn new() -> Self {
        Self {
            root_dir: resolve_engines_dir(),
        }
    }

    pub fn with_root(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    fn manifest_path(&self) -> PathBuf {
        self.root_dir.join(MANIFEST_FILENAME)
    }

    pub fn list_engines(&self) -> Result<Vec<EngineRecord>, AppError> {
        let path = self.manifest_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let content = fs::read_to_string(&path)?;
        serde_json::from_str(&content)
            .map_err(|e| AppError::Internal(format!("Corrupt engines manifest: {e}")))
    }

    fn save_engines(&self, records: &[EngineRecord]) -> Result<(), AppError> {
        fs::create_dir_all(&self.root_dir)?;
        let content = serde_json::to_string_pretty(records)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let tmp = self.root_dir.join("engines.json.tmp");
        fs::write(&tmp, content)?;
        fs::rename(&tmp, self.manifest_path())?;
        Ok(())
    }

    pub fn set_active_engine(&self, engine_id: &str) -> Result<EngineRecord, AppError> {
        let mut records = self.list_engines()?;
        let mut found = None;
        for rec in &mut records {
            if rec.id == engine_id {
                rec.is_active = true;
                found = Some(rec.clone());
            } else {
                rec.is_active = false;
            }
        }
        let active = found.ok_or_else(|| {
            AppError::EngineNotFound(format!("Engine ID not installed: {engine_id}"))
        })?;
        self.save_engines(&records)?;
        Ok(active)
    }

    pub fn active_engine(&self) -> Result<Option<EngineRecord>, AppError> {
        Ok(self.list_engines()?.into_iter().find(|r| r.is_active))
    }

    pub async fn fetch_llama_cpp_releases(&self) -> Result<Vec<EngineReleaseInfo>, AppError> {
        let client = reqwest::Client::builder()
            .user_agent("OpenLoom/0.1")
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;
        let resp = client
            .get(GITHUB_RELEASES_URL)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Failed to fetch llama.cpp releases: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "GitHub Releases API returned status {}",
                resp.status()
            )));
        }
        let body = resp
            .text()
            .await
            .map_err(|e| AppError::Network(format!("Failed reading releases body: {e}")))?;
        parse_llama_cpp_releases_json(&body)
    }

    pub async fn install_engine(
        &self,
        release: &EngineReleaseInfo,
        sink: Arc<dyn EventSink>,
    ) -> Result<EngineRecord, AppError> {
        fs::create_dir_all(&self.root_dir)?;
        let safe_dir_name = sanitize_dir_name(&release.release_id);
        let install_dir = self.root_dir.join(&safe_dir_name);
        let temp_zip = self.root_dir.join(format!("{safe_dir_name}.zip.part"));

        let client = reqwest::Client::builder()
            .user_agent("OpenLoom/0.1")
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;
        let resp = client
            .get(&release.download_url)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Failed downloading engine: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "Engine download returned HTTP {}",
                resp.status()
            )));
        }

        let total = resp.content_length().unwrap_or(release.size_bytes);
        let mut file = File::create(&temp_zip)?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk
                .map_err(|e| AppError::Network(format!("Stream error during download: {e}")))?;
            file.write_all(&bytes)?;
            hasher.update(&bytes);
            downloaded = downloaded.saturating_add(bytes.len() as u64);
            sink.emit_json(
                "engine://install-progress",
                json!({
                    "releaseId": release.release_id,
                    "downloadedBytes": downloaded,
                    "totalBytes": total,
                    "phase": "downloading"
                }),
            );
        }
        file.flush()?;
        drop(file);

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "verifying"
            }),
        );

        let computed_sha = hex::encode(hasher.finalize());
        if let Some(expected) = release.sha256.as_deref() {
            if !computed_sha.eq_ignore_ascii_case(expected) {
                let _ = fs::remove_file(&temp_zip);
                return Err(AppError::ChecksumMismatch(format!(
                    "expected={expected}, actual={computed_sha}"
                )));
            }
        }

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "extracting"
            }),
        );

        let binary_path = match extract_zip_and_locate_binary(&temp_zip, &install_dir) {
            Ok(p) => p,
            Err(e) => {
                let _ = fs::remove_file(&temp_zip);
                return Err(e);
            }
        };
        let _ = fs::remove_file(&temp_zip);

        let record = self.register_record(
            release.release_id.clone(),
            release.kind,
            release.version.clone(),
            release.backend,
            binary_path,
            Some(computed_sha),
        )?;

        sink.emit_json(
            "engine://install-progress",
            json!({
                "releaseId": release.release_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
                "phase": "done"
            }),
        );
        Ok(record)
    }

    pub fn import_engine_zip(
        &self,
        zip_path: &Path,
        backend: BackendKind,
        sink: Arc<dyn EventSink>,
    ) -> Result<EngineRecord, AppError> {
        if !zip_path.exists() {
            return Err(AppError::Io(format!("ZIP not found: {}", zip_path.display())));
        }
        let stem = zip_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("imported");
        let backend_str = match backend {
            BackendKind::Vulkan => "vulkan",
            BackendKind::Cuda => "cuda",
            BackendKind::Cpu => "cpu",
        };
        let version = format!("offline-{stem}");
        let id = format!("llama.cpp:{version}:{backend_str}");
        let install_dir = self.root_dir.join(sanitize_dir_name(&id));

        sink.emit_json(
            "engine://install-progress",
            json!({ "releaseId": id, "downloadedBytes": 0, "totalBytes": 0, "phase": "extracting" }),
        );

        let binary_path = extract_zip_and_locate_binary(zip_path, &install_dir)?;
        let sha256 = compute_file_sha256(zip_path).ok();
        let record = self.register_record(
            id.clone(),
            EngineKind::LlamaCpp,
            version,
            backend,
            binary_path,
            sha256,
        )?;

        sink.emit_json(
            "engine://install-progress",
            json!({ "releaseId": id, "downloadedBytes": 0, "totalBytes": 0, "phase": "done" }),
        );
        Ok(record)
    }

    fn register_record(
        &self,
        id: String,
        kind: EngineKind,
        version: String,
        backend: BackendKind,
        binary_path: PathBuf,
        sha256: Option<String>,
    ) -> Result<EngineRecord, AppError> {
        let mut records = self.list_engines()?;
        for rec in &mut records {
            rec.is_active = false;
        }
        records.retain(|r| r.id != id);

        let record = EngineRecord {
            id,
            kind,
            version,
            backend,
            binary_path: binary_path.to_string_lossy().into_owned(),
            sha256,
            is_active: true,
            installed_at_ms: current_timestamp_ms(),
        };
        records.push(record.clone());
        self.save_engines(&records)?;
        Ok(record)
    }
}

impl Default for EngineManager {
    fn default() -> Self {
        Self::new()
    }
}

fn sanitize_dir_name(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn compute_file_sha256(path: &Path) -> Result<String, AppError> {
    let bytes = fs::read(path)?;
    Ok(hex::encode(Sha256::digest(&bytes)))
}

fn extract_zip_and_locate_binary(zip_path: &Path, dest_dir: &Path) -> Result<PathBuf, AppError> {
    if dest_dir.exists() {
        let _ = fs::remove_dir_all(dest_dir);
    }
    fs::create_dir_all(dest_dir)?;

    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::ArchiveInvalid(format!("Invalid zip archive: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::ArchiveInvalid(format!("Failed reading zip entry {i}: {e}")))?;

        let Some(rel_path) = entry.enclosed_name() else {
            return Err(AppError::ArchiveInvalid(
                "Zip contains unsafe path traversal entry".to_string(),
            ));
        };
        if rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(AppError::ArchiveInvalid(
                "Zip contains parent directory reference".to_string(),
            ));
        }

        let out_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            std::io::copy(&mut entry, &mut out_file)?;
        }
    }

    // Locate llama-server.exe (Windows) or llama-server (POSIX)
    for entry in WalkDir::new(dest_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "llama-server.exe" || name == "llama-server" {
            return Ok(entry.into_path());
        }
    }

    Err(AppError::ArchiveInvalid(
        "Archive does not contain llama-server binary".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use zip::write::SimpleFileOptions;

    fn create_mock_engine_zip(zip_path: &Path, inner_name: &str, bytes: &[u8]) {
        let f = File::create(zip_path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file(inner_name, SimpleFileOptions::default())
            .unwrap();
        zw.write_all(bytes).unwrap();
        zw.finish().unwrap();
    }

    #[test]
    fn parses_and_filters_github_releases_json() {
        let sample = r#"[
          {
            "tag_name": "b5500",
            "published_at": "2026-12-01T00:00:00Z",
            "prerelease": false,
            "draft": false,
            "assets": [
              { "name": "llama-b5500-bin-win-vulkan-x64.zip", "browser_download_url": "https://example/vulkan.zip", "size": 100, "digest": "sha256:ABCD1234" },
              { "name": "llama-b5500-bin-win-cuda-cu12.4-x64.zip", "browser_download_url": "https://example/cuda.zip", "size": 200 },
              { "name": "cudart-llama-bin-win-cuda-cu12.4-x64.zip", "browser_download_url": "https://example/cudart.zip", "size": 300 },
              { "name": "llama-b5500-bin-win-cpu-x64.zip", "browser_download_url": "https://example/cpu.zip", "size": 50 },
              { "name": "llama-b5500-bin-macos-arm64.zip", "browser_download_url": "https://example/mac.zip", "size": 50 }
            ]
          }
        ]"#;

        let parsed = parse_llama_cpp_releases_json(sample).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].backend, BackendKind::Vulkan);
        assert_eq!(parsed[0].sha256.as_deref(), Some("abcd1234"));
        assert_eq!(parsed[1].backend, BackendKind::Cuda);
        assert_eq!(parsed[2].backend, BackendKind::Cpu);
    }

    #[test]
    fn imports_offline_zip_and_supports_rollback() {
        let dir = std::env::temp_dir().join(format!("openloom_eng_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let z1 = dir.join("v1.zip");
        let z2 = dir.join("v2.zip");
        create_mock_engine_zip(&z1, "bin/llama-server.exe", b"mock-v1");
        create_mock_engine_zip(&z2, "llama-server.exe", b"mock-v2");

        let mgr = EngineManager::with_root(dir.join("engines"));
        let sink = Arc::new(NoopEventSink);
        let r1 = mgr.import_engine_zip(&z1, BackendKind::Vulkan, sink.clone()).unwrap();
        let r2 = mgr.import_engine_zip(&z2, BackendKind::Vulkan, sink).unwrap();

        assert_eq!(mgr.list_engines().unwrap().len(), 2);
        assert_eq!(mgr.active_engine().unwrap().unwrap().id, r2.id);

        // Rollback to r1
        mgr.set_active_engine(&r1.id).unwrap();
        assert_eq!(mgr.active_engine().unwrap().unwrap().id, r1.id);
        assert!(Path::new(&r1.binary_path).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn install_engine_rejects_sha256_mismatch() {
        let dir = std::env::temp_dir().join(format!("openloom_sha_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 512];
            let _ = sock.read(&mut buf).await;
            let body = b"corrupted-bytes";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            sock.write_all(body).await.unwrap();
        });

        let rel = EngineReleaseInfo {
            release_id: "llama.cpp:b9999:vulkan".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b9999".to_string(),
            backend: BackendKind::Vulkan,
            asset_name: "bad.zip".to_string(),
            download_url: format!("http://{addr}/bad.zip"),
            size_bytes: 15,
            sha256: Some("0000000000000000000000000000000000000000000000000000000000000000".to_string()),
            published_at: None,
        };

        let mgr = EngineManager::with_root(dir.join("engines"));
        let err = mgr
            .install_engine(&rel, Arc::new(NoopEventSink))
            .await
            .expect_err("checksum mismatch should error");
        assert_eq!(err.code(), "ERR_CHECKSUM_MISMATCH");

        let _ = server.await;
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[ignore = "Requires internet access; run explicitly to test live llama.cpp Vulkan download"]
    async fn live_download_vulkan_llamacpp_and_verify_binary() {
        let mgr = EngineManager::new();
        let releases = mgr.fetch_llama_cpp_releases().await.unwrap();
        let vulkan = releases
            .into_iter()
            .find(|r| r.backend == BackendKind::Vulkan)
            .expect("should find Windows x64 Vulkan release");
        println!("Downloading {} ({} bytes)...", vulkan.asset_name, vulkan.size_bytes);
        let rec = mgr
            .install_engine(&vulkan, Arc::new(NoopEventSink))
            .await
            .unwrap();
        println!("Installed at {}", rec.binary_path);
        let out = std::process::Command::new(&rec.binary_path)
            .arg("--version")
            .output()
            .unwrap();
        println!("Exit: {}, stdout/stderr: {}{}", out.status, String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success());
    }
}
