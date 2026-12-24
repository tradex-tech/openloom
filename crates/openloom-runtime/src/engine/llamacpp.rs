use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use openloom_core::planner::build_llama_cli_args;
use openloom_core::planner::oom::{classify_oom, downgrade_plan};
use openloom_core::{AppError, EngineKind, GgufMetadata, LaunchPlan};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::engine::job::ChildJobGuard;
use crate::engine::{FailureKind, InferenceEngine, RunningEngineProcess};
use crate::events::EventSink;

const MAX_STDERR_LINES: usize = 200;
const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(250);
const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(120);
const WARMUP_TIMEOUT: Duration = Duration::from_secs(15);

pub struct LlamaCppEngine {
    startup_timeout: Duration,
}

impl LlamaCppEngine {
    pub fn new() -> Self {
        Self {
            startup_timeout: DEFAULT_STARTUP_TIMEOUT,
        }
    }

    pub fn with_timeout(startup_timeout: Duration) -> Self {
        Self { startup_timeout }
    }
}

impl Default for LlamaCppEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Pure helper stripping `--cache-reuse <val>` when falling back on older `llama.cpp` builds.
pub fn strip_cache_reuse_flag(args: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--cache-reuse" {
            skip_next = true;
            continue;
        }
        out.push(arg);
    }
    out
}

#[async_trait]
impl InferenceEngine for LlamaCppEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::LlamaCpp
    }

    fn build_args(
        &self,
        plan: &LaunchPlan,
        model_path: &str,
        bind_host: &str,
        bind_port: u16,
        drop_cache_reuse: bool,
    ) -> Vec<String> {
        let args = build_llama_cli_args(plan, model_path, bind_host, bind_port);
        if drop_cache_reuse {
            strip_cache_reuse_flag(args)
        } else {
            args
        }
    }

    async fn start(
        &self,
        binary_path: &Path,
        args: &[String],
        bind_port: u16,
        sink: Arc<dyn EventSink>,
    ) -> Result<RunningEngineProcess, AppError> {
        if !binary_path.exists() {
            return Err(AppError::EngineNotFound(format!(
                "Engine binary not found: {}",
                binary_path.display()
            )));
        }

        let mut cmd = Command::new(binary_path);
        cmd.args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::EngineStartFailed(format!("Failed to spawn llama-server: {e}")))?;
        let pid = child.id();
        let job_guard = pid.and_then(ChildJobGuard::attach);

        let stderr_tail: Arc<Mutex<VecDeque<String>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(MAX_STDERR_LINES)));
        let log_task = child.stderr.take().map(|stderr| {
            let tail = Arc::clone(&stderr_tail);
            let sink_clone = Arc::clone(&sink);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let level = if line.to_ascii_lowercase().contains("error") {
                        "error"
                    } else if line.to_ascii_lowercase().contains("warn") {
                        "warn"
                    } else {
                        "info"
                    };
                    if let Ok(mut buf) = tail.lock() {
                        if buf.len() >= MAX_STDERR_LINES {
                            buf.pop_front();
                        }
                        buf.push_back(line.clone());
                    }
                    sink_clone.emit_json(
                        "runtime://log",
                        json!({ "line": line, "level": level }),
                    );
                }
            })
        });

        let mut proc = RunningEngineProcess {
            kind: EngineKind::LlamaCpp,
            pid,
            port: bind_port,
            child,
            job_guard,
            stderr_tail,
            log_task,
        };

        let health_url = format!("http://127.0.0.1:{bind_port}/health");
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let deadline = Instant::now() + self.startup_timeout;

        loop {
            if let Ok(Some(status)) = proc.child.try_wait() {
                // Wait briefly for stderr reader to flush final lines.
                tokio::time::sleep(Duration::from_millis(80)).await;
                let tail = proc.tail_text();
                return match self.classify_failure(&tail) {
                    FailureKind::Oom => Err(AppError::EngineOom(tail)),
                    FailureKind::UnsupportedFlag(flag) => {
                        Err(AppError::EngineStartFailed(format!("unsupported flag: {flag}\n{tail}")))
                    }
                    FailureKind::Other(_) => Err(AppError::EngineStartFailed(format!(
                        "llama-server exited with status {status}: {tail}"
                    ))),
                };
            }

            if let Ok(resp) = client.get(&health_url).send().await {
                if resp.status().is_success() {
                    // Best-effort silent 1-token warmup to trigger GPU shader compilation during load.
                    run_silent_warmup(bind_port, &sink).await;
                    return Ok(proc);
                }
            }

            if Instant::now() >= deadline {
                let tail = proc.tail_text();
                let _ = self.stop(proc).await;
                return Err(AppError::EngineStartFailed(format!(
                    "Timed out waiting for /health on port {bind_port}: {tail}"
                )));
            }

            tokio::time::sleep(HEALTH_POLL_INTERVAL).await;
        }
    }

    fn classify_failure(&self, stderr_tail: &str) -> FailureKind {
        let lower = stderr_tail.to_ascii_lowercase();
        if lower.contains("--cache-reuse")
            && (lower.contains("unknown")
                || lower.contains("invalid")
                || lower.contains("unrecognized")
                || lower.contains("unsupported"))
        {
            return FailureKind::UnsupportedFlag("--cache-reuse".to_string());
        }
        if classify_oom(stderr_tail) {
            return FailureKind::Oom;
        }
        FailureKind::Other(stderr_tail.to_string())
    }
}

