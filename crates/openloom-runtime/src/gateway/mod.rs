pub mod anthropic;
pub mod openai;

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use openloom_core::{AppError, GatewayStatus};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

use crate::engine::controller::RuntimeController;
use crate::events::EventSink;
use crate::store::Store;

pub const DEFAULT_BIND_HOST: &str = "127.0.0.1";
const IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub(crate) struct GatewayAppState {
    pub store: Store,
    pub runtime: RuntimeController,
    pub api_key: Option<String>,
    pub auto_load_enabled: bool,
    pub request_count: Arc<AtomicU64>,
    pub http_client: reqwest::Client,
    pub sink: Arc<dyn EventSink>,
}

/// Manages the local Axum HTTP gateway bound strictly to `127.0.0.1`.
#[derive(Clone)]
pub struct GatewayServer {
    store: Store,
    runtime: RuntimeController,
    inner: Arc<Mutex<Option<RunningGateway>>>,
}

struct RunningGateway {
    port: u16,
    api_key: Option<String>,
    idle_unload_minutes: u32,
    auto_load_enabled: bool,
    request_count: Arc<AtomicU64>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    server_task: JoinHandle<()>,
    idle_task: JoinHandle<()>,
}

impl GatewayServer {
    pub fn new(store: Store, runtime: RuntimeController) -> Self {
        Self {
            store,
            runtime,
            inner: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn status(&self) -> GatewayStatus {
        let active_model_name = self.runtime.active_model_name().await;
        let idle_seconds_remaining = self.runtime.idle_seconds_remaining().await;
        let guard = self.inner.lock().await;
        match guard.as_ref() {
            Some(g) => GatewayStatus {
                running: true,
                bind_host: DEFAULT_BIND_HOST.to_string(),
                port: g.port,
                base_url: format!("http://{DEFAULT_BIND_HOST}:{}", g.port),
                auth_required: g.api_key.as_deref().is_some_and(|k| !k.is_empty()),
                idle_unload_minutes: g.idle_unload_minutes,
                idle_seconds_remaining,
                auto_load_enabled: g.auto_load_enabled,
                request_count: g.request_count.load(Ordering::Relaxed),
                active_model_name,
            },
            None => GatewayStatus {
                running: false,
                bind_host: DEFAULT_BIND_HOST.to_string(),
                port: 11435,
                base_url: "http://127.0.0.1:11435".to_string(),
                auth_required: false,
                idle_unload_minutes: 10,
                idle_seconds_remaining: None,
                auto_load_enabled: true,
                request_count: 0,
                active_model_name,
            },
        }
    }

    pub async fn start(
        &self,
        port: u16,
        api_key: Option<String>,
        idle_unload_minutes: u32,
        sink: Arc<dyn EventSink>,
    ) -> Result<GatewayStatus, AppError> {
        let auto_load = self.store.get_gateway_auto_load();
        self.start_with_options(port, api_key, idle_unload_minutes, auto_load, sink)
            .await
    }

    pub async fn start_with_options(
        &self,
        port: u16,
        api_key: Option<String>,
        idle_unload_minutes: u32,
        auto_load_enabled: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<GatewayStatus, AppError> {
        self.stop().await;

        let addr: SocketAddr = format!("{DEFAULT_BIND_HOST}:{port}")
            .parse()
            .map_err(|e| AppError::InvalidArgument(format!("Invalid port {port}: {e}")))?;

        let listener = TcpListener::bind(addr).await.map_err(|err| {
            if err.kind() == ErrorKind::AddrInUse {
                AppError::PortInUse(port)
            } else {
                AppError::Io(format!("Failed binding gateway on {addr}: {err}"))
            }
        })?;
        let bound_port = listener.local_addr()?.port();

        let normalized_key = api_key.filter(|s| !s.trim().is_empty());
        let http_client = reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .build()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let request_count = Arc::new(AtomicU64::new(0));
        let threshold = Duration::from_secs((idle_unload_minutes as u64) * 60);
        self.runtime.set_idle_threshold(threshold).await;

        let app_state = GatewayAppState {
            store: self.store.clone(),
            runtime: self.runtime.clone(),
            api_key: normalized_key.clone(),
            auto_load_enabled,
            request_count: Arc::clone(&request_count),
            http_client,
            sink: Arc::clone(&sink),
        };

        let app = build_router(app_state);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        let idle_runtime = self.runtime.clone();
        let idle_task = tokio::spawn(async move {
            if idle_unload_minutes == 0 {
                return;
            }
            loop {
                tokio::time::sleep(IDLE_CHECK_INTERVAL).await;
                let _ = idle_runtime
                    .maybe_unload_if_idle(threshold, Arc::clone(&sink))
                    .await;
            }
        });

        *self.inner.lock().await = Some(RunningGateway {
            port: bound_port,
            api_key: normalized_key,
            idle_unload_minutes,
            auto_load_enabled,
            request_count,
            shutdown_tx: Some(shutdown_tx),
            server_task,
            idle_task,
        });

        Ok(self.status().await)
    }

    pub async fn stop(&self) {
        let maybe_old = self.inner.lock().await.take();
        if let Some(mut old) = maybe_old {
            old.idle_task.abort();
            if let Some(tx) = old.shutdown_tx.take() {
                let _ = tx.send(());
            }
            let _ = tokio::time::timeout(Duration::from_secs(2), &mut old.server_task).await;
            old.server_task.abort();
        }
    }

    pub async fn reconfigure(
        &self,
        port: u16,
        api_key: Option<String>,
        idle_unload_minutes: u32,
        auto_load_enabled: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<GatewayStatus, AppError> {
        self.start_with_options(port, api_key, idle_unload_minutes, auto_load_enabled, sink)
            .await
    }
}

pub(crate) fn build_router(state: GatewayAppState) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .route("/v1/models", get(openai::list_models_handler))
        .route(
            "/v1/chat/completions",
            post(openai::chat_completions_handler),
        )
        .route("/v1/completions", post(openai::completions_handler))
        .route("/v1/embeddings", post(openai::embeddings_handler))
        .route("/v1/messages", post(anthropic::messages_handler))
        .layer(middleware::from_fn(cors_middleware))
        .with_state(state)
}

async fn cors_middleware(req: Request<Body>, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        apply_cors_headers(resp.headers_mut());
        return resp;
    }
    let mut resp = next.run(req).await;
    apply_cors_headers(resp.headers_mut());
    resp
}

fn apply_cors_headers(headers: &mut HeaderMap) {
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("*"),
    );
}

async fn health_handler(State(state): State<GatewayAppState>) -> impl IntoResponse {
    let active_model = state.runtime.active_model_name().await;
    let model_loaded = state.runtime.is_running().await;
    let idle_seconds_remaining = state.runtime.idle_seconds_remaining().await;
    Json(json!({
        "status": "ok",
        "model_loaded": model_loaded,
        "active_model": active_model,
        "idle_seconds_remaining": idle_seconds_remaining,
        "auto_load_enabled": state.auto_load_enabled,
        "request_count": state.request_count.load(Ordering::Relaxed),
    }))
}

pub(crate) async fn resolve_upstream_base_url(
    state: &GatewayAppState,
    requested_model: Option<&str>,
) -> Result<String, Response> {
    if let Some(url) = state.runtime.active_internal_base_url().await {
        return Ok(url);
    }
    if !state.auto_load_enabled {
        return Err(no_model_response());
    }
    state
        .runtime
        .ensure_model_running(&state.store, requested_model, Arc::clone(&state.sink))
        .await
        .map_err(|err| {
            let status = match &err {
                AppError::ModelNotLoaded(_) | AppError::EngineNotFound(_) => {
                    StatusCode::SERVICE_UNAVAILABLE
                }
                _ => StatusCode::BAD_GATEWAY,
            };
            (
                status,
                Json(json!({
                    "error": {
                        "code": err.code(),
                        "message": err.to_string()
                    }
                })),
            )
                .into_response()
        })
}

pub(crate) fn check_api_key(expected: &Option<String>, headers: &HeaderMap) -> bool {
    let Some(secret) = expected.as_deref() else {
        return true;
    };
    if secret.is_empty() {
        return true;
    }

    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(token) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            if token.trim() == secret {
                return true;
            }
        }
    }
    if let Some(x_key) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        if x_key.trim() == secret {
            return true;
        }
    }
    false
}

