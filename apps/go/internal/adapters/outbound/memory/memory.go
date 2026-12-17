// Package memory implementa ProductRepository e VectorStore em memória,
// carregados do seed JSON (APP_MODE=local).
package memory

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// LoadProducts lê products.json do diretório do seed.
func LoadProducts(dir string) ([]domain.Product, error) {
	return loadJSON[domain.Product](filepath.Join(dir, "products.json"))
}

// LoadKnowledge lê knowledge.json do diretório do seed.
func LoadKnowledge(dir string) ([]domain.KnowledgeDoc, error) {
	return loadJSON[domain.KnowledgeDoc](filepath.Join(dir, "knowledge.json"))
}

func loadJSON[T any](path string) ([]T, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("read seed: %w", err)
	}
	var out []T
	if err := json.Unmarshal(raw, &out); err != nil {
		return nil, fmt.Errorf("decode %s: %w", path, err)
	}
	return out, nil
}

// ProductRepo é um repositório somente leitura em memória. Seguro para uso concorrente.
type ProductRepo struct {
	all        []domain.Product
	byID       map[string]domain.Product
	byCategory map[string][]domain.Product
}

var _ ports.ProductRepository = (*ProductRepo)(nil)

// NewProductRepo indexa os produtos por id e categoria.
func NewProductRepo(products []domain.Product) *ProductRepo {
	r := &ProductRepo{all: products, byID: make(map[string]domain.Product, len(products)), byCategory: map[string][]domain.Product{}}
	for _, p := range products {
		r.byID[p.ID] = p
		r.byCategory[p.Category] = append(r.byCategory[p.Category], p)
	}
	return r
}

func (r *ProductRepo) Name() string { return "memory" }

func (r *ProductRepo) Get(_ context.Context, id string) (domain.Product, error) {
	p, ok := r.byID[id]
	if !ok {
		return domain.Product{}, domain.ErrNotFound
	}
	return p, nil
}

// Candidates devolve o slice interno (o domínio não o altera).
func (r *ProductRepo) Candidates(_ context.Context, category string) ([]domain.Product, error) {
	if category == "" {
		return r.all, nil
	}
	return r.byCategory[category], nil
}

type indexedDoc struct {
	doc domain.KnowledgeDoc
	vec []float32
}

// VectorStore faz busca bruta por cosseno.
type VectorStore struct{ docs []indexedDoc }

var _ ports.VectorStore = (*VectorStore)(nil)

// NewVectorStore calcula o embedding de cada documento com o embedder dado.
func NewVectorStore(ctx context.Context, docs []domain.KnowledgeDoc, emb ports.Embedder) (*VectorStore, error) {
	s := &VectorStore{docs: make([]indexedDoc, 0, len(docs))}
	for _, d := range docs {
		v, err := emb.Embed(ctx, d.EmbeddingText())
		if err != nil {
			return nil, fmt.Errorf("embed %s: %w", d.ID, err)
		}
		s.docs = append(s.docs, indexedDoc{doc: d, vec: v})
	}
	return s, nil
}

func (s *VectorStore) Name() string { return "memory" }

// Query devolve todos os documentos com score; quem ordena e corta é o domínio.
func (s *VectorStore) Query(_ context.Context, vector []float32, _ int) ([]domain.KnowledgeHit, error) {
	hits := make([]domain.KnowledgeHit, 0, len(s.docs))
	for _, d := range s.docs {
		hits = append(hits, domain.KnowledgeHit{
			ID: d.doc.ID, Title: d.doc.Title, Category: d.doc.Category,
			Score: domain.Cosine(vector, d.vec), Snippet: domain.Snippet(d.doc.Text),
		})
	}
	return hits, nil
}
