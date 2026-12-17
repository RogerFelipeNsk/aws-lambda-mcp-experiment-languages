//! Domínio puro do MCP de produtos. Só `std`: sem serde, sem tokio, sem AWS, sem MCP.
//!
//! Tudo aqui é determinístico e testado contra os golden values do contrato
//! (`docs/plans/01-contrato-mcp.md`).

pub mod embedding;
pub mod error;
pub mod knowledge;
pub mod product;
pub mod simulation;
pub mod text;

pub use error::DomainError;
