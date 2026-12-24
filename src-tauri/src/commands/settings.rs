use std::collections::HashMap;
use std::fs;

use openloom_core::AppError;
use openloom_runtime::resolve_logs_dir;
use serde_json::Value;
use tauri::State;

use crate::AppState;

#[tauri::command]
pub async fn get_all_settings(
    state: State<'_, AppState>,
) -> Result<HashMap<String, Value>, AppError> {
    state.store.get_all_settings()
}

#[tauri::command]
pub async fn set_setting(
    key: String,
    value: Value,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.store.set_setting(&key, &value)
}

#[tauri::command]
pub async fn open_logs_dir() -> Result<(), AppError> {
    let dir = resolve_logs_dir();
    fs::create_dir_all(&dir)?;

    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| AppError::Io(format!("Failed opening logs folder: {e}")))?;
    }
    Ok(())
}
