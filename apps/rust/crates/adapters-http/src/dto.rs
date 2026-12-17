//! DTOs de entrada e saída das tools (serde + schemars). A ordem dos campos aqui é a
//! ordem das chaves no JSON (preserve_order), igual ao seed e à referência.

use application::{KnowledgeSearchOutput, PriceSimulationOutput, RuntimeInfo};
use domain::product::{Product, ProductQueryInput, ProductSearchResult, ProductSummary};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- entrada

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SearchProductsArgs {
    /// texto livre; cada token precisa aparecer em nome, descrição, tags ou categoria
    pub query: Option<String>,
    /// categoria exata (ex.: outdoor, audio, kitchen)
    pub category: Option<String>,
    /// preço mínimo em centavos (inclusivo)
    #[schemars(range(min = 0))]
    pub min_price_cents: Option<i64>,
    /// preço máximo em centavos (inclusivo)
    #[schemars(range(min = 0))]
    pub max_price_cents: Option<i64>,
    /// só produtos com estoque > 0 (default false)
    pub in_stock_only: Option<bool>,
    /// 1 a 50, default 10
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<i64>,
}

impl From<SearchProductsArgs> for ProductQueryInput {
    fn from(a: SearchProductsArgs) -> Self {
        ProductQueryInput {
            query: a.query,
            category: a.category,
            min_price_cents: a.min_price_cents,
            max_price_cents: a.max_price_cents,
            in_stock_only: a.in_stock_only,
            limit: a.limit,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetProductArgs {
    /// id do produto (ex.: p-0001)
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchKnowledgeArgs {
    /// pergunta em linguagem natural (1 a 500 caracteres)
    #[schemars(length(min = 1, max = 500))]
    pub query: String,
    /// 1 a 10, default 5
    #[schemars(range(min = 1, max = 10))]
    pub top_k: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PriceSimulationArgs {
    /// id do produto
    pub product_id: String,
    /// 1 a 5000000, default 100000
    #[schemars(range(min = 1, max = 5_000_000))]
    pub iterations: Option<i64>,
    /// 0 a 9007199254740991, default 42
    #[schemars(range(min = 0, max = 9_007_199_254_740_991_i64))]
    pub seed: Option<i64>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct RuntimeInfoArgs {}

// ---------------------------------------------------------------- saída

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProductSummaryDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i64,
    pub rating: f64,
}

impl From<&ProductSummary> for ProductSummaryDto {
    fn from(s: &ProductSummary) -> Self {
        Self {
            id: s.id.clone(),
            name: s.name.clone(),
            category: s.category.clone(),
            price_cents: s.price_cents,
            currency: s.currency.clone(),
            stock: s.stock,
            rating: s.rating,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchProductsOut {
    pub items: Vec<ProductSummaryDto>,
    pub total_matched: usize,
}

impl From<&ProductSearchResult> for SearchProductsOut {
    fn from(r: &ProductSearchResult) -> Self {
        Self {
            items: r.items.iter().map(Into::into).collect(),
            total_matched: r.total_matched,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProductDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i64,
    pub rating: f64,
}

impl From<&Product> for ProductDto {
    fn from(p: &Product) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            category: p.category.clone(),
            description: p.description.clone(),
            tags: p.tags.clone(),
            price_cents: p.price_cents,
            currency: p.currency.clone(),
            stock: p.stock,
            rating: p.rating,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct KnowledgeItemDto {
    pub id: String,
    pub title: String,
    pub category: String,
    pub score: f64,
    pub snippet: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SearchKnowledgeOut {
    pub items: Vec<KnowledgeItemDto>,
    pub embedder: String,
}

impl From<&KnowledgeSearchOutput> for SearchKnowledgeOut {
    fn from(o: &KnowledgeSearchOutput) -> Self {
        Self {
            items: o
                .items
                .iter()
                .map(|h| KnowledgeItemDto {
                    id: h.id.clone(),
                    title: h.title.clone(),
                    category: h.category.clone(),
                    score: h.score,
                    snippet: h.snippet.clone(),
                })
                .collect(),
            embedder: o.embedder.to_owned(),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PriceSimulationOut {
    pub product_id: String,
    pub iterations: u64,
    pub seed: u64,
    pub total_revenue_cents: u64,
    pub mean_revenue_cents: u64,
    pub min_revenue_cents: u64,
    pub max_revenue_cents: u64,
    /// 16 dígitos hex (u64 não cabe em número JSON seguro)
    pub checksum: String,
}

impl From<&PriceSimulationOutput> for PriceSimulationOut {
    fn from(o: &PriceSimulationOutput) -> Self {
        let r = &o.result;
        Self {
            product_id: o.product_id.clone(),
            iterations: r.iterations,
            seed: r.seed,
            total_revenue_cents: r.total_revenue_cents,
            mean_revenue_cents: r.mean_revenue_cents,
            min_revenue_cents: r.min_revenue_cents,
            max_revenue_cents: r.max_revenue_cents,
            checksum: r.checksum.clone(),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AdaptersDto {
    pub products: String,
    pub vectors: String,
    pub embedder: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RuntimeInfoDto {
    pub lang: String,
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
    pub adapters: AdaptersDto,
}

impl From<&RuntimeInfo> for RuntimeInfoDto {
    fn from(i: &RuntimeInfo) -> Self {
        let s = &i.snapshot;
        Self {
            lang: s.lang.to_owned(),
            lang_version: s.lang_version.clone(),
            mcp_sdk: s.mcp_sdk.clone(),
            boot_id: s.boot_id.clone(),
            pid: s.pid,
            uptime_ms: s.uptime_ms,
            init_ms: (s.init_ms * 1000.0).round() / 1000.0,
            in_flight: s.in_flight,
            peak_in_flight: s.peak_in_flight,
            rss_bytes: s.rss_bytes,
            app_mode: s.app_mode.clone(),
            adapters: AdaptersDto {
                products: i.products_adapter.to_owned(),
                vectors: i.vectors_adapter.to_owned(),
                embedder: i.embedder_adapter.to_owned(),
            },
        }
    }
}
