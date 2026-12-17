//! Log JSON por linha no stdout (contrato seção 6). Nunca recebe token nem Authorization.

use serde_json::{Value, json};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Logger {
    lang: &'static str,
    boot_id: String,
    info: bool,
}

impl Logger {
    pub fn new(lang: &'static str, boot_id: String, level: &str) -> Self {
        let info = !matches!(level.to_ascii_lowercase().as_str(), "warn" | "error");
        Self {
            lang,
            boot_id,
            info,
        }
    }

    pub fn boot_id(&self) -> &str {
        &self.boot_id
    }

    pub fn emit(&self, v: &Value) {
        let mut out = std::io::stdout().lock();
        let _ = serde_json::to_writer(&mut out, v);
        let _ = out.write_all(b"\n");
    }

    #[allow(clippy::too_many_arguments)]
    pub fn http(
        &self,
        method: &str,
        path: &str,
        status: u16,
        duration_ms: f64,
        in_flight: i64,
        rss_bytes: u64,
    ) {
        if !self.info {
            return;
        }
        self.emit(&json!({
            "msg": "http", "ts": now_rfc3339(), "lang": self.lang, "boot_id": self.boot_id,
            "method": method, "path": path, "status": status,
            "duration_ms": round2(duration_ms), "in_flight": in_flight, "rss_bytes": rss_bytes,
        }));
    }

    pub fn tool(&self, tool: &str, duration_ms: f64, is_error: bool) {
        if !self.info {
            return;
        }
        self.emit(&json!({
            "msg": "tool", "lang": self.lang, "boot_id": self.boot_id,
            "tool": tool, "duration_ms": round2(duration_ms), "is_error": is_error,
        }));
    }

    pub fn event(&self, msg: &str, fields: Value) {
        let mut v =
            json!({ "msg": msg, "ts": now_rfc3339(), "lang": self.lang, "boot_id": self.boot_id });
        if let (Some(dst), Value::Object(src)) = (v.as_object_mut(), fields) {
            dst.extend(src);
        }
        self.emit(&v);
    }
}

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// `2026-12-15T22:00:00.000Z` sem dependência de data/hora.
pub fn now_rfc3339() -> String {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format_rfc3339(d.as_secs() as i64, d.subsec_millis())
}

pub fn format_rfc3339(secs: i64, millis: u32) -> String {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    // algoritmo civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339() {
        assert_eq!(format_rfc3339(0, 0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_rfc3339(1_797_372_000, 5), "2026-12-15T22:00:00.005Z");
        assert_eq!(format_rfc3339(951_782_400, 999), "2000-02-29T00:00:00.999Z");
    }
}
