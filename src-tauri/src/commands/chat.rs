use std::sync::Arc;

use openloom_core::profiles::match_model_profile;
use openloom_core::{
    AppError, Conversation, MessageRecord, ModelProfile, Project, SamplingOverrides,
};
use tauri::{AppHandle, State};

use crate::event_sink::TauriEventSink;
use crate::AppState;

#[tauri::command]
pub async fn list_projects(state: State<'_, AppState>) -> Result<Vec<Project>, AppError> {
    state.store.list_projects()
}

#[tauri::command]
pub async fn create_project(
    name: String,
    system_prompt: Option<String>,
    state: State<'_, AppState>,
) -> Result<Project, AppError> {
    state.store.create_project(&name, system_prompt.as_deref())
}

#[tauri::command]
pub async fn update_project(
    project_id: String,
    name: Option<String>,
    system_prompt: Option<String>,
    state: State<'_, AppState>,
) -> Result<Project, AppError> {
    let sys_opt = system_prompt.as_ref().map(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    state
        .store
        .update_project(&project_id, name.as_deref(), sys_opt)
}

#[tauri::command]
pub async fn delete_project(
    project_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.delete_project(&project_id)
}

#[tauri::command]
pub async fn move_conversation_to_project(
    conversation_id: String,
    project_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Conversation, AppError> {
    state
        .store
        .move_conversation_to_project(&conversation_id, project_id.as_deref())
}

#[tauri::command]
pub async fn list_conversations(state: State<'_, AppState>) -> Result<Vec<Conversation>, AppError> {
    state.store.list_conversations()
}

#[tauri::command]
pub async fn create_conversation(
    title: Option<String>,
    model_id: Option<String>,
    system_prompt: Option<String>,
    project_id: Option<String>,
    state: State<'_, AppState>,
) -> Result<Conversation, AppError> {
    state.store.create_conversation(
        title.as_deref(),
        model_id.as_deref(),
        system_prompt.as_deref(),
        project_id.as_deref(),
    )
}

#[tauri::command]
pub async fn update_conversation(
    conversation_id: String,
    title: Option<String>,
    system_prompt: Option<String>,
    state: State<'_, AppState>,
) -> Result<Conversation, AppError> {
    let sys_opt = system_prompt.as_ref().map(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    state
        .store
        .update_conversation(&conversation_id, title.as_deref(), sys_opt)
}

#[tauri::command]
pub async fn get_messages(
    conversation_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<MessageRecord>, AppError> {
    state.store.get_messages(&conversation_id)
}

#[tauri::command]
pub async fn delete_conversation(
    conversation_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.delete_conversation(&conversation_id)
}

#[tauri::command]
pub async fn delete_message(
    message_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.delete_message(&message_id)
}

#[tauri::command]
pub async fn send_chat_message(
    conversation_id: String,
    content: String,
    sampling_overrides: Option<SamplingOverrides>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .chat
        .send_chat_message(
            state.store.clone(),
            state.runtime.clone(),
            conversation_id,
            content,
            sampling_overrides,
            sink,
        )
        .await
}

#[tauri::command]
pub async fn regenerate_last_message(
    conversation_id: String,
    sampling_overrides: Option<SamplingOverrides>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, AppError> {
    let Some(prompt) = state.store.pop_last_turn_for_regenerate(&conversation_id)? else {
        return Err(AppError::InvalidArgument(
            "No previous message to regenerate".to_string(),
        ));
    };
    let sink = Arc::new(TauriEventSink::new(app));
    state
        .chat
        .send_chat_message(
            state.store.clone(),
            state.runtime.clone(),
            conversation_id,
            prompt,
            sampling_overrides,
            sink,
        )
        .await
}

#[tauri::command]
pub async fn abort_generation(
    request_id: String,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.chat.abort_generation(&request_id).await
}

#[tauri::command]
pub async fn get_model_profile(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<ModelProfile, AppError> {
    let model = state.store.get_model(&model_id)?;
    let arch = model.architecture.as_deref().unwrap_or("");
    Ok(match_model_profile(arch, &model.display_name))
}
