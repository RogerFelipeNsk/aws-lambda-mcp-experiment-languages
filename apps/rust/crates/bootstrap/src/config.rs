//! Configuração lida do ambiente uma vez, no boot. Falta de config obrigatória = erro claro.

use std::fmt;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Local,
    Aws,
}

impl AppMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Aws => "aws",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwsSettings {
    pub products_table: String,
    pub vector_bucket: String,
    pub vector_index: String,
    pub embedding_model_id: String,
    pub embedding_dimensions: i32,
    pub region: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    pub mode: AppMode,
    pub listen: String,
    pub seed_dir: PathBuf,
    pub token: String,
    pub allow_fault_injection: bool,
    pub log_level: String,
    pub aws: Option<AwsSettings>,
}

// Debug manual: nunca imprimir o token.
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("mode", &self.mode)
            .field("listen", &self.listen)
            .field("seed_dir", &self.seed_dir)
            .field("token", &"<redacted>")
            .field("allow_fault_injection", &self.allow_fault_injection)
            .field("log_level", &self.log_level)
            .field("aws", &self.aws)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "config error: {}", self.0)
    }
}
impl std::error::Error for ConfigError {}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// `lookup` abstrai o ambiente para os testes.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |k: &str| lookup(k).filter(|v| !v.trim().is_empty());

        let mode = match get("APP_MODE").as_deref().unwrap_or("local") {
            "local" => AppMode::Local,
            "aws" => AppMode::Aws,
            other => {
                return Err(ConfigError(format!(
                    "APP_MODE must be local or aws, got {other:?}"
                )));
            }
        };
        let token =
            get("MCP_API_TOKEN").ok_or_else(|| ConfigError("MCP_API_TOKEN is required".into()))?;
        let listen = match (get("AWS_LAMBDA_HTTP_ENDPOINT"), get("PORT")) {
            (Some(ep), _) => ep,
            (None, Some(port)) => format!("0.0.0.0:{port}"),
            (None, None) => "127.0.0.1:8080".into(),
        };
        let aws = match mode {
            AppMode::Local => None,
            AppMode::Aws => {
                let mut missing = Vec::new();
                let mut req = |k: &'static str| {
                    get(k).unwrap_or_else(|| {
                        missing.push(k);
                        String::new()
                    })
                };
                let products_table = req("PRODUCTS_TABLE");
                let vector_bucket = req("VECTOR_BUCKET");
                let vector_index = req("VECTOR_INDEX");
                if !missing.is_empty() {
                    return Err(ConfigError(format!(
                        "APP_MODE=aws requires {}",
                        missing.join(", ")
                    )));
                }
                let dims = get("EMBEDDING_DIMENSIONS").unwrap_or_else(|| "256".into());
                let embedding_dimensions =
                    dims.parse::<i32>().ok().filter(|d| *d > 0).ok_or_else(|| {
                        ConfigError(format!(
                            "EMBEDDING_DIMENSIONS must be a positive integer, got {dims:?}"
                        ))
                    })?;
                Some(AwsSettings {
                    products_table,
                    vector_bucket,
                    vector_index,
                    embedding_model_id: get("EMBEDDING_MODEL_ID")
                        .unwrap_or_else(|| "amazon.titan-embed-text-v2:0".into()),
                    embedding_dimensions,
                    region: get("AWS_REGION"),
                })
            }
        };
        Ok(Self {
            mode,
            listen,
            seed_dir: PathBuf::from(get("SEED_DIR").unwrap_or_else(|| "../../data/seed".into())),
            token,
            allow_fault_injection: get("ALLOW_FAULT_INJECTION").as_deref() == Some("1"),
            log_level: get("LOG_LEVEL").unwrap_or_else(|| "info".into()),
            aws,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| m.get(k).cloned())
    }

    #[test]
    fn token_is_required() {
        let e = cfg(&[]).unwrap_err();
        assert!(e.0.contains("MCP_API_TOKEN"));
    }

    #[test]
    fn local_defaults() {
        let c = cfg(&[("MCP_API_TOKEN", "t")]).unwrap();
        assert_eq!(c.mode, AppMode::Local);
        assert_eq!(c.listen, "127.0.0.1:8080");
        assert_eq!(c.seed_dir, PathBuf::from("../../data/seed"));
        assert!(!c.allow_fault_injection);
        assert!(!format!("{c:?}").contains("\"t\""));
    }

    #[test]
    fn listen_precedence() {
        let c = cfg(&[("MCP_API_TOKEN", "t"), ("PORT", "8082")]).unwrap();
        assert_eq!(c.listen, "0.0.0.0:8082");
        let c = cfg(&[
            ("MCP_API_TOKEN", "t"),
            ("PORT", "8082"),
            ("AWS_LAMBDA_HTTP_ENDPOINT", "127.0.0.1:9001"),
        ])
        .unwrap();
        assert_eq!(c.listen, "127.0.0.1:9001");
    }

    #[test]
    fn aws_without_table_fails_clearly() {
        let e = cfg(&[
            ("MCP_API_TOKEN", "t"),
            ("APP_MODE", "aws"),
            ("VECTOR_BUCKET", "b"),
            ("VECTOR_INDEX", "i"),
        ])
        .unwrap_err();
        assert!(e.to_string().contains("PRODUCTS_TABLE"), "{e}");
    }

    #[test]
    fn aws_full() {
        let c = cfg(&[
            ("MCP_API_TOKEN", "t"),
            ("APP_MODE", "aws"),
            ("PRODUCTS_TABLE", "tbl"),
            ("VECTOR_BUCKET", "b"),
            ("VECTOR_INDEX", "i"),
            ("ALLOW_FAULT_INJECTION", "1"),
        ])
        .unwrap();
        let a = c.aws.unwrap();
        assert_eq!(a.embedding_model_id, "amazon.titan-embed-text-v2:0");
        assert_eq!(a.embedding_dimensions, 256);
        assert!(c.allow_fault_injection);
    }

    #[test]
    fn bad_mode() {
        assert!(cfg(&[("MCP_API_TOKEN", "t"), ("APP_MODE", "prod")]).is_err());
    }
}
