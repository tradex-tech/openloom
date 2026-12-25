use std::sync::Arc;
use std::time::Duration;

use openloom_core::profiles::strip_history_thinking;
use openloom_core::{AppError, StudioPromptMode};
use serde_json::{json, Value};

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::store::Store;

/// Builds a concise, model-aware system prompt for local LLM prompt enhancement.
pub fn build_enhance_system_prompt(
    mode: StudioPromptMode,
    target_family: Option<&str>,
) -> String {
    let fam = target_family.unwrap_or("").to_ascii_lowercase();
    let is_qwen_image = fam.contains("qwen-image") || fam.contains("qwen_image");

    match (mode, is_qwen_image) {
        (StudioPromptMode::Edit, _) => {
            "You rewrite image editing instructions so an instruction-based diffusion editor executes them accurately. Preserve any exact quoted text verbatim (including Chinese text). Keep the instruction clear, direct, and single-sentence. Output ONLY the final instruction with no quotes, markdown, or explanation.".to_string()
        }
        (StudioPromptMode::Outpaint, _) => {
            "You describe seamless visual continuation for image outpainting borders. Keep lighting, texture, perspective, and mood cohesive with the existing scene. If input is Chinese, translate to concise natural English unless specific text is quoted. Output ONLY the prompt text with no quotes or explanation.".to_string()
        }
        (StudioPromptMode::T2i, true) => {
            "You enhance image generation prompts for Qwen-Image. Preserve any exact quoted Chinese or English text intended to appear in posters/signs. Enrich composition, lighting, color palette, lens feel, and material detail concisely. Output ONLY the enhanced prompt with no preamble, quotes, or explanation.".to_string()
        }
        (StudioPromptMode::T2i, false) => {
            "You translate and expand brief user ideas (Chinese or English) into vivid, concise natural-language English prompts for FLUX/SDXL diffusion models. Describe subject, lighting, environment, composition, and style cleanly in under 90 words. Output ONLY the prompt text with no quotes, labels, or explanation.".to_string()
        }
    }
}

/// Cleans model output by stripping `<think>...</think>` reasoning blocks and surrounding quotes.
pub fn clean_enhanced_prompt(raw: &str) -> String {
    let stripped = strip_history_thinking(raw);
    let trimmed = stripped.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| trimmed.strip_prefix('「').and_then(|s| s.strip_suffix('」')))
        .unwrap_or(trimmed);
    unquoted.trim().to_string()
}

/// Calls the local OpenLoom `llama-server` to enhance/translate a Studio prompt.
/// Automatically wakes an installed LLM if none is loaded (serialized via `RuntimeController`).
pub async fn enhance_studio_prompt(
    store: &Store,
    runtime: &RuntimeController,
    raw_prompt: &str,
    mode: StudioPromptMode,
    target_family: Option<&str>,
    sink: Arc<dyn EventSink>,
) -> Result<String, AppError> {
    let input = raw_prompt.trim();
    if input.is_empty() {
        return Err(AppError::InvalidArgument(
            "Enter a brief description before enhancing".to_string(),
        ));
    }

    let base_url = runtime.ensure_model_running(store, None, sink).await?;
    let _in_flight = runtime.acquire_in_flight().await;

    let system = build_enhance_system_prompt(mode, target_family);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| AppError::Network(e.to_string()))?;

    let body = json!({
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": input }
        ],
        "temperature": 0.4,
        "max_tokens": 300,
        "stream": false
    });

    let resp = client
        .post(format!("{base_url}/v1/chat/completions"))
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Local LLM prompt enhancer failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "Local LLM returned HTTP {} during prompt enhancement",
            resp.status()
        )));
    }

    let data: Value = resp
        .json()
        .await
        .map_err(|e| AppError::Network(format!("Invalid JSON from local LLM: {e}")))?;

    let content = data
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Internal("Local LLM returned empty completion".to_string()))?;

    Ok(clean_enhanced_prompt(content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ActiveProcessSlot;
    use crate::events::NoopEventSink;
    use axum::{routing::post, Json, Router};
    use tokio::net::TcpListener;

    #[test]
    fn cleans_think_tags_and_quotes_from_enhanced_prompt() {
        let raw = "<think>User wants a sunlit cafe poster.</think>\n\"Warm minimalist coffee shop interior at golden hour, soft rim lighting\"";
        assert_eq!(
            clean_enhanced_prompt(raw),
            "Warm minimalist coffee shop interior at golden hour, soft rim lighting"
        );
    }

    #[tokio::test]
    async fn enhances_prompt_against_mock_local_llm() {
        let app = Router::new().route(
            "/v1/chat/completions",
            post(|| async {
                Json(json!({
                    "choices": [{
                        "message": {
                            "content": "<think>translate</think>Minimal ceramic espresso cup on oak table, morning light"
                        }
                    }]
                }))
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let store = Store::open_in_memory().unwrap();
        let rt = RuntimeController::new(ActiveProcessSlot::default());
        rt.set_mock_running("mock-qwen", format!("http://{addr}")).await;

        let out = enhance_studio_prompt(
            &store,
            &rt,
            "木桌上的濃縮咖啡杯",
            StudioPromptMode::T2i,
            Some("flux1-schnell"),
            Arc::new(NoopEventSink),
        )
        .await
        .unwrap();
        assert_eq!(out, "Minimal ceramic espresso cup on oak table, morning light");
    }
}
