//! Use cases das 5 tools. Orquestram ports + domínio; não sabem de HTTP, MCP nem AWS.

use crate::ports::{
    ComputePool, Embedder, ProductRepository, RuntimeSnapshot, RuntimeStats, VectorStore,
};
use domain::DomainError;
use domain::knowledge::{KnowledgeHit, KnowledgeQuery, rank};
use domain::product::{self, Product, ProductQuery, ProductQueryInput, ProductSearchResult};
use domain::simulation::{SimulationParams, SimulationResult, simulate};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct KnowledgeSearchOutput {
    pub items: Vec<KnowledgeHit>,
    pub embedder: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceSimulationOutput {
    pub product_id: String,
    pub result: SimulationResult,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeInfo {
    pub snapshot: RuntimeSnapshot,
    pub products_adapter: &'static str,
    pub vectors_adapter: &'static str,
    pub embedder_adapter: &'static str,
}

/// Fachada dos use cases. Montada uma vez pelo container e compartilhada (`Arc`).
pub struct App {
    products: Arc<dyn ProductRepository>,
    embedder: Arc<dyn Embedder>,
    vectors: Arc<dyn VectorStore>,
    compute: Arc<dyn ComputePool>,
    stats: Arc<dyn RuntimeStats>,
}

impl App {
    pub fn new(
        products: Arc<dyn ProductRepository>,
        embedder: Arc<dyn Embedder>,
        vectors: Arc<dyn VectorStore>,
        compute: Arc<dyn ComputePool>,
        stats: Arc<dyn RuntimeStats>,
    ) -> Self {
        Self {
            products,
            embedder,
            vectors,
            compute,
            stats,
        }
    }

    pub async fn search_products(
        &self,
        input: ProductQueryInput,
    ) -> Result<ProductSearchResult, DomainError> {
        let q = ProductQuery::parse(input)?;
        let candidates = self.products.list(q.category.as_deref()).await?;
        Ok(product::search(candidates.iter().map(|p| p.as_ref()), &q))
    }

    pub async fn get_product(&self, id: &str) -> Result<Arc<Product>, DomainError> {
        if id.is_empty() {
            return Err(DomainError::invalid("id is required"));
        }
        self.products
            .get(id)
            .await?
            .ok_or_else(|| DomainError::product_not_found(id))
    }

    pub async fn search_knowledge(
        &self,
        query: Option<String>,
        top_k: Option<i64>,
    ) -> Result<KnowledgeSearchOutput, DomainError> {
        let q = KnowledgeQuery::parse(query, top_k)?;
        let vector = self.embedder.embed(&q.query).await?;
        let mut items = self.vectors.query(vector, q.top_k).await?;
        rank(&mut items);
        items.truncate(q.top_k as usize);
        Ok(KnowledgeSearchOutput {
            items,
            embedder: self.embedder.kind(),
        })
    }

    pub async fn price_simulation(
        &self,
        product_id: &str,
        iterations: Option<i64>,
        seed: Option<i64>,
    ) -> Result<PriceSimulationOutput, DomainError> {
        // argumentos primeiro: argumento ruim é erro de argumento mesmo com id inexistente
        let params = SimulationParams::parse(iterations, seed)?;
        let product = self.get_product(product_id).await?;
        let price = u64::try_from(product.price_cents).map_err(|_| {
            DomainError::upstream(format!("product {product_id} has negative price"))
        })?;
        let result = self
            .compute
            .run(Box::new(move || simulate(price, params)))
            .await?;
        Ok(PriceSimulationOutput {
            product_id: product.id.clone(),
            result,
        })
    }

    pub fn runtime_info(&self) -> RuntimeInfo {
        RuntimeInfo {
            snapshot: self.stats.snapshot(),
            products_adapter: self.products.kind(),
            vectors_adapter: self.vectors.kind(),
            embedder_adapter: self.embedder.kind(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{BoxFuture, CpuJob, PortResult};
    use std::future::Future;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    /// executor mínimo: os fakes resolvem na hora, então um poll basta
    fn block_on<F: Future>(f: F) -> F::Output {
        let mut f = std::pin::pin!(f);
        let mut cx = Context::from_waker(Waker::noop());
        match f.as_mut().poll(&mut cx) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("fake future pending"),
        }
    }

    struct FakeRepo {
        items: Vec<Arc<Product>>,
        last_category: Mutex<Option<Option<String>>>,
    }
    impl ProductRepository for FakeRepo {
        fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, PortResult<Option<Arc<Product>>>> {
            let found = self.items.iter().find(|p| p.id == id).cloned();
            Box::pin(async move { Ok(found) })
        }
        fn list<'a>(
            &'a self,
            category: Option<&'a str>,
        ) -> BoxFuture<'a, PortResult<Vec<Arc<Product>>>> {
            *self.last_category.lock().unwrap() = Some(category.map(str::to_owned));
            let v = self
                .items
                .iter()
                .filter(|p| category.is_none_or(|c| p.category == c))
                .cloned()
                .collect();
            Box::pin(async move { Ok(v) })
        }
        fn kind(&self) -> &'static str {
            "fake"
        }
    }

    struct FakeEmbedder;
    impl Embedder for FakeEmbedder {
        fn embed<'a>(&'a self, text: &'a str) -> BoxFuture<'a, PortResult<Vec<f32>>> {
            let v = domain::embedding::hash_embed_f32(text);
            Box::pin(async move { Ok(v) })
        }
        fn kind(&self) -> &'static str {
            "hashing"
        }
    }

    struct FakeVectors;
    impl VectorStore for FakeVectors {
        fn query<'a>(
            &'a self,
            _v: Vec<f32>,
            _k: u32,
        ) -> BoxFuture<'a, PortResult<Vec<KnowledgeHit>>> {
            let hit = |id: &str, score| KnowledgeHit {
                id: id.into(),
                title: "t".into(),
                category: "c".into(),
                score,
                snippet: "s".into(),
            };
            // fora de ordem e mais que top_k, para provar que o use case ordena e corta
            let v = vec![hit("k-2", 0.1), hit("k-3", 0.9), hit("k-1", 0.9)];
            Box::pin(async move { Ok(v) })
        }
        fn kind(&self) -> &'static str {
            "fake"
        }
    }

    struct InlineCompute;
    impl ComputePool for InlineCompute {
        fn run(&self, job: CpuJob) -> BoxFuture<'static, PortResult<SimulationResult>> {
            let r = job();
            Box::pin(async move { Ok(r) })
        }
    }

    struct FakeStats;
    impl RuntimeStats for FakeStats {
        fn snapshot(&self) -> RuntimeSnapshot {
            RuntimeSnapshot {
                lang: "rust",
                lang_version: "x".into(),
                mcp_sdk: "rmcp".into(),
                boot_id: "b".into(),
                pid: 1,
                uptime_ms: 0,
                init_ms: 0.0,
                in_flight: 1,
                peak_in_flight: 1,
                rss_bytes: 0,
                app_mode: "local".into(),
            }
        }
    }

    fn product(id: &str, cat: &str, price: i64) -> Arc<Product> {
        Arc::new(Product {
            id: id.into(),
            name: format!("Thing {id}"),
            category: cat.into(),
            description: "desc".into(),
            tags: vec![],
            price_cents: price,
            currency: "BRL".into(),
            stock: 1,
            rating: 4.5,
        })
    }

    fn app() -> (App, Arc<FakeRepo>) {
        let repo = Arc::new(FakeRepo {
            items: vec![
                product("p-0001", "audio", 22290),
                product("p-0002", "outdoor", 10000),
            ],
            last_category: Mutex::new(None),
        });
        let app = App::new(
            repo.clone(),
            Arc::new(FakeEmbedder),
            Arc::new(FakeVectors),
            Arc::new(InlineCompute),
            Arc::new(FakeStats),
        );
        (app, repo)
    }

    #[test]
    fn get_product_not_found_is_domain_error() {
        let (app, _) = app();
        let err = block_on(app.get_product("p-9999")).unwrap_err();
        assert!(matches!(err, DomainError::NotFound(_)));
        assert!(err.to_string().contains("not found"));
        assert_eq!(block_on(app.get_product("p-0001")).unwrap().id, "p-0001");
    }

    #[test]
    fn search_products_pushes_category_to_repository() {
        let (app, repo) = app();
        let r = block_on(app.search_products(ProductQueryInput {
            category: Some("outdoor".into()),
            ..Default::default()
        }))
        .unwrap();
        assert_eq!(r.total_matched, 1);
        assert_eq!(
            *repo.last_category.lock().unwrap(),
            Some(Some("outdoor".into()))
        );
        let r = block_on(app.search_products(Default::default())).unwrap();
        assert_eq!(r.items[0].id, "p-0002");
        assert_eq!(*repo.last_category.lock().unwrap(), Some(None));
    }

    #[test]
    fn search_products_invalid_limit() {
        let (app, _) = app();
        let err = block_on(app.search_products(ProductQueryInput {
            limit: Some(0),
            ..Default::default()
        }))
        .unwrap_err();
        assert!(matches!(err, DomainError::InvalidArgument(_)));
    }

    #[test]
    fn search_knowledge_ranks_and_truncates() {
        let (app, _) = app();
        let out = block_on(app.search_knowledge(Some("anything".into()), Some(2))).unwrap();
        let ids: Vec<_> = out.items.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, vec!["k-1", "k-3"]);
        assert_eq!(out.embedder, "hashing");
        assert!(block_on(app.search_knowledge(None, None)).is_err());
    }

    #[test]
    fn price_simulation_golden_and_errors() {
        let (app, _) = app();
        let out = block_on(app.price_simulation("p-0001", Some(100_000), Some(42))).unwrap();
        assert_eq!(out.product_id, "p-0001");
        assert_eq!(out.result.checksum, "7aa70686f7b287ae");
        assert_eq!(out.result.total_revenue_cents, 95_750_959_896);
        let err = block_on(app.price_simulation("p-9999", None, None)).unwrap_err();
        assert!(matches!(err, DomainError::NotFound(_)));
        let err = block_on(app.price_simulation("p-9999", Some(0), None)).unwrap_err();
        assert!(matches!(err, DomainError::InvalidArgument(_)));
    }

    #[test]
    fn runtime_info_reports_adapters() {
        let (app, _) = app();
        let info = app.runtime_info();
        assert_eq!(
            (
                info.products_adapter,
                info.vectors_adapter,
                info.embedder_adapter
            ),
            ("fake", "fake", "hashing")
        );
    }
}
