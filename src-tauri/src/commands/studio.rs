use std::path::PathBuf;
use std::sync::Arc;

use openloom_core::{
    AppError, BackendKind, MirrorId, QuickEditOps, StudioAsset, StudioCatalogItem,
    StudioCollection, StudioDownloadTask, StudioEditRequest, StudioEngineStatus,
    StudioGenerateRequest, StudioMediaType, StudioModelRecord, StudioModelRole, StudioPromptMode,
    StudioRemoteModelResult,
};
use openloom_runtime::hardware::create_hardware_probe;
use openloom_runtime::store::studio::StudioAssetFilter;
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

// ── Collections ──────────────────────────────────────────────────────────────

#[tauri::command]
pub fn studio_list_collections(state: State<'_, AppState>) -> Result<Vec<StudioCollection>, AppError> {
    state.studio.list_collections(&state.store)
}

#[tauri::command]
pub fn studio_create_collection(
    state: State<'_, AppState>,
    name: String,
) -> Result<StudioCollection, AppError> {
    state.studio.create_collection(&state.store, &name)
}

#[tauri::command]
pub fn studio_rename_collection(
    state: State<'_, AppState>,
    collection_id: String,
    name: String,
) -> Result<StudioCollection, AppError> {
    state
        .studio
        .rename_collection(&state.store, &collection_id, &name)
}

#[tauri::command]
pub fn studio_delete_collection(
    state: State<'_, AppState>,
    collection_id: String,
    move_to_inbox: Option<bool>,
) -> Result<(), AppError> {
    state
        .studio
        .delete_collection(&state.store, &collection_id, move_to_inbox.unwrap_or(true))
}

// ── Assets ───────────────────────────────────────────────────────────────────

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn studio_list_assets(
    state: State<'_, AppState>,
    collection_id: Option<String>,
    inbox_only: Option<bool>,
    media_type: Option<StudioMediaType>,
    favorite_only: Option<bool>,
    query: Option<String>,
    tag: Option<String>,
) -> Result<Vec<StudioAsset>, AppError> {
    state.studio.list_assets(
        &state.store,
        &StudioAssetFilter {
            collection_id,
            inbox_only: inbox_only.unwrap_or(false),
            media_type,
            favorite_only: favorite_only.unwrap_or(false),
            query,
            tag,
        },
    )
}

#[tauri::command]
pub fn studio_get_lineage(
    state: State<'_, AppState>,
    root_asset_id: String,
) -> Result<Vec<StudioAsset>, AppError> {
    state.studio.get_lineage(&state.store, &root_asset_id)
}

#[tauri::command]
pub fn studio_move_asset(
    state: State<'_, AppState>,
    asset_id: String,
    collection_id: Option<String>,
) -> Result<StudioAsset, AppError> {
    state
        .studio
        .move_asset(&state.store, &asset_id, collection_id.as_deref())
}

#[tauri::command]
pub fn studio_update_asset_meta(
    state: State<'_, AppState>,
    asset_id: String,
    is_favorite: Option<bool>,
    tags: Option<Vec<String>>,
) -> Result<StudioAsset, AppError> {
    state
        .store
        .update_studio_asset_meta(&asset_id, is_favorite, tags.as_deref())
}

#[tauri::command]
pub fn studio_delete_asset(
    state: State<'_, AppState>,
    asset_id: String,
    delete_file: Option<bool>,
) -> Result<(), AppError> {
    state
        .studio
        .delete_asset(&state.store, &asset_id, delete_file.unwrap_or(true))
}

#[tauri::command]
pub fn studio_import_image(
    state: State<'_, AppState>,
    source_path: String,
    collection_id: Option<String>,
) -> Result<StudioAsset, AppError> {
    state.studio.import_image_path(
        &state.store,
        PathBuf::from(source_path).as_path(),
        collection_id.as_deref(),
    )
}

