package application

import (
	"context"
	"errors"
	"strings"
	"testing"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

type fakeRepo struct {
	products  []domain.Product
	gotCat    string
	getCalls  int
	failCands error
}

func (f *fakeRepo) Name() string { return "fake" }
func (f *fakeRepo) Get(_ context.Context, id string) (domain.Product, error) {
	f.getCalls++
	for _, p := range f.products {
		if p.ID == id {
			return p, nil
		}
	}
	return domain.Product{}, domain.ErrNotFound
}
func (f *fakeRepo) Candidates(_ context.Context, cat string) ([]domain.Product, error) {
	f.gotCat = cat
	return f.products, f.failCands
}

type fakeEmb struct{ calls []string }

func (f *fakeEmb) Name() string { return "fake-emb" }
func (f *fakeEmb) Embed(_ context.Context, s string) ([]float32, error) {
	f.calls = append(f.calls, s)
	return []float32{1, 0}, nil
}

type fakeVec struct{ gotK int }

func (f *fakeVec) Name() string { return "fake-vec" }
func (f *fakeVec) Query(_ context.Context, _ []float32, k int) ([]domain.KnowledgeHit, error) {
	f.gotK = k
	return []domain.KnowledgeHit{{ID: "b", Score: 0.5}, {ID: "a", Score: 0.5}, {ID: "c", Score: 0.9}}, nil
}

type fakeStats struct{}

func (fakeStats) Snapshot() ports.RuntimeSnapshot {
	return ports.RuntimeSnapshot{BootID: "boot", InFlight: 1}
}

func newApp() (*App, *fakeRepo, *fakeEmb, *fakeVec) {
	r := &fakeRepo{products: []domain.Product{
		{ID: "p-1", Category: "x", PriceCents: 10000, Name: "Thing"},
		{ID: "p-2", Category: "y", PriceCents: 50, Name: "Other"},
	}}
	e, v := &fakeEmb{}, &fakeVec{}
	return New(r, e, v, fakeStats{}, "local", "sdk v0"), r, e, v
}

func TestGetProductNotFound(t *testing.T) {
	app, _, _, _ := newApp()
	_, err := app.GetProduct.Execute(t.Context(), GetProductInput{ID: "nope"})
	if !errors.Is(err, domain.ErrNotFound) || !strings.Contains(err.Error(), "not found") {
		t.Fatalf("err = %v", err)
	}
	if _, err := app.GetProduct.Execute(t.Context(), GetProductInput{}); err == nil {
		t.Fatal("missing id must fail")
	}
}

func TestSearchProductsPassesCategory(t *testing.T) {
	app, repo, _, _ := newApp()
	cat := "x"
	r, err := app.SearchProducts.Execute(t.Context(), SearchProductsInput{Category: &cat})
	if err != nil || repo.gotCat != "x" || r.TotalMatched != 1 {
		t.Fatalf("%v %q %+v", err, repo.gotCat, r)
	}
	bad := 0
	if _, err := app.SearchProducts.Execute(t.Context(), SearchProductsInput{Limit: &bad}); err == nil {
		t.Fatal("limit 0 must fail")
	}
	repo.failCands = errors.New("boom")
	if _, err := app.SearchProducts.Execute(t.Context(), SearchProductsInput{}); err == nil {
		t.Fatal("repo error must propagate")
	}
}

func TestSearchKnowledgeRanks(t *testing.T) {
	app, _, emb, vec := newApp()
	k := 2
	r, err := app.SearchKnowledge.Execute(t.Context(), SearchKnowledgeInput{Query: "q", TopK: &k})
	if err != nil {
		t.Fatal(err)
	}
	if len(r.Items) != 2 || r.Items[0].ID != "c" || r.Items[1].ID != "a" || r.Embedder != "fake-emb" || vec.gotK != 2 || emb.calls[0] != "q" {
		t.Fatalf("%+v", r)
	}
	if _, err := app.SearchKnowledge.Execute(t.Context(), SearchKnowledgeInput{}); err == nil {
		t.Fatal("missing query must fail")
	}
}

func TestPriceSimulation(t *testing.T) {
	app, repo, _, _ := newApp()
	it, seed := int64(10), int64(42)
	r, err := app.PriceSimulation.Execute(t.Context(), PriceSimulationInput{ProductID: "p-1", Iterations: &it, Seed: &seed})
	if err != nil || r.Checksum != "6fc003a061eb5326" || r.ProductID != "p-1" || r.TotalRevenueCents != 4521836 {
		t.Fatalf("%v %+v", err, r)
	}
	zero := int64(0)
	repo.getCalls = 0
	if _, err := app.PriceSimulation.Execute(t.Context(), PriceSimulationInput{ProductID: "p-1", Iterations: &zero}); err == nil || repo.getCalls != 0 {
		t.Fatalf("iterations=0 must fail before I/O: %v calls=%d", err, repo.getCalls)
	}
	if _, err := app.PriceSimulation.Execute(t.Context(), PriceSimulationInput{ProductID: "zz"}); !errors.Is(err, domain.ErrNotFound) {
		t.Fatalf("err = %v", err)
	}
}

func TestRuntimeInfo(t *testing.T) {
	app, _, _, _ := newApp()
	info := app.RuntimeInfo.Execute(t.Context())
	if info.Lang != "go" || info.BootID != "boot" || info.Adapters.Products != "fake" || info.Adapters.Vectors != "fake-vec" {
		t.Fatalf("%+v", info)
	}
}
