use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use openloom_core::planner::{compute_launch_plan, DEFAULT_INTERNAL_PORT};
use openloom_core::profiles::match_model_profile;
use openloom_core::{
    AppError, EngineRecord, HardwareSnapshot, ModelRecord, PlanOverrides, RuntimeStateKind,
    RuntimeStatus,
};
use serde_json::json;
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::engine::llamacpp::start_with_oom_fallback;
use crate::engine::{ActiveProcessSlot, EngineRegistry};
use crate::events::EventSink;
use crate::hardware::create_hardware_probe;
use crate::store::Store;

/// Coordinates model lifecycle, active process state, activity tracking, auto-wake, and idle auto-unload.
#[derive(Clone)]
pub struct RuntimeController {
    registry: Arc<EngineRegistry>,
    process_slot: ActiveProcessSlot,
    status: Arc<Mutex<RuntimeStatus>>,
    internal_port: u16,
    last_activity: Arc<Mutex<Instant>>,
    idle_threshold: Arc<Mutex<Duration>>,
    last_launched_model_id: Arc<Mutex<Option<String>>>,
    last_overrides: Arc<Mutex<Option<PlanOverrides>>>,
    start_mutex: Arc<Mutex<()>>,
    heavy_studio_lock: Arc<Mutex<()>>,
    in_flight: Arc<AtomicUsize>,
    upstream_override: Arc<Mutex<Option<String>>>,
}

impl RuntimeController {
    pub fn new(process_slot: ActiveProcessSlot) -> Self {
        Self {
            registry: Arc::new(EngineRegistry::with_defaults()),
            process_slot,
            status: Arc::new(Mutex::new(idle_status())),
            internal_port: DEFAULT_INTERNAL_PORT,
            last_activity: Arc::new(Mutex::new(Instant::now())),
            idle_threshold: Arc::new(Mutex::new(Duration::from_secs(10 * 60))),
            last_launched_model_id: Arc::new(Mutex::new(None)),
            last_overrides: Arc::new(Mutex::new(None)),
            start_mutex: Arc::new(Mutex::new(())),
            heavy_studio_lock: Arc::new(Mutex::new(())),
            in_flight: Arc::new(AtomicUsize::new(0)),
            upstream_override: Arc::new(Mutex::new(None)),
        }
    }

    pub fn internal_port(&self) -> u16 {
        self.internal_port
    }

    pub async fn set_idle_threshold(&self, threshold: Duration) {
        *self.idle_threshold.lock().await = threshold;
    }

    pub async fn get_status(&self) -> RuntimeStatus {
        let mut st = self.status.lock().await.clone();
        if st.state == RuntimeStateKind::Running {
            let threshold = *self.idle_threshold.lock().await;
            if threshold.is_zero() {
                st.idle_seconds_remaining = None;
            } else if self.in_flight_count() > 0 {
                st.idle_seconds_remaining = Some(threshold.as_secs());
            } else {
                let elapsed = self.idle_elapsed().await;
                st.idle_seconds_remaining = Some(threshold.saturating_sub(elapsed).as_secs());
            }
        } else {
            st.idle_seconds_remaining = None;
        }
        st
    }

    pub async fn idle_seconds_remaining(&self) -> Option<u64> {
        if !self.is_running().await {
            return None;
        }
        let threshold = *self.idle_threshold.lock().await;
        if threshold.is_zero() {
            return None;
        }
        if self.in_flight_count() > 0 {
            return Some(threshold.as_secs());
        }
        let elapsed = self.idle_elapsed().await;
        Some(threshold.saturating_sub(elapsed).as_secs())
    }

    /// Returns a snapshot of the active engine's stderr tail log lines.
    pub async fn get_engine_logs(&self) -> Vec<String> {
        self.process_slot.get_logs().await
    }