#[tauri::command]
pub fn studio_import_image_bytes(
    state: State<'_, AppState>,
    bytes_base64: String,
    mime_type: Option<String>,
    collection_id: Option<String>,
) -> Result<StudioAsset, AppError> {
    state.studio.import_image_bytes(
        &state.store,
        &bytes_base64,
        mime_type.as_deref(),
        collection_id.as_deref(),
    )
}

#[tauri::command]
pub fn studio_reveal_in_explorer(
    state: State<'_, AppState>,
    asset_id: Option<String>,
    collection_id: Option<String>,
) -> Result<(), AppError> {
    let (target_path, select_file) = if let Some(aid) = asset_id {
        let asset = state.store.get_studio_asset(&aid)?;
        (PathBuf::from(asset.file_path), true)
    } else if let Some(cid) = collection_id {
        let col = state.store.get_studio_collection(&cid)?;
        (state.studio.studio_root(&state.store).join(col.folder_name), false)
    } else {
        (state.studio.studio_root(&state.store), false)
    };

    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if select_file && target_path.exists() {
            cmd.arg(format!("/select,{}", target_path.to_string_lossy()));
        } else {
            let _ = std::fs::create_dir_all(&target_path);
            cmd.arg(target_path);
        }
        cmd.spawn()
            .map_err(|e| AppError::Io(format!("Failed opening Explorer: {e}")))?;
    }
    #[cfg(not(windows))]
    {
        let _ = (target_path, select_file);
    }
    Ok(())
}

#[tauri::command]
pub fn studio_export_asset(
    state: State<'_, AppState>,
    asset_id: String,
    target_path: String,
    format: Option<String>,
    quality: Option<u8>,
) -> Result<(), AppError> {
    state.studio.export_asset(
        &state.store,
        &asset_id,
        PathBuf::from(target_path).as_path(),
        format.as_deref(),
        quality,
    )
}

// ── Edit & Batch Jobs ────────────────────────────────────────────────────────

#[tauri::command]
pub fn studio_quick_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_id: String,
    ops: QuickEditOps,
) -> Result<StudioAsset, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .studio
        .run_quick_edit(&state.store, &asset_id, &ops, &sink)
}

#[tauri::command]
pub async fn studio_remove_background(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_id: String,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_remove_background(state.store.clone(), asset_id, sink)
        .await)
}

#[tauri::command]
pub async fn studio_erase_object(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_id: String,
    mask_base64: String,
    feather_px: Option<u32>,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_erase_object(state.store.clone(), asset_id, mask_base64, feather_px, sink)
        .await)
}

#[tauri::command]
pub async fn studio_upscale_image(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_id: String,
    scale: u8,
    preset: String,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_upscale_image(state.store.clone(), asset_id, scale, preset, sink)
        .await)
}

#[tauri::command]
pub async fn studio_start_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    tool: String,
    output_dir: String,
    scale: Option<u8>,
    preset: Option<String>,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_batch(
            state.store.clone(),
            paths,
            tool,
            output_dir,
            scale.unwrap_or(2),
            preset.unwrap_or_else(|| "photo".to_string()),
            sink,
        )
        .await)
}

#[tauri::command]
pub async fn studio_cancel_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<bool, AppError> {
    Ok(state.studio.cancel_job(&job_id).await)
}

#[tauri::command]
pub async fn studio_install_tool_runtime(
    app: AppHandle,
    state: State<'_, AppState>,
    engine_kind: String,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .studio
        .install_tool_runtime(&engine_kind, sink)
        .await
}

// ── Models, Catalog, sd.cpp Engine & Generation (Sprint D3) ──────────────────

#[tauri::command]
pub fn studio_list_models(
    state: State<'_, AppState>,
    role: Option<StudioModelRole>,
) -> Result<Vec<StudioModelRecord>, AppError> {
    state.studio.list_models(&state.store, role)
}

#[tauri::command]
pub async fn studio_get_catalog(
    state: State<'_, AppState>,
) -> Result<Vec<StudioCatalogItem>, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    state.studio.get_catalog(&state.store, &hw)
}

