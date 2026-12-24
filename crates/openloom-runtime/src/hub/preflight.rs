use std::io::Cursor;

use futures_util::StreamExt;
use openloom_core::fit::estimate_remote_fit;
use openloom_core::gguf::parse_gguf_reader;
use openloom_core::planner::compute_launch_plan;
use openloom_core::{HardwareSnapshot, MirrorId, PreFlightResult};
use reqwest::header::RANGE;
use reqwest::StatusCode;

use crate::hub::build_remote_file_url;

/// Initial HTTP Range probe size (256 KiB).
pub const PREFLIGHT_INITIAL_BYTES: usize = 256 * 1024;
/// Second-step probe size (2 MiB).
pub const PREFLIGHT_STEP2_BYTES: usize = 2 * 1024 * 1024;
/// Hard traffic cap for L2 remote GGUF header probing (8 MiB — fits Qwen3/DeepSeek 151k+ vocab headers).
pub const PREFLIGHT_MAX_BYTES: usize = 8 * 1024 * 1024;

const PROBE_STEPS: &[usize] = &[
    PREFLIGHT_INITIAL_BYTES,
    PREFLIGHT_STEP2_BYTES,
    PREFLIGHT_MAX_BYTES,
];

/// Runs L2 Pre-Flight GGUF header probing via HTTP Range against a mirror repo file.
/// Never writes to disk and never exceeds `PREFLIGHT_MAX_BYTES` (8 MiB).
pub async fn preflight_remote_gguf(
    hw: &HardwareSnapshot,
    repo_id: &str,
    filename: &str,
    mirror: MirrorId,
    total_size_bytes: u64,
    shard_count: u32,
) -> PreFlightResult {
    preflight_remote_gguf_with_token(hw, repo_id, filename, mirror, total_size_bytes, shard_count, None)
        .await
}

/// Runs L2 Pre-Flight GGUF header probing with an optional HuggingFace bearer token
/// (only attached for `HuggingFace` / `HfMirror`).
pub async fn preflight_remote_gguf_with_token(
    hw: &HardwareSnapshot,
    repo_id: &str,
    filename: &str,
    mirror: MirrorId,
    total_size_bytes: u64,
    shard_count: u32,
    hf_token: Option<&str>,
) -> PreFlightResult {
    let url = build_remote_file_url(mirror, repo_id, filename);
    let token = hf_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| matches!(mirror, MirrorId::HuggingFace | MirrorId::HfMirror));
    preflight_remote_gguf_from_url_with_token(hw, &url, filename, total_size_bytes, shard_count, token)
        .await
}

/// Core L2 Pre-Flight implementation targeting any direct HTTP(S) URL.
pub async fn preflight_remote_gguf_from_url(
    hw: &HardwareSnapshot,
    url: &str,
    filename: &str,
    total_size_bytes: u64,
    shard_count: u32,
) -> PreFlightResult {
    preflight_remote_gguf_from_url_with_token(hw, url, filename, total_size_bytes, shard_count, None)
        .await
}

pub async fn preflight_remote_gguf_from_url_with_token(
    hw: &HardwareSnapshot,
    url: &str,
    filename: &str,
    total_size_bytes: u64,
    shard_count: u32,
    bearer_token: Option<&str>,
) -> PreFlightResult {
    let l1 = estimate_remote_fit(hw, filename, total_size_bytes);
    let client = match reqwest::Client::builder()
        .user_agent("OpenLoom/0.1")
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            return fallback_result(l1, 0, format!("HTTP client init failed: {err}"));
        }
    };

    let mut total_fetched = 0u64;
    let mut last_err = String::new();

    for (idx, &step_bytes) in PROBE_STEPS.iter().enumerate() {
        let end_inclusive = (step_bytes - 1) as u64;
        let fetched = match fetch_range_capped(&client, url, end_inclusive, total_size_bytes, bearer_token).await {
            Ok(b) => {
                total_fetched = b.len() as u64;
                b
            }
            Err(reason) => return fallback_result(l1, total_fetched, reason),
        };

        match parse_gguf_reader(
            &mut Cursor::new(&fetched),
            filename,
            total_size_bytes,
            shard_count.max(1),
        ) {
            Ok(meta) => {
                let plan = compute_launch_plan(hw, &meta, None);
                return PreFlightResult {
                    exact_header: true,
                    bytes_fetched: total_fetched,
                    fallback_reason: None,
                    metadata: Some(meta),
                    plan: Some(plan),
                    l1_estimate: l1,
                };
            }
            Err(err) if is_truncated_header_error(&err.to_string()) && idx + 1 < PROBE_STEPS.len() && fetched.len() < PREFLIGHT_MAX_BYTES => {
                last_err = err.to_string();
                continue;
            }
            Err(err) => {
                last_err = err.to_string();
                break;
            }
        }
    }

    fallback_result(
        l1,
        total_fetched,
        format!("Header exceeded 8 MiB cap or invalid: {last_err}"),
    )
}

