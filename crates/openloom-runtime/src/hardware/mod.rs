pub mod fallback;
#[cfg(windows)]
pub mod windows;

use async_trait::async_trait;
use openloom_core::{AppError, HardwareSnapshot, MemoryReading};

#[async_trait]
pub trait HardwareProbe: Send + Sync {
    async fn snapshot(&self) -> Result<HardwareSnapshot, AppError>;
    async fn refresh_memory(&self) -> Result<MemoryReading, AppError>;
}

pub fn create_hardware_probe() -> Box<dyn HardwareProbe> {
    #[cfg(windows)]
    {
        Box::new(windows::WindowsHardwareProbe::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(fallback::FallbackHardwareProbe::new())
    }
}

/// Queries live primary GPU video memory usage `(used_bytes, budget_bytes)` where supported.
pub fn query_primary_gpu_vram_usage() -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        windows::query_primary_gpu_vram_usage()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub(crate) fn current_timestamp_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::planner::GIB;
    use openloom_core::BackendKind;

    #[tokio::test]
    async fn probe_snapshot_reports_valid_hardware() {
        let probe = create_hardware_probe();
        let snap = probe.snapshot().await.expect("hardware snapshot should succeed");
        println!(
            "HardwareSnapshot:\n{}",
            serde_json::to_string_pretty(&snap).unwrap()
        );

        assert!(snap.total_ram_bytes > 0);
        assert!(snap.free_ram_bytes > 0);
        assert!(snap.free_ram_bytes <= snap.total_ram_bytes);
        assert!(snap.physical_cores >= 1);
        assert!(snap.p_core_count >= 1 && snap.p_core_count <= snap.physical_cores);
        assert!(snap.available_backends.contains(&BackendKind::Cpu));

        let reading = probe.refresh_memory().await.expect("refresh memory should succeed");
        assert_eq!(reading.total_ram_bytes, snap.total_ram_bytes);
        assert!(reading.free_ram_bytes > 0);

        #[cfg(windows)]
        {
            if let Some(gpu) = snap.selected_gpu_index.and_then(|i| snap.gpus.iter().find(|g| g.index == i)) {
                println!(
                    "Selected GPU: {} (dedicated={} MiB, shared={:.2} GiB, integrated={})",
                    gpu.name,
                    gpu.dedicated_vram_bytes / (1024 * 1024),
                    gpu.shared_system_memory_bytes as f64 / GIB as f64,
                    gpu.is_integrated
                );
                if gpu.vendor_id == 0x8086 && gpu.is_integrated {
                    assert_eq!(snap.recommended_backend, BackendKind::Vulkan);
                    assert!(gpu.shared_system_memory_bytes > 8 * GIB);
                }
            }
        }
    }
}
