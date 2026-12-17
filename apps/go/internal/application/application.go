// Package application contém os use cases. Depende só de domain e ports.
package application

import (
	"context"
	"errors"
	"fmt"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// SearchProductsInput: campos ausentes ficam nil.
type SearchProductsInput struct {
	Query         *string `json:"query,omitempty"`
	Category      *string `json:"category,omitempty"`
	MinPriceCents *int64  `json:"min_price_cents,omitempty"`
	MaxPriceCents *int64  `json:"max_price_cents,omitempty"`
	InStockOnly   *bool   `json:"in_stock_only,omitempty"`
	Limit         *int    `json:"limit,omitempty"`
}

// SearchProducts filtra o catálogo.
type SearchProducts struct{ Repo ports.ProductRepository }

func (uc SearchProducts) Execute(ctx context.Context, in SearchProductsInput) (domain.SearchResult, error) {
	f := domain.ProductFilter{
		Query:         deref(in.Query),
		Category:      deref(in.Category),
		MinPriceCents: in.MinPriceCents,
		MaxPriceCents: in.MaxPriceCents,
		InStockOnly:   deref(in.InStockOnly),
		Limit:         domain.DefaultSearchLimit,
	}
	if in.Limit != nil {
		f.Limit = *in.Limit
	}
	if err := f.Validate(); err != nil {
		return domain.SearchResult{}, err
	}
	candidates, err := uc.Repo.Candidates(ctx, f.Category)
	if err != nil {
		return domain.SearchResult{}, fmt.Errorf("load candidates: %w", err)
	}
	return domain.FilterProducts(candidates, f), nil
}

// GetProductInput é o argumento de get_product.
type GetProductInput struct {
	ID string `json:"id"`
}

// GetProduct devolve o produto completo.
type GetProduct struct{ Repo ports.ProductRepository }

func (uc GetProduct) Execute(ctx context.Context, in GetProductInput) (domain.Product, error) {
	if in.ID == "" {
		return domain.Product{}, &domain.InvalidArgumentError{Field: "id", Reason: "is required"}
	}
	return getProduct(ctx, uc.Repo, in.ID)
}

func getProduct(ctx context.Context, repo ports.ProductRepository, id string) (domain.Product, error) {
	p, err := repo.Get(ctx, id)
	if errors.Is(err, domain.ErrNotFound) {
		return domain.Product{}, fmt.Errorf("product %q %w", id, domain.ErrNotFound)
	}
	return p, err
}

// SearchKnowledgeInput é o argumento de search_knowledge.
type SearchKnowledgeInput struct {
	Query string `json:"query"`
	TopK  *int   `json:"top_k,omitempty"`
}

// SearchKnowledge faz embedding da query e busca no vector store.
type SearchKnowledge struct {
	Embedder ports.Embedder
	Vectors  ports.VectorStore
}

func (uc SearchKnowledge) Execute(ctx context.Context, in SearchKnowledgeInput) (domain.KnowledgeResult, error) {
	q := domain.KnowledgeQuery{Query: in.Query, TopK: domain.DefaultTopK}
	if in.TopK != nil {
		q.TopK = *in.TopK
	}
	if err := q.Validate(); err != nil {
		return domain.KnowledgeResult{}, err
	}
	vec, err := uc.Embedder.Embed(ctx, q.Query)
	if err != nil {
		return domain.KnowledgeResult{}, fmt.Errorf("embed query: %w", err)
	}
	hits, err := uc.Vectors.Query(ctx, vec, q.TopK)
	if err != nil {
		return domain.KnowledgeResult{}, fmt.Errorf("query vectors: %w", err)
	}
	return domain.KnowledgeResult{Items: domain.RankHits(hits, q.TopK), Embedder: uc.Embedder.Name()}, nil
}

// PriceSimulationInput é o argumento de price_simulation.
type PriceSimulationInput struct {
	ProductID  string `json:"product_id"`
	Iterations *int64 `json:"iterations,omitempty"`
	Seed       *int64 `json:"seed,omitempty"`
}

// PriceSimulation roda a simulação de CPU sobre o preço do produto.
type PriceSimulation struct{ Repo ports.ProductRepository }

func (uc PriceSimulation) Execute(ctx context.Context, in PriceSimulationInput) (domain.SimulationResult, error) {
	if in.ProductID == "" {
		return domain.SimulationResult{}, &domain.InvalidArgumentError{Field: "product_id", Reason: "is required"}
	}
	iter := int64(domain.DefaultIterations)
	if in.Iterations != nil {
		iter = *in.Iterations
	}
	seed := int64(domain.DefaultSeed)
	if in.Seed != nil {
		seed = *in.Seed
	}
	// valida antes de I/O: argumento ruim não deve custar uma leitura
	if err := domain.ValidateSimulation(iter, seed); err != nil {
		return domain.SimulationResult{}, err
	}
	p, err := getProduct(ctx, uc.Repo, in.ProductID)
	if err != nil {
		return domain.SimulationResult{}, err
	}
	if p.PriceCents < 0 {
		return domain.SimulationResult{}, fmt.Errorf("product %q has negative price", p.ID)
	}
	r, err := domain.SimulatePrice(uint64(p.PriceCents), iter, seed)
	r.ProductID = p.ID
	return r, err
}

// Adapters identifica as implementações montadas.
type Adapters struct {
	Products string `json:"products"`
	Vectors  string `json:"vectors"`
	Embedder string `json:"embedder"`
}

// RuntimeInfoOutput é a saída de runtime_info e de GET /meta.
type RuntimeInfoOutput struct {
	Lang         string   `json:"lang"`
	LangVersion  string   `json:"lang_version"`
	MCPSDK       string   `json:"mcp_sdk"`
	BootID       string   `json:"boot_id"`
	PID          int      `json:"pid"`
	UptimeMS     int64    `json:"uptime_ms"`
	InitMS       float64  `json:"init_ms"`
	InFlight     int64    `json:"in_flight"`
	PeakInFlight int64    `json:"peak_in_flight"`
	RSSBytes     int64    `json:"rss_bytes"`
	AppMode      string   `json:"app_mode"`
	Adapters     Adapters `json:"adapters"`
	GoMaxProcs   int      `json:"gomaxprocs"`
}

// RuntimeInfo descreve o processo.
type RuntimeInfo struct {
	Stats   ports.RuntimeStats
	AppMode string
	MCPSDK  string
	Adapt   Adapters
}

func (uc RuntimeInfo) Execute(context.Context) RuntimeInfoOutput {
	s := uc.Stats.Snapshot()
	return RuntimeInfoOutput{
		Lang: "go", LangVersion: s.LangVersion, MCPSDK: uc.MCPSDK,
		BootID: s.BootID, PID: s.PID, UptimeMS: s.UptimeMS, InitMS: s.InitMS,
		InFlight: s.InFlight, PeakInFlight: s.PeakInFlight, RSSBytes: s.RSSBytes,
		AppMode: uc.AppMode, Adapters: uc.Adapt, GoMaxProcs: s.GoMaxProcs,
	}
}

// App agrupa os use cases para os adapters de entrada.
type App struct {
	SearchProducts  SearchProducts
	GetProduct      GetProduct
	SearchKnowledge SearchKnowledge
	PriceSimulation PriceSimulation
	RuntimeInfo     RuntimeInfo
}

// New monta os use cases a partir das ports.
func New(repo ports.ProductRepository, emb ports.Embedder, vec ports.VectorStore, stats ports.RuntimeStats, appMode, mcpSDK string) *App {
	return &App{
		SearchProducts:  SearchProducts{Repo: repo},
		GetProduct:      GetProduct{Repo: repo},
		SearchKnowledge: SearchKnowledge{Embedder: emb, Vectors: vec},
		PriceSimulation: PriceSimulation{Repo: repo},
		RuntimeInfo: RuntimeInfo{Stats: stats, AppMode: appMode, MCPSDK: mcpSDK,
			Adapt: Adapters{Products: repo.Name(), Vectors: vec.Name(), Embedder: emb.Name()}},
	}
}

func deref[T any](p *T) T {
	if p == nil {
		var zero T
		return zero
	}
	return *p
}
