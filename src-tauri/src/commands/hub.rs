use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use openloom_core::{
    AppError, DirectorySourceType, DownloadTask, MirrorId, ModelDirectory, ModelRecord,
    PreFlightResult, RankingsSnapshot, RemoteModelResult, ScanSummary,
};
use openloom_runtime::hub::rankings::load_evaluated_rankings;
use openloom_runtime::{create_hardware_probe, EventSink};
use openloom_runtime::hub::preflight::preflight_remote_gguf_with_token;
use openloom_runtime::hub::scanner::scan_all_models;
use openloom_runtime::hub::search::{search_remote_models as runtime_search, SearchOptions};
use serde_json::json;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> Result<Vec<ModelRecord>, AppError> {
    state.store.list_models()
}

#[tauri::command]
pub async fn list_model_directories(
    state: State<'_, AppState>,
) -> Result<Vec<ModelDirectory>, AppError> {
    state.store.list_model_directories()
}

#[tauri::command]
pub async fn add_model_directory(
    path: String,
    state: State<'_, AppState>,
) -> Result<ModelDirectory, AppError> {
    state
        .store
        .add_model_directory(&path, DirectorySourceType::Custom, true)
}

#[tauri::command]
pub async fn remove_model_directory(
    id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.remove_model_directory(&id)
}

#[tauri::command]
pub async fn delete_model(
    model_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let active_id = state.runtime.get_status().await.active_model_id;
    let sink: Arc<dyn EventSink> = Arc::new(TauriEventSink::new(app));
    if active_id.as_deref() == Some(model_id.as_str()) {
        let _ = state.runtime.stop_model(Arc::clone(&sink)).await;
    }

    let paths = state.store.delete_downloaded_model(&model_id)?;
    for p in paths {
        if p.exists() {
            let _ = fs::remove_file(&p);
        }
    }
    sink.emit_json("hub://models-updated", json!({ "deletedModelId": model_id }));
    Ok(())
}

#[tauri::command]
pub async fn scan_models(
    detect_external: bool,
    state: State<'_, AppState>,
) -> Result<ScanSummary, AppError> {
    let dirs = state.store.list_model_directories()?;
    let custom_dirs: Vec<(String, PathBuf)> = dirs
        .into_iter()
        .filter(|d| d.enabled)
        .map(|d| (d.id, PathBuf::from(d.path)))
        .collect();
    let summary =
        tokio::task::spawn_blocking(move || scan_all_models(&custom_dirs, detect_external))
            .await
            .map_err(|e| AppError::Internal(format!("Join error: {e}")))?;
    state.store.upsert_scanned_models(&summary.models)?;
    Ok(summary)
}

#[tauri::command]
pub async fn search_remote_models(
    query: String,
    mirror: MirrorId,
    limit: Option<usize>,
    only_fitting: Option<bool>,
    hide_degraded: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<RemoteModelResult>, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let opts = SearchOptions {
        query,
        mirror,
        limit: limit.unwrap_or(10),
        only_fitting: only_fitting.unwrap_or(false),
        hide_degraded: hide_degraded.unwrap_or(false),
        hf_token: state.store.get_hf_token(),
    };
    runtime_search(&hw, &opts).await
}

#[tauri::command]
pub async fn preflight_remote_gguf(
    repo_id: String,
    filename: String,
    mirror: MirrorId,
    total_size_bytes: u64,
    shard_count: Option<u32>,
    state: State<'_, AppState>,
) -> Result<PreFlightResult, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let hf_token = state.store.get_hf_token();
    Ok(preflight_remote_gguf_with_token(
        &hw,
        &repo_id,
        &filename,
        mirror,
        total_size_bytes,
        shard_count.unwrap_or(1),
        hf_token.as_deref(),
    )
    .await)
}

#[tauri::command]
pub async fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, AppError> {
    Ok(state.downloader.list_tasks().await)
}

#[tauri::command]
pub async fn start_download(
    repo_id: String,
    filename: String,
    mirror: MirrorId,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DownloadTask, AppError> {
    let dest_dir = state.store.get_managed_models_dir()?;
    let hf_token = state.store.get_hf_token();
    let concurrency = state.store.get_download_concurrency();
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .downloader
        .start_download_with_options(
            repo_id,
            filename,
            mirror,
            dest_dir,
            hf_token,
            Some(state.store.clone()),
            concurrency,
            sink,
        )
        .await
}

#[tauri::command]
pub async fn pause_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.pause_download(&task_id).await
}

#[tauri::command]
pub async fn resume_download(
    task_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    let hf_token = state.store.get_hf_token();
    let concurrency = state.store.get_download_concurrency();
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .downloader
        .resume_download_with_options(
            &task_id,
            hf_token,
            Some(state.store.clone()),
            concurrency,
            sink,
        )
        .await
}

#[tauri::command]
pub async fn cancel_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.cancel_download(&task_id).await
}

#[tauri::command]
pub async fn remove_download(task_id: String, state: State<'_, AppState>) -> Result<(), AppError> {
    state.downloader.remove_download(&task_id).await
}

#[tauri::command]
pub async fn get_model_rankings(
    mirror: Option<MirrorId>,
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<RankingsSnapshot, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    let active_mirror = mirror.unwrap_or(MirrorId::HuggingFace);
    let installed_llm = state.store.list_models().unwrap_or_default();
    let installed_studio = state.store.list_studio_models(None).unwrap_or_default();
    load_evaluated_rankings(
        &hw,
        active_mirror,
        force_refresh.unwrap_or(false),
        &installed_llm,
        &installed_studio,
    )
    .await
}
