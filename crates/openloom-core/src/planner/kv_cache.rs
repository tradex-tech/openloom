use crate::types::{GgufMetadata, KvCacheType};

const MIN_FALLBACK_KV_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB

/// Estimates KV Cache footprint in bytes using `docs/03-AUTO-TIERING-SPEC.md` §3.2.
pub fn estimate_kv_cache_bytes(
    meta: &GgufMetadata,
    context_length: u32,
    kv_type: KvCacheType,
) -> u64 {
    let ctx = context_length as f64;
    if let Some(head_kv) = meta.head_count_kv.filter(|&h| h > 0) {
        let blocks = meta.block_count as f64;
        let head_dim_fallback = meta
            .head_count
            .filter(|&h| h > 0)
            .map(|h| meta.embedding_length / h)
            .unwrap_or(128);
        let k_len = meta.key_length.unwrap_or(head_dim_fallback) as f64;
        let v_len = meta.value_length.unwrap_or(head_dim_fallback) as f64;

        if blocks > 0.0 && (k_len + v_len) > 0.0 {
            let bytes = blocks * ctx * (head_kv as f64) * (k_len + v_len) * kv_type.bytes_per_element();
            return bytes.ceil() as u64;
        }
    }

    // Conservative fallback when head_count_kv is missing.
    let base = (meta.total_file_bytes / 16).max(MIN_FALLBACK_KV_BYTES) as f64;
    (base * (ctx / 8192.0)).ceil() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::QuantQualityTier;

    fn sample_meta() -> GgufMetadata {
        GgufMetadata {
            file_path: "qwen3-8b.gguf".to_string(),
            general_name: Some("Qwen3-8B".to_string()),
            architecture: "qwen3".to_string(),
            file_type: Some(15),
            quant_label: "Q4_K_M".to_string(),
            quant_quality_tier: QuantQualityTier::BalancedRecommended,
            gguf_version: 3,
            tensor_count: 100,
            metadata_kv_count: 20,
            block_count: 36,
            context_length: 32768,
            embedding_length: 4096,
            head_count: Some(32),
            head_count_kv: Some(8),
            key_length: Some(128),
            value_length: Some(128),
            expert_count: None,
            expert_used_count: None,
            is_moe: false,
            total_file_bytes: 5_000_000_000,
            shard_count: 1,
            non_expert_bytes: 5_000_000_000,
            expert_bytes_total: 0,
            embedding_and_output_bytes: 500_000_000,
            per_layer_expert_bytes: 0,
            per_layer_total_bytes: 125_000_000,
        }
    }

    #[test]
    fn q8_0_saves_about_47_percent_vs_f16_across_contexts() {
        let meta = sample_meta();
        for ctx in [8192u32, 16384, 32768] {
            let f16 = estimate_kv_cache_bytes(&meta, ctx, KvCacheType::F16);
            let q8 = estimate_kv_cache_bytes(&meta, ctx, KvCacheType::Q8_0);
            let q4 = estimate_kv_cache_bytes(&meta, ctx, KvCacheType::Q4_0);
            let savings = 1.0 - (q8 as f64 / f16 as f64);
            assert!(
                (0.44..=0.49).contains(&savings),
                "ctx={ctx} savings={savings:.4}"
            );
            assert!(q4 < q8 && q8 < f16);
        }
    }

    #[test]
    fn fallback_when_head_count_kv_missing() {
        let mut meta = sample_meta();
        meta.head_count_kv = None;
        let kv_8k = estimate_kv_cache_bytes(&meta, 8192, KvCacheType::Q8_0);
        let kv_16k = estimate_kv_cache_bytes(&meta, 16384, KvCacheType::Q8_0);
        assert!(kv_8k >= MIN_FALLBACK_KV_BYTES);
        assert_eq!(kv_16k, kv_8k * 2);
    }
}
