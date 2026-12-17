//! Integração do adapter HTTP/MCP (camada 2 do plano de testes): router montado pelo
//! container real (APP_MODE=local, seed), chamado em memória com `oneshot`.

use adapters_http::{HttpState, Logger, build_router};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use bootstrap::config::Config;
use bootstrap::container::Container;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;

const TOKEN: &str = "test-token";

async fn router(fault: bool) -> Router {
    let seed = format!("{}/../../../../data/seed", env!("CARGO_MANIFEST_DIR"));
    let mut env: HashMap<&str, String> = HashMap::new();
    env.insert("MCP_API_TOKEN", TOKEN.into());
    env.insert("SEED_DIR", seed);
    env.insert("LOG_LEVEL", "error".into());
    if fault {
        env.insert("ALLOW_FAULT_INJECTION", "1".into());
    }
    let config = Config::from_lookup(|k| env.get(k).cloned()).unwrap();
    let c = Container::build(config, Instant::now()).await.unwrap();
    let state = HttpState {
        app: c.app,
        counters: c.counters.clone(),
        log: Arc::new(Logger::new("rust", c.counters.boot_id.clone(), "error")),
        token: Arc::from(TOKEN),
        allow_fault_injection: c.config.allow_fault_injection,
        rss: || 0,
    };
    build_router(state, CancellationToken::new())
}

struct Resp {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    fn header(&self, k: &str) -> &str {
        self.headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    }
}

async fn send(r: &Router, req: Request<Body>) -> Resp {
    let resp = r.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let body = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    Resp {
        status,
        headers,
        body,
    }
}

fn get(path: &str, auth: bool) -> Request<Body> {
    let mut b = Request::get(path);
    if auth {
        b = b.header("authorization", format!("Bearer {TOKEN}"));
    }
    b.body(Body::empty()).unwrap()
}

