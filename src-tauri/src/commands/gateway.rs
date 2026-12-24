use std::sync::Arc;

use openloom_core::{AppError, GatewayStatus};
use serde_json::json;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn get_gateway_status(state: State<'_, AppState>) -> Result<GatewayStatus, AppError> {
    Ok(state.gateway.status().await)
}

#[tauri::command]
pub async fn update_gateway_config(
    port: u16,
    api_key: Option<String>,
    idle_unload_minutes: u32,
    auto_load_enabled: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<GatewayStatus, AppError> {
    let auto_load = auto_load_enabled.unwrap_or_else(|| state.store.get_gateway_auto_load());
    let sink = Arc::new(TauriEventSink::new(app));
    let status = state
        .gateway
        .reconfigure(port, api_key.clone(), idle_unload_minutes, auto_load, sink)
        .await?;
    state.store.set_setting("gateway_port", &json!(port))?;
    state
        .store
        .set_setting("gateway_api_key", &json!(api_key))?;
    state
        .store
        .set_setting("idle_unload_minutes", &json!(idle_unload_minutes))?;
    state
        .store
        .set_setting("gateway_auto_load", &json!(auto_load))?;
    Ok(status)
}
