use crate::types::ModelProfile;

/// Matches a model's architecture and name/filename to golden sampling parameters.
/// Follows `docs/03-AUTO-TIERING-SPEC.md` §4.1.
pub fn match_model_profile(architecture: &str, name_or_filename: &str) -> ModelProfile {
    let arch = architecture.to_ascii_lowercase();
    let name = name_or_filename.to_ascii_lowercase();
    let combined = format!("{arch} {name}");

    // DeepSeek-R1 check first so R1-distilled Qwen/Llama models use R1 sampling.
    if combined.contains("deepseek-r1")
        || combined.contains("deepseek_r1")
        || contains_word(&combined, "r1")
        || (combined.contains("deepseek") && combined.contains("think"))
    {
        return ModelProfile {
            profile_id: "deepseek-r1".to_string(),
            temperature: 0.6,
            top_p: 0.95,
            top_k: 0,
            min_p: 0.0,
            repeat_penalty: 1.0,
            strip_history_thinking: true,
        };
    }

    // Qwen3 thinking mode
    if (arch.contains("qwen3") || name.contains("qwen3"))
        && (name.contains("thinking") || !name.contains("instruct"))
    {
        return ModelProfile {
            profile_id: "qwen3-thinking".to_string(),
            temperature: 0.6,
            top_p: 0.95,
            top_k: 20,
            min_p: 0.0,
            repeat_penalty: 1.0,
            strip_history_thinking: true,
        };
    }

    // Qwen3 instruct / Qwen2.5 general
    if arch.contains("qwen") || name.contains("qwen") {
        return ModelProfile {
            profile_id: "qwen-general".to_string(),
            temperature: 0.7,
            top_p: 0.8,
            top_k: 20,
            min_p: 0.0,
            repeat_penalty: 1.05,
            strip_history_thinking: true,
        };
    }

    // Gemma 2 / 3
    if arch.contains("gemma") || name.contains("gemma") {
        return ModelProfile {
            profile_id: "gemma".to_string(),
            temperature: 1.0,
            top_p: 0.95,
            top_k: 64,
            min_p: 0.0,
            repeat_penalty: 1.0,
            strip_history_thinking: false,
        };
    }

    // Llama 3 / 4
    if arch.contains("llama") || name.contains("llama") {
        return ModelProfile {
            profile_id: "llama".to_string(),
            temperature: 0.6,
            top_p: 0.9,
            top_k: 0,
            min_p: 0.05,
            repeat_penalty: 1.05,
            strip_history_thinking: false,
        };
    }

    // Default fallback
    ModelProfile {
        profile_id: "default".to_string(),
        temperature: 0.7,
        top_p: 0.9,
        top_k: 40,
        min_p: 0.05,
        repeat_penalty: 1.05,
        strip_history_thinking: true,
    }
}

/// Strips all `<think>...</think>` blocks from historical assistant content.
/// Per spec §4.2, if stripping produces an empty string, returns the original content.
pub fn strip_history_thinking(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;

    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + "<think>".len()..];
        if let Some(end) = after_open.find("</think>") {
            rest = &after_open[end + "</think>".len()..];
        } else {
            // Unclosed <think> block: drop remainder from open tag onwards
            rest = "";
            break;
        }
    }
    out.push_str(rest);

    let trimmed = out.trim();
    if trimmed.is_empty() {
        content.to_string()
    } else {
        trimmed.to_string()
    }
}

fn contains_word(haystack: &str, word: &str) -> bool {
    for (idx, _) in haystack.match_indices(word) {
        let before_ok = idx == 0 || !haystack.as_bytes()[idx - 1].is_ascii_alphanumeric();
        let after = idx + word.len();
        let after_ok =
            after >= haystack.len() || !haystack.as_bytes()[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
    }
    false
}
