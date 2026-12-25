use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::AppError;
use reqwest::header::{CONTENT_RANGE, ETAG, RANGE};
use reqwest::{StatusCode, Url};
use tokio::sync::RwLock;

pub const DEFAULT_DOWNLOAD_CONCURRENCY: usize = 8;
pub const DEFAULT_CHUNK_SIZE: u64 = 16 * 1024 * 1024; // 16 MiB
pub const MULTI_CONN_MIN_BYTES: u64 = 16 * 1024 * 1024; // 16 MiB

const WRITE_BUF_SIZE: usize = 256 * 1024;
const MAX_CHUNK_RETRIES: u32 = 5;
const PROGRESS_TICK: Duration = Duration::from_millis(200);
const PERSIST_TICK: Duration = Duration::from_secs(1);

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub resolved_url: String,
    pub total_bytes: u64,
    pub supports_range: bool,
    pub etag: Option<String>,
    pub same_origin: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct ChunkedConfig {
    pub concurrency: usize,
    pub chunk_size: u64,
    pub min_size_for_parallel: u64,
}

impl Default for ChunkedConfig {
    fn default() -> Self {
        Self {
            concurrency: DEFAULT_DOWNLOAD_CONCURRENCY,
            chunk_size: DEFAULT_CHUNK_SIZE,
            min_size_for_parallel: MULTI_CONN_MIN_BYTES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkedControl {
    Continue,
    Pause,
    Cancel,
}

#[derive(Debug, Clone)]
pub enum ChunkedOutcome {
    Completed {
        total_bytes: u64,
    },
    Paused {
        downloaded_bytes: u64,
        total_bytes: u64,
        completed_chunks: Vec<u32>,
        etag: Option<String>,
    },
    Cancelled,
}

/// Builds a keep-alive HTTP client optimized for multi-connection CDN downloads.
/// Uses `read_timeout` instead of a total-request timeout so multi-GB downloads never abort prematurely.
pub fn build_accelerated_client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .user_agent("OpenLoom/0.2")
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .pool_max_idle_per_host(16)
        .tcp_nodelay(true)
        .build()
        .map_err(|e| AppError::Network(e.to_string()))
}

fn is_same_origin(origin_url: &str, resolved_url: &str) -> bool {
    let Ok(a) = Url::parse(origin_url) else {
        return false;
    };
    let Ok(b) = Url::parse(resolved_url) else {
        return false;
    };
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let (_, total_part) = header_val.rsplit_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

/// Probes a remote URL with a 1-byte Range request, resolving redirects (CDN URL),
/// total size, ETag, and whether multi-connection Range downloads are supported.
pub async fn probe_remote_file(
    client: &reqwest::Client,
    url: &str,
    bearer_token: Option<&str>,
) -> Result<ProbeResult, AppError> {
    let mut req = client.get(url).header(RANGE, "bytes=0-0");
    if let Some(tok) = bearer_token.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(tok);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Download probe failed for {url}: {e}")))?;

    let status = resp.status();
    let resolved_url = resp.url().to_string();
    let same_origin = is_same_origin(url, &resolved_url);
    let etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    match status {
        StatusCode::PARTIAL_CONTENT => {
            let total_bytes = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range_total)
                .unwrap_or(0);
            Ok(ProbeResult {
                resolved_url,
                total_bytes,
                supports_range: total_bytes > 0,
                etag,
                same_origin,
            })
        }
        StatusCode::OK => Ok(ProbeResult {
            resolved_url,
            total_bytes: resp.content_length().unwrap_or(0),
            supports_range: false,
            etag,
            same_origin,
        }),
        _ => Err(AppError::Network(format!(
            "Unexpected HTTP status {status} probing {url}"
        ))),
    }
}

fn chunk_bounds(chunk_idx: u32, total_bytes: u64, chunk_size: u64) -> (u64, u64) {
    let start = (chunk_idx as u64).saturating_mul(chunk_size);
    let end = start
        .saturating_add(chunk_size)
        .saturating_sub(1)
        .min(total_bytes.saturating_sub(1));
    (start, end)
}

/// Computes total unique completed bytes for a list of chunk indices, handling a shorter last chunk.
pub fn completed_bytes_for_chunks(completed: &[u32], total_bytes: u64, chunk_size: u64) -> u64 {
    if total_bytes == 0 || chunk_size == 0 {
        return 0;
    }
    let num_chunks = total_bytes.div_ceil(chunk_size);
    let mut seen = HashSet::with_capacity(completed.len());
    let mut sum = 0u64;
    for &idx in completed {
        if (idx as u64) < num_chunks && seen.insert(idx) {
            let (start, end) = chunk_bounds(idx, total_bytes, chunk_size);
            if end >= start {
                sum = sum.saturating_add(end - start + 1);
            }
        }
    }
    sum
}

fn write_at(file: &Arc<Mutex<File>>, offset: u64, data: &[u8]) -> Result<(), AppError> {
    let mut guard = file
        .lock()
        .map_err(|_| AppError::Internal("Download file lock poisoned".to_string()))?;
    guard.seek(SeekFrom::Start(offset))?;
    guard.write_all(data)?;
    Ok(())
}

/// Downloads a remote file into a pre-allocated `.part` file using dynamic work-stealing
/// multi-connection HTTP Range requests with chunk-level resume and 429 automatic backoff.
#[allow(clippy::too_many_arguments)]
pub async fn download_chunked_to_part<FControl, FProgress, FPersist>(
    client: &reqwest::Client,
    origin_url: &str,
    probe: &ProbeResult,
    bearer_token: Option<&str>,
    part_path: &Path,
    config: ChunkedConfig,
    initial_completed: &[u32],
    check_control: FControl,
    on_progress: FProgress,
    on_persist: FPersist,
) -> Result<ChunkedOutcome, AppError>
where
    FControl: Fn() -> ChunkedControl + Send + Sync + 'static,
    FProgress: Fn(u64, u64, u64) + Send + Sync + 'static,
    FPersist: Fn(u64, Vec<u32>, Option<String>) + Send + Sync + 'static,
{
    let total_bytes = probe.total_bytes;
    let chunk_size = config.chunk_size.max(1024);
    let num_chunks = total_bytes.div_ceil(chunk_size);
    if num_chunks == 0 || num_chunks > u32::MAX as u64 {
        return Err(AppError::InvalidArgument(
            "Invalid chunk count for download".to_string(),
        ));
    }

    if let Some(parent) = part_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(part_path)?;
    if file.metadata()?.len() != total_bytes {
        file.set_len(total_bytes)?;
    }
    let shared_file = Arc::new(Mutex::new(file));

    let mut completed_init_set = HashSet::new();
    let mut pending_vec = VecDeque::new();
    for idx in 0..num_chunks as u32 {
        if initial_completed.contains(&idx) {
            completed_init_set.insert(idx);
        } else {
            pending_vec.push_back(idx);
        }
    }

    let init_completed_bytes =
        completed_bytes_for_chunks(initial_completed, total_bytes, chunk_size);
    let pending_len = pending_vec.len();
    if pending_len == 0 {
        on_progress(total_bytes, total_bytes, 0);
        return Ok(ChunkedOutcome::Completed { total_bytes });
    }

    let requested_concurrency = config.concurrency.clamp(1, 12);
    let worker_count = requested_concurrency.min(pending_len).max(1);

    let pending = Arc::new(Mutex::new(pending_vec));
    let completed_set = Arc::new(Mutex::new(completed_init_set));
    let completed_bytes = Arc::new(AtomicU64::new(init_completed_bytes));
    let in_flight_bytes = Arc::new(AtomicU64::new(0));
    let session_downloaded = Arc::new(AtomicU64::new(0));
    let active_url = Arc::new(RwLock::new((probe.resolved_url.clone(), probe.same_origin)));
    let active_workers_limit = Arc::new(AtomicUsize::new(requested_concurrency));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let first_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

    let check_control = Arc::new(check_control);
    let on_progress = Arc::new(on_progress);
    let on_persist = Arc::new(on_persist);
    let origin_url_arc = Arc::new(origin_url.to_string());
    let token_arc = Arc::new(
        bearer_token
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    );
    let etag_arc = Arc::new(probe.etag.clone());
    let started = Instant::now();

    // Progress & periodic sidecar persistence ticker
    let ticker_handle = {
        let completed_bytes = Arc::clone(&completed_bytes);
        let in_flight_bytes = Arc::clone(&in_flight_bytes);
        let session_downloaded = Arc::clone(&session_downloaded);
        let completed_set = Arc::clone(&completed_set);
        let stop_flag = Arc::clone(&stop_flag);
        let on_progress = Arc::clone(&on_progress);
        let on_persist = Arc::clone(&on_persist);
        let etag_arc = Arc::clone(&etag_arc);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(PROGRESS_TICK);
            let mut last_persist = Instant::now();
            loop {
                interval.tick().await;
                if stop_flag.load(Ordering::SeqCst) {
                    break;
                }
                let done = completed_bytes
                    .load(Ordering::Relaxed)
                    .saturating_add(in_flight_bytes.load(Ordering::Relaxed))
                    .min(total_bytes);
                let elapsed = started.elapsed().as_secs_f64().max(0.001);
                let speed = (session_downloaded.load(Ordering::Relaxed) as f64 / elapsed) as u64;
                on_progress(done, total_bytes, speed);

                if last_persist.elapsed() >= PERSIST_TICK {
                    last_persist = Instant::now();
                    let snapshot_chunks: Vec<u32> = completed_set
                        .lock()
                        .map(|g| {
                            let mut v: Vec<u32> = g.iter().copied().collect();
                            v.sort_unstable();
                            v
                        })
                        .unwrap_or_default();
                    let persisted_bytes = completed_bytes.load(Ordering::Relaxed);
                    on_persist(persisted_bytes, snapshot_chunks, (*etag_arc).clone());
                }
            }
        })
    };

