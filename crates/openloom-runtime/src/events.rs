use std::sync::{Arc, Mutex};

use serde_json::Value;

/// Decoupled event sink trait so `openloom-runtime` has zero dependency on Tauri UI.
pub trait EventSink: Send + Sync {
    fn emit_json(&self, event: &str, payload: Value);
}

/// Silent sink used by unit tests and headless callers.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit_json(&self, _event: &str, _payload: Value) {}
}

/// In-memory sink capturing emitted events for assertions in unit tests.
#[derive(Debug, Default, Clone)]
pub struct RecordingEventSink {
    events: Arc<Mutex<Vec<(String, Value)>>>,
}

impl RecordingEventSink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn recorded(&self) -> Vec<(String, Value)> {
        self.events.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn events_named(&self, name: &str) -> Vec<Value> {
        self.events
            .lock()
            .map(|g| {
                g.iter()
                    .filter(|(e, _)| e == name)
                    .map(|(_, p)| p.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl EventSink for RecordingEventSink {
    fn emit_json(&self, event: &str, payload: Value) {
        if let Ok(mut g) = self.events.lock() {
            g.push((event.to_string(), payload));
        }
    }
}
