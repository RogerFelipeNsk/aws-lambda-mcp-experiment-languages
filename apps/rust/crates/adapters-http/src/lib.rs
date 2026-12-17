//! Adapters de entrada: HTTP (axum) e MCP (rmcp, Streamable HTTP stateless) sobre a mesma `App`.
//!
//! Camadas do router, de fora para dentro:
//! `instrument` (in_flight, headers x-*, log http) -> `CatchPanicLayer` (panic -> 500) ->
//! `auth` (só nas rotas protegidas) -> handlers.

pub mod counters;
pub mod dto;
pub mod log;
pub mod mcp;
pub mod router;

pub use counters::Counters;
pub use log::Logger;
pub use router::{HttpState, build_router};
