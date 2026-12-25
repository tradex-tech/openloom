use std::cmp::Ordering;

use crate::planner::{
    COMPUTE_BUFFER_OVERHEAD, DGPU_VRAM_RESERVE, GIB, HINT_INTEL_SHARED_MEM_OVERRIDE,
    IGPU_SHARED_RESERVE, OS_RAM_RESERVE, WARN_LOW_MEMORY,
};
use crate::quant::{classify_quant_tier, extract_quant_label};
use crate::types::{
    BackendKind, ExperienceRating, GpuAdapter, HardwareBudgetSummary, HardwareSnapshot,
    QuantQualityTier, RemoteFitEstimate, RemoteModelResult,
};

const FAST_BUDGET_OVERHEAD: u64 = (1.5 * GIB as f64) as u64; // ~1 GiB 8K q8_0 KV + 0.5 GiB compute
const MIN_KV_ESTIMATE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
const RECLAIMABLE_OS_RESERVE: u64 = 5 * GIB;

pub const HINT_STRETCH_RAM_OR_MMAP: &str = "HINT_STRETCH_RAM_OR_MMAP";

struct BudgetPool<'a> {
    selected_gpu: Option<&'a GpuAdapter>,
    is_unified_memory: bool,
    safe_gpu: u64,
    safe_ram: u64,
    max_total_need: u64,
    reclaimable_ram: u64,
    reclaimable_total: u64,
    moe_mmap_ceiling: u64,
}

fn resolve_budget_pool(hw: &HardwareSnapshot) -> BudgetPool<'_> {
    let backend = hw.recommended_backend;
    let selected_gpu = if backend == BackendKind::Cpu {
        None
    } else {
        hw.selected_gpu_index
            .and_then(|idx| hw.gpus.iter().find(|g| g.index == idx))
            .or_else(|| hw.gpus.iter().find(|g| !g.is_software_adapter))
    };

    let is_unified_memory = selected_gpu.is_some_and(|g| g.is_integrated);
    let safe_ram = hw.free_ram_bytes.saturating_sub(OS_RAM_RESERVE);
    let reclaimable_ram = hw
        .total_ram_bytes
        .saturating_sub(RECLAIMABLE_OS_RESERVE)
        .max(safe_ram);
    let ram_mmap = (hw.total_ram_bytes as f64 * 1.25) as u64;

    let (safe_gpu, max_total_need, reclaimable_total, moe_mmap_ceiling) = match (backend, selected_gpu) {
        (BackendKind::Cpu, _) | (_, None) => (0u64, safe_ram, reclaimable_ram, ram_mmap),
        (_, Some(gpu)) if gpu.is_integrated => {
            let sg = gpu
                .shared_system_memory_bytes
                .saturating_sub(IGPU_SHARED_RESERVE)
                .min(safe_ram);
            (sg, safe_ram, reclaimable_ram, ram_mmap)
        }
        (_, Some(gpu)) => {
            let sg = gpu.dedicated_vram_bytes.saturating_sub(DGPU_VRAM_RESERVE);
            (
                sg,
                sg.saturating_add(safe_ram),
                sg.saturating_add(reclaimable_ram),
                sg.saturating_add(ram_mmap),
            )
        }
    };

    BudgetPool {
        selected_gpu,
        is_unified_memory,
        safe_gpu,
        safe_ram,
        max_total_need,
        reclaimable_ram,
        reclaimable_total,
        moe_mmap_ceiling,
    }
}

/// Computes human-readable hardware budget ceilings per `docs/03-AUTO-TIERING-SPEC.md` §7.1.
pub fn compute_hardware_budget(hw: &HardwareSnapshot) -> HardwareBudgetSummary {
    let pool = resolve_budget_pool(hw);
    let max_fast_model_bytes = if hw.recommended_backend == BackendKind::Cpu {
        0
    } else {
        pool.safe_gpu.saturating_sub(FAST_BUDGET_OVERHEAD)
    };
    let max_smooth_moe_bytes = if hw.recommended_backend == BackendKind::Cpu || pool.safe_gpu == 0 {
        0
    } else {
        pool.max_total_need.saturating_sub(FAST_BUDGET_OVERHEAD)
    };

    HardwareBudgetSummary {
        recommended_backend: hw.recommended_backend,
        is_unified_memory: pool.is_unified_memory,
        safe_gpu_bytes: pool.safe_gpu,
        safe_ram_bytes: pool.safe_ram,
        max_fast_model_bytes,
        max_smooth_moe_bytes,
    }
}

