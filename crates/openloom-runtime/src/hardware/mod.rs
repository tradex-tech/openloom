pub mod fallback;
#[cfg(windows)]
pub mod windows;

use std::collections::HashMap;

use async_trait::async_trait;
use openloom_core::{
    AppError, HardwareSnapshot, MemoryProcessEntry, MemoryReading, MemoryUsageReport,
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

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

const MIN_PROCESS_REPORT_BYTES: u64 = 32 * 1024 * 1024; // 32 MiB

const EXCLUDED_PROCESS_NAMES: &[&str] = &[
    "system",
    "idle",
    "system idle process",
    "registry",
    "memory compression",
    "svchost",
    "csrss",
    "smss",
    "lsass",
    "wininit",
    "winlogon",
    "services",
    "dwm",
    "ntoskrnl",
    "msmpeng",
    "nissrv",
    "securityhealthservice",
    "explorer",
    "openloom",
    "llama-server",
    "sd-cli",
    "realesrgan-ncnn-vulkan",
    "searchhost",
    "searchindexer",
    "fontdrvhost",
    "audiodg",
    "ctfmon",
    "runtimebroker",
    "sihost",
    "taskhostw",
    "startmenuexperiencehost",
    "shellexperiencehost",
    "textinputhost",
    "conhost",
    "wmiprvse",
    "spoolsv",
    "dllhost",
    "dashost",
    "lsaiso",
    "sgrmbroker",
    "smartscreen",
    "taskmgr",
    "applicationframehost",
    "widgets",
    "widgetservice",
    "phoneexperiencehost",
    "lockapp",
    "useroobebroker",
    "mousocoreworker",
    "tiworker",
    "trustedinstaller",
];

fn normalize_process_name(raw_name: &str) -> (String, String) {
    let trimmed = raw_name.trim();
    let without_exe = if trimmed.len() >= 4 && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".exe")
    {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };
    (without_exe.to_ascii_lowercase(), without_exe.to_string())
}

fn map_process_group(norm: &str, display_fallback: &str) -> (String, String) {
    match norm {
        "chrome" => ("chrome".to_string(), "Google Chrome".to_string()),
        "msedge" => ("msedge".to_string(), "Microsoft Edge".to_string()),
        "msedgewebview2" => ("msedgewebview2".to_string(), "Edge WebView2".to_string()),
        "firefox" => ("firefox".to_string(), "Firefox".to_string()),
        "brave" => ("brave".to_string(), "Brave Browser".to_string()),
        "cursor" => ("cursor".to_string(), "Cursor".to_string()),
        "code" => ("code".to_string(), "VS Code".to_string()),
        "antigravity" => ("antigravity".to_string(), "Antigravity".to_string()),
        "wechat" | "weixin" | "wechatappex" => ("wechat".to_string(), "WeChat".to_string()),
        "line" => ("line".to_string(), "LINE".to_string()),
        "discord" => ("discord".to_string(), "Discord".to_string()),
        "slack" => ("slack".to_string(), "Slack".to_string()),
        "teams" | "ms-teams" => ("teams".to_string(), "Microsoft Teams".to_string()),
        "telegram" => ("telegram".to_string(), "Telegram".to_string()),
        "ollama" | "ollama_llama_server" => ("ollama".to_string(), "Ollama".to_string()),
        "lm studio" => ("lm studio".to_string(), "LM Studio".to_string()),
        "docker desktop" | "com.docker.backend" | "vmmem" | "vmmemwsl" => {
            ("docker-wsl".to_string(), "Docker / WSL".to_string())
        }
        "photoshop" => ("photoshop".to_string(), "Adobe Photoshop".to_string()),
        "figma" => ("figma".to_string(), "Figma".to_string()),
        "obs64" => ("obs64".to_string(), "OBS Studio".to_string()),
        "steam" | "steamwebhelper" => ("steam".to_string(), "Steam".to_string()),
        "spotify" => ("spotify".to_string(), "Spotify".to_string()),
        "notion" => ("notion".to_string(), "Notion".to_string()),
        _ => (norm.to_string(), display_fallback.to_string()),
    }
}

/// Returns a safe read-only snapshot of top memory-consuming user apps grouped by logical app name.
pub async fn get_top_memory_processes(limit: usize) -> Result<MemoryUsageReport, AppError> {
    let clamped_limit = limit.clamp(1, 20);
    tokio::task::spawn_blocking(move || {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory(),
        );

        let total_ram_bytes = sys.total_memory();
        let free_ram_bytes = sys.available_memory();
        let used_ram_bytes = total_ram_bytes.saturating_sub(free_ram_bytes);

        let mut grouped: HashMap<String, MemoryProcessEntry> = HashMap::new();

        for proc_info in sys.processes().values() {
            let raw_name = proc_info.name().to_string_lossy();
            let (norm, without_exe) = normalize_process_name(&raw_name);
            if norm.is_empty() || EXCLUDED_PROCESS_NAMES.contains(&norm.as_str()) {
                continue;
            }
            let (group_key, display_name) = map_process_group(&norm, &without_exe);
            let mem = proc_info.memory();
            let entry = grouped.entry(group_key.clone()).or_insert_with(|| MemoryProcessEntry {
                name: display_name,
                process_name: group_key,
                memory_bytes: 0,
                process_count: 0,
            });
            entry.memory_bytes = entry.memory_bytes.saturating_add(mem);
            entry.process_count = entry.process_count.saturating_add(1);
        }

        let mut top_processes: Vec<MemoryProcessEntry> = grouped
            .into_values()
            .filter(|e| e.memory_bytes >= MIN_PROCESS_REPORT_BYTES)
            .collect();
        top_processes.sort_by_key(|a| std::cmp::Reverse(a.memory_bytes));
        top_processes.truncate(clamped_limit);

        Ok(MemoryUsageReport {
            total_ram_bytes,
            free_ram_bytes,
            used_ram_bytes,
            top_processes,
        })
    })
    .await
    .map_err(|e| AppError::HardwareProbe(format!("Join error: {e}")))?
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
    async fn top_memory_processes_returns_sorted_report() {
        let report = get_top_memory_processes(8)
            .await
            .expect("top memory report should succeed");
        assert!(report.total_ram_bytes > 0);
        assert!(report.used_ram_bytes <= report.total_ram_bytes);
        assert!(report.top_processes.len() <= 8);

        for pair in report.top_processes.windows(2) {
            assert!(pair[0].memory_bytes >= pair[1].memory_bytes);
        }
        for entry in &report.top_processes {
            assert!(!EXCLUDED_PROCESS_NAMES.contains(&entry.process_name.as_str()));
            assert!(entry.memory_bytes >= MIN_PROCESS_REPORT_BYTES);
            assert!(entry.process_count >= 1);
        }
    }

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
