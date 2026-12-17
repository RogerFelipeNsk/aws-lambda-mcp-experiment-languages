//! Container de DI (composition root). Único lugar que conhece todas as implementações:
//! lê a config, cria os adapters (e os clientes AWS) UMA vez e injeta na `App`.

use crate::compute::TokioComputePool;
use crate::config::{AppMode, Config};
use crate::stats::ProcessStats;
use adapters_http::Counters;
use adapters_memory::seed::{load_knowledge, load_products};
use adapters_memory::{HashingEmbedder, MemoryProductRepository, MemoryVectorStore};
use application::App;
use application::ports::{Embedder, ProductRepository, VectorStore};
use std::io::Read;
use std::sync::Arc;
use std::time::Instant;

pub struct Container {
    pub config: Config,
    pub app: Arc<App>,
    pub counters: Arc<Counters>,
    pub init_ms: f64,
}

#[derive(Debug)]
pub struct ContainerError(pub String);

impl std::fmt::Display for ContainerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ContainerError {}

type Outbound = (
    Arc<dyn ProductRepository>,
    Arc<dyn Embedder>,
    Arc<dyn VectorStore>,
);

impl Container {
    /// `started` = instante do início do processo (para uptime).
    pub async fn build(config: Config, started: Instant) -> Result<Self, ContainerError> {
        let t0 = Instant::now();
        let counters = Arc::new(Counters::new(new_boot_id()));

        let (products, embedder, vectors): Outbound = match config.mode {
            AppMode::Local => local_adapters(&config)?,
            AppMode::Aws => aws_adapters(&config).await?,
        };

        let stats = Arc::new(ProcessStats::new(
            counters.clone(),
            started,
            config.mode.as_str(),
        ));
        let app = Arc::new(App::new(
            products,
            embedder,
            vectors,
            Arc::new(TokioComputePool::per_cpu()),
            stats.clone(),
        ));
        let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
        stats.set_init_ms(init_ms);
        Ok(Self {
            config,
            app,
            counters,
            init_ms,
        })
    }
}

fn local_adapters(config: &Config) -> Result<Outbound, ContainerError> {
    let products = load_products(&config.seed_dir).map_err(|e| ContainerError(e.to_string()))?;
    let docs = load_knowledge(&config.seed_dir).map_err(|e| ContainerError(e.to_string()))?;
    Ok((
        Arc::new(MemoryProductRepository::new(products)),
        Arc::new(HashingEmbedder),
        Arc::new(MemoryVectorStore::from_docs(docs)),
    ))
}

/// Clientes do SDK criados aqui, uma vez, e compartilhados por todas as requests.
async fn aws_adapters(config: &Config) -> Result<Outbound, ContainerError> {
    let s = config
        .aws
        .as_ref()
        .ok_or_else(|| ContainerError("APP_MODE=aws sem configuração AWS".into()))?;
    let a = adapters_aws::build(&adapters_aws::AwsResources {
        products_table: s.products_table.clone(),
        vector_bucket: s.vector_bucket.clone(),
        vector_index: s.vector_index.clone(),
        embedding_model_id: s.embedding_model_id.clone(),
        embedding_dimensions: s.embedding_dimensions,
        region: s.region.clone(),
    })
    .await;
    Ok((
        Arc::new(a.products),
        Arc::new(a.embedder),
        Arc::new(a.vectors),
    ))
}

/// 16 bytes aleatórios em hex (32 chars). `/dev/urandom`; fallback no `RandomState` da std.
pub fn new_boot_id() -> String {
    let mut buf = [0u8; 16];
    let ok = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .is_ok();
    if !ok {
        use std::hash::{BuildHasher, Hasher};
        for chunk in buf.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(Instant::now().elapsed().as_nanos());
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(pairs: &[(&str, &str)]) -> Config {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| m.get(k).cloned()).unwrap()
    }

    fn seed_dir() -> String {
        format!("{}/../../../../data/seed", env!("CARGO_MANIFEST_DIR"))
    }

    #[tokio::test]
    async fn local_mode_builds_with_seed() {
        let dir = seed_dir();
        let c = Container::build(
            config(&[("MCP_API_TOKEN", "t"), ("SEED_DIR", &dir)]),
            Instant::now(),
        )
        .await
        .unwrap();
        assert!(c.init_ms > 0.0);
        let info = c.app.runtime_info();
        assert_eq!(
            (
                info.products_adapter,
                info.vectors_adapter,
                info.embedder_adapter
            ),
            ("memory", "memory", "hashing")
        );
        assert_eq!(info.snapshot.app_mode, "local");
        assert_eq!(info.snapshot.boot_id, c.counters.boot_id);
        let p = c.app.get_product("p-0001").await.unwrap();
        assert_eq!(p.price_cents, 22290);
        let sim = c
            .app
            .price_simulation("p-0001", Some(100_000), Some(42))
            .await
            .unwrap();
        assert_eq!(sim.result.checksum, "7aa70686f7b287ae");
    }

    #[tokio::test]
    async fn local_mode_bad_seed_dir_fails() {
        let e = Container::build(
            config(&[("MCP_API_TOKEN", "t"), ("SEED_DIR", "/nope")]),
            Instant::now(),
        )
        .await
        .err()
        .unwrap();
        assert!(e.0.contains("products.json"), "{e}");
    }

    /// Monta sem chamar a AWS: os clientes do SDK resolvem credenciais só no 1º request.
    #[tokio::test]
    async fn aws_mode_builds_without_network() {
        let c = Container::build(
            config(&[
                ("MCP_API_TOKEN", "t"),
                ("APP_MODE", "aws"),
                ("PRODUCTS_TABLE", "mcp-lang-exp-products"),
                ("VECTOR_BUCKET", "bkt"),
                ("VECTOR_INDEX", "knowledge"),
                ("AWS_REGION", "us-east-1"),
            ]),
            Instant::now(),
        )
        .await
        .unwrap();
        let info = c.app.runtime_info();
        assert_eq!(
            (
                info.products_adapter,
                info.vectors_adapter,
                info.embedder_adapter
            ),
            ("dynamodb", "s3vectors", "bedrock")
        );
        assert_eq!(info.snapshot.app_mode, "aws");
        // validação de argumento continua antes de qualquer I/O
        let e = c
            .app
            .price_simulation("p-0001", Some(0), None)
            .await
            .unwrap_err();
        assert!(matches!(e, domain::DomainError::InvalidArgument(_)));
    }

    #[test]
    fn boot_id_is_32_hex_and_unique() {
        let (a, b) = (new_boot_id(), new_boot_id());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