/// Heuristic check for MoE filenames (e.g., `Qwen3-30B-A3B`, `Mixtral`, `DeepSeek-MoE`).
pub fn is_likely_moe_filename(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    if lower.contains("moe") || lower.contains("mixtral") {
        return true;
    }
    // Look for "-a<digits>b" or "_a<digits>b" active-parameter tags (e.g., 30b-a3b, 235b-a22b)
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if (bytes[i] == b'-' || bytes[i] == b'_')
            && i + 3 < bytes.len()
            && bytes[i + 1] == b'a'
        {
            let mut j = i + 2;
            let mut saw_digit = false;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                if bytes[j].is_ascii_digit() {
                    saw_digit = true;
                }
                j += 1;
            }
            if saw_digit && j < bytes.len() && bytes[j] == b'b' {
                let after_ok = j + 1 == bytes.len() || !bytes[j + 1].is_ascii_alphanumeric();
                if after_ok {
                    return true;
                }
            }
        }
    }
    false
}

fn estimate_l1_full_need(size_bytes: u64) -> (u64, u64) {
    let kv_est = (size_bytes / 16).max(MIN_KV_ESTIMATE_BYTES);
    let fixed_cost = kv_est.saturating_add(COMPUTE_BUFFER_OVERHEAD);
    (fixed_cost, size_bytes.saturating_add(fixed_cost))
}

/// Millisecond L1 remote model fit estimation using only filename and total byte size (§7.2).
pub fn estimate_remote_fit(
    hw: &HardwareSnapshot,
    filename: &str,
    size_bytes: u64,
) -> RemoteFitEstimate {
    let pool = resolve_budget_pool(hw);
    let is_likely_moe = is_likely_moe_filename(filename);
    let quant_tier = classify_quant_tier(filename);
    let is_unknown_quant = extract_quant_label(filename, None) == "UNKNOWN";
    let (fixed_cost, full_need) = estimate_l1_full_need(size_bytes);

    let non_expert_est = (size_bytes as f64 * 0.20) as u64;
    let mut used_stretch = false;

    let rating = if hw.recommended_backend == BackendKind::Cpu || pool.safe_gpu == 0 {
        if full_need <= pool.safe_ram {
            ExperienceRating::UsableSlow
        } else if full_need <= pool.reclaimable_total
            || (is_likely_moe
                && non_expert_est.saturating_add(fixed_cost) <= pool.reclaimable_ram
                && full_need <= pool.moe_mmap_ceiling)
        {
            used_stretch = true;
            ExperienceRating::UsableSlow
        } else {
            ExperienceRating::NotRecommended
        }
    } else if full_need <= pool.safe_gpu {
        ExperienceRating::Fast
    } else if is_likely_moe {
        if non_expert_est.saturating_add(fixed_cost) <= pool.safe_gpu
            && full_need <= pool.max_total_need
        {
            ExperienceRating::Smooth
        } else if full_need <= pool.max_total_need {
            ExperienceRating::UsableSlow
        } else if non_expert_est.saturating_add(fixed_cost) <= pool.reclaimable_ram
            && full_need <= pool.moe_mmap_ceiling
        {
            used_stretch = true;
            ExperienceRating::UsableSlow
        } else {
            ExperienceRating::NotRecommended
        }
    } else if full_need <= pool.max_total_need {
        ExperienceRating::UsableSlow
    } else if full_need <= pool.reclaimable_total {
        used_stretch = true;
        ExperienceRating::UsableSlow
    } else {
        ExperienceRating::NotRecommended
    };

    let base_score: i16 = match rating {
        ExperienceRating::Fast => 90,
        ExperienceRating::Smooth => 75,
        ExperienceRating::UsableSlow => {
            if used_stretch {
                35
            } else {
                45
            }
        }
        ExperienceRating::NotRecommended => 10,
    };
    let quant_delta: i16 = if is_unknown_quant {
        -10
    } else {
        match quant_tier {
            QuantQualityTier::DynamicImatrix => 10,
            QuantQualityTier::BalancedRecommended => 5,
            QuantQualityTier::Lossless => 3,
            QuantQualityTier::DegradedWarning => -25,
        }
    };
    let fit_score = (base_score + quant_delta).clamp(0, 100) as u8;

    let mut reason_code = None;
    if rating == ExperienceRating::NotRecommended {
        reason_code = Some(WARN_LOW_MEMORY.to_string());
    } else if used_stretch {
        reason_code = Some(HINT_STRETCH_RAM_OR_MMAP.to_string());
    } else if let Some(gpu) = pool.selected_gpu {
        let is_intel_igpu = gpu.vendor_id == 0x8086 && gpu.is_integrated;
        let default_wddm_cap = (hw.total_ram_bytes as f64 * 0.55) as u64;
        if is_intel_igpu
            && full_need > pool.safe_gpu
            && full_need <= pool.safe_ram
            && gpu.shared_system_memory_bytes <= default_wddm_cap
        {
            reason_code = Some(HINT_INTEL_SHARED_MEM_OVERRIDE.to_string());
        }
    }

    RemoteFitEstimate {
        rating,
        fit_score,
        quant_tier,
        is_best_for_hardware: false,
        is_likely_moe,
        reason_code,
    }
}

