use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use serde_json::{json, Value};

use crate::gateway::{
    check_api_key, resolve_upstream_base_url, unauthorized_response, GatewayAppState,
};

pub(crate) async fn list_models_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    let active_name = state.runtime.active_model_name().await;
    let indexed = state.store.list_models().unwrap_or_default();

    let mut data: Vec<Value> = indexed
        .into_iter()
        .map(|m| {
            let loaded = active_name.as_deref() == Some(m.display_name.as_str());
            json!({
                "id": m.display_name,
                "object": "model",
                "created": m.created_at / 1000,
                "owned_by": "openloom-local",
                "loaded": loaded,
            })
        })
        .collect();

    if let Some(name) = active_name {
        if !data.iter().any(|item| item["id"].as_str() == Some(&name)) {
            data.insert(
                0,
                json!({
                    "id": name,
                    "object": "model",
                    "created": 0,
                    "owned_by": "openloom-local",
                    "loaded": true,
                }),
            );
        }
    }

    Json(json!({ "object": "list", "data": data })).into_response()
}

pub(crate) async fn chat_completions_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    proxy_openai_post(state, headers, body, "/v1/chat/completions").await
}

pub(crate) async fn completions_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    proxy_openai_post(state, headers, body, "/v1/completions").await
}

pub(crate) async fn embeddings_handler(
    State(state): State<GatewayAppState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    proxy_openai_post(state, headers, body, "/v1/embeddings").await
}

async fn proxy_openai_post(
    state: GatewayAppState,
    headers: HeaderMap,
    body: Value,
    endpoint_path: &str,
) -> Response {
    if !check_api_key(&state.api_key, &headers) {
        return unauthorized_response();
    }

    state.request_count.fetch_add(1, Ordering::Relaxed);
    let requested_model = body.get("model").and_then(|v| v.as_str());
    let base_url = match resolve_upstream_base_url(&state, requested_model).await {
        Ok(url) => url,
        Err(resp) => return resp,
    };

    let is_stream = body.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);
    let guard = state.runtime.acquire_in_flight().await;

    let upstream_url = format!("{base_url}{endpoint_path}");
    let resp = match state
        .http_client
        .post(&upstream_url)
        .json(&body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "code": "ERR_NETWORK", "message": err.to_string() } })),
            )
                .into_response();
        }
    };

    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    if is_stream {
        let byte_stream = resp.bytes_stream().map(move |item| {
            let _keep = &guard;
            item.map_err(|e| std::io::Error::other(e.to_string()))
        });
        return Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from_stream(byte_stream))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": { "code": "ERR_NETWORK", "message": err.to_string() } })),
            )
                .into_response();
        }
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(bytes))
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
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_openai_upstream() -> (String, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("\"stream\":true") {
                    let body = concat!(
                        "data: {\"id\":\"1\",\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                        "data: {\"id\":\"1\",\"choices\":[{\"delta\":{\"content\":\"!\"}}]}\n\n",
                        "data: [DONE]\n\n"
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                } else {
                    let body = r#"{"id":"1","object":"chat.completion","choices":[{"index":0,"message":{"role":"assistant","content":"Hello from mock"},"finish_reason":"stop"}],"usage":{"prompt_tokens":5,"completion_tokens":3}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[tokio::test]
    async fn openai_models_non_stream_and_sse_work() {
        let (upstream_url, upstream_task) = spawn_mock_openai_upstream().await;
        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime.set_mock_running("Qwen3-8B", upstream_url).await;

        let gw = GatewayServer::new(store, runtime);
        let status = gw
            .start(0, None, 10, Arc::new(NoopEventSink))
            .await
            .unwrap();
        let client = reqwest::Client::new();

        // /v1/models
        let models: Value = client
            .get(format!("{}/v1/models", status.base_url))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(models["object"], "list");
        assert_eq!(models["data"][0]["id"], "Qwen3-8B");

        // non-stream
        let reply: Value = client
            .post(format!("{}/v1/chat/completions", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "messages": [{"role": "user", "content": "hi"}],
                "stream": false
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(reply["choices"][0]["message"]["content"], "Hello from mock");

        // stream
        let sse = client
            .post(format!("{}/v1/chat/completions", status.base_url))
            .json(&json!({
                "model": "Qwen3-8B",
                "messages": [{"role": "user", "content": "hi"}],
                "stream": true
            }))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(sse.contains("\"content\":\"Hi\""));
        assert!(sse.contains("[DONE]"));

        gw.stop().await;
        upstream_task.abort();
    }
}
