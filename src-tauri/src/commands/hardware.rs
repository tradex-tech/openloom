use std::path::Path;
use std::time::Instant;

use openloom_core::fit::compute_hardware_budget;
use openloom_core::gguf::parse_gguf_file;
use openloom_core::planner::compute_launch_plan;
use openloom_core::{
    AppError, HardwareBudgetSummary, HardwareSnapshot, InspectAndPlanResult, MemoryReading,
    MemoryUsageReport, PlanOverrides,
};
use openloom_runtime::create_hardware_probe;

#[tauri::command]
pub async fn get_hardware_snapshot() -> Result<HardwareSnapshot, AppError> {
    create_hardware_probe().snapshot().await
}

#[tauri::command]
pub async fn get_hardware_budget() -> Result<HardwareBudgetSummary, AppError> {
    let hw = create_hardware_probe().snapshot().await?;
    Ok(compute_hardware_budget(&hw))
}

#[tauri::command]
pub async fn refresh_memory() -> Result<MemoryReading, AppError> {
    create_hardware_probe().refresh_memory().await
}

#[tauri::command]
pub async fn get_top_memory_processes(
    limit: Option<usize>,
) -> Result<MemoryUsageReport, AppError> {
    openloom_runtime::get_top_memory_processes(limit.unwrap_or(8)).await
}

#[tauri::command]
pub async fn inspect_gguf_and_plan(
    path: String,
    overrides: Option<PlanOverrides>,
) -> Result<InspectAndPlanResult, AppError> {
    let trimmed = path.trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        return Err(AppError::InvalidArgument("GGUF path cannot be empty".to_string()));
    }

    let hw = create_hardware_probe().snapshot().await?;
    let (metadata, parse_ms) = tokio::task::spawn_blocking(move || -> Result<_, AppError> {
        let start = Instant::now();
        let meta = parse_gguf_file(Path::new(&trimmed))?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        Ok((meta, elapsed_ms))
    })
    .await
    .map_err(|e| AppError::Internal(format!("Join error: {e}")))??;

    let plan = compute_launch_plan(&hw, &metadata, overrides.as_ref());
    Ok(InspectAndPlanResult {
        metadata,
        plan,
        parse_ms,
    })
}