async fn run_silent_warmup(bind_port: u16, sink: &Arc<dyn EventSink>) {
    let warmup_started = Instant::now();
    let warmup_client = match reqwest::Client::builder().timeout(WARMUP_TIMEOUT).build() {
        Ok(c) => c,
        Err(_) => return,
    };
    let url = format!("http://127.0.0.1:{bind_port}/v1/chat/completions");
    let body = json!({
        "model": "warmup",
        "messages": [{ "role": "user", "content": "." }],
        "max_tokens": 4,
        "temperature": 0.0,
        "stream": false
    });
    match warmup_client.post(&url).json(&body).send().await {
        Ok(_) => {
            let ms = warmup_started.elapsed().as_millis();
            sink.emit_json(
                "runtime://log",
                json!({
                    "line": format!("Engine warmup completed in {ms} ms"),
                    "level": "info"
                }),
            );
        }
        Err(err) => {
            tracing::debug!(error = %err, "Silent warmup skipped or timed out");
        }
    }
}

/// Starts an engine using the initial plan, automatically:
/// - stripping `--cache-reuse` once if an older `llama.cpp` build rejects it, and
/// - downgrading up to 2 times via `downgrade_plan` on OOM failures (`runtime://fallback`).
#[allow(clippy::too_many_arguments)]
pub async fn start_with_oom_fallback(
    engine: &dyn InferenceEngine,
    binary_path: &Path,
    model_path: &str,
    meta: &GgufMetadata,
    initial_plan: &LaunchPlan,
    bind_host: &str,
    bind_port: u16,
    sink: Arc<dyn EventSink>,
) -> Result<(RunningEngineProcess, LaunchPlan), AppError> {
    let mut current_plan = initial_plan.clone();
    let mut drop_cache_reuse = false;

    loop {
        let args = engine.build_args(
            &current_plan,
            model_path,
            bind_host,
            bind_port,
            drop_cache_reuse,
        );
        match engine
            .start(binary_path, &args, bind_port, Arc::clone(&sink))
            .await
        {
            Ok(proc) => return Ok((proc, current_plan)),
            Err(err) => {
                let err_text = err.to_string();
                let kind = match &err {
                    AppError::EngineOom(_) => FailureKind::Oom,
                    _ => engine.classify_failure(&err_text),
                };

                match kind {
                    FailureKind::UnsupportedFlag(flag) if flag == "--cache-reuse" && !drop_cache_reuse => {
                        drop_cache_reuse = true;
                        sink.emit_json(
                            "runtime://log",
                            json!({
                                "line": "Older llama.cpp build does not support --cache-reuse; retrying without it.",
                                "level": "warn"
                            }),
                        );
                        continue;
                    }
                    FailureKind::Oom => {
                        if let Some(next_plan) = downgrade_plan(&current_plan, meta) {
                            sink.emit_json(
                                "runtime://fallback",
                                json!({
                                    "level": next_plan.fallback_level,
                                    "reasonCode": "ERR_ENGINE_OOM",
                                    "previousPlan": current_plan,
                                    "nextPlan": next_plan,
                                }),
                            );
                            current_plan = next_plan;
                            continue;
                        }
                        return Err(err);
                    }
                    _ => return Err(err),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingEventSink;
    use openloom_core::planner::compute_launch_plan;
    use openloom_core::{BackendKind, GpuAdapter, HardwareSnapshot, QuantQualityTier};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample_meta_moe() -> GgufMetadata {
        GgufMetadata {
            file_path: "qwen3-30b.gguf".to_string(),
            general_name: Some("Qwen3-30B-A3B".to_string()),
            architecture: "qwen3moe".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 500,
            metadata_kv_count: 30,
            block_count: 48,
            context_length: 32768,
            embedding_length: 2048,
            head_count: Some(32),
            head_count_kv: Some(4),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: Some(128),
            expert_used_count: Some(8),
            is_moe: true,
            total_file_bytes: 17_500_000_000,
            shard_count: 1,
            non_expert_bytes: 2_500_000_000,
            expert_bytes_total: 15_000_000_000,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: 15_000_000_000 / 48,
            per_layer_total_bytes: 17_000_000_000 / 48,
        }
    }

    fn sample_hw() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * 1024 * 1024 * 1024,
            free_ram_bytes: 22 * 1024 * 1024 * 1024,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel Arc 140T".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 16 * 1024 * 1024 * 1024,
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
    fn build_args_includes_and_strips_cache_reuse() {
        let engine = LlamaCppEngine::new();
        let meta = sample_meta_moe();
        let plan = compute_launch_plan(&sample_hw(), &meta, None);

        let full = engine.build_args(&plan, "m.gguf", "127.0.0.1", 11436, false);
        assert!(full.windows(2).any(|w| w == ["--cache-reuse", "256"]));
        assert!(full.windows(2).any(|w| w == ["-t", "6"]));
        assert!(full.contains(&"--n-cpu-moe".to_string()));

        let stripped = engine.build_args(&plan, "m.gguf", "127.0.0.1", 11436, true);
        assert!(!stripped.contains(&"--cache-reuse".to_string()));
        assert!(!stripped.contains(&"256".to_string()) || stripped.windows(2).any(|w| w == ["-ub", "256"]));
    }

    #[test]
    fn classify_failure_detects_oom_and_unsupported_flag() {
        let engine = LlamaCppEngine::new();
        assert_eq!(
            engine.classify_failure("vk::OutOfDeviceMemoryError allocating kv"),
            FailureKind::Oom
        );
        assert_eq!(
            engine.classify_failure("error: unknown argument: --cache-reuse"),
            FailureKind::UnsupportedFlag("--cache-reuse".to_string())
        );
        assert!(matches!(
            engine.classify_failure("corrupted gguf header"),
            FailureKind::Other(_)
        ));
    }

    struct MockOomEngine {
        attempts: AtomicUsize,
        fail_until: usize,
        saw_no_cache_reuse: Arc<Mutex<bool>>,
    }

    #[async_trait]
    impl InferenceEngine for MockOomEngine {
        fn kind(&self) -> EngineKind {
            EngineKind::LlamaCpp
        }

        fn build_args(
            &self,
            plan: &LaunchPlan,
            model_path: &str,
            bind_host: &str,
            bind_port: u16,
            drop_cache_reuse: bool,
        ) -> Vec<String> {
            LlamaCppEngine::new().build_args(plan, model_path, bind_host, bind_port, drop_cache_reuse)
        }

        async fn start(
            &self,
            _binary_path: &Path,
            args: &[String],
            _bind_port: u16,
            _sink: Arc<dyn EventSink>,
        ) -> Result<RunningEngineProcess, AppError> {
            let n = self.attempts.fetch_add(1, Ordering::SeqCst);
            if !args.contains(&"--cache-reuse".to_string()) {
                *self.saw_no_cache_reuse.lock().unwrap() = true;
            }
            if n == 0 && self.fail_until == 99 {
                return Err(AppError::EngineStartFailed(
                    "unknown argument: --cache-reuse".to_string(),
                ));
            }
            if self.fail_until != 99 && n < self.fail_until {
                return Err(AppError::EngineOom("vk::OutOfDeviceMemoryError".to_string()));
            }
            // Spawn nothing real — just return error sentinel to distinguish exhausted vs reached
            Err(AppError::Internal(format!("REACHED_ATTEMPT_{n}")))
        }

        fn classify_failure(&self, stderr_tail: &str) -> FailureKind {
            LlamaCppEngine::new().classify_failure(stderr_tail)
        }
    }

    #[tokio::test]
    async fn oom_fallback_emits_two_downgrades_then_stops() {
        let meta = sample_meta_moe();
        let plan = compute_launch_plan(&sample_hw(), &meta, None);
        let sink = Arc::new(RecordingEventSink::new());
        let engine = MockOomEngine {
            attempts: AtomicUsize::new(0),
            fail_until: 5,
            saw_no_cache_reuse: Arc::new(Mutex::new(false)),
        };

        let res = start_with_oom_fallback(
            &engine,
            Path::new("llama-server.exe"),
            "m.gguf",
            &meta,
            &plan,
            "127.0.0.1",
            11436,
            sink.clone(),
        )
        .await;

        assert!(matches!(res, Err(AppError::EngineOom(_))));
        assert_eq!(engine.attempts.load(Ordering::SeqCst), 3); // Level 0, 1, 2
        let fallbacks = sink.events_named("runtime://fallback");
        assert_eq!(fallbacks.len(), 2);
        assert_eq!(fallbacks[0]["level"], 1);
        assert_eq!(fallbacks[1]["level"], 2);
    }

    #[tokio::test]
    async fn unsupported_cache_reuse_retries_without_flag() {
        let meta = sample_meta_moe();
        let plan = compute_launch_plan(&sample_hw(), &meta, None);
        let sink = Arc::new(RecordingEventSink::new());
        let flag = Arc::new(Mutex::new(false));
        let engine = MockOomEngine {
            attempts: AtomicUsize::new(0),
            fail_until: 99,
            saw_no_cache_reuse: flag.clone(),
        };

        let res = start_with_oom_fallback(
            &engine,
            Path::new("llama-server.exe"),
            "m.gguf",
            &meta,
            &plan,
            "127.0.0.1",
            11436,
            sink,
        )
        .await;
        assert!(*flag.lock().unwrap());
        assert!(matches!(res, Err(AppError::Internal(s)) if s == "REACHED_ATTEMPT_1"));
    }
}
