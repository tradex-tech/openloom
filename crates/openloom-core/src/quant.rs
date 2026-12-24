use crate::types::QuantQualityTier;

/// Classifies a GGUF quantization label or filename into a quality tier.
/// Matches `docs/03-AUTO-TIERING-SPEC.md` §4.3.
pub fn classify_quant_tier(label_or_filename: &str) -> QuantQualityTier {
    let upper = label_or_filename.to_ascii_uppercase();

    // Check degraded / over-compressed tiers first.
    if upper.contains("Q2_K_S")
        || upper.contains("Q2_K")
        || upper.contains("IQ2_")
        || upper.contains("IQ1_")
        || upper.contains("IQ2-")
        || upper.contains("IQ1-")
    {
        return QuantQualityTier::DegradedWarning;
    }

    // Dynamic / imatrix recommended quantizations.
    if upper.contains("UD-")
        || upper.contains("UD_")
        || upper.contains("DYNAMIC")
        || upper.contains("IMATRIX")
        || upper.contains("IQ4_XS")
        || upper.contains("IQ4_NL")
    {
        return QuantQualityTier::DynamicImatrix;
    }

    // Near-lossless / lossless weights.
    if contains_token(&upper, "F16")
        || contains_token(&upper, "BF16")
        || contains_token(&upper, "FP16")
        || upper.contains("Q8_0")
    {
        return QuantQualityTier::Lossless;
    }

    // Standard balanced recommendations (Q4_K_M, Q5_K_M, Q6_K, fallback).
    if upper.contains("Q4_K_M") || upper.contains("Q5_K_M") || upper.contains("Q6_K") {
        return QuantQualityTier::BalancedRecommended;
    }

    QuantQualityTier::BalancedRecommended
}

/// Extracts a human-readable quantization label from a filename or fallback GGML file_type.
pub fn extract_quant_label(filename: &str, file_type: Option<u32>) -> String {
    let upper = filename.to_ascii_uppercase();
    const PATTERNS: &[&str] = &[
        "UD-IQ4_XS",
        "UD-Q4_K_XL",
        "UD-Q4_K_M",
        "UD-Q3_K_XL",
        "UD-Q2_K_XL",
        "UD-Q5_K_XL",
        "UD-Q6_K_XL",
        "UD-Q8_K_XL",
        "IQ4_XS",
        "IQ4_NL",
        "IQ3_XXS",
        "IQ3_XS",
        "IQ3_M",
        "IQ2_XXS",
        "IQ2_XS",
        "IQ2_M",
        "IQ1_S",
        "IQ1_M",
        "Q8_0",
        "Q6_K",
        "Q5_K_M",
        "Q5_K_S",
        "Q5_0",
        "Q4_K_M",
        "Q4_K_S",
        "Q4_0",
        "Q3_K_L",
        "Q3_K_M",
        "Q3_K_S",
        "Q2_K_S",
        "Q2_K",
        "BF16",
        "FP16",
        "F16",
        "F32",
    ];
    for pat in PATTERNS {
        if upper.contains(pat) {
            return (*pat).to_string();
        }
    }

    match file_type {
        Some(0) => "F32".to_string(),
        Some(1) => "F16".to_string(),
        Some(2) => "Q4_0".to_string(),
        Some(7) => "Q8_0".to_string(),
        Some(8) => "Q5_0".to_string(),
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
