//! Implementação do port `RuntimeStats`: contadores + RSS + uptime + versões.

use adapters_http::Counters;
use application::ports::{RuntimeSnapshot, RuntimeStats};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

pub const LANG: &str = "rust";
pub const LANG_VERSION: &str = env!("RUSTC_VERSION");
pub const MCP_SDK: &str = concat!("rmcp ", env!("RMCP_VERSION"));

pub struct ProcessStats {
    counters: Arc<Counters>,
    started: Instant,
    init_ms: OnceLock<f64>,
    app_mode: String,
}

impl ProcessStats {
    pub fn new(counters: Arc<Counters>, started: Instant, app_mode: &str) -> Self {
        Self {
            counters,
            started,
            init_ms: OnceLock::new(),
            app_mode: app_mode.into(),
        }
    }
    /// gravado pelo container ao terminar a montagem
    pub fn set_init_ms(&self, ms: f64) {
        let _ = self.init_ms.set(ms);
    }
}

impl RuntimeStats for ProcessStats {
    fn snapshot(&self) -> RuntimeSnapshot {
        RuntimeSnapshot {
            lang: LANG,
            lang_version: LANG_VERSION.into(),
            mcp_sdk: MCP_SDK.into(),
            boot_id: self.counters.boot_id.clone(),
            pid: std::process::id(),
            uptime_ms: self.started.elapsed().as_millis() as u64,
            init_ms: self.init_ms.get().copied().unwrap_or(0.0),
            in_flight: self.counters.in_flight(),
            peak_in_flight: self.counters.peak(),
            rss_bytes: rss_bytes(),
            app_mode: self.app_mode.clone(),
        }
    }
}

/// RSS do processo. Linux: `VmRSS` de `/proc/self/status` (kB). macOS: 0 (sem
/// dependência extra só para dev local; o número que importa é o da AWS).
pub fn rss_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|v| v.parse::<u64>().ok())
            })
            .map(|kb| kb * 1024)
            .unwrap_or(0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}
