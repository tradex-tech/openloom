use std::path::Path;

use async_trait::async_trait;
use openloom_core::planner::GIB;
use openloom_core::{AppError, BackendKind, GpuAdapter, HardwareSnapshot, MemoryReading};
use sysinfo::System;
use windows::core::Interface;
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    DXGI_ERROR_NOT_FOUND, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

use super::{current_timestamp_ms, HardwareProbe};

const VENDOR_MICROSOFT: u32 = 0x1414;
const VENDOR_INTEL: u32 = 0x8086;
const VENDOR_AMD: u32 = 0x1002;
const VENDOR_NVIDIA: u32 = 0x10DE;

pub struct WindowsHardwareProbe;

impl WindowsHardwareProbe {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsHardwareProbe {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl HardwareProbe for WindowsHardwareProbe {
    async fn snapshot(&self) -> Result<HardwareSnapshot, AppError> {
        tokio::task::spawn_blocking(collect_windows_snapshot)
            .await
            .map_err(|e| AppError::HardwareProbe(format!("Join error: {e}")))?
    }

    async fn refresh_memory(&self) -> Result<MemoryReading, AppError> {
        tokio::task::spawn_blocking(|| {
            let mut sys = System::new();
            sys.refresh_memory();
            let total_ram_bytes = sys.total_memory();
            let free_ram_bytes = sys.available_memory();
            let (gpu_vram_used_bytes, gpu_vram_budget_bytes) =
                match query_primary_gpu_vram_usage_capped(total_ram_bytes) {
                    Some((used, budget)) => (Some(used), Some(budget)),
                    None => (None, None),
                };
            Ok(MemoryReading {
                total_ram_bytes,
                free_ram_bytes,
                gpu_vram_used_bytes,
                gpu_vram_budget_bytes,
                captured_at_ms: current_timestamp_ms(),
            })
        })
        .await
        .map_err(|e| AppError::HardwareProbe(format!("Join error: {e}")))?
    }
}

/// Queries live DXGI video memory usage `(used_bytes, budget_bytes)` for the primary GPU.
/// For integrated UMA GPUs, sums `LOCAL + NON_LOCAL` segments capped to total system RAM.
pub fn query_primary_gpu_vram_usage() -> Option<(u64, u64)> {
    let mut sys = System::new();
    sys.refresh_memory();
    query_primary_gpu_vram_usage_capped(sys.total_memory())
}

fn query_primary_gpu_vram_usage_capped(total_ram_bytes: u64) -> Option<(u64, u64)> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut candidates: Vec<(
        GpuAdapter,
        windows::Win32::Graphics::Dxgi::IDXGIAdapter1,
        windows::Win32::Foundation::LUID,
    )> = Vec::new();
    let mut dxgi_idx: u32 = 0;

    loop {
        let adapter = match unsafe { factory.EnumAdapters1(dxgi_idx) } {
            Ok(a) => a,
            Err(err) if err.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(_) => break,
        };
        dxgi_idx += 1;

        let desc = match unsafe { adapter.GetDesc1() } {
            Ok(d) => d,
            Err(_) => continue,
        };
        let is_software = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0
            || desc.VendorId == VENDOR_MICROSOFT;
        if is_software {
            continue;
        }
        let dedicated_vram_bytes = desc.DedicatedVideoMemory as u64;
        let shared_system_memory_bytes = desc.SharedSystemMemory as u64;
        let is_integrated = classify_integrated(desc.VendorId, dedicated_vram_bytes);
        candidates.push((
            GpuAdapter {
                index: candidates.len(),
                name: utf16_array_to_string(&desc.Description),
                vendor_id: desc.VendorId,
                device_id: desc.DeviceId,
                dedicated_vram_bytes,
                shared_system_memory_bytes,
                is_integrated,
                is_software_adapter: false,
            },
            adapter,
            desc.AdapterLuid,
        ));
    }

    let gpus: Vec<GpuAdapter> = candidates.iter().map(|(g, _, _)| g.clone()).collect();
    let primary_idx = select_primary_gpu(&gpus)?;
    let (primary_gpu, primary_adapter, luid) = candidates.get(primary_idx)?;

    // Budget comes from DXGI adapter memory info.
    let budget = if let Ok(adapter3) = primary_adapter.cast::<IDXGIAdapter3>() {
        let mut local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        let local_ok = unsafe {
            adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local_info)
        }
        .is_ok();
        if local_ok {
            if primary_gpu.is_integrated {
                let mut non_local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                let non_local_ok = unsafe {
                    adapter3.QueryVideoMemoryInfo(
                        0,
                        DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
                        &mut non_local_info,
                    )
                }
                .is_ok();
                let raw_budget = local_info
                    .Budget
                    .saturating_add(if non_local_ok { non_local_info.Budget } else { 0 });
                if total_ram_bytes > 0 {
                    raw_budget.min(total_ram_bytes)
                } else {
                    raw_budget
                }
            } else {
                local_info.Budget
            }
        } else {
            0
        }
    } else {
        0
    };