async fn fetch_range_capped(
    client: &reqwest::Client,
    url: &str,
    end_inclusive: u64,
    total_size_bytes: u64,
    bearer_token: Option<&str>,
) -> Result<Vec<u8>, String> {
    let clamped_end = end_inclusive.min((PREFLIGHT_MAX_BYTES - 1) as u64);
    let range_header = format!("bytes=0-{clamped_end}");
    let mut req = client.get(url).header(RANGE, range_header);
    if let Some(tok) = bearer_token {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Range request failed: {e}"))?;

    match resp.status() {
        StatusCode::PARTIAL_CONTENT => {}
        StatusCode::OK if total_size_bytes > 0 && total_size_bytes <= PREFLIGHT_MAX_BYTES as u64 => {}
        StatusCode::OK => {
            return Err("Upstream server does not support HTTP Range requests".to_string());
        }
        status => {
            return Err(format!("Unexpected HTTP status {status}"));
        }
    }

    let mut buf = Vec::with_capacity((clamped_end + 1) as usize);
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Stream read error: {e}"))?;
        let remaining = PREFLIGHT_MAX_BYTES.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = bytes.len().min(remaining);
        buf.extend_from_slice(&bytes[..take]);
        if buf.len() >= PREFLIGHT_MAX_BYTES {
            break;
        }
    }

    Ok(buf)
}

fn is_truncated_header_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("failed to fill whole buffer")
        || lower.contains("unexpected eof")
        || lower.contains("unexpected end of file")
}

