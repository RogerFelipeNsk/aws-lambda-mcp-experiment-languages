//! Ports (contratos de saída). Implementados pelos adapters; a aplicação só vê os traits.
//!
//! `async fn` em trait não é dyn-compatible, e o container escolhe a implementação em
//! runtime (`APP_MODE`), então as ports devolvem `BoxFuture` (o que `async-trait` geraria),
//! sem puxar dependência para este crate.

use domain::DomainError;
use domain::knowledge::KnowledgeHit;
use domain::product::Product;
use domain::simulation::SimulationResult;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type PortResult<T> = Result<T, DomainError>;

/// Catálogo de produtos.
pub trait ProductRepository: Send + Sync {
    /// Um produto por id; `Ok(None)` se não existe.
    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, PortResult<Option<Arc<Product>>>>;
    /// Candidatos para a busca. Com `category`, só os daquela categoria (GSI no DynamoDB);
    /// sem, o catálogo todo (Scan). Os demais filtros rodam no domínio.
    fn list<'a>(
        &'a self,
        category: Option<&'a str>,
    ) -> BoxFuture<'a, PortResult<Vec<Arc<Product>>>>;
    /// nome do adapter para `runtime_info.adapters.products`
    fn kind(&self) -> &'static str;
}

/// Texto -> vetor.
pub trait Embedder: Send + Sync {
    fn embed<'a>(&'a self, text: &'a str) -> BoxFuture<'a, PortResult<Vec<f32>>>;
    /// `hashing` ou `bedrock` (vai em `search_knowledge.embedder` e em `runtime_info`)
    fn kind(&self) -> &'static str;
}

/// Busca vetorial: devolve os `top_k` mais próximos, já com score (cosseno) e snippet.
pub trait VectorStore: Send + Sync {
    fn query<'a>(
        &'a self,
        vector: Vec<f32>,
        top_k: u32,
    ) -> BoxFuture<'a, PortResult<Vec<KnowledgeHit>>>;
    fn kind(&self) -> &'static str;
}

/// Executa trabalho de CPU fora do event loop (no adapter: `spawn_blocking` + semáforo).
pub type CpuJob = Box<dyn FnOnce() -> SimulationResult + Send + 'static>;
pub trait ComputePool: Send + Sync {
    fn run(&self, job: CpuJob) -> BoxFuture<'static, PortResult<SimulationResult>>;
}

/// Instantâneo de instrumentação do processo.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeSnapshot {
    pub lang: &'static str,
    pub lang_version: String,
    pub mcp_sdk: String,
    pub boot_id: String,
    pub pid: u32,
    pub uptime_ms: u64,
    pub init_ms: f64,
    pub in_flight: i64,
    pub peak_in_flight: i64,
    pub rss_bytes: u64,
    pub app_mode: String,
}

/// Contadores do processo (in_flight, RSS, boot_id...). Implementado no bootstrap.
pub trait RuntimeStats: Send + Sync {
    fn snapshot(&self) -> RuntimeSnapshot;
}
