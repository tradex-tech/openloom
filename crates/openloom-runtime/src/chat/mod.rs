use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use openloom_core::profiles::{match_model_profile, strip_history_thinking};
use openloom_core::{
    AppError, BackendKind, BenchmarkResult, ChatMetrics, MessageRole, ModelProfile,
    SamplingOverrides,
};
use serde_json::{json, Value};
use sysinfo::System;
use tokio::sync::{watch, Mutex};
use uuid::Uuid;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::hardware::query_primary_gpu_vram_usage;
use crate::store::Store;

const MEMORY_SAMPLE_INTERVAL: Duration = Duration::from_millis(500);
const BENCHMARK_PROMPT: &str = "Write a concise Rust function that computes the Fibonacci sequence iteratively with overflow checking, explain its time and space complexity in two bullet points, and provide one unit test verifying the first ten values.";

/// Incrementally splits `<think>...</think>` tags across arbitrary streaming chunk boundaries.
#[derive(Debug, Default)]
pub struct ThinkStreamParser {
    in_think: bool,
    pending: String,
}

impl ThinkStreamParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Consumes a content chunk and returns `(delta_content, delta_thinking)`.
    pub fn push(&mut self, chunk: &str) -> (String, String) {
        self.pending.push_str(chunk);
        let mut out_content = String::new();
        let mut out_think = String::new();

        loop {
            if !self.in_think {
                if let Some(pos) = self.pending.find("<think>") {
                    out_content.push_str(&self.pending[..pos]);
                    self.pending.drain(..pos + "<think>".len());
                    self.in_think = true;
                } else {
                    let keep = partial_suffix_len(&self.pending, "<think>");
                    let emit_len = self.pending.len().saturating_sub(keep);
                    if emit_len > 0 {
                        out_content.push_str(&self.pending[..emit_len]);
                        self.pending.drain(..emit_len);
                    }
                    break;
                }
            } else if let Some(pos) = self.pending.find("</think>") {
                out_think.push_str(&self.pending[..pos]);
                self.pending.drain(..pos + "</think>".len());
                self.in_think = false;
            } else {
                let keep = partial_suffix_len(&self.pending, "</think>");
                let emit_len = self.pending.len().saturating_sub(keep);
                if emit_len > 0 {
                    out_think.push_str(&self.pending[..emit_len]);
                    self.pending.drain(..emit_len);
                }
                break;
            }
        }

        (out_content, out_think)
    }

    /// Flushes any trailing buffered text at end of stream.
    pub fn finish(&mut self) -> (String, String) {
        let rest = std::mem::take(&mut self.pending);
        if self.in_think {
            (String::new(), rest)
        } else {
            (rest, String::new())
        }
    }
}

fn partial_suffix_len(text: &str, tag: &str) -> usize {
    let max_check = text.len().min(tag.len().saturating_sub(1));
    for len in (1..=max_check).rev() {
        if text.is_char_boundary(text.len() - len) && tag.starts_with(&text[text.len() - len..]) {
            return len;
        }
    }
    0
}

fn apply_sampling_overrides(
    base: &ModelProfile,
    overrides: Option<&SamplingOverrides>,
) -> ModelProfile {
    let mut p = base.clone();
    if let Some(ov) = overrides {
        if let Some(v) = ov.temperature {
            p.temperature = v;
        }
        if let Some(v) = ov.top_p {
            p.top_p = v;
        }
        if let Some(v) = ov.top_k {
            p.top_k = v;
        }
        if let Some(v) = ov.min_p {
            p.min_p = v;
        }
        if let Some(v) = ov.repeat_penalty {
            p.repeat_penalty = v;
        }
        if let Some(v) = ov.strip_history_thinking {
            p.strip_history_thinking = v;
        }
    }
    p
}

