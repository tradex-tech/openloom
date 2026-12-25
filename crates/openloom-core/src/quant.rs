use crate::types::QuantQualityTier;

/// Classifies a GGUF quantization label or filename into a quality tier.
/// Matches `docs/03-AUTO-TIERING-SPEC.md` §4.3.
pub fn classify_quant_tier(label_or_filename: &str) -> QuantQualityTier {
    let norm = label_or_filename.to_ascii_uppercase().replace('-', "_");

    // Check degraded / over-compressed tiers first.
    if norm.contains("UD_Q2_K")
        || norm.contains("Q2_K_S")
        || norm.contains("Q2_K")
        || norm.contains("IQ2_")
        || norm.contains("IQ1_")
        || norm.contains("TQ1_")
        || norm.contains("TQ2_")
    {
        return QuantQualityTier::DegradedWarning;
    }

    // Dynamic / imatrix recommended quantizations.
    if norm.contains("UD_")
        || norm.contains("DYNAMIC")
        || norm.contains("IMATRIX")
        || norm.contains("IQ4_XS")
        || norm.contains("IQ4_NL")
        || norm.contains("IQ4_")
    {
        return QuantQualityTier::DynamicImatrix;
    }

    // Near-lossless / lossless weights.
    if contains_token(&norm, "F16")
        || contains_token(&norm, "BF16")
        || contains_token(&norm, "FP16")
        || contains_token(&norm, "F32")
        || norm.contains("Q8_0")
        || norm.contains("Q8_K_XL")
    {
        return QuantQualityTier::Lossless;
    }

    // Standard balanced recommendations (Q4_K_M, Q4_K, Q5_K_M, Q6_K, fallback).
    QuantQualityTier::BalancedRecommended
}