fn fallback_result(
    l1: openloom_core::RemoteFitEstimate,
    bytes_fetched: u64,
    reason: String,
) -> PreFlightResult {
    PreFlightResult {
        exact_header: false,
        bytes_fetched,
        fallback_reason: Some(reason),
        metadata: None,
        plan: None,
        l1_estimate: l1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::planner::GIB;
    use openloom_core::{BackendKind, GpuAdapter};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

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

    fn build_gguf_with_padding(padding_len: usize) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&3u32.to_le_bytes()); // v3
        buf.extend_from_slice(&1u64.to_le_bytes()); // tensor_count = 1
        let kv_count: u64 = if padding_len > 0 { 6 } else { 5 };
        buf.extend_from_slice(&kv_count.to_le_bytes());

        let write_kv_str = |b: &mut Vec<u8>, k: &str, v: &str| {
            b.extend_from_slice(&(k.len() as u64).to_le_bytes());
            b.extend_from_slice(k.as_bytes());
            b.extend_from_slice(&8u32.to_le_bytes());
            b.extend_from_slice(&(v.len() as u64).to_le_bytes());
            b.extend_from_slice(v.as_bytes());
        };
        let write_kv_u32 = |b: &mut Vec<u8>, k: &str, v: u32| {
            b.extend_from_slice(&(k.len() as u64).to_le_bytes());
            b.extend_from_slice(k.as_bytes());
            b.extend_from_slice(&4u32.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        };

        write_kv_str(&mut buf, "general.architecture", "qwen3");
        write_kv_u32(&mut buf, "qwen3.block_count", 32);
        write_kv_u32(&mut buf, "qwen3.context_length", 32768);
        write_kv_u32(&mut buf, "qwen3.embedding_length", 4096);
        write_kv_u32(&mut buf, "qwen3.attention.head_count", 32);
        if padding_len > 0 {
            let pad = "x".repeat(padding_len);
            write_kv_str(&mut buf, "general.description", &pad);
        }

        // Single tensor descriptor
        let tname = "token_embd.weight";
        buf.extend_from_slice(&(tname.len() as u64).to_le_bytes());
        buf.extend_from_slice(tname.as_bytes());
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&4096u64.to_le_bytes());
        buf.extend_from_slice(&151936u64.to_le_bytes());
        buf.extend_from_slice(&12u32.to_le_bytes()); // Q4_K
        buf.extend_from_slice(&0u64.to_le_bytes());
        buf
    }

    async fn spawn_range_server(
        data: Arc<Vec<u8>>,
        support_range: bool,
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut req_buf = vec![0u8; 4096];
                let n = sock.read(&mut req_buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&req_buf[..n]);

                if support_range {
                    if let Some(line) = req
                        .lines()
                        .find(|l| l.to_ascii_lowercase().starts_with("range:"))
                    {
                        let spec = line.split("bytes=").nth(1).unwrap_or("0-0").trim();
                        let mut parts = spec.split('-');
                        let start = parts
                            .next()
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(0);
                        let end = parts
                            .next()
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(data.len().saturating_sub(1))
                            .min(data.len().saturating_sub(1));
                        let slice = &data[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            data.len(),
                            slice.len()
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(slice).await;
                        continue;
                    }
                }

                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = sock.write_all(header.as_bytes()).await;
                let _ = sock.write_all(&data[..data.len().min(64)]).await;
            }
        });
        (format!("http://{addr}/model.gguf"), handle)
    }

    #[tokio::test]
    async fn preflight_succeeds_within_256kib() {
        let data = Arc::new(build_gguf_with_padding(0));
        let (url, srv) = spawn_range_server(data, true).await;
        let res = preflight_remote_gguf_from_url(
            &sample_hw(),
            &url,
            "Qwen3-8B-Q4_K_M.gguf",
            5_000_000_000,
            1,
        )
        .await;
        assert!(res.exact_header);
        assert!(res.bytes_fetched <= PREFLIGHT_INITIAL_BYTES as u64);
        assert!(res.metadata.is_some());
        assert!(res.plan.is_some());
        srv.abort();
    }

    #[tokio::test]
    async fn preflight_expands_from_256kib_to_2mib() {
        let data = Arc::new(build_gguf_with_padding(400 * 1024));
        let (url, srv) = spawn_range_server(data, true).await;
        let res = preflight_remote_gguf_from_url(
            &sample_hw(),
            &url,
            "Qwen3-14B-Q4_K_M.gguf",
            9_000_000_000,
            1,
        )
        .await;
        assert!(res.exact_header);
        assert!(res.bytes_fetched > PREFLIGHT_INITIAL_BYTES as u64);
        assert!(res.bytes_fetched <= PREFLIGHT_STEP2_BYTES as u64);
        assert_eq!(res.metadata.unwrap().block_count, 32);
        srv.abort();
    }

    #[tokio::test]
    async fn preflight_expands_to_8mib_for_large_vocab_headers() {
        let data = Arc::new(build_gguf_with_padding(3 * 1024 * 1024));
        let (url, srv) = spawn_range_server(data, true).await;
        let res = preflight_remote_gguf_from_url(
            &sample_hw(),
            &url,
            "Qwen3-Coder-30B-A3B-Q4_K_M.gguf",
            18_000_000_000,
            1,
        )
        .await;
        assert!(res.exact_header);
        assert!(res.bytes_fetched > PREFLIGHT_STEP2_BYTES as u64);
        assert!(res.bytes_fetched <= PREFLIGHT_MAX_BYTES as u64);
        assert_eq!(res.metadata.unwrap().block_count, 32);
        srv.abort();
    }

    #[tokio::test]
    async fn preflight_falls_back_to_l1_when_server_ignores_range() {
        let data = Arc::new(build_gguf_with_padding(0));
        let (url, srv) = spawn_range_server(data, false).await;
        let res = preflight_remote_gguf_from_url(
            &sample_hw(),
            &url,
            "Qwen3-30B-A3B-Q4_K_M.gguf",
            17_500_000_000,
            1,
        )
        .await;
        assert!(!res.exact_header);
        assert!(res.fallback_reason.is_some());
        assert!(res.bytes_fetched <= PREFLIGHT_MAX_BYTES as u64);
        assert!(res.l1_estimate.is_likely_moe);
        srv.abort();
    }
}
