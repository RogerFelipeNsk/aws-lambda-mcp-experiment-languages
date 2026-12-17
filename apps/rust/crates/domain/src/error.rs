use std::fmt;

/// Erros de domínio. Os adapters de entrada traduzem para o protocolo
/// (`InvalidArgument` -> JSON-RPC -32602; `NotFound` -> `isError: true`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    /// argumento fora de faixa ou ausente
    InvalidArgument(String),
    /// entidade não existe; a mensagem sempre contém "not found"
    NotFound(String),
    /// falha em dependência externa (repositório, vetor, embedder)
    Upstream(String),
}

impl DomainError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::InvalidArgument(msg.into())
    }
    pub fn product_not_found(id: &str) -> Self {
        Self::NotFound(format!("product not found: {id}"))
    }
    pub fn upstream(msg: impl Into<String>) -> Self {
        Self::Upstream(msg.into())
    }
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidArgument(m) => write!(f, "invalid argument: {m}"),
            Self::NotFound(m) => f.write_str(m),
            Self::Upstream(m) => write!(f, "upstream error: {m}"),
        }
    }
}

impl std::error::Error for DomainError {}