/// Extracts a human-readable quantization label from a filename or fallback GGML file_type.
/// Handles underscore, hyphen, bare K-quants (`Q4_K`, `Q5_K`, `Q3_K`), dynamic quants,
/// FP8/MXFP4, and compact no-separator forms (`Q4KM`, `Q4K`).
pub fn extract_quant_label(filename: &str, file_type: Option<u32>) -> String {
    let norm = filename.to_ascii_uppercase().replace('-', "_");

    // Ordered strictly from most-specific to least-specific.
    const PATTERNS: &[(&str, &str)] = &[
        // Dynamic / Unsloth
        ("UD_IQ4_XS", "UD-IQ4_XS"),
        ("UD_IQ4_NL", "UD-IQ4_NL"),
        ("UD_Q8_K_XL", "UD-Q8_K_XL"),
        ("UD_Q6_K_XL", "UD-Q6_K_XL"),
        ("UD_Q5_K_XL", "UD-Q5_K_XL"),
        ("UD_Q5_K_S", "UD-Q5_K_S"),
        ("UD_Q4_K_XL", "UD-Q4_K_XL"),
        ("UD_Q4_K_S", "UD-Q4_K_S"),
        ("UD_Q3_K_XL", "UD-Q3_K_XL"),
        ("UD_Q2_K_XL", "UD-Q2_K_XL"),
        ("UD_Q4_K_M", "UD-Q4_K_M"),
        ("UD_Q5_K_M", "UD-Q5_K_M"),
        ("UD_Q6_K", "UD-Q6_K"),
        ("UD_IQ3_XXS", "UD-IQ3_XXS"),
        ("UD_IQ3_XS", "UD-IQ3_XS"),
        ("UD_IQ3_M", "UD-IQ3_M"),
        ("UD_IQ3_S", "UD-IQ3_S"),
        ("UD_IQ2_XXS", "UD-IQ2_XXS"),
        ("UD_IQ2_XS", "UD-IQ2_XS"),
        ("UD_IQ2_M", "UD-IQ2_M"),
        ("UD_IQ2_S", "UD-IQ2_S"),
        ("UD_IQ1_M", "UD-IQ1_M"),
        ("UD_IQ1_S", "UD-IQ1_S"),
        // Extended K-quants
        ("Q8_K_XL", "Q8_K_XL"),
        ("Q6_K_XL", "Q6_K_XL"),
        ("Q5_K_XL", "Q5_K_XL"),
        ("Q4_K_XL", "Q4_K_XL"),
        ("Q3_K_XL", "Q3_K_XL"),
        ("Q2_K_XL", "Q2_K_XL"),
        ("Q6_K_L", "Q6_K_L"),
        ("Q5_K_L", "Q5_K_L"),
        ("Q4_K_L", "Q4_K_L"),
        ("Q3_K_L", "Q3_K_L"),
        ("Q5_K_M", "Q5_K_M"),
        ("Q5_K_S", "Q5_K_S"),
        ("Q4_K_M", "Q4_K_M"),
        ("Q4_K_S", "Q4_K_S"),
        ("Q3_K_M", "Q3_K_M"),
        ("Q3_K_S", "Q3_K_S"),
        ("Q2_K_S", "Q2_K_S"),
        // Bare K-quants (e.g. `model-Q4_K.gguf`, `model.Q4-K.gguf`)
        ("Q6_K", "Q6_K"),
        ("Q5_K", "Q5_K"),
        ("Q4_K", "Q4_K"),
        ("Q3_K", "Q3_K"),
        ("Q2_K", "Q2_K"),
        // IQ / Legacy / Float formats
        ("IQ4_XS", "IQ4_XS"),
        ("IQ4_NL", "IQ4_NL"),
        ("IQ3_XXS", "IQ3_XXS"),
        ("IQ3_XS", "IQ3_XS"),
        ("IQ3_M", "IQ3_M"),
        ("IQ3_S", "IQ3_S"),
        ("IQ2_XXS", "IQ2_XXS"),
        ("IQ2_XS", "IQ2_XS"),
        ("IQ2_M", "IQ2_M"),
        ("IQ2_S", "IQ2_S"),
        ("IQ1_M", "IQ1_M"),
        ("IQ1_S", "IQ1_S"),
        ("Q8_1", "Q8_1"),
        ("Q8_0", "Q8_0"),
        ("Q5_1", "Q5_1"),
        ("Q5_0", "Q5_0"),
        ("Q4_1", "Q4_1"),
        ("Q4_0", "Q4_0"),
        ("MXFP4", "MXFP4"),
        ("SMX4_XL", "SMX4_XL"),
        ("SMX4_L", "SMX4_L"),
        ("SMX4_M", "SMX4_M"),
        ("SMX4_S", "SMX4_S"),
        ("SMX3_XL", "SMX3_XL"),
        ("SMX3_L", "SMX3_L"),
        ("SMX3_M", "SMX3_M"),
        ("TQ2_0", "TQ2_0"),
        ("TQ1_0", "TQ1_0"),
        ("BF16", "BF16"),
        ("FP16", "FP16"),
        ("F16", "F16"),
        ("FP8", "FP8"),
        ("FP4", "FP4"),
        ("F32", "F32"),
        // Compact no-separator fallbacks
        ("Q4KM", "Q4_K_M"),
        ("Q4KS", "Q4_K_S"),
        ("Q5KM", "Q5_K_M"),
        ("Q5KS", "Q5_K_S"),
        ("Q6K", "Q6_K"),
        ("Q5K", "Q5_K"),
        ("Q4K", "Q4_K"),
        ("Q3K", "Q3_K"),
        ("Q2K", "Q2_K"),
    ];
    for &(pat, display) in PATTERNS {
        if norm.contains(pat) {
            return display.to_string();
        }
    }

    match file_type {
        Some(0) => "F32".to_string(),
        Some(1) => "F16".to_string(),
        Some(2) => "Q4_0".to_string(),
        Some(3) => "Q4_1".to_string(),
        Some(7) => "Q8_0".to_string(),
        Some(8) => "Q5_0".to_string(),
        Some(9) => "Q5_1".to_string(),
        Some(10) => "Q2_K".to_string(),
        Some(11) => "Q3_K_S".to_string(),
        Some(12) => "Q3_K_M".to_string(),
        Some(13) => "Q3_K_L".to_string(),
        Some(14) => "Q4_K_S".to_string(),
        Some(15) => "Q4_K_M".to_string(),
        Some(16) => "Q5_K_S".to_string(),
        Some(17) => "Q5_K_M".to_string(),
        Some(18) => "Q6_K".to_string(),
        Some(19) => "IQ2_XXS".to_string(),
        Some(20) => "IQ2_XS".to_string(),
        Some(21) => "Q2_K_S".to_string(),
        Some(22) => "IQ3_XS".to_string(),
        Some(23) => "IQ3_XXS".to_string(),
        Some(24) => "IQ1_S".to_string(),
        Some(25) => "IQ4_NL".to_string(),
        Some(26) => "IQ3_S".to_string(),
        Some(27) => "IQ3_M".to_string(),
        Some(28) => "IQ2_S".to_string(),
        Some(29) => "IQ2_M".to_string(),
        Some(30) => "IQ4_XS".to_string(),
        Some(31) => "IQ1_M".to_string(),
        Some(32) => "BF16".to_string(),
        _ => "UNKNOWN".to_string(),
    }
}