    // System-wide adapter usage comes from Win32 PDH keyed by DXGI AdapterLuid
    // (because IDXGIAdapter3::QueryVideoMemoryInfo only reports the calling process).
    let (dedicated_used, shared_used) = query_pdh_gpu_adapter_memory(luid.HighPart, luid.LowPart)?;
    let used = if primary_gpu.is_integrated {
        dedicated_used.saturating_add(shared_used)
    } else {
        dedicated_used
    };
    if used == 0 {
        return None;
    }

    let fallback_budget = if primary_gpu.is_integrated {
        primary_gpu.shared_system_memory_bytes
    } else {
        primary_gpu.dedicated_vram_bytes
    };
    Some((used, if budget > 0 { budget } else { fallback_budget }))
}

fn query_pdh_gpu_adapter_memory(luid_high: i32, luid_low: u32) -> Option<(u64, u64)> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
        PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_LARGE,
    };

    let instance = format!(
        "luid_0x{:08X}_0x{:08X}_phys_0",
        luid_high as u32, luid_low
    );
    let ded_path: Vec<u16> = format!("\\GPU Adapter Memory({instance})\\Dedicated Usage\0")
        .encode_utf16()
        .collect();
    let shr_path: Vec<u16> = format!("\\GPU Adapter Memory({instance})\\Shared Usage\0")
        .encode_utf16()
        .collect();

    unsafe {
        let mut query: isize = 0;
        if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
            return None;
        }

        let mut ded_counter: isize = 0;
        let mut shr_counter: isize = 0;
        let ded_ok = PdhAddEnglishCounterW(query, PCWSTR(ded_path.as_ptr()), 0, &mut ded_counter) == 0;
        let shr_ok = PdhAddEnglishCounterW(query, PCWSTR(shr_path.as_ptr()), 0, &mut shr_counter) == 0;

        let result = if (ded_ok || shr_ok) && PdhCollectQueryData(query) == 0 {
            let mut ded_val = 0u64;
            if ded_ok {
                let mut val = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(ded_counter, PDH_FMT_LARGE, None, &mut val) == 0 {
                    ded_val = val.Anonymous.largeValue.max(0) as u64;
                }
            }
            let mut shr_val = 0u64;
            if shr_ok {
                let mut val = PDH_FMT_COUNTERVALUE::default();
                if PdhGetFormattedCounterValue(shr_counter, PDH_FMT_LARGE, None, &mut val) == 0 {
                    shr_val = val.Anonymous.largeValue.max(0) as u64;
                }
            }
            Some((ded_val, shr_val))
        } else {
            None
        };

        let _ = PdhCloseQuery(query);
        result
    }
}

fn collect_windows_snapshot() -> Result<HardwareSnapshot, AppError> {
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
    let p_core_count = detect_p_core_count(physical_cores);

    let os_name = System::long_os_version().unwrap_or_else(|| "Windows".to_string());
    let gpus = enumerate_dxgi_adapters();
    let selected_gpu_index = select_primary_gpu(&gpus);
    let (available_backends, recommended_backend) = probe_backends(&gpus, selected_gpu_index);

    Ok(HardwareSnapshot {
        os: os_name,
        arch: std::env::consts::ARCH.to_string(),
        cpu_brand,
        physical_cores,
        p_core_count,
        logical_cores,
        total_ram_bytes: sys.total_memory(),
        free_ram_bytes: sys.available_memory(),
        gpus,
        selected_gpu_index,
        available_backends,
        recommended_backend,
        captured_at_ms: current_timestamp_ms(),
    })
}

