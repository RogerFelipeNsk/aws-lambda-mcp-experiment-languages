//! Bin `server`: lê a config, monta o container, escuta e trata SIGTERM/SIGINT.

use adapters_http::{HttpState, Logger, build_router};
use bootstrap::config::Config;
use bootstrap::container::Container;
use bootstrap::stats::{LANG, rss_bytes};
use serde_json::json;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Tempo máximo para drenar requests em voo depois do sinal (a plataforma dá 1 s).
const DRAIN: Duration = Duration::from_millis(800);

fn main() -> ExitCode {
    let started = Instant::now();
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => return fatal(&e.to_string()),
    };
    // multi-thread com 1 worker por vCPU (default do Tokio = available_parallelism)
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => return fatal(&format!("tokio runtime: {e}")),
    };
    rt.block_on(run(config, started))
}

fn fatal(msg: &str) -> ExitCode {
    println!("{}", json!({"msg": "fatal", "lang": LANG, "error": msg}));
    ExitCode::from(1)
}

async fn run(config: Config, started: Instant) -> ExitCode {
    let container = match Container::build(config, started).await {
        Ok(c) => c,
        Err(e) => return fatal(&e.to_string()),
    };
    let Container {
        config,
        app,
        counters,
        init_ms,
    } = container;
    let log = Arc::new(Logger::new(
        LANG,
        counters.boot_id.clone(),
        &config.log_level,
    ));
    install_panic_hook(log.clone());

    let listener = match tokio::net::TcpListener::bind(&config.listen).await {
        Ok(l) => l,
        Err(e) => return fatal(&format!("bind {}: {e}", config.listen)),
    };
    let shutdown = CancellationToken::new();
    let state = HttpState {
        app,
        counters,
        log: log.clone(),
        token: Arc::from(config.token.as_str()),
        allow_fault_injection: config.allow_fault_injection,
        rss: rss_bytes,
    };
    let router = build_router(state, shutdown.clone());

    log.emit(&json!({
        "msg": "boot", "lang": LANG, "boot_id": log.boot_id(),
        "init_ms": (init_ms * 1000.0).round() / 1000.0, "listen": config.listen,
        "app_mode": config.mode.as_str(),
        "startup_ms": (started.elapsed().as_secs_f64() * 1e6).round() / 1000.0,
    }));

    let signal = shutdown.clone();
    let server = axum::serve(listener, router).with_graceful_shutdown(async move {
        wait_for_signal().await;
        signal.cancel();
    });

    let drain_deadline = {
        let token = shutdown.clone();
        async move {
            token.cancelled().await;
            tokio::time::sleep(DRAIN).await;
        }
    };

    tokio::select! {
        r = server => {
            if let Err(e) = r {
                log.event("serve_error", json!({"error": e.to_string()}));
                return ExitCode::from(1);
            }
            log.event("shutdown", json!({"drained": true}));
        }
        _ = drain_deadline => {
            log.event("shutdown", json!({"drained": false, "drain_ms": DRAIN.as_millis() as u64}));
        }
    }
    ExitCode::SUCCESS
}

async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (mut term, mut int) = match (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
        ) {
            (Ok(t), Ok(i)) => (t, i),
            _ => return std::future::pending().await,
        };
        tokio::select! {
            _ = term.recv() => {},
            _ = int.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Panic vira uma linha JSON no log (o `CatchPanicLayer` cuida da resposta 500).
fn install_panic_hook(log: Arc<Logger>) {
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".into());
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        log.event("panic", json!({"error": msg, "at": at}));
    }));
}
