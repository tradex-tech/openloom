use crate::planner::kv_cache::estimate_kv_cache_bytes;
use crate::planner::{build_llama_cli_args, COMPUTE_BUFFER_OVERHEAD};
use crate::types::{GgufMetadata, KvCacheType, LaunchPlan};

/// Case-insensitive OOM signatures matching `docs/03-AUTO-TIERING-SPEC.md` §5.
const OOM_KEYWORDS: &[&str] = &[
    "out of memory",
    "vk::outofdevicememoryerror",
    "failed to allocate",
    "cuda out of memory",
    "cudamalloc failed",
    "not enough memory",
    "errorallocating",
    "unable to allocate backend buffer",
];

/// Returns true if the engine stderr tail indicates an out-of-memory failure.
pub fn classify_oom(stderr_tail: &str) -> bool {
    let lower = stderr_tail.to_ascii_lowercase();
    OOM_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// Applies the next automatic OOM downgrade step:
/// - Level 0 -> Level 1: halve context (min 4096); MoE `n_cpu_moe += 4`; Dense `gpu_layers -= 4`
/// - Level 1 -> Level 2: context 4096, KV `q4_0`; MoE `cpu_moe_all = true`; Dense `gpu_layers /= 2`
/// - Level 2 -> `None`
pub fn downgrade_plan(plan: &LaunchPlan, meta: &GgufMetadata) -> Option<LaunchPlan> {
    let mut next = plan.clone();

    match plan.fallback_level {
        0 => {
            next.fallback_level = 1;
            next.context_length = (plan.context_length / 2).max(4096);
            if meta.is_moe {
                let current_cpu_moe = plan.n_cpu_moe.unwrap_or(0);
                let max_layers = meta.block_count.max(1);
                next.n_cpu_moe = Some(current_cpu_moe.saturating_add(4).min(max_layers));
                next.cpu_moe_all = false;
            } else {
                let effective_layers = if plan.gpu_layers >= 999 {
                    meta.block_count
                } else {
                    plan.gpu_layers
                };
                next.gpu_layers = effective_layers.saturating_sub(4);
            }
            next.warnings.push("OOM_DOWNGRADE_LEVEL_1".to_string());
        }
        1 => {
            next.fallback_level = 2;
            next.context_length = 4096;
            next.kv_cache_type = KvCacheType::Q4_0;
            if meta.is_moe {
                next.cpu_moe_all = true;
                next.n_cpu_moe = None;
            } else {
                let effective_layers = if plan.gpu_layers >= 999 {
                    meta.block_count
                } else {
                    plan.gpu_layers
                };
                next.gpu_layers = effective_layers / 2;
            }
            next.warnings.push("OOM_DOWNGRADE_LEVEL_2".to_string());
        }
        _ => return None,
    }

    next.estimated_kv_cache_bytes =
        estimate_kv_cache_bytes(meta, next.context_length, next.kv_cache_type);
    // Keep estimated footprint consistent after downgrade
    if next.cpu_moe_all {
        next.estimated_gpu_bytes = meta
            .non_expert_bytes
            .saturating_add(next.estimated_kv_cache_bytes)
            .saturating_add(COMPUTE_BUFFER_OVERHEAD);
        next.estimated_ram_bytes = meta.expert_bytes_total;
    } else if meta.is_moe {
        let cpu_layers = next.n_cpu_moe.unwrap_or(0) as u64;
        let ram_experts = cpu_layers.saturating_mul(meta.per_layer_expert_bytes);
        let gpu_experts = meta.expert_bytes_total.saturating_sub(ram_experts);
        next.estimated_gpu_bytes = meta
            .non_expert_bytes
            .saturating_add(gpu_experts)
            .saturating_add(next.estimated_kv_cache_bytes)
            .saturating_add(COMPUTE_BUFFER_OVERHEAD);
        next.estimated_ram_bytes = ram_experts;
    } else if meta.block_count > 0 && next.gpu_layers < 999 {
        let gpu_weight = meta
            .embedding_and_output_bytes
            .saturating_add((next.gpu_layers as u64).saturating_mul(meta.per_layer_total_bytes))
            .min(meta.total_file_bytes);
        next.estimated_gpu_bytes = gpu_weight
            .saturating_add(next.estimated_kv_cache_bytes)
            .saturating_add(COMPUTE_BUFFER_OVERHEAD);
        next.estimated_ram_bytes = meta.total_file_bytes.saturating_sub(gpu_weight);
    }

    next.cli_args = build_llama_cli_args(&next, &meta.file_path, "127.0.0.1", 11436);
    Some(next)
}