#[tauri::command]
pub fn studio_scan_local_models(
    state: State<'_, AppState>,
    directory_path: String,
) -> Result<Vec<StudioModelRecord>, AppError> {
    state
        .studio
        .scan_local_models(&state.store, PathBuf::from(directory_path).as_path())
}

#[tauri::command]
pub fn studio_delete_model(state: State<'_, AppState>, model_id: String) -> Result<(), AppError> {
    state.studio.delete_model(&state.store, &model_id)
}

#[tauri::command]
pub fn studio_get_engine_status(state: State<'_, AppState>) -> Result<StudioEngineStatus, AppError> {
    Ok(state.studio.get_sdcpp_engine_status())
}

#[tauri::command]
pub async fn studio_install_sdcpp_engine(
    app: AppHandle,
    state: State<'_, AppState>,
    backend: BackendKind,
) -> Result<StudioEngineStatus, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state.studio.install_sdcpp_engine(backend, sink).await
}

#[tauri::command]
pub fn studio_import_sdcpp_zip(
    state: State<'_, AppState>,
    zip_path: String,
    backend: BackendKind,
) -> Result<StudioEngineStatus, AppError> {
    state
        .studio
        .import_sdcpp_zip(PathBuf::from(zip_path).as_path(), backend)
}

#[tauri::command]
pub async fn studio_download_catalog_model(
    app: AppHandle,
    state: State<'_, AppState>,
    catalog_id: String,
    mirror: MirrorId,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_download_catalog_model(state.store.clone(), catalog_id, mirror, sink)
        .await)
}

#[tauri::command]
pub fn studio_list_downloads(state: State<'_, AppState>) -> Result<Vec<StudioDownloadTask>, AppError> {
    Ok(state.studio.list_download_tasks())
}

#[tauri::command]
pub async fn studio_pause_download(
    state: State<'_, AppState>,
    job_id: String,
    app: AppHandle,
) -> Result<bool, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state.studio.pause_download(&job_id, &sink).await)
}

#[tauri::command]
pub async fn studio_resume_download(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .studio
        .resume_download(state.store.clone(), job_id, sink)
        .await
}

#[tauri::command]
pub async fn studio_remove_download(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), AppError> {
    state.studio.remove_download(&state.store, &job_id).await
}

#[tauri::command]
pub async fn studio_search_remote_models(
    state: State<'_, AppState>,
    query: String,
    mirror: MirrorId,
    limit: Option<usize>,
    only_fitting: Option<bool>,
) -> Result<Vec<StudioRemoteModelResult>, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    state
        .studio
        .search_remote_models(
            &state.store,
            &hw,
            &query,
            mirror,
            limit.unwrap_or(12),
            only_fitting.unwrap_or(false),
        )
        .await
}

#[tauri::command]
pub async fn studio_download_remote_model(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_id: String,
    filename: String,
    mirror: MirrorId,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_download_remote_model(state.store.clone(), repo_id, filename, mirror, sink)
        .await)
}

#[tauri::command]
pub async fn studio_enhance_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    raw_prompt: String,
    mode: StudioPromptMode,
    target_family: Option<String>,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    state
        .studio
        .enhance_prompt(
            &state.store,
            &state.runtime,
            &raw_prompt,
            mode,
            target_family.as_deref(),
            sink,
        )
        .await
}

#[tauri::command]
pub async fn studio_generate_image(
    app: AppHandle,
    state: State<'_, AppState>,
    req: StudioGenerateRequest,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_generate_image(state.store.clone(), state.runtime.clone(), req, sink)
        .await)
}

#[tauri::command]
pub async fn studio_edit_image(
    app: AppHandle,
    state: State<'_, AppState>,
    req: StudioEditRequest,
) -> Result<String, AppError> {
    let sink: Arc<dyn openloom_runtime::EventSink> = Arc::new(TauriEventSink::new(app));
    Ok(state
        .studio
        .start_edit_image(state.store.clone(), state.runtime.clone(), req, sink)
        .await)
}