fn rpc(body: Value) -> Request<Body> {
    Request::post("/mcp")
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .header("host", "127.0.0.1")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn call(name: &str, args: Value) -> Request<Body> {
    rpc(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
    )
}

fn assert_instrumented(r: &Resp) {
    for h in ["x-lang", "x-boot-id", "x-in-flight", "x-peak-in-flight"] {
        assert!(
            r.headers.contains_key(h),
            "header {h} ausente (status {})",
            r.status
        );
    }
    assert_eq!(r.header("x-lang"), "rust");
}

#[tokio::test]
async fn auth_and_instrumentation_headers() {
    let r = router(false).await;
    let ok = send(&r, get("/healthz", false)).await;
    assert_eq!(ok.status, 200);
    assert_eq!(ok.json(), json!({"ok": true}));
    assert_instrumented(&ok);

    let unauth = send(&r, get("/busy?ms=0", false)).await;
    assert_eq!(unauth.status, 401);
    assert_eq!(unauth.header("www-authenticate"), "Bearer");
    assert_instrumented(&unauth);

    let wrong = send(
        &r,
        Request::get("/busy?ms=0")
            .header("authorization", "Bearer nope")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(wrong.status, 401);

    let nf = send(&r, get("/nope", false)).await;
    assert_eq!(nf.status, 404);
    assert_eq!(nf.json(), json!({"error": "not found"}));
    assert_instrumented(&nf);

    let mcp_get = send(&r, get("/mcp", true)).await;
    assert_eq!(mcp_get.status, 405);
    let del = send(
        &r,
        Request::delete("/mcp")
            .header("authorization", format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(del.status, 405);
}

#[tokio::test]
async fn panic_is_recovered_and_process_keeps_boot_id() {
    let r = router(true).await;
    let before = send(&r, get("/healthz", false)).await;
    let p = send(&r, get("/fail?mode=panic", true)).await;
    assert_eq!(p.status, 500);
    assert_eq!(p.json(), json!({"error": "internal error"}));
    assert_instrumented(&p);
    let after = send(&r, get("/healthz", false)).await;
    assert_eq!(before.header("x-boot-id"), after.header("x-boot-id"));
    // in_flight voltou a 1 (o guard decrementou mesmo com panic)
    assert_eq!(after.header("x-in-flight"), "1");

    let h500 = send(&r, get("/fail?mode=http500", true)).await;
    assert_eq!(h500.status, 500);
    assert_eq!(h500.json(), json!({"error": "injected http500"}));
}

#[tokio::test]
async fn fault_injection_off_is_forbidden() {
    let r = router(false).await;
    assert_eq!(send(&r, get("/fail?mode=panic", true)).await.status, 403);
    assert_eq!(send(&r, get("/fail?mode=crash", true)).await.status, 403);
    assert_eq!(send(&r, get("/fail?mode=other", true)).await.status, 400);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn busy_requests_stack_instead_of_serializing() {
    let r = router(false).await;
    let t0 = Instant::now();
    let handles: Vec<_> = (0..20)
        .map(|_| {
            let r = r.clone();
            tokio::spawn(async move { send(&r, get("/busy?ms=300", true)).await })
        })
        .collect();
    let mut peak = 0i64;
    for h in handles {
        let resp = h.await.unwrap();
        assert_eq!(resp.status, 200);
        peak = peak.max(resp.header("x-peak-in-flight").parse().unwrap());
        let b = resp.json();
        assert_eq!(b["slept_ms"], 300);
    }
    let wall = t0.elapsed();
    assert!(wall < Duration::from_millis(1000), "parede {wall:?}");
    assert!(peak > 1, "peak_in_flight {peak}");
    assert_eq!(send(&r, get("/busy?ms=10001", true)).await.status, 400);
    assert_eq!(send(&r, get("/busy?ms=abc", true)).await.status, 400);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_mcp_calls_raise_peak_in_flight() {
    let r = router(false).await;
    let handles: Vec<_> = (0..32)
        .map(|i| {
            let r = r.clone();
            tokio::spawn(async move {
                let req = match i % 3 {
                    0 => call(
                        "search_products",
                        json!({"category": "outdoor", "limit": 3}),
                    ),
                    1 => call(
                        "price_simulation",
                        json!({"product_id": "p-0001", "iterations": 200000, "seed": i}),
                    ),
                    _ => call("get_product", json!({"id": "p-0001"})),
                };
                send(&r, req).await
            })
        })
        .collect();
    let mut peak = 0i64;
    for h in handles {
        let resp = h.await.unwrap();
        assert_eq!(resp.status, 200);
        let v = resp.json();
        assert!(v["result"]["isError"] != json!(true), "{v}");
        peak = peak.max(resp.header("x-peak-in-flight").parse().unwrap());
    }
    assert!(peak > 1, "peak {peak}");
}

/// Plano Rust, ponto 2: /healthz responde em < 50 ms enquanto 8 simulações de 2M rodam.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn healthz_stays_fast_under_cpu_load() {
    let r = router(false).await;
    let sims: Vec<_> = (0..8)
        .map(|i| {
            let r = r.clone();
            tokio::spawn(async move {
                send(
                    &r,
                    call(
                        "price_simulation",
                        json!({"product_id": "p-0001", "iterations": 2_000_000, "seed": i}),
                    ),
                )
                .await
            })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(30)).await;
    let mut worst = Duration::ZERO;
    for _ in 0..5 {
        let t0 = Instant::now();
        let h = send(&r, get("/healthz", false)).await;
        assert_eq!(h.status, 200);
        worst = worst.max(t0.elapsed());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut done = 0;
    for s in sims {
        let resp = s.await.unwrap();
        assert_eq!(resp.status, 200);
        done += 1;
    }
    assert_eq!(done, 8);
    assert!(worst < Duration::from_millis(50), "pior /healthz {worst:?}");
}

#[tokio::test]
async fn mcp_stateless_basics() {
    let r = router(false).await;
    let init = send(
        &r,
        rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}})),
    )
    .await;
    assert_eq!(init.status, 200);
    assert!(init.header("content-type").starts_with("application/json"));
    assert!(!init.headers.contains_key("mcp-session-id"));
    let v = init.json();
    assert_eq!(v["result"]["serverInfo"]["name"], "mcp-products-rust");
    assert_eq!(v["result"]["serverInfo"]["version"], "0.1.0");

    let n = send(
        &r,
        rpc(json!({"jsonrpc":"2.0","method":"notifications/initialized"})),
    )
    .await;
    assert_eq!(n.status, 202);

    let list = send(
        &r,
        rpc(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})),
    )
    .await;
    let tools = list.json()["result"]["tools"].as_array().cloned().unwrap();
    assert_eq!(tools.len(), 5);
    assert!(
        tools
            .iter()
            .all(|t| t["inputSchema"]["type"] == "object" && t["outputSchema"]["type"] == "object")
    );

    // ordem das chaves igual ao seed (o harness compara JSON.stringify)
    let gp = send(&r, call("get_product", json!({"id": "p-0001"}))).await;
    let sc = &gp.json()["result"]["structuredContent"];
    let keys: Vec<_> = sc.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys,
        [
            "id",
            "name",
            "category",
            "description",
            "tags",
            "price_cents",
            "currency",
            "stock",
            "rating"
        ]
    );
    let text = gp.json()["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), *sc);

    let nf = send(&r, call("get_product", json!({"id": "p-9999"})))
        .await
        .json();
    assert_eq!(nf["result"]["isError"], true);
    assert!(
        nf["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("not found")
    );

    for (tool, args) in [
        ("search_products", json!({"limit": 0})),
        ("search_products", json!({"limit": "x"})),
        ("search_knowledge", json!({})),
        (
            "price_simulation",
            json!({"product_id": "p-0001", "iterations": 0}),
        ),
    ] {
        let v = send(&r, call(tool, args.clone())).await.json();
        // contrato: -32602 ou isError (o rmcp usa isError quando a desserialização falha)
        assert!(
            v["error"]["code"] == -32602 || v["result"]["isError"] == true,
            "{tool} {args}: {v}"
        );
    }

    let bad = send(
        &r,
        Request::post("/mcp")
            .header("authorization", format!("Bearer {TOKEN}"))
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(Body::from("{not json"))
            .unwrap(),
    )
    .await;
    assert!(
        bad.status == 400 || bad.json()["error"]["code"] == -32700,
        "status {}",
        bad.status
    );
}
