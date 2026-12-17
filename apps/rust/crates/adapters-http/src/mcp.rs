//! Servidor MCP (rmcp) com as 5 tools. Stateless: o `StreamableHttpService` cria um
//! `McpServer` por request (clone barato: Arcs + router de tools montado uma vez).

use crate::dto::*;
use crate::log::Logger;
use application::App;
use domain::DomainError;
use futures::FutureExt;
use rmcp::handler::server::common::schema_for_output;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde::Serialize;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Instant;

pub const SERVER_VERSION: &str = "0.1.0";

#[derive(Clone)]
pub struct McpServer {
    app: Arc<App>,
    log: Arc<Logger>,
    lang: &'static str,
    tool_router: ToolRouter<Self>,
}

type ToolResult = Result<CallToolResult, ErrorData>;

/// Erro de domínio -> protocolo: argumento ruim vira JSON-RPC -32602; "not found" e
/// falha de dependência viram resultado com `isError: true`.
pub fn map_domain_error(e: DomainError) -> ToolResult {
    match e {
        DomainError::InvalidArgument(_) => Err(ErrorData::invalid_params(e.to_string(), None)),
        DomainError::NotFound(_) | DomainError::Upstream(_) => {
            Ok(CallToolResult::error(vec![ContentBlock::text(
                e.to_string(),
            )]))
        }
    }
}

fn structured<T: Serialize>(v: &T) -> ToolResult {
    let value =
        serde_json::to_value(v).map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
    Ok(CallToolResult::structured(value))
}

/// Mede, loga e isola cada tool: um panic dentro dela vira erro JSON-RPC interno
/// (-32603), sem derrubar o processo nem depender de onde o rmcp roda o future.
pub async fn guard_tool<F>(log: &Logger, name: &'static str, fut: F) -> ToolResult
where
    F: Future<Output = ToolResult>,
{
    let t0 = Instant::now();
    let r = AssertUnwindSafe(fut)
        .catch_unwind()
        .await
        .unwrap_or_else(|_| Err(ErrorData::internal_error("internal error", None)));
    let is_error = match &r {
        Ok(res) => res.is_error == Some(true),
        Err(_) => true,
    };
    log.tool(name, t0.elapsed().as_secs_f64() * 1000.0, is_error);
    r
}

#[tool_router(router = tool_router)]
impl McpServer {
    pub fn new(app: Arc<App>, log: Arc<Logger>, lang: &'static str) -> Self {
        Self {
            app,
            log,
            lang,
            tool_router: Self::tool_router(),
        }
    }

    async fn guarded<F>(&self, name: &'static str, fut: F) -> ToolResult
    where
        F: Future<Output = ToolResult>,
    {
        guard_tool(&self.log, name, fut).await
    }

    #[tool(
        name = "search_products",
        description = "Search the product catalog by free text, category, price range and stock. Sorted by price then id.",
        output_schema = schema_for_output::<SearchProductsOut>()
    )]
    async fn search_products(
        &self,
        Parameters(args): Parameters<SearchProductsArgs>,
    ) -> ToolResult {
        self.guarded("search_products", async {
            match self.app.search_products(args.into()).await {
                Ok(r) => structured(&SearchProductsOut::from(&r)),
                Err(e) => map_domain_error(e),
            }
        })
        .await
    }

    #[tool(
        name = "get_product",
        description = "Get one product by id, with description and tags.",
        output_schema = schema_for_output::<ProductDto>()
    )]
    async fn get_product(&self, Parameters(args): Parameters<GetProductArgs>) -> ToolResult {
        self.guarded("get_product", async {
            match self.app.get_product(&args.id).await {
                Ok(p) => structured(&ProductDto::from(p.as_ref())),
                Err(e) => map_domain_error(e),
            }
        })
        .await
    }

    #[tool(
        name = "search_knowledge",
        description = "Semantic search over the store knowledge base (shipping, returns, warranty, care, loyalty).",
        output_schema = schema_for_output::<SearchKnowledgeOut>()
    )]
    async fn search_knowledge(
        &self,
        Parameters(args): Parameters<SearchKnowledgeArgs>,
    ) -> ToolResult {
        self.guarded("search_knowledge", async {
            match self
                .app
                .search_knowledge(Some(args.query), args.top_k)
                .await
            {
                Ok(o) => structured(&SearchKnowledgeOut::from(&o)),
                Err(e) => map_domain_error(e),
            }
        })
        .await
    }

    #[tool(
        name = "price_simulation",
        description = "Deterministic CPU-bound revenue simulation for a product (integer splitmix64).",
        output_schema = schema_for_output::<PriceSimulationOut>()
    )]
    async fn price_simulation(
        &self,
        Parameters(args): Parameters<PriceSimulationArgs>,
    ) -> ToolResult {
        self.guarded("price_simulation", async {
            match self
                .app
                .price_simulation(&args.product_id, args.iterations, args.seed)
                .await
            {
                Ok(o) => structured(&PriceSimulationOut::from(&o)),
                Err(e) => map_domain_error(e),
            }
        })
        .await
    }

    #[tool(
        name = "runtime_info",
        description = "Process introspection: boot_id, in-flight requests, RSS, init time and active adapters.",
        output_schema = schema_for_output::<RuntimeInfoDto>()
    )]
    async fn runtime_info(&self, Parameters(_args): Parameters<RuntimeInfoArgs>) -> ToolResult {
        self.guarded("runtime_info", async {
            structured(&RuntimeInfoDto::from(&self.app.runtime_info()))
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(
            Implementation::new(format!("mcp-products-{}", self.lang), SERVER_VERSION),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn panic_inside_tool_becomes_internal_error() {
        let log = Logger::new("rust", "b".into(), "error");
        let r = guard_tool(&log, "boom", async { panic!("tool exploded") }).await;
        let e = r.unwrap_err();
        assert_eq!(e.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
    }

    #[test]
    fn domain_errors_map_to_protocol() {
        let e = map_domain_error(DomainError::invalid("limit")).unwrap_err();
        assert_eq!(e.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        let r = map_domain_error(DomainError::product_not_found("p-1")).unwrap();
        assert_eq!(r.is_error, Some(true));
    }
}