/// Marks the single best quantization file inside a repo result slice (§7.3).
/// Excludes `NotRecommended` and `DegradedWarning` candidates.
pub fn pick_best_quant_for_repo(hw: &HardwareSnapshot, items: &mut [RemoteModelResult]) {
    for item in items.iter_mut() {
        item.is_best_for_hardware = false;
        item.fit.is_best_for_hardware = false;
    }

    let pool = resolve_budget_pool(hw);
    let safe_gpu_75 = (pool.safe_gpu as f64 * 0.75) as u64;

    let mut best_idx: Option<usize> = None;
    for (idx, item) in items.iter().enumerate() {
        if item.fit.rating == ExperienceRating::NotRecommended
            || item.fit.quant_tier == QuantQualityTier::DegradedWarning
        {
            continue;
        }
        match best_idx {
            None => best_idx = Some(idx),
            Some(cur) => {
                if compare_candidates(item, &items[cur], safe_gpu_75) == Ordering::Greater {
                    best_idx = Some(idx);
                }
            }
        }
    }

    if let Some(idx) = best_idx {
        items[idx].is_best_for_hardware = true;
        items[idx].fit.is_best_for_hardware = true;
    }
}

fn rating_rank(r: ExperienceRating) -> u8 {
    match r {
        ExperienceRating::Fast => 3,
        ExperienceRating::Smooth => 2,
        ExperienceRating::UsableSlow => 1,
        ExperienceRating::NotRecommended => 0,
    }
}

fn quant_quality_rank(item: &RemoteModelResult, safe_gpu_75: u64) -> u8 {
    let label = item.quant_label.to_ascii_uppercase();
    if label == "UNKNOWN" {
        return 0;
    }
    let (_, full_need) = estimate_l1_full_need(item.size_bytes);
    match item.fit.quant_tier {
        QuantQualityTier::Lossless => {
            if safe_gpu_75 > 0 && full_need <= safe_gpu_75 {
                6 // Plenty of headroom (>=25%) -> lossless / Q8_0 shines
            } else {
                1 // Avoid squeezing context when headroom < 25%
            }
        }
        QuantQualityTier::DynamicImatrix => 5,
        QuantQualityTier::BalancedRecommended => {
            if label.contains("Q6_K") {
                4
            } else if label.contains("Q5_K") {
                3
            } else {
                2
            }
        }
        QuantQualityTier::DegradedWarning => 0,
    }
}