fn contains_token(haystack: &str, token: &str) -> bool {
    for (idx, _) in haystack.match_indices(token) {
        let before_ok = idx == 0 || !haystack.as_bytes()[idx - 1].is_ascii_alphanumeric();
        let after = idx + token.len();
        let after_ok =
            after >= haystack.len() || !haystack.as_bytes()[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_bare_hyphenated_compact_and_modern_quant_labels() {
        assert_eq!(extract_quant_label("Qwen3-8B-Q4_K.gguf", None), "Q4_K");
        assert_eq!(extract_quant_label("Qwen3-8B-Q4-K-M.gguf", None), "Q4_K_M");
        assert_eq!(extract_quant_label("Qwen3-8B-Q4KM.gguf", None), "Q4_K_M");
        assert_eq!(extract_quant_label("Qwen3-8B-Q4K.gguf", None), "Q4_K");
        assert_eq!(extract_quant_label("model-Q5_K.gguf", None), "Q5_K");
        assert_eq!(extract_quant_label("model-Q4_1.gguf", None), "Q4_1");
        assert_eq!(extract_quant_label("Qwen3-8B-UD-Q4_K_XL.gguf", None), "UD-Q4_K_XL");
        assert_eq!(extract_quant_label("Qwen4-35B-A3B-UD-Q4_K_S.gguf", None), "UD-Q4_K_S");
        assert_eq!(extract_quant_label("Qwen4-35B-A3B-UD-IQ3_XXS.gguf", None), "UD-IQ3_XXS");
        assert_eq!(extract_quant_label("Qwen4-35B-A3B-Heretic-SMX4_L.gguf", None), "SMX4_L");
        assert_eq!(extract_quant_label("Qwen4-35B-A3B-Heretic-SMX3_XL.gguf", None), "SMX3_XL");
        assert_eq!(extract_quant_label("Qwen3-8B-Q8_0.gguf", None), "Q8_0");
        assert_eq!(extract_quant_label("flux-fp8_e4m3fn.safetensors", None), "FP8");
        assert_eq!(extract_quant_label("gpt-oss-mxfp4.gguf", None), "MXFP4");
        assert_eq!(extract_quant_label("model.gguf", Some(15)), "Q4_K_M");
        assert_eq!(extract_quant_label("model.gguf", Some(3)), "Q4_1");
        assert_eq!(extract_quant_label("model.gguf", None), "UNKNOWN");
    }

    #[test]
    fn classifies_quant_tiers_with_hyphens_and_modern_formats() {
        assert_eq!(classify_quant_tier("UD-Q4-K-XL"), QuantQualityTier::DynamicImatrix);
        assert_eq!(classify_quant_tier("UD-Q2_K_XL"), QuantQualityTier::DegradedWarning);
        assert_eq!(classify_quant_tier("Q8_K_XL"), QuantQualityTier::Lossless);
        assert_eq!(classify_quant_tier("Q4_K"), QuantQualityTier::BalancedRecommended);
    }
}