fn make_auto_title(content: &str) -> String {
    let single_line: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = single_line.chars();
    let prefix: String = chars.by_ref().take(42).collect();
    if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[derive(Debug, Default)]
struct StreamTimings {
    prompt_n: Option<u32>,
    predicted_n: Option<u32>,
    prompt_per_second: Option<f64>,
    predicted_per_second: Option<f64>,
}

impl StreamTimings {
    fn update_from_json(&mut self, val: &Value) {
        let Some(t) = val.get("timings") else {
            return;
        };
        if let Some(v) = t.get("prompt_n").and_then(|v| v.as_u64()) {
            self.prompt_n = Some(v as u32);
        }
        if let Some(v) = t.get("predicted_n").and_then(|v| v.as_u64()) {
            self.predicted_n = Some(v as u32);
        }
        if let Some(v) = t.get("prompt_per_second").and_then(|v| v.as_f64()) {
            if v.is_finite() && v > 0.0 {
                self.prompt_per_second = Some(v);
            }
        }
        if let Some(v) = t.get("predicted_per_second").and_then(|v| v.as_f64()) {
            if v.is_finite() && v > 0.0 {
                self.predicted_per_second = Some(v);
            }
        }
    }
}

fn sample_memory(sys: &mut System, peak_ram_mb: &mut u32, peak_vram_mb: &mut Option<u32>) {
    sys.refresh_memory();
    let ram_mb = (sys.used_memory() / (1024 * 1024)) as u32;
    if ram_mb > *peak_ram_mb {
        *peak_ram_mb = ram_mb;
    }
    if let Some((used_bytes, _budget)) = query_primary_gpu_vram_usage() {
        let vram_mb = (used_bytes / (1024 * 1024)) as u32;
        *peak_vram_mb = Some(peak_vram_mb.map_or(vram_mb, |prev| prev.max(vram_mb)));
    }
}

/// Manages streaming chat generations, `<think>` parsing, abort handles, benchmarks, and telemetry.
#[derive(Clone)]
pub struct ChatService {
    aborts: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    http_client: reqwest::Client,
}

impl Default for ChatService {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatService {
    pub fn new() -> Self {
        let http_client = reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            aborts: Arc::new(Mutex::new(HashMap::new())),
            http_client,
        }
    }

    pub async fn abort_generation(&self, request_id: &str) -> Result<(), AppError> {
        if let Some(tx) = self.aborts.lock().await.get(request_id) {
            let _ = tx.send(true);
        }
        Ok(())
    }

    /// Runs a deterministic quick benchmark against the currently running engine.
    pub async fn run_quick_benchmark(
        &self,
        runtime: &RuntimeController,
    ) -> Result<BenchmarkResult, AppError> {
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Err(AppError::ModelNotLoaded(
                "Start a model before running a benchmark".to_string(),
            ));
        };
        let status = runtime.get_status().await;
        let model_name = status
            .active_model_name
            .unwrap_or_else(|| "openloom-local".to_string());
        let backend = status
            .plan
            .as_ref()
            .map(|p| p.backend)
            .unwrap_or(BackendKind::Cpu);

        let _guard = runtime.acquire_in_flight().await;
        let payload = json!({
            "model": model_name,
            "messages": [{ "role": "user", "content": BENCHMARK_PROMPT }],
            "max_tokens": 64,
            "temperature": 0.0,
            "stream": true,
            "stream_options": { "include_usage": true },
        });

        let mut sys = System::new();
        let mut peak_ram_mb = 0u32;
        let mut peak_vram_mb: Option<u32> = None;
        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let mut last_sample = Instant::now();

        let started = Instant::now();
        let resp = self
            .http_client
            .post(format!("{base_url}/v1/chat/completions"))
            .json(&payload)
            .send()
            .await
            .map_err(|e| AppError::Network(format!("Benchmark request failed: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::Network(format!("Benchmark HTTP error: {e}")))?;

        let mut stream = resp.bytes_stream();
        let mut buffer = String::new();
        let mut first_token_at: Option<Instant> = None;
        let mut last_token_at: Option<Instant> = None;
        let mut prompt_tokens = 0u32;
        let mut completion_tokens = 0u32;
        let mut text_chars = 0usize;
        let mut timings = StreamTimings::default();

        'bench_loop: while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| AppError::Network(e.to_string()))?;
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(data_raw) = line.strip_prefix("data:") else {
                    continue;
                };
                let data_str = data_raw.trim();
                if data_str == "[DONE]" {
                    break 'bench_loop;
                }
                let Ok(val) = serde_json::from_str::<Value>(data_str) else {
                    continue;
                };
                timings.update_from_json(&val);
                if let Some(u) = val.get("usage") {
                    if let Some(pt) = u.get("prompt_tokens").and_then(|v| v.as_u64()) {
                        prompt_tokens = pt as u32;
                    }
                    if let Some(ct) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                        completion_tokens = ct as u32;
                    }
                }
                let piece = val
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let reasoning = val
                    .pointer("/choices/0/delta/reasoning_content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !piece.is_empty() || !reasoning.is_empty() {
                    let now = Instant::now();
                    if first_token_at.is_none() {
                        first_token_at = Some(now);
                    }
                    last_token_at = Some(now);
                    text_chars += piece.len() + reasoning.len();
                }
            }
            if last_sample.elapsed() >= MEMORY_SAMPLE_INTERVAL {
                sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                last_sample = Instant::now();
            }
        }

        sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
        let duration_ms = started.elapsed().as_millis() as u64;
        let ttft_ms = first_token_at
            .map(|t| t.duration_since(started).as_millis() as u64)
            .unwrap_or(duration_ms);
        let final_prompt = timings.prompt_n.unwrap_or(prompt_tokens);
        let final_completion = timings
            .predicted_n
            .or((completion_tokens > 0).then_some(completion_tokens))
            .unwrap_or(((text_chars / 4).max(1)) as u32);
        let prompt_tps = timings.prompt_per_second.unwrap_or_else(|| {
            if final_prompt > 0 && ttft_ms > 0 {
                final_prompt as f64 / (ttft_ms as f64 / 1000.0)
            } else {
                0.0
            }
        });
        let decode_tps = timings.predicted_per_second.unwrap_or_else(|| {
            match (first_token_at, last_token_at) {
                (Some(f), Some(l)) if l > f && final_completion > 1 => {
                    (final_completion - 1) as f64 / l.duration_since(f).as_secs_f64()
                }
                _ => {
                    let gen_s = (duration_ms.saturating_sub(ttft_ms) as f64 / 1000.0).max(0.001);
                    final_completion as f64 / gen_s
                }
            }
        });

        Ok(BenchmarkResult {
            model_name,
            backend,
            prompt_tokens: final_prompt,
            completion_tokens: final_completion,
            ttft_ms,
            prompt_tokens_per_sec: round1(prompt_tps),
            decode_tokens_per_sec: round1(decode_tps),
            peak_vram_mb,
            peak_ram_mb: Some(peak_ram_mb),
        })
    }

    pub async fn send_chat_message(
        &self,
        store: Store,
        runtime: RuntimeController,
        conversation_id: String,
        user_content: String,
        sampling_overrides: Option<SamplingOverrides>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        let conv = store.get_conversation(&conversation_id)?;
        let Some(base_url) = runtime.active_internal_base_url().await else {
            return Err(AppError::ModelNotLoaded(
                "Start a model before sending chat messages".to_string(),
            ));
        };

        let status = runtime.get_status().await;
        let active_model_id = status.active_model_id.clone();
        let active_model_name = status
            .active_model_name
            .clone()
            .unwrap_or_else(|| "openloom-local".to_string());
        let base_profile = status
            .active_profile
            .unwrap_or_else(|| match_model_profile("", &active_model_name));
        let profile = apply_sampling_overrides(&base_profile, sampling_overrides.as_ref());

        // Auto-title conversation on first user message when still using default title.
        if conv.title == "New Chat" && !user_content.trim().is_empty() {
            let auto_title = make_auto_title(&user_content);
            if !auto_title.is_empty() {
                let _ = store.update_conversation(&conversation_id, Some(&auto_title), None);
            }
        }

        // Persist user message before building prompt history.
        store.insert_message(
            &conversation_id,
            MessageRole::User,
            &user_content,
            None,
            active_model_id.as_deref(),
            None,
        )?;

        let history = store.get_messages(&conversation_id)?;
        let mut messages = Vec::new();
        let effective_system_prompt: Option<String> = conv
            .system_prompt
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .or_else(|| {
                conv.project_id
                    .as_deref()
                    .and_then(|pid| store.get_project(pid).ok())
                    .and_then(|p| p.system_prompt)
                    .filter(|s| !s.trim().is_empty())
            });
        if let Some(sys) = effective_system_prompt.as_deref() {
            messages.push(json!({ "role": "system", "content": sys }));
        }
        for msg in &history {
            let content = if msg.role == MessageRole::Assistant && profile.strip_history_thinking {
                strip_history_thinking(&msg.content)
            } else {
                msg.content.clone()
            };
            messages.push(json!({
                "role": msg.role.as_str(),
                "content": content,
            }));
        }

        let mut payload = json!({
            "model": active_model_name,
            "messages": messages,
            "stream": true,
            "stream_options": { "include_usage": true },
            "temperature": profile.temperature,
            "top_p": profile.top_p,
            "top_k": profile.top_k,
            "min_p": profile.min_p,
            "repeat_penalty": profile.repeat_penalty,
        });
        if let Some(max_tok) = sampling_overrides
            .as_ref()
            .and_then(|o| o.max_tokens)
            .filter(|&n| n > 0)
        {
            payload["max_tokens"] = json!(max_tok);
        }

        let request_id = Uuid::new_v4().to_string();
        let (abort_tx, mut abort_rx) = watch::channel(false);
        self.aborts
            .lock()
            .await
            .insert(request_id.clone(), abort_tx);

        let aborts_map = Arc::clone(&self.aborts);
        let req_id_task = request_id.clone();
        let client = self.http_client.clone();
        tokio::spawn(async move {
            let _guard = runtime.acquire_in_flight().await;
            let started = Instant::now();
            let mut first_token_at: Option<Instant> = None;
            let mut last_token_at: Option<Instant> = None;
            let mut full_content = String::new();
            let mut full_thinking = String::new();
            let mut prompt_tokens: u32 = 0;
            let mut completion_tokens: u32 = 0;
            let mut timings = StreamTimings::default();
            let mut parser = ThinkStreamParser::new();

            let mut sys = System::new();
            let mut peak_ram_mb = 0u32;
            let mut peak_vram_mb: Option<u32> = None;
            sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
            let mut last_sample = Instant::now();

            let resp_res = client
                .post(format!("{base_url}/v1/chat/completions"))
                .json(&payload)
                .send()
                .await;

            let resp = match resp_res {
                Ok(r) if r.status().is_success() => r,
                Ok(r) => {
                    let msg = format!("Upstream engine returned HTTP {}", r.status());
                    emit_chat_error(&sink, &req_id_task, AppError::Network(msg));
                    aborts_map.lock().await.remove(&req_id_task);
                    return;
                }
                Err(e) => {
                    emit_chat_error(&sink, &req_id_task, AppError::Network(e.to_string()));
                    aborts_map.lock().await.remove(&req_id_task);
                    return;
                }
            };

            let mut stream = resp.bytes_stream();
            let mut buffer = String::new();
            let mut aborted = false;

            'stream_loop: loop {
                tokio::select! {
                    _ = abort_rx.changed() => {
                        if *abort_rx.borrow() {
                            aborted = true;
                            break 'stream_loop;
                        }
                    }
                    maybe_chunk = stream.next() => {
                        match maybe_chunk {
                            Some(Ok(bytes)) => {
                                buffer.push_str(&String::from_utf8_lossy(&bytes));
                                while let Some(pos) = buffer.find('\n') {
                                    let line = buffer[..pos].trim().to_string();
                                    buffer.drain(..=pos);
                                    let Some(data_raw) = line.strip_prefix("data:") else {
                                        continue;
                                    };
                                    let data_str = data_raw.trim();
                                    if data_str == "[DONE]" {
                                        break 'stream_loop;
                                    }
                                    let Ok(val) = serde_json::from_str::<Value>(data_str) else {
                                        continue;
                                    };
                                    timings.update_from_json(&val);
                                    if let Some(u) = val.get("usage") {
                                        if let Some(pt) = u.get("prompt_tokens").and_then(|v| v.as_u64()) {
                                            prompt_tokens = pt as u32;
                                        }
                                        if let Some(ct) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                                            completion_tokens = ct as u32;
                                        }
                                    }
                                    let reasoning = val
                                        .pointer("/choices/0/delta/reasoning_content")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("");
                                    let content_piece = val
                                        .pointer("/choices/0/delta/content")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("");

                                    let mut emit_c = String::new();
                                    let mut emit_t = String::new();
                                    if !reasoning.is_empty() {
                                        emit_t.push_str(reasoning);
                                    }
                                    if !content_piece.is_empty() {
                                        let (dc, dt) = parser.push(content_piece);
                                        emit_c.push_str(&dc);
                                        emit_t.push_str(&dt);
                                    }
                                    if !emit_c.is_empty() || !emit_t.is_empty() {
                                        let now = Instant::now();
                                        if first_token_at.is_none() {
                                            first_token_at = Some(now);
                                        }
                                        last_token_at = Some(now);
                                        full_content.push_str(&emit_c);
                                        full_thinking.push_str(&emit_t);
                                        sink.emit_json(
                                            "chat://token",
                                            json!({
                                                "requestId": req_id_task,
                                                "deltaContent": emit_c,
                                                "deltaThinking": emit_t,
                                            }),
                                        );
                                    }
                                }
                                if last_sample.elapsed() >= MEMORY_SAMPLE_INTERVAL {
                                    sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);
                                    last_sample = Instant::now();
                                }
                            }
                            Some(Err(e)) => {
                                emit_chat_error(&sink, &req_id_task, AppError::Network(e.to_string()));
                                aborts_map.lock().await.remove(&req_id_task);
                                return;
                            }
                            None => break 'stream_loop,
                        }
                    }
                }
            }

            let (tail_c, tail_t) = parser.finish();
            if !tail_c.is_empty() || !tail_t.is_empty() {
                let now = Instant::now();
                if first_token_at.is_none() {
                    first_token_at = Some(now);
                }
                last_token_at = Some(now);
                full_content.push_str(&tail_c);
                full_thinking.push_str(&tail_t);
                sink.emit_json(
                    "chat://token",
                    json!({
                        "requestId": req_id_task,
                        "deltaContent": tail_c,
                        "deltaThinking": tail_t,
                    }),
                );
            }

            sample_memory(&mut sys, &mut peak_ram_mb, &mut peak_vram_mb);

            let duration_ms = started.elapsed().as_millis() as u64;
            let ttft_val = first_token_at
                .map(|t| t.duration_since(started).as_millis() as u64)
                .unwrap_or(duration_ms);
            let final_prompt_tokens = timings.prompt_n.unwrap_or(prompt_tokens);
            let est_completion = timings
                .predicted_n
                .or((completion_tokens > 0).then_some(completion_tokens))
                .unwrap_or_else(|| {
                    ((full_content.len() + full_thinking.len()) / 4)
                        .max(usize::from(!full_content.is_empty() || !full_thinking.is_empty()))
                        as u32
                });

            let tokens_per_sec = if let Some(pps) = timings.predicted_per_second {
                round1(pps)
            } else if est_completion > 1 {
                match (first_token_at, last_token_at) {
                    (Some(f), Some(l)) if l > f => {
                        let gen_secs = l.duration_since(f).as_secs_f64().max(0.001);
                        round1((est_completion - 1) as f64 / gen_secs)
                    }
                    _ => {
                        let gen_secs =
                            (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
                        round1(est_completion as f64 / gen_secs)
                    }
                }
            } else if est_completion == 1 {
                let gen_secs = (duration_ms.saturating_sub(ttft_val) as f64 / 1000.0).max(0.001);
                round1(1.0 / gen_secs)
            } else {
                0.0
            };

            let prompt_tokens_per_sec = timings.prompt_per_second.map(round1);

            let metrics = ChatMetrics {
                ttft_ms: ttft_val,
                duration_ms,
                prompt_tokens: final_prompt_tokens,
                completion_tokens: est_completion,
                prompt_tokens_per_sec,
                tokens_per_sec,
                peak_vram_mb,
                peak_ram_mb: Some(peak_ram_mb),
            };

            let thinking_opt = if full_thinking.trim().is_empty() {
                None
            } else {
                Some(full_thinking.as_str())
            };
            let msg_id = store
                .insert_message(
                    &conversation_id,
                    MessageRole::Assistant,
                    &full_content,
                    thinking_opt,
                    active_model_id.as_deref(),
                    Some(&metrics),
                )
                .map(|m| m.id)
                .unwrap_or_default();

            if aborted {
                sink.emit_json(
                    "chat://done",
                    json!({ "requestId": req_id_task, "messageId": msg_id, "metrics": metrics, "aborted": true }),
                );
            } else {
                sink.emit_json(
                    "chat://done",
                    json!({ "requestId": req_id_task, "messageId": msg_id, "metrics": metrics }),
                );
            }
            aborts_map.lock().await.remove(&req_id_task);
        });

        Ok(request_id)
    }
}