fn compare_candidates(a: &RemoteModelResult, b: &RemoteModelResult, safe_gpu_75: u64) -> Ordering {
    rating_rank(a.fit.rating)
        .cmp(&rating_rank(b.fit.rating))
        .then_with(|| quant_quality_rank(a, safe_gpu_75).cmp(&quant_quality_rank(b, safe_gpu_75)))
        .then_with(|| a.fit.fit_score.cmp(&b.fit.fit_score))
        // On tie, prefer leaner file size (b.size_bytes vs a.size_bytes)
        .then_with(|| b.size_bytes.cmp(&a.size_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MirrorId;

    fn hw_intel_arc_32gb() -> HardwareSnapshot {
        HardwareSnapshot {
            os: "Windows 11 Pro".to_string(),
            arch: "x86_64".to_string(),
            cpu_brand: "Intel(R) Core(TM) Ultra 9 285H".to_string(),
            physical_cores: 16,
            p_core_count: 6,
            logical_cores: 16,
            total_ram_bytes: 32 * GIB,
            free_ram_bytes: 22 * GIB,
            gpus: vec![GpuAdapter {
                index: 0,
                name: "Intel(R) Arc(TM) 140T GPU (16GB)".to_string(),
                vendor_id: 0x8086,
                device_id: 0x7D51,
                dedicated_vram_bytes: 128 * 1024 * 1024,
                shared_system_memory_bytes: 16 * GIB,
                is_integrated: true,
                is_software_adapter: false,
            }],
            selected_gpu_index: Some(0),
            available_backends: vec![BackendKind::Vulkan, BackendKind::Cpu],
            recommended_backend: BackendKind::Vulkan,
            captured_at_ms: 0,
        }
    }

    fn make_remote(filename: &str, size_bytes: u64, hw: &HardwareSnapshot) -> RemoteModelResult {
        let fit = estimate_remote_fit(hw, filename, size_bytes);
        let quant_label = extract_quant_label(filename, None);
        RemoteModelResult {
            repo_id: "unsloth/Qwen3-30B-A3B-GGUF".to_string(),
            filename: filename.to_string(),
            size_bytes,
            shard_count: 1,
            quant_label,
            quant_quality_tier: fit.quant_tier,
            downloads: 1000,
            mirror: MirrorId::HuggingFace,
            fit,
            is_best_for_hardware: false,
        }
    }

    // T10: Hardware budget, L1 remote scoring, and best-quant picker
    #[test]
    fn t10_hardware_budget_l1_fit_and_best_quant_picker() {
        let hw = hw_intel_arc_32gb();

        // 1. Hardware budget summary
        let budget = compute_hardware_budget(&hw);
        assert_eq!(budget.recommended_backend, BackendKind::Vulkan);
        assert!(budget.is_unified_memory);
        assert_eq!(budget.safe_ram_bytes, 18 * GIB);
        assert_eq!(budget.safe_gpu_bytes, (14.5 * GIB as f64) as u64);
        assert_eq!(budget.max_fast_model_bytes, 13 * GIB);
        assert_eq!(budget.max_smooth_moe_bytes, (16.5 * GIB as f64) as u64);

        // 2. L1 estimates for 8B, 14B, 30B-A3B MoE, 70B Dense
        let f8 = estimate_remote_fit(&hw, "Qwen3-8B-Q4_K_M.gguf", 5_000_000_000);
        assert_eq!(f8.rating, ExperienceRating::Fast);
        assert!(!f8.is_likely_moe);

        let f14 = estimate_remote_fit(&hw, "Qwen3-14B-Q4_K_M.gguf", 9_000_000_000);
        assert_eq!(f14.rating, ExperienceRating::Fast);

        let f30_moe = estimate_remote_fit(&hw, "Qwen3-30B-A3B-UD-Q4_K_M.gguf", 17_500_000_000);
        assert!(f30_moe.is_likely_moe);
        assert_eq!(f30_moe.rating, ExperienceRating::Smooth);
        assert_eq!(
            f30_moe.reason_code.as_deref(),
            Some(HINT_INTEL_SHARED_MEM_OVERRIDE)
        );

        let f70 = estimate_remote_fit(&hw, "Llama-3-70B-Q4_K_M.gguf", 42_000_000_000);
        assert_eq!(f70.rating, ExperienceRating::NotRecommended);
        assert_eq!(f70.reason_code.as_deref(), Some(WARN_LOW_MEMORY));

        // 3. Best quant picker: excludes degraded Q2_K & oversized Q8_0, picks UD-Q4_K_M
        let mut repo_files = vec![
            make_remote("Qwen3-14B-Q2_K.gguf", 5_500_000_000, &hw),
            make_remote("Qwen3-14B-Q4_K_M.gguf", 9_000_000_000, &hw),
            make_remote("Qwen3-14B-UD-Q4_K_M.gguf", 9_200_000_000, &hw),
            make_remote("Qwen3-14B-Q6_K.gguf", 12_000_000_000, &hw),
            make_remote("Qwen3-14B-Q8_0.gguf", 15_500_000_000, &hw), // exceeds safe_gpu
        ];
        pick_best_quant_for_repo(&hw, &mut repo_files);

        let best: Vec<&str> = repo_files
            .iter()
            .filter(|r| r.is_best_for_hardware)
            .map(|r| r.filename.as_str())
            .collect();
        assert_eq!(best, vec!["Qwen3-14B-UD-Q4_K_M.gguf"]);
        assert!(repo_files[2].fit.is_best_for_hardware);

        // 4. Q6_K beats Q4_K_M when no Dynamic/imatrix variant exists and fits Fast
        let mut balanced_only = vec![
            make_remote("Model-14B-Q4_K_M.gguf", 9_000_000_000, &hw),
            make_remote("Model-14B-Q6_K.gguf", 12_000_000_000, &hw),
            make_remote("Model-14B-Q2_K.gguf", 5_500_000_000, &hw),
        ];
        pick_best_quant_for_repo(&hw, &mut balanced_only);
        assert!(balanced_only[1].is_best_for_hardware);
        assert!(!balanced_only[0].is_best_for_hardware);
        assert!(!balanced_only[2].is_best_for_hardware);
    }

    #[test]
    fn unknown_quant_is_penalized_and_loses_to_known_q4_k_m() {
        let hw = hw_intel_arc_32gb();
        let unknown = make_remote("mystery-model-custom.gguf", 5_000_000_000, &hw);
        let q4 = make_remote("mystery-model-Q4_K_M.gguf", 5_000_000_000, &hw);
        assert_eq!(unknown.quant_label, "UNKNOWN");
        assert!(unknown.fit.fit_score < q4.fit.fit_score);

        let mut candidates = vec![unknown, q4];
        pick_best_quant_for_repo(&hw, &mut candidates);
        assert!(!candidates[0].is_best_for_hardware);
        assert!(candidates[1].is_best_for_hardware);
    }

    #[test]
    fn tight_ram_laptop_rates_stretch_dense_and_qwen4_moe_as_usable_slow() {
        let mut hw = hw_intel_arc_32gb();
        hw.free_ram_bytes = 15 * GIB;

        let qwen3_8b = estimate_remote_fit(&hw, "Qwen3-8B-Q4_K_M.gguf", 5_000_000_000);
        assert_eq!(qwen3_8b.rating, ExperienceRating::Fast);

        let qwen3_14b = estimate_remote_fit(&hw, "Qwen3-14B-Q4_K_M.gguf", 14_000_000_000);
        assert_eq!(qwen3_14b.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            qwen3_14b.reason_code.as_deref(),
            Some(HINT_STRETCH_RAM_OR_MMAP)
        );

        let qwen4_q4 = estimate_remote_fit(&hw, "Qwen4-35B-A3B-UD-Q4_K_M.gguf", 35_200_000_000);
        assert_eq!(qwen4_q4.rating, ExperienceRating::UsableSlow);
        assert_eq!(
            qwen4_q4.reason_code.as_deref(),
            Some(HINT_STRETCH_RAM_OR_MMAP)
        );

        let qwen4_q6 = estimate_remote_fit(&hw, "Qwen4-35B-A3B-Q6_K.gguf", 51_000_000_000);
        assert_eq!(qwen4_q6.rating, ExperienceRating::NotRecommended);

        let llama_70b = estimate_remote_fit(&hw, "Llama-3-70B-Q4_K_M.gguf", 42_000_000_000);
        assert_eq!(llama_70b.rating, ExperienceRating::NotRecommended);
    }
}
