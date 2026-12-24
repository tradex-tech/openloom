pub mod controller;
pub mod job;
pub mod llamacpp;
pub mod manager;

use job::ChildJobGuard;

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use openloom_core::{AppError, EngineKind, LaunchPlan};
use tokio::process::Child;
use tokio::task::JoinHandle;

use crate::events::EventSink;

/// Classification of an engine startup or runtime failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    Oom,
    UnsupportedFlag(String),
    Other(String),
}

/// Handle representing a running local inference engine child process.
pub struct RunningEngineProcess {
    pub kind: EngineKind,
    pub pid: Option<u32>,
    pub port: u16,
    pub child: Child,
    pub job_guard: Option<ChildJobGuard>,
    pub stderr_tail: Arc<Mutex<VecDeque<String>>>,
    pub log_task: Option<JoinHandle<()>>,
}

impl RunningEngineProcess {
    pub fn tail_text(&self) -> String {
        self.stderr_tail
            .lock()
            .map(|buf| buf.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    }
}

/// Pluggable inference engine adapter contract.
#[async_trait]
pub trait InferenceEngine: Send + Sync {
    fn kind(&self) -> EngineKind;

    fn build_args(
        &self,
        plan: &LaunchPlan,
        model_path: &str,
        bind_host: &str,
        bind_port: u16,
        drop_cache_reuse: bool,
    ) -> Vec<String>;

    async fn start(
        &self,
        binary_path: &Path,
        args: &[String],
        bind_port: u16,
        sink: Arc<dyn EventSink>,
    ) -> Result<RunningEngineProcess, AppError>;

    async fn stop(&self, mut handle: RunningEngineProcess) -> Result<(), AppError> {
        if let Some(task) = handle.log_task.take() {
            task.abort();
        }
        let _ = handle.child.start_kill();
        let _ = handle.child.wait().await;
        Ok(())
    }

    fn classify_failure(&self, stderr_tail: &str) -> FailureKind;
}

/// Registry dispatching inference engine implementations by `EngineKind`.
/// Pre-reserves slots for future engines (`ik_llama.cpp`, `sd.cpp`, `mlx`, `strata`, `edge0`).
#[derive(Default)]
pub struct EngineRegistry {
    engines: HashMap<EngineKind, Arc<dyn InferenceEngine>>,
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self {
            engines: HashMap::new(),
        }
    }

    /// Creates a registry pre-loaded with v0.1 built-in engines (`llama.cpp`).
    pub fn with_defaults() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(llamacpp::LlamaCppEngine::new()));
        reg
    }

    pub fn register(&mut self, engine: Arc<dyn InferenceEngine>) {
        self.engines.insert(engine.kind(), engine);
    }

    pub fn get(&self, kind: EngineKind) -> Result<Arc<dyn InferenceEngine>, AppError> {
        self.engines.get(&kind).cloned().ok_or_else(|| {
            AppError::EngineUnsupported(format!(
                "Engine '{}' is not registered in this build",
                kind.as_str()
            ))
        })
    }

    pub fn registered_kinds(&self) -> Vec<EngineKind> {
        self.engines.keys().copied().collect()
    }
}

/// Shared slot holding the currently active engine child process for clean shutdown hooks.
#[derive(Default, Clone)]
pub struct ActiveProcessSlot(Arc<tokio::sync::Mutex<Option<RunningEngineProcess>>>);

impl ActiveProcessSlot {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn set(&self, proc: RunningEngineProcess) {
        let mut guard = self.0.lock().await;
        if let Some(mut old) = guard.take() {
            if let Some(task) = old.log_task.take() {
                task.abort();
            }
            let _ = old.child.start_kill();
            let _ = old.child.wait().await;
        }
        *guard = Some(proc);
    }

    pub async fn stop_if_running(&self) {
        let mut guard = self.0.lock().await;
        if let Some(mut proc) = guard.take() {
            if let Some(task) = proc.log_task.take() {
                task.abort();
            }
            let _ = proc.child.start_kill();
            let _ = proc.child.wait().await;
        }
    }

    /// Returns a snapshot of the active engine's buffered stderr log lines.
    pub async fn get_logs(&self) -> Vec<String> {
        let guard = self.0.lock().await;
        match guard.as_ref() {
            Some(proc) => proc
                .stderr_tail
                .lock()
                .map(|buf| buf.iter().cloned().collect())
                .unwrap_or_default(),
            None => Vec::new(),
        }
    }

    /// Best-effort synchronous kill for window exit hooks.
    pub fn kill_blocking(&self) {
        if let Ok(mut guard) = self.0.try_lock() {
            if let Some(mut proc) = guard.take() {
                if let Some(task) = proc.log_task.take() {
                    task.abort();
                }
                let _ = proc.child.start_kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_registers_and_rejects_unregistered_engines() {
        let reg = EngineRegistry::with_defaults();
        assert!(reg.get(EngineKind::LlamaCpp).is_ok());

        for future in [
            EngineKind::IkLlamaCpp,
            EngineKind::SdCpp,
            EngineKind::Mlx,
            EngineKind::Strata,
            EngineKind::Edge0,
        ] {
            let err = match reg.get(future) {
                Ok(_) => panic!("future engine {future:?} should not be registered yet"),
                Err(e) => e,
            };
            assert_eq!(err.code(), "ERR_ENGINE_UNSUPPORTED");
        }
    }
}
