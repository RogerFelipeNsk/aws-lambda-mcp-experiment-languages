package domain

import (
	"encoding/json"
	"errors"
	"math"
	"os"
	"path/filepath"
	"slices"
	"testing"
)

const seedDir = "../../../../data/seed"

func loadSeed[T any](t *testing.T, name string) []T {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(seedDir, name))
	if err != nil {
		t.Fatalf("read seed: %v", err)
	}
	var out []T
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatalf("decode seed: %v", err)
	}
	return out
}

func TestTokenize(t *testing.T) {
	cases := []struct {
		in   string
		want []string
	}{
		{"How do I return Wireless-Earbuds, 2x?", []string{"return", "wireless", "earbuds", "2x"}},
		{"", nil},
		{"the a of and I my", nil},
		{"model 42 x 7 abc123", []string{"model", "42", "abc123"}},
		{"tent,lamp;;stove!!tent", []string{"tent", "lamp", "stove", "tent"}},
	}
	for _, c := range cases {
		if got := Tokenize(c.in); !slices.Equal(got, c.want) {
			t.Errorf("Tokenize(%q) = %v, want %v", c.in, got, c.want)
		}
	}
}

func TestFNV1a32(t *testing.T) {
	for tok, want := range map[string]uint32{"wireless": 0x7735b4f1, "tent": 0xaa134e60, "a1": 0x1c24b8a7} {
		if got := FNV1a32(tok); got != want {
			t.Errorf("FNV1a32(%q) = %#x, want %#x", tok, got, want)
		}
	}
}

func TestHashEmbed(t *testing.T) {
	v := HashEmbed("wireless")
	if v[241] != 1 {
		t.Errorf("wireless idx 241 = %v, want +1", v[241])
	}
	v = HashEmbed("tent")
	if v[96] != -1 {
		t.Errorf("tent idx 96 = %v, want -1", v[96])
	}
	if Cosine(HashEmbed(""), HashEmbed("tent")) != 0 {
		t.Error("zero norm must give 0")
	}
}

func TestSimulateGolden(t *testing.T) {
	cases := []struct {
		price               uint64
		iter, seed          int64
		total, mean, lo, hi uint64
		checksum            string
	}{
		{10000, 1, 0, 257958, 257958, 257958, 257958, "e220a8397b1dcdaf"},
		{10000, 10, 42, 4521836, 452183, 25698, 951936, "6fc003a061eb5326"},
		{22290, 100000, 42, 95750959896, 957509, 15603, 2228700, "7aa70686f7b287ae"},
	}
	for _, c := range cases {
		r, err := SimulatePrice(c.price, c.iter, c.seed)
		if err != nil {
			t.Fatal(err)
		}
		if r.TotalRevenueCents != c.total || r.MeanRevenueCents != c.mean || r.MinRevenueCents != c.lo ||
			r.MaxRevenueCents != c.hi || r.Checksum != c.checksum {
			t.Errorf("SimulatePrice(%d,%d,%d) = %+v", c.price, c.iter, c.seed, r)
		}
	}
}

func TestSimulateRejects(t *testing.T) {
	for _, it := range []int64{0, -1, MaxIterations + 1} {
		_, err := SimulatePrice(100, it, 1)
		if _, ok := errors.AsType[*InvalidArgumentError](err); !ok {
			t.Errorf("iterations=%d: want InvalidArgumentError, got %v", it, err)
		}
	}
	for _, s := range []int64{-1, MaxSeed + 1} {
		if _, err := SimulatePrice(100, 1, s); err == nil {
			t.Errorf("seed=%d: want error", s)
		}
	}
	if _, err := SimulatePrice(100, 1, MaxSeed); err != nil {
		t.Errorf("seed=MaxSeed: %v", err)
	}
}

func ptr(v int64) *int64 { return &v }

func ids(items []ProductSummary) []string {
	out := make([]string, len(items))
	for i, it := range items {
		out[i] = it.ID
	}
	return out
}

