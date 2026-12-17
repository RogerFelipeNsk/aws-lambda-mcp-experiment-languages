package domain

import (
	"cmp"
	"slices"
	"strings"
)

// Product é a entidade do catálogo (todos os campos do seed).
type Product struct {
	ID          string   `json:"id"`
	Name        string   `json:"name"`
	Category    string   `json:"category"`
	Description string   `json:"description"`
	Tags        []string `json:"tags"`
	PriceCents  int64    `json:"price_cents"`
	Currency    string   `json:"currency"`
	Stock       int64    `json:"stock"`
	Rating      float64  `json:"rating"`
}

// ProductSummary é o item devolvido por search_products.
type ProductSummary struct {
	ID         string  `json:"id"`
	Name       string  `json:"name"`
	Category   string  `json:"category"`
	PriceCents int64   `json:"price_cents"`
	Currency   string  `json:"currency"`
	Stock      int64   `json:"stock"`
	Rating     float64 `json:"rating"`
}

// Summary projeta o produto para o formato de busca.
func (p Product) Summary() ProductSummary {
	return ProductSummary{ID: p.ID, Name: p.Name, Category: p.Category, PriceCents: p.PriceCents,
		Currency: p.Currency, Stock: p.Stock, Rating: p.Rating}
}

func (p Product) haystack() string {
	return strings.ToLower(p.Name + " " + p.Description + " " + strings.Join(p.Tags, " ") + " " + p.Category)
}

// Limites de search_products.
const (
	DefaultSearchLimit = 10
	MaxSearchLimit     = 50
)

// ProductFilter são os critérios de search_products. Ponteiros = campo ausente.
type ProductFilter struct {
	Query         string
	Category      string
	MinPriceCents *int64
	MaxPriceCents *int64
	InStockOnly   bool
	Limit         int
}

// Validate confere faixas e aplica o default de Limit (0 = ausente).
func (f *ProductFilter) Validate() error {
	if f.MinPriceCents != nil && *f.MinPriceCents < 0 {
		return invalid("min_price_cents", "must be >= 0")
	}
	if f.MaxPriceCents != nil && *f.MaxPriceCents < 0 {
		return invalid("max_price_cents", "must be >= 0")
	}
	if f.Limit < 1 || f.Limit > MaxSearchLimit {
		return invalid("limit", "must be between 1 and %d", MaxSearchLimit)
	}
	return nil
}

// SearchResult é a saída de search_products.
type SearchResult struct {
	Items        []ProductSummary `json:"items"`
	TotalMatched int              `json:"total_matched"`
}

// FilterProducts aplica todos os filtros, ordena por preço e id e corta no limite.
// Não altera o slice de entrada.
func FilterProducts(products []Product, f ProductFilter) SearchResult {
	tokens := Tokenize(f.Query)
	matched := make([]Product, 0, 16)
	for _, p := range products {
		if f.matches(p, tokens) {
			matched = append(matched, p)
		}
	}
	slices.SortFunc(matched, func(a, b Product) int {
		return cmp.Or(cmp.Compare(a.PriceCents, b.PriceCents), strings.Compare(a.ID, b.ID))
	})
	limit := f.Limit
	if limit <= 0 {
		limit = DefaultSearchLimit
	}
	items := make([]ProductSummary, 0, min(limit, len(matched)))
	for _, p := range matched[:min(limit, len(matched))] {
		items = append(items, p.Summary())
	}
	return SearchResult{Items: items, TotalMatched: len(matched)}
}

func (f ProductFilter) matches(p Product, tokens []string) bool {
	if f.Category != "" && p.Category != f.Category {
		return false
	}
	if f.MinPriceCents != nil && p.PriceCents < *f.MinPriceCents {
		return false
	}
	if f.MaxPriceCents != nil && p.PriceCents > *f.MaxPriceCents {
		return false
	}
	if f.InStockOnly && p.Stock <= 0 {
		return false
	}
	if len(tokens) > 0 {
		hay := p.haystack()
		for _, t := range tokens {
			if !strings.Contains(hay, t) {
				return false
			}
		}
	}
	return true
}