pub(crate) fn unauthorized_response() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": {
                "code": "ERR_UNAUTHORIZED",
                "message": "Invalid or missing API key"
            }
        })),
    )
        .into_response()
}

pub(crate) fn no_model_response() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": {
                "code": "ERR_MODEL_NOT_LOADED",
                "message": "No model is currently loaded in OpenLoom"
            }
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ActiveProcessSlot;
    use crate::events::NoopEventSink;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn port_in_use_returns_err_port_in_use() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        let gw = GatewayServer::new(store, runtime);

        let err = gw
            .start(port, None, 10, Arc::new(NoopEventSink))
            .await
            .expect_err("occupied port should fail");
        assert_eq!(err.code(), "ERR_PORT_IN_USE");
        drop(listener);
    }

    #[tokio::test]
    async fn auth_checks_bearer_and_x_api_key() {
        let expected = Some("secret-123".to_string());
        let mut h = HeaderMap::new();
        assert!(!check_api_key(&expected, &h));

        h.insert("authorization", "Bearer secret-123".parse().unwrap());
        assert!(check_api_key(&expected, &h));

        let mut h2 = HeaderMap::new();
        h2.insert("x-api-key", "secret-123".parse().unwrap());
        assert!(check_api_key(&expected, &h2));

        let mut h3 = HeaderMap::new();
        h3.insert("x-api-key", "wrong".parse().unwrap());
        assert!(!check_api_key(&expected, &h3));

        assert!(check_api_key(&None, &HeaderMap::new()));
    }

    #[tokio::test]
    async fn cors_preflight_embeddings_and_request_count_work() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let upstream = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = r#"{"object":"list","data":[{"object":"embedding","embedding":[0.1,0.2],"index":0}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let store = Store::open_in_memory().unwrap();
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        runtime
            .set_mock_running("Qwen3-8B", format!("http://{addr}"))
            .await;
        let gw = GatewayServer::new(store, runtime);
        let status = gw
            .start_with_options(0, None, 10, true, Arc::new(NoopEventSink))
            .await
            .unwrap();
        let client = reqwest::Client::new();

        let preflight = client
            .request(Method::OPTIONS, format!("{}/v1/chat/completions", status.base_url))
            .send()
            .await
            .unwrap();
        assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            preflight
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );

        let emb_resp = client
            .post(format!("{}/v1/embeddings", status.base_url))
            .json(&json!({ "model": "Qwen3-8B", "input": "hello" }))
            .send()
            .await
            .unwrap();
        assert_eq!(emb_resp.status(), StatusCode::OK);
        let emb_json: serde_json::Value = emb_resp.json().await.unwrap();
        assert_eq!(emb_json["data"][0]["object"], "embedding");
        assert_eq!(gw.status().await.request_count, 1);

        gw.stop().await;
        let _ = upstream.await;
    }

    #[tokio::test]
    async fn idle_auto_unload_stops_only_when_no_inflight_requests() {
        let runtime = RuntimeController::new(ActiveProcessSlot::new());
        let sink = Arc::new(NoopEventSink);
        runtime
            .set_mock_running("Qwen3-8B", "http://127.0.0.1:19999".to_string())
            .await;

        let guard = runtime.acquire_in_flight().await;
        tokio::time::sleep(Duration::from_millis(60)).await;
        // Must NOT unload while request is in flight
        assert!(!runtime.maybe_unload_if_idle(Duration::from_millis(30), sink.clone()).await);
        assert!(runtime.is_running().await);

        drop(guard);
        tokio::time::sleep(Duration::from_millis(60)).await;
        // Now idle and no in-flight requests -> unloads
        assert!(runtime.maybe_unload_if_idle(Duration::from_millis(30), sink).await);
        assert!(!runtime.is_running().await);
    }
}