fn emit_chat_error(sink: &Arc<dyn EventSink>, request_id: &str, err: AppError) {
    sink.emit_json(
        "chat://error",
        json!({ "requestId": request_id, "error": err.to_payload() }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ActiveProcessSlot;
    use crate::events::RecordingEventSink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn think_stream_parser_handles_split_tags_across_chunks() {
        let mut p = ThinkStreamParser::new();
        let mut content = String::new();
        let mut thinking = String::new();

        for chunk in ["<thi", "nk>step 1 ", "step 2</th", "ink>Hello ", "world!"] {
            let (c, t) = p.push(chunk);
            content.push_str(&c);
            thinking.push_str(&t);
        }
        let (fc, ft) = p.finish();
        content.push_str(&fc);
        thinking.push_str(&ft);

        assert_eq!(thinking, "step 1 step 2");
        assert_eq!(content, "Hello world!");
    }

    #[tokio::test]
    async fn done_sentinel_breaks_outer_stream_immediately_on_keep_alive_socket() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Fast\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\" reply\"}}],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":2},\"timings\":{\"prompt_n\":12,\"predicted_n\":24,\"prompt_per_second\":1450.25,\"predicted_per_second\":118.64}}\n\n",
                "data: [DONE]\n\n"
            );
            // Intentionally send chunked/no Connection: close and hold socket open 5 seconds!
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n",
                body.len()
            );
            let _ = sock.write_all(header.as_bytes()).await;
            let _ = sock.flush().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let store = Store::open_in_memory().unwrap();
        let conv = store.create_conversation(None, None, None, None).unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("Qwen-Test", format!("http://{addr}"))
            .await;
        let sink = Arc::new(RecordingEventSink::new());
        let chat = ChatService::new();

        let started = Instant::now();
        let _req_id = chat
            .send_chat_message(
                store.clone(),
                runtime,
                conv.id.clone(),
                "Hello keep alive test".to_string(),
                None,
                sink.clone(),
            )
            .await
            .unwrap();

        let mut done_event = None;
        for _ in 0..40 {
            let events = sink.events_named("chat://done");
            if let Some(ev) = events.first() {
                done_event = Some(ev.clone());
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let elapsed = started.elapsed();
        let done = done_event.expect("chat://done should fire immediately on [DONE]");
        assert!(
            elapsed < Duration::from_millis(1200),
            "expected immediate close on [DONE], took {elapsed:?}"
        );
        assert_eq!(done["metrics"]["tokensPerSec"], 118.6);
        assert_eq!(done["metrics"]["promptTokensPerSec"], 1450.3);
        assert_eq!(done["metrics"]["promptTokens"], 12);
        assert_eq!(done["metrics"]["completionTokens"], 24);
        assert_eq!(
            store.get_conversation(&conv.id).unwrap().title,
            "Hello keep alive test"
        );

        srv.abort();
    }
}