func TestFilterProducts(t *testing.T) {
	ps := []Product{
		{ID: "p-3", Name: "Red Tent", Category: "outdoor", PriceCents: 500, Stock: 0, Tags: []string{"camp"}},
		{ID: "p-1", Name: "Blue Tent", Category: "outdoor", PriceCents: 500, Stock: 3},
		{ID: "p-2", Name: "Lamp", Category: "home", PriceCents: 100, Stock: 1, Description: "warm light"},
		{ID: "p-4", Name: "Stove", Category: "outdoor", PriceCents: 900, Stock: 2},
	}
	cases := []struct {
		name  string
		f     ProductFilter
		want  []string
		total int
	}{
		{"all, ordered by price then id", ProductFilter{}, []string{"p-2", "p-1", "p-3", "p-4"}, 4},
		{"category", ProductFilter{Category: "outdoor"}, []string{"p-1", "p-3", "p-4"}, 3},
		{"min", ProductFilter{MinPriceCents: ptr(500)}, []string{"p-1", "p-3", "p-4"}, 3},
		{"max inclusive", ProductFilter{MaxPriceCents: ptr(500)}, []string{"p-2", "p-1", "p-3"}, 3},
		{"in stock", ProductFilter{InStockOnly: true}, []string{"p-2", "p-1", "p-4"}, 3},
		{"query tags+category", ProductFilter{Query: "camp outdoor"}, []string{"p-3"}, 1},
		{"query description", ProductFilter{Query: "LIGHT"}, []string{"p-2"}, 1},
		{"query substring", ProductFilter{Query: "ten"}, []string{"p-1", "p-3"}, 2},
		{"stopwords only = no text filter", ProductFilter{Query: "the a"}, []string{"p-2", "p-1", "p-3", "p-4"}, 4},
		{"combined", ProductFilter{Query: "tent", Category: "outdoor", InStockOnly: true, MaxPriceCents: ptr(600)}, []string{"p-1"}, 1},
		{"limit counts total before", ProductFilter{Limit: 2}, []string{"p-2", "p-1"}, 4},
		{"no match", ProductFilter{Query: "zzzz"}, []string{}, 0},
	}
	for _, c := range cases {
		got := FilterProducts(ps, c.f)
		if !slices.Equal(ids(got.Items), c.want) || got.TotalMatched != c.total {
			t.Errorf("%s: got %v/%d, want %v/%d", c.name, ids(got.Items), got.TotalMatched, c.want, c.total)
		}
	}
}

func TestFilterValidate(t *testing.T) {
	for _, l := range []int{0, 51, -3} {
		f := ProductFilter{Limit: l}
		if f.Validate() == nil {
			t.Errorf("limit %d should be invalid", l)
		}
	}
	f := ProductFilter{Limit: 10, MinPriceCents: ptr(-1)}
	if f.Validate() == nil {
		t.Error("negative min should be invalid")
	}
}

func TestSeedGoldenSearch(t *testing.T) {
	ps := loadSeed[Product](t, "products.json")
	got := FilterProducts(ps, ProductFilter{Category: "outdoor", MaxPriceCents: ptr(50000), Limit: 3})
	if want := []string{"p-0200", "p-0188", "p-0198"}; !slices.Equal(ids(got.Items), want) {
		t.Errorf("outdoor golden = %v, want %v", ids(got.Items), want)
	}
	if got := FilterProducts(ps, ProductFilter{Query: "zzzz"}); got.TotalMatched != 0 || len(got.Items) != 0 {
		t.Errorf("zzzz = %+v", got)
	}
}

func TestSeedGoldenKnowledge(t *testing.T) {
	docs := loadSeed[KnowledgeDoc](t, "knowledge.json")
	rank := func(q string) []KnowledgeHit {
		qv := HashEmbed(q)
		hits := make([]KnowledgeHit, 0, len(docs))
		for _, d := range docs {
			hits = append(hits, KnowledgeHit{ID: d.ID, Score: Cosine(qv, HashEmbed(d.EmbeddingText()))})
		}
		return RankHits(hits, 3)
	}
	hitIDs := func(h []KnowledgeHit) []string {
		out := []string{}
		for _, x := range h {
			out = append(out, x.ID)
		}
		return out
	}
	r := rank("compost kitchen scraps")
	if want := []string{"k-028", "k-016", "k-010"}; !slices.Equal(hitIDs(r), want) {
		t.Errorf("compost = %v", hitIDs(r))
	}
	if math.Abs(r[0].Score-0.4351941398892446) > 1e-9 { // valor da referência (contrato arredonda para 0.4352)
		t.Errorf("compost score = %v", r[0].Score)
	}
	if want := []string{"k-001", "k-003", "k-006"}; !slices.Equal(hitIDs(rank("how long does shipping take")), want) {
		t.Errorf("shipping = %v", hitIDs(rank("how long does shipping take")))
	}
}

func TestKnowledgeQueryValidate(t *testing.T) {
	bad := []KnowledgeQuery{{Query: "", TopK: 5}, {Query: "x", TopK: 0}, {Query: "x", TopK: 11}, {Query: string(make([]byte, 501)), TopK: 1}}
	for _, q := range bad {
		if q.Validate() == nil {
			t.Errorf("%+v should be invalid", q.TopK)
		}
	}
	if (KnowledgeQuery{Query: "x", TopK: 10}).Validate() != nil {
		t.Error("valid query rejected")
	}
}

func TestSnippet(t *testing.T) {
	long := string(make([]byte, 300))
	if len(Snippet(long)) != 160 || Snippet("abc") != "abc" {
		t.Error("snippet")
	}
}

func BenchmarkSimulate200k(b *testing.B) {
	for b.Loop() {
		_, _ = SimulatePrice(22290, 200_000, 42)
	}
}
