use std::collections::HashMap;
use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use futures_util::StreamExt;
use openloom_core::AppError;
use serde_json::{json, Value};

use crate::gateway::{
    check_api_key, resolve_upstream_base_url, unauthorized_response, GatewayAppState,
};

/// Translates an Anthropic `/v1/messages` request JSON (including tools, `tool_use`,
/// and `tool_result` blocks) into an OpenAI `/v1/chat/completions` JSON.
pub fn translate_anthropic_request_to_openai(req: &Value) -> Result<(Value, bool), AppError> {
    let model = req
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("openloom-local")
        .to_string();
    let stream = req.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);

    let mut messages = Vec::new();
    if let Some(sys) = req.get("system") {
        let sys_text = extract_content_text(sys);
        if !sys_text.is_empty() {
            messages.push(json!({ "role": "system", "content": sys_text }));
        }
    }

    if let Some(arr) = req.get("messages").and_then(|v| v.as_array()) {
        for m in arr {
            let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("user");
            match m.get("content") {
                Some(Value::Array(blocks)) if role == "assistant" => {
                    let mut texts = Vec::new();
                    let mut tool_calls = Vec::new();
                    for b in blocks {
                        let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                        match btype {
                            "text" => {
                                if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                                    if !t.is_empty() {
                                        texts.push(t);
                                    }
                                }
                            }
                            "tool_use" => {
                                let id = b
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("call_openloom");
                                let name = b.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                let input = b.get("input").cloned().unwrap_or_else(|| json!({}));
                                let args_str = serde_json::to_string(&input)
                                    .unwrap_or_else(|_| "{}".to_string());
                                tool_calls.push(json!({
                                    "id": id,
                                    "type": "function",
                                    "function": {
                                        "name": name,
                                        "arguments": args_str,
                                    }
                                }));
                            }
                            _ => {}
                        }
                    }
                    let mut msg = json!({ "role": "assistant" });
                    if texts.is_empty() && !tool_calls.is_empty() {
                        msg["content"] = Value::Null;
                    } else {
                        msg["content"] = json!(texts.join("\n"));
                    }
                    if !tool_calls.is_empty() {
                        msg["tool_calls"] = json!(tool_calls);
                    }
                    messages.push(msg);
                }
                Some(Value::Array(blocks)) if role == "user" => {
                    let mut texts = Vec::new();
                    for b in blocks {
                        let btype = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
                        match btype {
                            "tool_result" => {
                                let call_id = b
                                    .get("tool_use_id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let result_text = b
                                    .get("content")
                                    .map(extract_content_text)
                                    .unwrap_or_default();
                                messages.push(json!({
                                    "role": "tool",
                                    "tool_call_id": call_id,
                                    "content": result_text,
                                }));
                            }
                            "text" => {
                                if let Some(t) = b.get("text").and_then(|t| t.as_str()) {
                                    if !t.is_empty() {
                                        texts.push(t);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    if !texts.is_empty() {
                        messages.push(json!({ "role": "user", "content": texts.join("\n") }));
                    }
                }
                Some(content_val) => {
                    let text = extract_content_text(content_val);
                    messages.push(json!({ "role": role, "content": text }));
                }
                None => {
                    messages.push(json!({ "role": role, "content": "" }));
                }
            }
        }
    }

    let mut out = json!({
        "model": model,
        "messages": messages,
        "stream": stream,
    });
    if stream {
        out["stream_options"] = json!({ "include_usage": true });
    }
    if let Some(max_tokens) = req.get("max_tokens").and_then(|v| v.as_u64()) {
        out["max_tokens"] = json!(max_tokens);
    }
    if let Some(temp) = req.get("temperature").and_then(|v| v.as_f64()) {
        out["temperature"] = json!(temp);
    }
    if let Some(top_p) = req.get("top_p").and_then(|v| v.as_f64()) {
        out["top_p"] = json!(top_p);
    }
    if let Some(stop) = req.get("stop_sequences") {
        out["stop"] = stop.clone();
    }

    if let Some(tools) = req.get("tools").and_then(|v| v.as_array()) {
        let translated_tools: Vec<Value> = tools
            .iter()
            .filter_map(|t| {
                let name = t.get("name")?.as_str()?;
                let description = t
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let params = t
                    .get("input_schema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
                Some(json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": description,
                        "parameters": params,
                    }
                }))
            })
            .collect();
        if !translated_tools.is_empty() {
            out["tools"] = json!(translated_tools);
        }
    }

    if let Some(choice) = req.get("tool_choice") {
        let translated_choice = match choice.get("type").and_then(|v| v.as_str()) {
            Some("auto") => Some(json!("auto")),
            Some("any") => Some(json!("required")),
            Some("tool") => choice.get("name").and_then(|n| n.as_str()).map(|n| {
                json!({
                    "type": "function",
                    "function": { "name": n }
                })
            }),
            _ => None,
        };
        if let Some(tc) = translated_choice {
            out["tool_choice"] = tc;
        }
    }

    Ok((out, stream))
}

/// Translates a non-streaming OpenAI chat completion response into Anthropic Messages format.
pub fn translate_openai_response_to_anthropic(resp: &Value, requested_model: &str) -> Value {
    let id = resp
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("msg_openloom");
    let msg = resp.pointer("/choices/0/message");
    let mut content_blocks = Vec::new();

    if let Some(reasoning) = msg
        .and_then(|m| m.get("reasoning_content"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        content_blocks.push(json!({ "type": "thinking", "thinking": reasoning }));
    }

    if let Some(text) = msg
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        content_blocks.push(json!({ "type": "text", "text": text }));
    }

    if let Some(tool_calls) = msg
        .and_then(|m| m.get("tool_calls"))
        .and_then(|v| v.as_array())
    {
        for tc in tool_calls {
            let tc_id = tc
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("call_openloom");
            let name = tc
                .pointer("/function/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args_raw = tc
                .pointer("/function/arguments")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");
            let input: Value = serde_json::from_str(args_raw).unwrap_or_else(|_| json!({}));
            content_blocks.push(json!({
                "type": "tool_use",
                "id": tc_id,
                "name": name,
                "input": input,
            }));
        }
    }

    if content_blocks.is_empty() {
        content_blocks.push(json!({ "type": "text", "text": "" }));
    }

    let finish = resp
        .pointer("/choices/0/finish_reason")
        .and_then(|v| v.as_str())
        .unwrap_or("stop");
    let stop_reason = map_finish_reason(finish);

    let input_tokens = resp
        .pointer("/usage/prompt_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let output_tokens = resp
        .pointer("/usage/completion_tokens")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    json!({
        "id": id,
        "type": "message",
        "role": "assistant",
        "model": requested_model,
        "content": content_blocks,
        "stop_reason": stop_reason,
        "stop_sequence": null,
        "usage": {
            "input_tokens": input_tokens,
            "output_tokens": output_tokens,
        }
    })
}

fn map_finish_reason(finish: &str) -> &'static str {
    match finish {
        "length" => "max_tokens",
        "tool_calls" | "function_call" => "tool_use",
        "stop" => "end_turn",
        _ => "end_turn",
    }
}

fn extract_content_text(val: &Value) -> String {
    if let Some(s) = val.as_str() {
        return s.to_string();
    }
    if let Some(blocks) = val.as_array() {
        return blocks
            .iter()
            .filter_map(|b| {
                if b.get("type").and_then(|t| t.as_str()) == Some("text") {
                    b.get("text").and_then(|t| t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    String::new()
}

pub(crate) fn format_sse_event(event: &str, data: &Value) -> String {
    format!("event: {event}\ndata: {data}\n\n")
}

pub(crate) async fn messages_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    state.request_count.fetch_add(1, Ordering::Relaxed);
    let requested_model = body
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("openloom-local")
        .to_string();

    let base_url = match resolve_upstream_base_url(&state, Some(&requested_model)).await {
        Ok(url) => url,
        Err(resp) => return resp,
    };

    let (openai_req, is_stream) = match translate_anthropic_request_to_openai(&body) {
        Ok(res) => res,
        Err(err) => {
            return (StatusCode::BAD_REQUEST, Json(err.to_payload())).into_response();
        }
    };

    let guard = state.runtime.acquire_in_flight().await;
    let upstream_url = format!("{base_url}/v1/chat/completions");
    let resp = match state
        .http_client
        .post(&upstream_url)
        .json(&openai_req)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "type": "api_error", "message": err.to_string() } })),
            )
                .into_response();
        }
    };

    if !is_stream {
        let json_body: Value = match resp.json().await {
            Ok(v) => v,
            Err(err) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": { "type": "api_error", "message": err.to_string() } })),
                )
                    .into_response();
            }
        };
        return Json(translate_openai_response_to_anthropic(
            &json_body,
            &requested_model,
        ))
        .into_response();
    }

    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let mut upstream_stream = resp.bytes_stream();
    tokio::spawn(async move {
        let _keep = guard;
        let msg_start = json!({
            "type": "message_start",
            "message": {
                "id": "msg_openloom",
                "type": "message",
                "role": "assistant",
                "model": requested_model,
                "content": [],
                "stop_reason": null,
                "stop_sequence": null,
                "usage": { "input_tokens": 0, "output_tokens": 0 }
            }
        });
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event("message_start", &msg_start))))
            .await;

        let mut next_block_idx: usize = 0;
        let mut thinking_block_idx: Option<usize> = None;
        let mut text_block_idx: Option<usize> = None;
        let mut tool_block_indices: HashMap<usize, usize> = HashMap::new();
        let mut open_block_idx: Option<usize> = None;
        let mut finish_reason = "stop".to_string();
        let mut output_tokens: u64 = 0;
        let mut saw_tool_call = false;

        let mut buffer = String::new();
        'stream: while let Some(chunk) = upstream_stream.next().await {
            let Ok(bytes) = chunk else { break };
            buffer.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);
                let Some(payload) = line.strip_prefix("data:") else {
                    continue;
                };
                let data_str = payload.trim();
                if data_str == "[DONE]" {
                    break 'stream;
                }
                let Ok(val) = serde_json::from_str::<Value>(data_str) else {
                    continue;
                };

                if let Some(u) = val.get("usage") {
                    if let Some(ct) = u.get("completion_tokens").and_then(|v| v.as_u64()) {
                        output_tokens = ct;
                    }
                }
                if let Some(fr) = val
                    .pointer("/choices/0/finish_reason")
                    .and_then(|v| v.as_str())
                {
                    finish_reason = fr.to_string();
                }

                // 1. reasoning_content -> Anthropic thinking block
                if let Some(reasoning) = val
                    .pointer("/choices/0/delta/reasoning_content")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let idx = match thinking_block_idx {
                        Some(i) => i,
                        None => {
                            if let Some(prev) = open_block_idx.take() {
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_stop",
                                        &json!({ "type": "content_block_stop", "index": prev }),
                                    ))))
                                    .await;
                            }
                            let i = next_block_idx;
                            next_block_idx += 1;
                            thinking_block_idx = Some(i);
                            open_block_idx = Some(i);
                            let _ = tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_start",
                                    &json!({
                                        "type": "content_block_start",
                                        "index": i,
                                        "content_block": { "type": "thinking", "thinking": "" }
                                    }),
                                ))))
                                .await;
                            i
                        }
                    };
                    let delta_evt = json!({
                        "type": "content_block_delta",
                        "index": idx,
                        "delta": { "type": "thinking_delta", "thinking": reasoning }
                    });
                    if tx
                        .send(Ok(Bytes::from(format_sse_event(
                            "content_block_delta",
                            &delta_evt,
                        ))))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }

                // 2. content -> Anthropic text block
                if let Some(delta_text) = val
                    .pointer("/choices/0/delta/content")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let idx = match text_block_idx {
                        Some(i) => i,
                        None => {
                            if let Some(prev) = open_block_idx.take() {
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_stop",
                                        &json!({ "type": "content_block_stop", "index": prev }),
                                    ))))
                                    .await;
                            }
                            let i = next_block_idx;
                            next_block_idx += 1;
                            text_block_idx = Some(i);
                            open_block_idx = Some(i);
                            let _ = tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_start",
                                    &json!({
                                        "type": "content_block_start",
                                        "index": i,
                                        "content_block": { "type": "text", "text": "" }
                                    }),
                                ))))
                                .await;
                            i
                        }
                    };
                    let delta_evt = json!({
                        "type": "content_block_delta",
                        "index": idx,
                        "delta": { "type": "text_delta", "text": delta_text }
                    });
                    if tx
                        .send(Ok(Bytes::from(format_sse_event(
                            "content_block_delta",
                            &delta_evt,
                        ))))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }

                // 3. tool_calls -> Anthropic tool_use + input_json_delta
                if let Some(tcs) = val
                    .pointer("/choices/0/delta/tool_calls")
                    .and_then(|v| v.as_array())
                {
                    for tc in tcs {
                        saw_tool_call = true;
                        let openai_idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        let block_idx = if let Some(&existing) = tool_block_indices.get(&openai_idx) {
                            existing
                        } else {
                            if let Some(prev) = open_block_idx.take() {
                                let _ = tx
                                    .send(Ok(Bytes::from(format_sse_event(
                                        "content_block_stop",
                                        &json!({ "type": "content_block_stop", "index": prev }),
                                    ))))
                                    .await;
                            }
                            let i = next_block_idx;
                            next_block_idx += 1;
                            tool_block_indices.insert(openai_idx, i);
                            open_block_idx = Some(i);

                            let tc_id = tc
                                .get("id")
                                .and_then(|v| v.as_str())
                                .unwrap_or("call_openloom");
                            let name = tc
                                .pointer("/function/name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let _ = tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_start",
                                    &json!({
                                        "type": "content_block_start",
                                        "index": i,
                                        "content_block": {
                                            "type": "tool_use",
                                            "id": tc_id,
                                            "name": name,
                                            "input": {}
                                        }
                                    }),
                                ))))
                                .await;
                            i
                        };

                        if let Some(partial_args) = tc
                            .pointer("/function/arguments")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                        {
                            let delta_evt = json!({
                                "type": "content_block_delta",
                                "index": block_idx,
                                "delta": {
                                    "type": "input_json_delta",
                                    "partial_json": partial_args
                                }
                            });
                            if tx
                                .send(Ok(Bytes::from(format_sse_event(
                                    "content_block_delta",
                                    &delta_evt,
                                ))))
                                .await
                                .is_err()
                            {
                                return;
                            }
                        }
                    }
                }
            }
        }

        if let Some(last_idx) = open_block_idx.take() {
            let _ = tx
                .send(Ok(Bytes::from(format_sse_event(
                    "content_block_stop",
                    &json!({ "type": "content_block_stop", "index": last_idx }),
                ))))
                .await;
        }

        let stop_reason = if saw_tool_call && finish_reason == "stop" {
            "tool_use"
        } else {
            map_finish_reason(&finish_reason)
        };
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event(
                "message_delta",
                &json!({
                    "type": "message_delta",
                    "delta": { "stop_reason": stop_reason, "stop_sequence": null },
                    "usage": { "output_tokens": output_tokens }
                }),
            ))))
            .await;
        let _ = tx
            .send(Ok(Bytes::from(format_sse_event(
                "message_stop",
                &json!({ "type": "message_stop" }),
            ))))
            .await;
    });

    let body_stream = tokio_stream::wrappers::ReceiverStream::new(rx);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(body_stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::controller::RuntimeController;
    use crate::engine::ActiveProcessSlot;
    use crate::events::NoopEventSink;
    use crate::gateway::GatewayServer;
    use crate::store::Store;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn translates_request_and_non_streaming_response() {
        let req = json!({
            "model": "qwen3-8b",
            "system": "Be concise.",
            "max_tokens": 256,
            "temperature": 0.6,
            "stream": false,
            "messages": [
                { "role": "user", "content": [{ "type": "text", "text": "Hello" }] }
            ]
        });
        let (openai_req, is_stream) = translate_anthropic_request_to_openai(&req).unwrap();
        assert!(!is_stream);
        assert_eq!(openai_req["messages"][0]["role"], "system");
        assert_eq!(openai_req["messages"][0]["content"], "Be concise.");
        assert_eq!(openai_req["messages"][1]["content"], "Hello");
        assert_eq!(openai_req["max_tokens"], 256);

        let openai_resp = json!({
            "id": "chatcmpl-1",
            "choices": [{ "message": { "content": "Hi!" }, "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 4 }
        });
        let anth = translate_openai_response_to_anthropic(&openai_resp, "qwen3-8b");
        assert_eq!(anth["type"], "message");
        assert_eq!(anth["content"][0]["text"], "Hi!");
        assert_eq!(anth["stop_reason"], "end_turn");
        assert_eq!(anth["usage"]["input_tokens"], 10);
        assert_eq!(anth["usage"]["output_tokens"], 4);
    }

    #[test]
    fn translates_tools_tool_use_and_tool_result_roundtrip() {
        let req = json!({
            "model": "qwen3-coder",
            "max_tokens": 512,
            "tools": [
                {
                    "name": "read_file",
                    "description": "Read a file from disk",
                    "input_schema": {
                        "type": "object",
                        "properties": { "path": { "type": "string" } },
                        "required": ["path"]
                    }
                }
            ],
            "tool_choice": { "type": "tool", "name": "read_file" },
            "messages": [
                { "role": "user", "content": "Read main.rs" },
                {
                    "role": "assistant",
                    "content": [
                        { "type": "text", "text": "Reading it." },
                        { "type": "tool_use", "id": "call_1", "name": "read_file", "input": { "path": "src/main.rs" } }
                    ]
                },
                {
                    "role": "user",
                    "content": [
                        { "type": "tool_result", "tool_use_id": "call_1", "content": "fn main() {}" },
                        { "type": "text", "text": "Summarize it." }
                    ]
                }
            ]
        });

        let (openai_req, _) = translate_anthropic_request_to_openai(&req).unwrap();
        assert_eq!(openai_req["tools"][0]["type"], "function");
        assert_eq!(openai_req["tools"][0]["function"]["name"], "read_file");
        assert_eq!(openai_req["tool_choice"]["function"]["name"], "read_file");
        assert_eq!(openai_req["messages"][1]["tool_calls"][0]["id"], "call_1");
        assert_eq!(openai_req["messages"][2]["role"], "tool");
        assert_eq!(openai_req["messages"][2]["tool_call_id"], "call_1");
        assert_eq!(openai_req["messages"][2]["content"], "fn main() {}");
        assert_eq!(openai_req["messages"][3]["role"], "user");
        assert_eq!(openai_req["messages"][3]["content"], "Summarize it.");

        let openai_resp = json!({
            "id": "chatcmpl-tool",
            "choices": [{
                "message": {
                    "reasoning_content": "Need to read file",
                    "content": null,
                    "tool_calls": [{
                        "id": "call_99",
                        "type": "function",
                        "function": {
                            "name": "read_file",
                            "arguments": "{\"path\":\"Cargo.toml\"}"
                        }
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": { "prompt_tokens": 20, "completion_tokens": 12 }
        });
        let anth = translate_openai_response_to_anthropic(&openai_resp, "qwen3-coder");
        assert_eq!(anth["stop_reason"], "tool_use");
        assert_eq!(anth["content"][0]["type"], "thinking");
        assert_eq!(anth["content"][1]["type"], "tool_use");
        assert_eq!(anth["content"][1]["id"], "call_99");
        assert_eq!(anth["content"][1]["input"]["path"], "Cargo.toml");
    }

    #[tokio::test]
    async fn anthropic_messages_sse_tool_calls_and_keep_alive_done_work() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Checking\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_7\",\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"a.rs\\\"}\"}}]},\"finish_reason\":\"tool_calls\"}],\"usage\":{\"completion_tokens\":14}}\n\n",
                "data: [DONE]\n\n"
            );
            // Keep socket open to prove [DONE] breaks the outer loop immediately.
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.flush().await;
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("Qwen3-8B", format!("http://{addr}"))
            .await;
        let gw = GatewayServer::new(store, runtime);
        let status = gw
            .start(0, None, 10, Arc::new(NoopEventSink))
            .await
            .unwrap();

        let started = Instant::now();
        let sse = reqwest::Client::new()
            .post(format!("{}/v1/messages", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "max_tokens": 64,
                "stream": true,
                "messages": [{ "role": "user", "content": "hi" }]
            }))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();

        assert!(started.elapsed() < Duration::from_millis(1200));
        assert!(sse.contains("event: message_start"));
        assert!(sse.contains("\"type\":\"text_delta\""));
        assert!(sse.contains("\"text\":\"Checking\""));
        assert!(sse.contains("\"type\":\"tool_use\""));
        assert!(sse.contains("\"type\":\"input_json_delta\""));
        assert!(sse.contains("\"stop_reason\":\"tool_use\""));
        assert!(sse.contains("\"output_tokens\":14"));
        assert!(sse.contains("event: message_stop"));

        gw.stop().await;
        upstream.abort();
    }
}
