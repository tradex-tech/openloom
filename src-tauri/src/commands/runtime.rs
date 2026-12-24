use std::path::Path;
use std::sync::Arc;

use openloom_core::gguf::parse_gguf_file;
use openloom_core::planner::compute_launch_plan as core_compute_plan;
use openloom_core::{AppError, BenchmarkResult, LaunchPlan, PlanOverrides, RuntimeStatus};
use openloom_runtime::create_hardware_probe;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn compute_launch_plan(
    model_id: String,
    overrides: Option<PlanOverrides>,
    state: State<'_, AppState>,
) -> Result<LaunchPlan, AppError> {
    let model = state.store.get_model(&model_id)?;
    let hw = create_hardware_probe().snapshot().await?;
    let meta = match model.metadata {
        Some(m) => m,
        None => parse_gguf_file(Path::new(&model.path))?,
    };
    Ok(core_compute_plan(&hw, &meta, overrides.as_ref()))
}

#[tauri::command]
pub async fn start_model(
    model_id: String,
    overrides: Option<PlanOverrides>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let model = state.store.get_model(&model_id)?;
    let engine = state.store.get_active_engine()?.ok_or_else(|| {
        AppError::EngineNotFound("No active inference engine installed".to_string())
    })?;
    let hw = create_hardware_probe().snapshot().await?;
    let sink = Arc::new(TauriEventSink::new(app));
    let status = state
        .runtime
        .start_model(&model, &engine, &hw, overrides.as_ref(), sink)
        .await?;
    let _ = state.store.touch_model_used(&model_id);
    Ok(status)
}

#[tauri::command]
pub async fn stop_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RuntimeStatus, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state.runtime.stop_model(sink).await
}

#[tauri::command]
pub async fn get_runtime_status(state: State<'_, AppState>) -> Result<RuntimeStatus, AppError> {
    Ok(state.runtime.get_status().await)
}

#[tauri::command]
pub async fn get_engine_logs(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    Ok(state.runtime.get_engine_logs().await)
}

#[tauri::command]
pub async fn run_quick_benchmark(
    state: State<'_, AppState>,
) -> Result<BenchmarkResult, AppError> {
    state.chat.run_quick_benchmark(&state.runtime).await
}
