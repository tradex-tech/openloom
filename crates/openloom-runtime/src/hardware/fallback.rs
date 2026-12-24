use async_trait::async_trait;
use openloom_core::{AppError, BackendKind, HardwareSnapshot, MemoryReading};
use sysinfo::System;

use super::{current_timestamp_ms, HardwareProbe};

pub struct FallbackHardwareProbe;

impl FallbackHardwareProbe {
    pub fn new() -> Self {
        Self
    }
}

impl Default for FallbackHardwareProbe {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HardwareProbe for FallbackHardwareProbe {
    async fn snapshot(&self) -> Result<HardwareSnapshot, AppError> {
        tokio::task::spawn_blocking(|| {
            let mut sys = System::new();
            sys.refresh_memory();
            sys.refresh_cpu_all();

            let cpu_brand = sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unknown CPU".to_string());
            let logical_cores = sys.cpus().len().max(1);
            let physical_cores = sys.physical_core_count().unwrap_or(logical_cores).max(1);
            let os_name = System::long_os_version().unwrap_or_else(|| std::env::consts::OS.to_string());

            Ok(HardwareSnapshot {
                os: os_name,
                arch: std::env::consts::ARCH.to_string(),
                cpu_brand,
                physical_cores,
                p_core_count: physical_cores,
                logical_cores,
                total_ram_bytes: sys.total_memory(),
                free_ram_bytes: sys.available_memory(),
                gpus: Vec::new(),
                selected_gpu_index: None,
                available_backends: vec![BackendKind::Cpu],
                recommended_backend: BackendKind::Cpu,
                captured_at_ms: current_timestamp_ms(),
            })
        })
        .await
        .map_err(|e| AppError::HardwareProbe(format!("Join error: {e}")))?
    }

    async fn refresh_memory(&self) -> Result<MemoryReading, AppError> {
        tokio::task::spawn_blocking(|| {
            let mut sys = System::new();
            sys.refresh_memory();
            Ok(MemoryReading {
                total_ram_bytes: sys.total_memory(),
                free_ram_bytes: sys.available_memory(),
                gpu_vram_used_bytes: None,
                gpu_vram_budget_bytes: None,
                captured_at_ms: current_timestamp_ms(),
            })
        })
        .await
        .map_err(|e| AppError::HardwareProbe(format!("Join error: {e}")))?
    }
}