fn enumerate_dxgi_adapters() -> Vec<GpuAdapter> {
    let mut result = Vec::new();
    let factory: IDXGIFactory1 = match unsafe { CreateDXGIFactory1() } {
        Ok(f) => f,
        Err(err) => {
            tracing::warn!("CreateDXGIFactory1 failed: {err}");
            return result;
        }
    };

    let mut dxgi_idx: u32 = 0;
    loop {
        let adapter = match unsafe { factory.EnumAdapters1(dxgi_idx) } {
            Ok(a) => a,
            Err(err) if err.code() == DXGI_ERROR_NOT_FOUND => break,
            Err(err) => {
                tracing::warn!("EnumAdapters1({dxgi_idx}) failed: {err}");
                break;
            }
        };
        dxgi_idx += 1;

        let desc = match unsafe { adapter.GetDesc1() } {
            Ok(d) => d,
            Err(err) => {
                tracing::warn!("GetDesc1 failed: {err}");
                continue;
            }
        };

        let is_software = (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0
            || desc.VendorId == VENDOR_MICROSOFT;
        if is_software {
            continue;
        }

        let name = utf16_array_to_string(&desc.Description);
        let dedicated_vram_bytes = desc.DedicatedVideoMemory as u64;
        let shared_system_memory_bytes = desc.SharedSystemMemory as u64;
        let is_integrated = classify_integrated(desc.VendorId, dedicated_vram_bytes);

        result.push(GpuAdapter {
            index: result.len(),
            name,
            vendor_id: desc.VendorId,
            device_id: desc.DeviceId,
            dedicated_vram_bytes,
            shared_system_memory_bytes,
            is_integrated,
            is_software_adapter: false,
        });
    }

    result
}

fn classify_integrated(vendor_id: u32, dedicated_vram_bytes: u64) -> bool {
    if dedicated_vram_bytes >= 3 * GIB {
        return false;
    }
    if vendor_id == VENDOR_INTEL && dedicated_vram_bytes < GIB {
        return true;
    }
    if vendor_id == VENDOR_AMD && dedicated_vram_bytes <= 2 * GIB {
        return true;
    }
    vendor_id == VENDOR_INTEL || vendor_id == VENDOR_AMD
}

fn select_primary_gpu(gpus: &[GpuAdapter]) -> Option<usize> {
    let best_dgpu = gpus
        .iter()
        .filter(|g| !g.is_software_adapter && !g.is_integrated)
        .max_by_key(|g| g.dedicated_vram_bytes);
    if let Some(g) = best_dgpu {
        return Some(g.index);
    }

    gpus.iter()
        .filter(|g| !g.is_software_adapter && g.is_integrated)
        .max_by_key(|g| g.shared_system_memory_bytes)
        .map(|g| g.index)
}

fn probe_backends(
    gpus: &[GpuAdapter],
    selected_gpu_index: Option<usize>,
) -> (Vec<BackendKind>, BackendKind) {
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let system32 = Path::new(&sys_root).join("System32");
    let has_vulkan_dll = system32.join("vulkan-1.dll").exists();
    let has_cuda_dll = system32.join("nvcuda.dll").exists();

    let has_any_gpu = gpus.iter().any(|g| !g.is_software_adapter);
    let has_nvidia_gpu = gpus
        .iter()
        .any(|g| !g.is_software_adapter && g.vendor_id == VENDOR_NVIDIA);

    let mut available = Vec::new();
    if has_nvidia_gpu && has_cuda_dll {
        available.push(BackendKind::Cuda);
    }
    if has_any_gpu && has_vulkan_dll {
        available.push(BackendKind::Vulkan);
    }
    available.push(BackendKind::Cpu);

    let selected_is_nvidia_dgpu = selected_gpu_index
        .and_then(|idx| gpus.iter().find(|g| g.index == idx))
        .is_some_and(|g| g.vendor_id == VENDOR_NVIDIA && !g.is_integrated);

    let recommended = if selected_is_nvidia_dgpu && available.contains(&BackendKind::Cuda) {
        BackendKind::Cuda
    } else if has_any_gpu && available.contains(&BackendKind::Vulkan) {
        BackendKind::Vulkan
    } else {
        BackendKind::Cpu
    };

    (available, recommended)
}

/// Counts Intel/hybrid P-Cores using `GetLogicalProcessorInformationEx(RelationProcessorCore)`.
/// Falls back to `physical_cores` if uniform, failed, or `< 2`.
fn detect_p_core_count(physical_cores: usize) -> usize {
    let mut buffer_len: u32 = 0;
    let first =
        unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut buffer_len) };
    if let Err(err) = first {
        if err.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() {
            return physical_cores.max(1);
        }
    }
    if buffer_len == 0 {
        return physical_cores.max(1);
    }

    let mut buffer = vec![0u8; buffer_len as usize];
    let second = unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buffer.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX),
            &mut buffer_len,
        )
    };
    if second.is_err() {
        return physical_cores.max(1);
    }

    let mut efficiency_classes: Vec<u8> = Vec::new();
    let mut offset = 0usize;
    let total = buffer_len as usize;
    while offset + std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= total {
        let info = unsafe {
            &*(buffer.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
        };
        if info.Size == 0 {
            break;
        }
        if info.Relationship == RelationProcessorCore {
            let eff = unsafe { info.Anonymous.Processor.EfficiencyClass };
            efficiency_classes.push(eff);
        }
        offset += info.Size as usize;
    }

    if efficiency_classes.is_empty() {
        return physical_cores.max(1);
    }

    let max_eff = *efficiency_classes.iter().max().unwrap_or(&0);
    let min_eff = *efficiency_classes.iter().min().unwrap_or(&0);
    if max_eff == min_eff {
        return physical_cores.max(1);
    }

    let p_cores = efficiency_classes.iter().filter(|&&e| e == max_eff).count();
    if p_cores < 2 {
        physical_cores.max(1)
    } else {
        p_cores.min(physical_cores.max(1))
    }
}

fn utf16_array_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}