    let mut handles = Vec::with_capacity(worker_count);
    for worker_id in 0..worker_count {
        let client = client.clone();
        let origin_url_arc = Arc::clone(&origin_url_arc);
        let token_arc = Arc::clone(&token_arc);
        let shared_file = Arc::clone(&shared_file);
        let pending = Arc::clone(&pending);
        let completed_set = Arc::clone(&completed_set);
        let completed_bytes = Arc::clone(&completed_bytes);
        let in_flight_bytes = Arc::clone(&in_flight_bytes);
        let session_downloaded = Arc::clone(&session_downloaded);
        let active_url = Arc::clone(&active_url);
        let active_workers_limit = Arc::clone(&active_workers_limit);
        let stop_flag = Arc::clone(&stop_flag);
        let first_error = Arc::clone(&first_error);
        let check_control = Arc::clone(&check_control);

        handles.push(tokio::spawn(async move {
            loop {
                if stop_flag.load(Ordering::SeqCst) || check_control() != ChunkedControl::Continue {
                    stop_flag.store(true, Ordering::SeqCst);
                    break;
                }

                // Honor dynamic 429 throttle limit without killing the worker permanently.
                if worker_id >= active_workers_limit.load(Ordering::Relaxed) {
                    let has_work = pending.lock().map(|q| !q.is_empty()).unwrap_or(false);
                    if !has_work {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    continue;
                }

                let next_chunk = pending.lock().ok().and_then(|mut q| q.pop_front());
                let Some(chunk_idx) = next_chunk else {
                    break;
                };

                let (start, end) = chunk_bounds(chunk_idx, total_bytes, chunk_size);
                let expected_len = end - start + 1;
                let mut succeeded = false;
                let mut last_err = String::new();

                for attempt in 0..=MAX_CHUNK_RETRIES {
                    if stop_flag.load(Ordering::SeqCst)
                        || check_control() != ChunkedControl::Continue
                    {
                        stop_flag.store(true, Ordering::SeqCst);
                        break;
                    }

                    let (url, same_origin) = active_url.read().await.clone();
                    let mut req = client
                        .get(&url)
                        .header(RANGE, format!("bytes={start}-{end}"));
                    if same_origin {
                        if let Some(ref tok) = *token_arc {
                            req = req.bearer_auth(tok);
                        }
                    }

                    let resp = match req.send().await {
                        Ok(r) => r,
                        Err(e) => {
                            last_err = format!("Chunk {chunk_idx} request error: {e}");
                            sleep_with_control(
                                Duration::from_millis(400u64 << attempt.min(4)),
                                &stop_flag,
                                &*check_control,
                            )
                            .await;
                            continue;
                        }
                    };

                    let status = resp.status();
                    if status == StatusCode::TOO_MANY_REQUESTS
                        || status == StatusCode::SERVICE_UNAVAILABLE
                    {
                        // Halve active concurrency down to min 2 on upstream throttling.
                        let cur = active_workers_limit.load(Ordering::Relaxed);
                        let next_lim = (cur / 2).max(2);
                        active_workers_limit.store(next_lim, Ordering::Relaxed);
                        last_err = format!("HTTP {status} throttling on chunk {chunk_idx}");
                        sleep_with_control(
                            Duration::from_millis(500u64 << attempt.min(4)),
                            &stop_flag,
                            &*check_control,
                        )
                        .await;
                        continue;
                    }

                    if (status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN)
                        && !same_origin
                    {
                        // Signed CDN URL likely expired; re-probe origin URL once and retry.
                        if let Ok(new_probe) =
                            probe_remote_file(&client, &origin_url_arc, token_arc.as_deref()).await
                        {
                            *active_url.write().await =
                                (new_probe.resolved_url, new_probe.same_origin);
                            last_err = format!("Expired CDN URL refreshed (HTTP {status})");
                            continue;
                        }
                    }

                    if status != StatusCode::PARTIAL_CONTENT
                        && !(status == StatusCode::OK && start == 0 && expected_len == total_bytes)
                    {
                        last_err = format!("Unexpected HTTP {status} for chunk {chunk_idx}");
                        sleep_with_control(
                            Duration::from_millis(400u64 << attempt.min(4)),
                            &stop_flag,
                            &*check_control,
                        )
                        .await;
                        continue;
                    }

                    let mut stream = resp.bytes_stream();
                    let mut buf = Vec::with_capacity(WRITE_BUF_SIZE);
                    let mut written = 0u64;
                    let mut chunk_in_flight = 0u64;
                    let mut stream_err: Option<String> = None;
                    let mut interrupted = false;

                    while let Some(item) = stream.next().await {
                        if stop_flag.load(Ordering::SeqCst)
                            || check_control() != ChunkedControl::Continue
                        {
                            stop_flag.store(true, Ordering::SeqCst);
                            interrupted = true;
                            break;
                        }
                        match item {
                            Ok(bytes) => {
                                let room = expected_len.saturating_sub(written) as usize;
                                if room == 0 {
                                    break;
                                }
                                let take = bytes.len().min(room);
                                buf.extend_from_slice(&bytes[..take]);
                                let n = take as u64;
                                written = written.saturating_add(n);
                                chunk_in_flight = chunk_in_flight.saturating_add(n);
                                in_flight_bytes.fetch_add(n, Ordering::Relaxed);
                                session_downloaded.fetch_add(n, Ordering::Relaxed);

                                if buf.len() >= WRITE_BUF_SIZE {
                                    let write_offset = start + written - buf.len() as u64;
                                    if let Err(e) = write_at(&shared_file, write_offset, &buf) {
                                        stream_err = Some(e.to_string());
                                        break;
                                    }
                                    buf.clear();
                                }
                            }
                            Err(e) => {
                                stream_err = Some(format!("Chunk {chunk_idx} stream error: {e}"));
                                break;
                            }
                        }
                    }

                    if !interrupted && stream_err.is_none() && !buf.is_empty() {
                        let write_offset = start + written - buf.len() as u64;
                        if let Err(e) = write_at(&shared_file, write_offset, &buf) {
                            stream_err = Some(e.to_string());
                        }
                        buf.clear();
                    }

                    if !interrupted && stream_err.is_none() && written == expected_len {
                        // Move bytes cleanly from in-flight to completed.
                        in_flight_bytes.fetch_sub(chunk_in_flight, Ordering::Relaxed);
                        completed_bytes.fetch_add(expected_len, Ordering::Relaxed);
                        if let Ok(mut g) = completed_set.lock() {
                            g.insert(chunk_idx);
                        }
                        succeeded = true;
                        break;
                    }

                    // Roll back in-flight counter so retries never double-count progress.
                    in_flight_bytes.fetch_sub(chunk_in_flight, Ordering::Relaxed);
                    if interrupted {
                        break;
                    }
                    last_err = stream_err.unwrap_or_else(|| {
                        format!(
                            "Incomplete chunk {chunk_idx}: received {written}/{expected_len} bytes"
                        )
                    });
                    sleep_with_control(
                        Duration::from_millis(400u64 << attempt.min(4)),
                        &stop_flag,
                        &*check_control,
                    )
                    .await;
                }

                if stop_flag.load(Ordering::SeqCst) {
                    if !succeeded {
                        if let Ok(mut q) = pending.lock() {
                            q.push_front(chunk_idx);
                        }
                    }
                    break;
                }

                if !succeeded {
                    if let Ok(mut err_g) = first_error.lock() {
                        if err_g.is_none() {
                            *err_g = Some(if last_err.is_empty() {
                                format!("Failed downloading chunk {chunk_idx}")
                            } else {
                                last_err
                            });
                        }
                    }
                    stop_flag.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    stop_flag.store(true, Ordering::SeqCst);
    ticker_handle.abort();

    if let Ok(mut guard) = shared_file.lock() {
        let _ = guard.flush();
    }

    let final_chunks: Vec<u32> = completed_set
        .lock()
        .map(|g| {
            let mut v: Vec<u32> = g.iter().copied().collect();
            v.sort_unstable();
            v
        })
        .unwrap_or_default();
    let final_done = completed_bytes.load(Ordering::Relaxed);

    let ctrl_now = check_control();
    if ctrl_now == ChunkedControl::Cancel {
        return Ok(ChunkedOutcome::Cancelled);
    }
    if ctrl_now == ChunkedControl::Pause {
        on_persist(final_done, final_chunks.clone(), (*etag_arc).clone());
        return Ok(ChunkedOutcome::Paused {
            downloaded_bytes: final_done,
            total_bytes,
            completed_chunks: final_chunks,
            etag: (*etag_arc).clone(),
        });
    }

    if let Some(err_msg) = first_error.lock().ok().and_then(|mut g| g.take()) {
        on_persist(final_done, final_chunks, (*etag_arc).clone());
        return Err(AppError::Network(err_msg));
    }

    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    let speed = (session_downloaded.load(Ordering::Relaxed) as f64 / elapsed) as u64;
    on_progress(total_bytes, total_bytes, speed);

    Ok(ChunkedOutcome::Completed { total_bytes })
}

async fn sleep_with_control<F>(dur: Duration, stop_flag: &AtomicBool, check_control: &F)
where
    F: Fn() -> ChunkedControl,
{
    let deadline = Instant::now() + dur;
    while Instant::now() < deadline {
        if stop_flag.load(Ordering::SeqCst) || check_control() != ChunkedControl::Continue {
            stop_flag.store(true, Ordering::SeqCst);
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn parse_range(req: &str, total: usize) -> Option<(usize, usize)> {
        let line = req
            .lines()
            .find(|l| l.to_ascii_lowercase().starts_with("range:"))?;
        let spec = line.split("bytes=").nth(1)?.trim();
        let (s, e) = spec.split_once('-')?;
        let start = s.trim().parse::<usize>().ok()?;
        let end = if e.trim().is_empty() {
            total.saturating_sub(1)
        } else {
            e.trim().parse::<usize>().ok()?.min(total.saturating_sub(1))
        };
        Some((start, end))
    }

    async fn spawn_range_server(
        payload: Vec<u8>,
        fail_429_once: bool,
    ) -> (
        std::net::SocketAddr,
        Arc<Mutex<Vec<(usize, usize)>>>,
        tokio::task::JoinHandle<()>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let data = Arc::new(payload);
        let seen_ranges = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen_ranges);
        let hit_429 = Arc::new(AtomicBool::new(!fail_429_once));

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let data = Arc::clone(&data);
                let seen = Arc::clone(&seen_clone);
                let hit_429 = Arc::clone(&hit_429);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    loop {
                        let Ok(n) = sock.read(&mut buf).await else {
                            break;
                        };
                        if n == 0 {
                            break;
                        }
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let total = data.len();
                        let range = parse_range(&req, total);
                        if let Some((start, end)) = range {
                            if !(start == 0 && end == 0) {
                                if !hit_429.swap(true, Ordering::SeqCst) {
                                    let resp = "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                                    let _ = sock.write_all(resp.as_bytes()).await;
                                    break;
                                }
                                if let Ok(mut g) = seen.lock() {
                                    g.push((start, end));
                                }
                            }
                            let slice = &data[start..=end];
                            let header = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {}\r\nETag: \"test-etag\"\r\nConnection: close\r\n\r\n",
                                slice.len()
                            );
                            let _ = sock.write_all(header.as_bytes()).await;
                            let _ = sock.write_all(slice).await;
                            break;
                        }
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
                        );
                        let _ = sock.write_all(header.as_bytes()).await;
                        let _ = sock.write_all(&data).await;
                        break;
                    }
                });
            }
        });

        (addr, seen_ranges, handle)
    }

    #[tokio::test]
    async fn multi_connection_chunked_download_reassembles_exact_bytes_and_uses_parallel_ranges() {
        let dir = std::env::temp_dir().join(format!("openloom_chunked_par_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let part = dir.join("file.gguf.part");
        let payload: Vec<u8> = (0..65_536u32).map(|i| ((i * 37) % 251) as u8).collect();
        let (addr, seen_ranges, srv) = spawn_range_server(payload.clone(), false).await;
        let url = format!("http://{addr}/file.gguf");

        let client = build_accelerated_client().unwrap();
        let probe = probe_remote_file(&client, &url, None).await.unwrap();
        assert!(probe.supports_range);
        assert_eq!(probe.total_bytes, payload.len() as u64);

        let outcome = download_chunked_to_part(
            &client,
            &url,
            &probe,
            None,
            &part,
            ChunkedConfig {
                concurrency: 4,
                chunk_size: 4096,
                min_size_for_parallel: 8192,
            },
            &[],
            || ChunkedControl::Continue,
            |_, _, _| {},
            |_, _, _| {},
        )
        .await
        .unwrap();

        assert!(matches!(outcome, ChunkedOutcome::Completed { total_bytes } if total_bytes == payload.len() as u64));
        assert_eq!(fs::read(&part).unwrap(), payload);
        assert!(seen_ranges.lock().unwrap().len() >= 4);

        srv.abort();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn chunked_download_resumes_only_missing_chunks_from_sidecar() {
        let dir = std::env::temp_dir().join(format!("openloom_chunked_res_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let part = dir.join("file.gguf.part");
        let payload: Vec<u8> = (0..16_384u32).map(|i| ((i * 19 + 7) % 251) as u8).collect();

        // Pre-populate chunks 0 (0..4096) and 2 (8192..12288), leaving 1 and 3 empty.
        let mut partial = vec![0u8; payload.len()];
        partial[0..4096].copy_from_slice(&payload[0..4096]);
        partial[8192..12288].copy_from_slice(&payload[8192..12288]);
        fs::write(&part, &partial).unwrap();

        let (addr, seen_ranges, srv) = spawn_range_server(payload.clone(), false).await;
        let url = format!("http://{addr}/file.gguf");
        let client = build_accelerated_client().unwrap();
        let probe = probe_remote_file(&client, &url, None).await.unwrap();

        let outcome = download_chunked_to_part(
            &client,
            &url,
            &probe,
            None,
            &part,
            ChunkedConfig {
                concurrency: 4,
                chunk_size: 4096,
                min_size_for_parallel: 8192,
            },
            &[0, 2],
            || ChunkedControl::Continue,
            |_, _, _| {},
            |_, _, _| {},
        )
        .await
        .unwrap();

        assert!(matches!(outcome, ChunkedOutcome::Completed { .. }));
        assert_eq!(fs::read(&part).unwrap(), payload);
        let mut ranges = seen_ranges.lock().unwrap().clone();
        ranges.sort_unstable();
        assert_eq!(ranges, vec![(4096, 8191), (12288, 16383)]);

        srv.abort();
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn chunked_download_handles_429_backoff_and_succeeds() {
        let dir = std::env::temp_dir().join(format!("openloom_chunked_429_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let part = dir.join("file.gguf.part");
        let payload: Vec<u8> = (0..16_384u32).map(|i| (i % 253) as u8).collect();
        let (addr, _seen, srv) = spawn_range_server(payload.clone(), true).await;
        let url = format!("http://{addr}/file.gguf");

        let client = build_accelerated_client().unwrap();
        let probe = probe_remote_file(&client, &url, None).await.unwrap();

        let outcome = download_chunked_to_part(
            &client,
            &url,
            &probe,
            None,
            &part,
            ChunkedConfig {
                concurrency: 4,
                chunk_size: 4096,
                min_size_for_parallel: 8192,
            },
            &[],
            || ChunkedControl::Continue,
            |_, _, _| {},
            |_, _, _| {},
        )
        .await
        .unwrap();

        assert!(matches!(outcome, ChunkedOutcome::Completed { .. }));
        assert_eq!(fs::read(&part).unwrap(), payload);

        srv.abort();
        let _ = fs::remove_dir_all(&dir);
    }
}
