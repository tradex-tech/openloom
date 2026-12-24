use openloom_runtime::events::EventSink;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

/// Bridges `openloom-runtime` events to the Tauri frontend webview.
#[derive(Clone)]
pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriEventSink {
    fn emit_json(&self, event: &str, payload: Value) {
        if let Err(err) = self.app.emit(event, payload) {
            tracing::warn!(event, error = %err, "Failed to emit Tauri event");
        }
    }
}