    /// Ensures a model is running, serializing concurrent wake requests via `start_mutex`.
    pub async fn ensure_model_running(
        &self,
        store: &Store,
        requested_model: Option<&str>,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, AppError> {
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let _wake_guard = self.start_mutex.lock().await;
        if let Some(url) = self.active_internal_base_url().await {
            return Ok(url);
        }

        let models = store.list_models()?;
        if models.is_empty() {
            return Err(AppError::ModelNotLoaded(
                "No models indexed in OpenLoom for auto-wake".to_string(),
            ));
        }

        let last_id = self.last_launched_model_id.lock().await.clone();
        let target = requested_model
            .and_then(|req| {
                models
                    .iter()
                    .find(|m| m.display_name.eq_ignore_ascii_case(req) || m.id == req)
            })
            .or_else(|| {
                last_id
                    .as_deref()
                    .and_then(|id| models.iter().find(|m| m.id == id))
            })
            .or_else(|| models.first())
            .cloned()
            .ok_or_else(|| AppError::ModelNotLoaded("No model available".to_string()))?;

        let engine = store.get_active_engine()?.ok_or_else(|| {
            AppError::EngineNotFound("No active inference engine installed".to_string())
        })?;
        let overrides = self.last_overrides.lock().await.clone();
        let hw = create_hardware_probe().snapshot().await?;

        self.start_model(&target, &engine, &hw, overrides.as_ref(), sink)
            .await?;
        let _ = store.touch_model_used(&target.id);

        self.active_internal_base_url().await.ok_or_else(|| {
            AppError::ModelNotLoaded("Engine started but internal URL unavailable".to_string())
        })
    }

    pub async fn is_running(&self) -> bool {
        self.status.lock().await.state == RuntimeStateKind::Running
    }

    pub async fn active_model_name(&self) -> Option<String> {
        self.status.lock().await.active_model_name.clone()
    }

    pub async fn active_internal_base_url(&self) -> Option<String> {
        if let Some(ov) = self.upstream_override.lock().await.clone() {
            return Some(ov);
        }
        if self.is_running().await {
            Some(format!("http://127.0.0.1:{}", self.internal_port))
        } else {
            None
        }
    }

    /// Used by integration tests to point gateway/chat at a mock upstream HTTP server.
    pub async fn set_mock_running(&self, model_name: &str, base_url: String) {
        *self.upstream_override.lock().await = Some(base_url);
        let mut st = self.status.lock().await;
        st.state = RuntimeStateKind::Running;
        st.active_model_id = Some("mock-model".to_string());
        st.active_model_name = Some(model_name.to_string());
        st.active_profile = Some(match_model_profile("qwen3", model_name));
        st.last_error = None;
        drop(st);
        self.touch_activity().await;
    }

    pub async fn touch_activity(&self) {
        *self.last_activity.lock().await = Instant::now();
    }

    pub async fn idle_elapsed(&self) -> Duration {
        self.last_activity.lock().await.elapsed()
    }

    pub fn in_flight_count(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    pub async fn acquire_in_flight(&self) -> InFlightGuard {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        self.touch_activity().await;
        InFlightGuard {
            counter: Arc::clone(&self.in_flight),
            last_activity: Arc::clone(&self.last_activity),
        }
    }

    /// Acquires exclusive VRAM access for heavy Studio jobs (`sd.cpp`).
    /// Lightweight ONNX / Rust quick-edit tools should NOT call this.
    pub async fn acquire_heavy_studio_slot(
        &self,
        auto_unload_llm: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<StudioHeavySlotGuard, AppError> {
        let guard = Arc::clone(&self.heavy_studio_lock).lock_owned().await;
        if auto_unload_llm && self.is_running().await {
            if self.in_flight_count() > 0 {
                return Err(AppError::RuntimeBusy(
                    "An LLM generation is currently in progress; wait for it to finish before starting a heavy Studio job.".to_string(),
                ));
            }
            sink.emit_json(
                "runtime://log",
                json!({
                    "level": "info",
                    "line": "Unloading idle llama-server to free VRAM for Studio job."
                }),
            );
            let _ = self.stop_model(sink).await?;
        }
        Ok(StudioHeavySlotGuard { _guard: guard })
    }

    pub async fn start_model(
        &self,
        model: &ModelRecord,
        engine_rec: &EngineRecord,
        hw: &HardwareSnapshot,
        overrides: Option<&PlanOverrides>,
        sink: Arc<dyn EventSink>,
    ) -> Result<RuntimeStatus, AppError> {
        let meta = match &model.metadata {
            Some(m) => m.clone(),
            None => openloom_core::gguf::parse_gguf_file(Path::new(&model.path))?,
        };
        if let Some(kind) = detect_non_standalone_model(&model.path, &meta.architecture) {
            let err = AppError::EngineStartFailed(format!(
                "This GGUF file is a non-standalone auxiliary {kind} module ({}) and cannot be launched by itself. Delete it from Local Library and download a complete base model (e.g. Qwen3-8B-Q4_K_M or granite-3.1-2b-instruct).",
                meta.architecture
            ));
            tracing::warn!(
                model = %model.display_name,
                path = %model.path,
                arch = %meta.architecture,
                kind,
                "Blocked launch of non-standalone auxiliary GGUF"
            );
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Error;
            st.last_error = Some(err.to_payload());
            let snapshot = st.clone();
            drop(st);
            emit_status(&sink, &snapshot);
            return Err(err);
        }
        let plan = compute_launch_plan(hw, &meta, overrides);
        let profile = plan.profile.clone();

        {
            let mut st = self.status.lock().await;
            st.state = RuntimeStateKind::Starting;
            st.active_model_id = Some(model.id.clone());
            st.active_model_name = Some(model.display_name.clone());
            st.active_engine_id = Some(engine_rec.id.clone());
            st.active_profile = Some(profile.clone());
            st.plan = Some(plan.clone());
            st.last_error = None;
        }
        emit_status(&sink, &self.get_status().await);

        let engine = self.registry.get(engine_rec.kind)?;
        let res = start_with_oom_fallback(
            engine.as_ref(),
            Path::new(&engine_rec.binary_path),
            &model.path,
            &meta,
            &plan,
            "127.0.0.1",
            self.internal_port,
            Arc::clone(&sink),
        )
        .await;

        match res {
            Ok((proc, final_plan)) => {
                *self.upstream_override.lock().await = None;
                *self.last_launched_model_id.lock().await = Some(model.id.clone());
                *self.last_overrides.lock().await = overrides.cloned();
                self.process_slot.set(proc).await;
                self.touch_activity().await;
                let mut st = self.status.lock().await;
                st.state = RuntimeStateKind::Running;
                st.plan = Some(final_plan);
                st.last_error = None;
                let snapshot = st.clone();
                drop(st);
                emit_status(&sink, &snapshot);
                Ok(snapshot)
            }
            Err(err) => {
                tracing::error!(
                    model = %model.display_name,
                    path = %model.path,
                    error = %err,
                    "Failed to start llama-server"
                );
                let mut st = self.status.lock().await;
                st.state = RuntimeStateKind::Error;
                st.last_error = Some(err.to_payload());
                let snapshot = st.clone();
                drop(st);
                emit_status(&sink, &snapshot);
                Err(err)
            }
        }
    }

    pub async fn stop_model(&self, sink: Arc<dyn EventSink>) -> Result<RuntimeStatus, AppError> {
        *self.upstream_override.lock().await = None;
        self.process_slot.stop_if_running().await;
        let idle = idle_status();
        *self.status.lock().await = idle.clone();
        emit_status(&sink, &idle);
        Ok(idle)
    }

    /// Checks whether an idle running model should be unloaded; returns `true` if stopped.
    pub async fn maybe_unload_if_idle(
        &self,
        threshold: Duration,
        sink: Arc<dyn EventSink>,
    ) -> bool {
        if threshold.is_zero() {
            return false;
        }
        if !self.is_running().await || self.in_flight_count() > 0 {
            return false;
        }
        if self.idle_elapsed().await >= threshold {
            let _ = self.stop_model(sink).await;
            return true;
        }
        false
    }
}

/// RAII guard preventing idle auto-unload while a request or SSE stream is active.
pub struct InFlightGuard {
    counter: Arc<AtomicUsize>,
    last_activity: Arc<Mutex<Instant>>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.last_activity.try_lock() {
            *guard = Instant::now();
        }
    }
}

/// RAII guard serializing heavy Studio (`sd.cpp`) inference jobs.
pub struct StudioHeavySlotGuard {
    _guard: OwnedMutexGuard<()>,
}

/// Detects speculative-decoding drafters, MTP prediction heads, or adapter GGUFs
/// that cannot be started as standalone chat models in `llama-server`.
pub fn detect_non_standalone_model(path: &str, architecture: &str) -> Option<&'static str> {
    let arch = architecture.to_ascii_lowercase();
    let filename = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    if arch == "dflash" || filename.starts_with("dflash-") || filename.starts_with("dflash_") {
        return Some("dflash");
    }
    if filename.starts_with("mtp-") || filename.starts_with("mtp_") || arch == "qwen4exp" {
        return Some("mtp");
    }
    if filename.contains("mmproj") || filename.contains("imatrix") {
        return Some("auxiliary");
    }
    if crate::hub::search::contains_auxiliary_token(path) {
        if filename.contains("dflash") {
            return Some("dflash");
        }
        if filename.contains("mtp") {
            return Some("mtp");
        }
        return Some("auxiliary");
    }
    None
}

fn idle_status() -> RuntimeStatus {
    RuntimeStatus {
        state: RuntimeStateKind::Idle,
        active_model_id: None,
        active_model_name: None,
        active_engine_id: None,
        active_profile: None,
        plan: None,
        last_error: None,
        idle_seconds_remaining: None,
    }
}

fn emit_status(sink: &Arc<dyn EventSink>, status: &RuntimeStatus) {
    if let Ok(val) = serde_json::to_value(status) {
        sink.emit_json("runtime://status", val);
    } else {
        sink.emit_json("runtime://status", json!({ "state": "error" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::NoopEventSink;

    fn make_controller() -> RuntimeController {
        RuntimeController::new(ActiveProcessSlot::default())
    }

    #[tokio::test]
    async fn heavy_studio_slot_unloads_idle_llm_when_enabled() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;
        assert!(ctrl.is_running().await);

        let _slot = ctrl.acquire_heavy_studio_slot(true, sink).await.unwrap();
        assert!(!ctrl.is_running().await);
    }

    #[tokio::test]
    async fn heavy_studio_slot_keeps_llm_when_auto_unload_disabled() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;

        let _slot = ctrl.acquire_heavy_studio_slot(false, sink).await.unwrap();
        assert!(ctrl.is_running().await);
    }

    #[tokio::test]
    async fn heavy_studio_slot_rejects_when_llm_stream_is_in_flight() {
        let ctrl = make_controller();
        let sink: Arc<dyn EventSink> = Arc::new(NoopEventSink);
        ctrl.set_mock_running("qwen3", "http://127.0.0.1:19999".to_string()).await;
        let _active = ctrl.acquire_in_flight().await;

        let err = ctrl.acquire_heavy_studio_slot(true, sink).await.err().unwrap();
        assert_eq!(err.code(), "ERR_RUNTIME_BUSY");
        assert!(ctrl.is_running().await);
    }

    #[test]
    fn detect_non_standalone_model_blocks_drafters_and_mtp_heads() {
        assert_eq!(
            detect_non_standalone_model("C:/m/dflash-Muse-Glimmer-1.5-30B-Q8_0.gguf", "dflash"),
            Some("dflash")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/mtp-Qwen4-35B-A3B-Uncensored-Q8_0.gguf", "qwen4exp"),
            Some("mtp")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/mmproj-F16.gguf", "clip"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Dflash2-Q8_0.gguf", "qwen3"),
            Some("dflash")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-engram-IQ4_NL.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Huihui-Qwen4-35B-A3B-patch-all-5.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Qwen4-35B-A3B-Heretic-V2-DenseOnly.gguf", "qwen3"),
            Some("auxiliary")
        );
        assert_eq!(detect_non_standalone_model("C:/m/Qwen3-8B-Q4_K_M.gguf", "qwen3"), None);
        assert_eq!(
            detect_non_standalone_model("C:/m/granite-3b-code-instruct-Q4_K_M.gguf", "granite"),
            None
        );
        assert_eq!(
            detect_non_standalone_model("C:/m/Hermes-3-Llama-3.1-8B-Q4_K_M.gguf", "llama"),
            None
        );
    }
}
