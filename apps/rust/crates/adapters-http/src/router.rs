//! Router axum: rotas HTTP fora do MCP, o serviço MCP em `/mcp` e os middlewares.

use crate::counters::{Counters, InFlightGuard};
use crate::dto::RuntimeInfoDto;
use crate::log::Logger;
use crate::mcp::McpServer;
use application::App;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post_service};
use axum::{Extension, Json, Router};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde::Deserialize;
use serde_json::json;
use std::any::Any;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tower_http::catch_panic::CatchPanicLayer;

pub const LANG: &str = "rust";

#[derive(Clone)]
pub struct HttpState {
    pub app: Arc<App>,
    pub counters: Arc<Counters>,
    pub log: Arc<Logger>,
    pub token: Arc<str>,
    pub allow_fault_injection: bool,
    /// lido do processo para o log http (Linux: /proc; macOS: 0)
    pub rss: fn() -> u64,
}

/// in_flight no início da request (inclui ela), para /busy
#[derive(Clone, Copy)]
struct InFlightAtStart(i64);

pub fn build_router(state: HttpState, shutdown: CancellationToken) -> Router {
    let mcp_config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false) // stateless: sem Mcp-Session-Id
        .with_json_response(true) // application/json em vez de SSE
        .with_sse_keep_alive(None)
        // o Host na AWS é o domínio do endpoint (desconhecido no build); a proteção é o Bearer
        .disable_allowed_hosts()
        .with_cancellation_token(shutdown);
    let server = McpServer::new(state.app.clone(), state.log.clone(), LANG);
    let mcp = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(LocalSessionManager::default()),
        mcp_config,
    );

    let protected = Router::new()
        .route(
            "/mcp",
            post_service(mcp)
                .get(method_not_allowed)
                .delete(method_not_allowed),
        )
        .route("/busy", get(busy))
        .route("/fail", get(fail))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth));

    Router::new()
        .route("/healthz", get(healthz))
        .route("/meta", get(meta))
        .merge(protected)
        .fallback(not_found)
        .layer(CatchPanicLayer::custom(panic_response))
        .layer(middleware::from_fn_with_state(state.clone(), instrument))
        .with_state(state)
}

// ---------------------------------------------------------------- middleware

async fn instrument(State(s): State<HttpState>, mut req: Request, next: Next) -> Response {
    let t0 = Instant::now();
    let guard = InFlightGuard::enter(&s.counters);
    let at_start = guard.at_start;
    req.extensions_mut().insert(InFlightAtStart(at_start));
    let method = req.method().as_str().to_owned();
    let path = req.uri().path().to_owned();

    let mut resp = next.run(req).await;

    let h = resp.headers_mut();
    h.insert("x-lang", HeaderValue::from_static(LANG));
    if let Ok(v) = HeaderValue::from_str(&s.counters.boot_id) {
        h.insert("x-boot-id", v);
    }
    h.insert("x-in-flight", HeaderValue::from(at_start));
    h.insert("x-peak-in-flight", HeaderValue::from(s.counters.peak()));
    drop(guard);
    s.log.http(
        &method,
        &path,
        resp.status().as_u16(),
        t0.elapsed().as_secs_f64() * 1000.0,
        at_start,
        (s.rss)(),
    );
    resp
}

async fn auth(State(s): State<HttpState>, req: Request, next: Next) -> Response {
    if bearer_ok(req.headers(), &s.token) {
        next.run(req).await
    } else {
        let mut r = (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "unauthorized"})),
        )
            .into_response();
        r.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        r
    }
}

fn bearer_ok(headers: &HeaderMap, token: &str) -> bool {
    let Some(v) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Some((scheme, presented)) = v.split_once(' ') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer")
        && constant_time_eq(presented.trim().as_bytes(), token.as_bytes())
}

/// Comparação em tempo constante no conteúdo (o tamanho vaza, o que é aceitável aqui).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

fn panic_response(_err: Box<dyn Any + Send + 'static>) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error": "internal error"})),
    )
        .into_response()
}

// ---------------------------------------------------------------- handlers

async fn healthz() -> Json<serde_json::Value> {
    Json(json!({"ok": true}))
}

async fn meta(State(s): State<HttpState>) -> Json<RuntimeInfoDto> {
    Json(RuntimeInfoDto::from(&s.app.runtime_info()))
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({"error": "not found"}))).into_response()
}

async fn method_not_allowed() -> Response {
    let mut r = (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(json!({"error": "method not allowed"})),
    )
        .into_response();
    r.headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static("POST"));
    r
}

#[derive(Deserialize)]
struct BusyQuery {
    ms: Option<String>,
}

async fn busy(
    State(s): State<HttpState>,
    Extension(InFlightAtStart(in_flight)): Extension<InFlightAtStart>,
    Query(q): Query<BusyQuery>,
) -> Response {
    let ms = match q.ms.as_deref() {
        None => 200,
        Some(v) => match v.parse::<u64>() {
            Ok(n) if n <= 10_000 => n,
            _ => return bad_request("ms must be an integer between 0 and 10000"),
        },
    };
    tokio::time::sleep(Duration::from_millis(ms)).await;
    Json(json!({"boot_id": s.counters.boot_id, "in_flight": in_flight, "slept_ms": ms}))
        .into_response()
}

async fn fail(State(s): State<HttpState>, Query(q): Query<HashMap<String, String>>) -> Response {
    match q.get("mode").map(String::as_str) {
        Some("http500") => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "injected http500"})),
        )
            .into_response(),
        Some("panic") | Some("crash") if !s.allow_fault_injection => (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "fault injection disabled"})),
        )
            .into_response(),
        Some("panic") => panic!("injected panic"),
        Some("crash") => {
            s.log.event("crash", json!({"reason": "injected crash"}));
            std::process::exit(1)
        }
        _ => bad_request("mode must be http500, panic or crash"),
    }
}

fn bad_request(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg}))).into_response()
}
