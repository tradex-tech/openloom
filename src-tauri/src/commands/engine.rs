use std::path::Path;
use std::sync::Arc;

use openloom_core::{AppError, BackendKind, EngineKind, EngineRecord, EngineReleaseInfo};
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_engines(state: State<'_, AppState>) -> Result<Vec<EngineRecord>, AppError> {
    state.store.list_engines()
}

#[tauri::command]
pub async fn fetch_available_engine_releases(
    kind: EngineKind,
    state: State<'_, AppState>,
) -> Result<Vec<EngineReleaseInfo>, AppError> {
    if kind != EngineKind::LlamaCpp {
        return Err(AppError::EngineUnsupported(format!(
            "Engine '{}' is not supported yet",
            kind.as_str()
        )));
    }
    state.engine_manager.fetch_llama_cpp_releases().await
}

#[tauri::command]
pub async fn install_engine(
    release_id: String,
    backend: BackendKind,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineRecord, AppError> {
    let releases = state.engine_manager.fetch_llama_cpp_releases().await?;
    let release = releases
        .into_iter()
        .find(|r| r.release_id == release_id && r.backend == backend)
        .ok_or_else(|| AppError::EngineNotFound(format!("Release not found: {release_id}")))?;
    let sink = Arc::new(TauriEventSink::new(app));
    let rec = state.engine_manager.install_engine(&release, sink).await?;
    state.store.upsert_engine(&rec)?;
    Ok(rec)
}

#[tauri::command]
pub async fn import_engine_zip(
    zip_path: String,
    backend: BackendKind,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineRecord, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    let rec = state
        .engine_manager
        .import_engine_zip(Path::new(zip_path.trim()), backend, sink)?;
    state.store.upsert_engine(&rec)?;
    Ok(rec)
}

#[tauri::command]
pub async fn set_active_engine(
    engine_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let _ = state.engine_manager.set_active_engine(&engine_id);
    state.store.set_active_engine(&engine_id)
}
