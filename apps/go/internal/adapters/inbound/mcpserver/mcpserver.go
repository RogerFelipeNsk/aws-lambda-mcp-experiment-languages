// Package mcpserver registra as 5 tools no SDK MCP oficial e as liga aos use cases.
package mcpserver

import (
	"context"
	"fmt"
	"log/slog"
	"net/http"
	"runtime/debug"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/application"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/logging"
)

// Identidade anunciada no initialize.
const (
	ServerName    = "mcp-products-go"
	ServerVersion = "0.1.0"
)

// DTOs de entrada: só existem para gerar o JSON Schema (tags jsonschema).
// Têm os mesmos campos dos inputs da aplicação, então a conversão é direta.
type searchProductsArgs struct {
	Query         *string `json:"query,omitempty" jsonschema:"free text; every token must be a substring of name, description, tags or category"`
	Category      *string `json:"category,omitempty" jsonschema:"exact category"`
	MinPriceCents *int64  `json:"min_price_cents,omitempty" jsonschema:"inclusive lower bound, >= 0"`
	MaxPriceCents *int64  `json:"max_price_cents,omitempty" jsonschema:"inclusive upper bound, >= 0"`
	InStockOnly   *bool   `json:"in_stock_only,omitempty" jsonschema:"only products with stock > 0 (default false)"`
	Limit         *int    `json:"limit,omitempty" jsonschema:"1-50, default 10"`
}

type getProductArgs struct {
	ID string `json:"id" jsonschema:"product id, e.g. p-0001"`
}

type searchKnowledgeArgs struct {
	Query string `json:"query" jsonschema:"question, 1-500 chars"`
	TopK  *int   `json:"top_k,omitempty" jsonschema:"1-10, default 5"`
}

type priceSimulationArgs struct {
	ProductID  string `json:"product_id" jsonschema:"product id"`
	Iterations *int64 `json:"iterations,omitempty" jsonschema:"1-5000000, default 100000"`
	Seed       *int64 `json:"seed,omitempty" jsonschema:"0-9007199254740991, default 42"`
}

type runtimeInfoArgs struct{}

// New cria o servidor MCP com as tools registradas.
func New(app *application.App, logger *slog.Logger) *mcp.Server {
	s := mcp.NewServer(&mcp.Implementation{Name: ServerName, Version: ServerVersion}, nil)

	addTool(s, logger, &mcp.Tool{Name: "search_products", Description: "Search the product catalog by text, category, price range and stock."},
		func(ctx context.Context, a searchProductsArgs) (domain.SearchResult, error) {
			return app.SearchProducts.Execute(ctx, application.SearchProductsInput(a))
		})
	addTool(s, logger, &mcp.Tool{Name: "get_product", Description: "Get a product by id."},
		func(ctx context.Context, a getProductArgs) (domain.Product, error) {
			return app.GetProduct.Execute(ctx, application.GetProductInput(a))
		})
	addTool(s, logger, &mcp.Tool{Name: "search_knowledge", Description: "Semantic search over the store knowledge base (shipping, returns, warranty, care...)."},
		func(ctx context.Context, a searchKnowledgeArgs) (domain.KnowledgeResult, error) {
			return app.SearchKnowledge.Execute(ctx, application.SearchKnowledgeInput(a))
		})
	addTool(s, logger, &mcp.Tool{Name: "price_simulation", Description: "Deterministic integer-only revenue simulation (CPU bound)."},
		func(ctx context.Context, a priceSimulationArgs) (domain.SimulationResult, error) {
			return app.PriceSimulation.Execute(ctx, application.PriceSimulationInput(a))
		})
	addTool(s, logger, &mcp.Tool{Name: "runtime_info", Description: "Process introspection: boot id, in-flight requests, RSS, init time, adapters."},
		func(ctx context.Context, _ runtimeInfoArgs) (application.RuntimeInfoOutput, error) {
			return app.RuntimeInfo.Execute(ctx), nil
		})
	return s
}

// addTool registra um handler tipado com log de tool e recover próprio: o SDK
// pode despachar o handler fora da goroutine da request HTTP, e um panic ali
// derrubaria o processo inteiro (e todas as requests em voo no environment).
func addTool[In, Out any](s *mcp.Server, logger *slog.Logger, t *mcp.Tool, fn func(context.Context, In) (Out, error)) {
	mcp.AddTool(s, t, func(ctx context.Context, _ *mcp.CallToolRequest, in In) (_ *mcp.CallToolResult, out Out, err error) {
		start := time.Now()
		defer func() {
			if rec := recover(); rec != nil {
				logger.Error("tool panic", "tool", t.Name, "panic", fmt.Sprint(rec), "stack", string(debug.Stack()))
				err = fmt.Errorf("internal error")
			}
			logger.Info("tool", "tool", t.Name, "duration_ms", logging.MS(time.Since(start)), "is_error", err != nil)
		}()
		out, err = fn(ctx, in)
		return nil, out, err
	})
}

// Handler devolve o handler Streamable HTTP stateless com resposta application/json.
func Handler(s *mcp.Server) http.Handler {
	return mcp.NewStreamableHTTPHandler(func(*http.Request) *mcp.Server { return s }, &mcp.StreamableHTTPOptions{
		Stateless:    true,
		JSONResponse: true,
		// Na Lambda o processo escuta em 127.0.0.1 mas o Host é o domínio público:
		// a proteção anti DNS-rebinding do SDK devolveria 403 em toda request.
		// A autenticação Bearer já protege o endpoint.
		DisableLocalhostProtection: true,
	})
}
