package domain

import (
	"cmp"
	"slices"
	"strings"
)

// KnowledgeDoc é um documento da base de conhecimento.
type KnowledgeDoc struct {
	ID       string `json:"id"`
	Category string `json:"category"`
	Title    string `json:"title"`
	Text     string `json:"text"`
}

// EmbeddingText é o texto que o embedder usa para o documento.
func (d KnowledgeDoc) EmbeddingText() string { return d.Title + " " + d.Text }

// KnowledgeHit é um item de search_knowledge.
type KnowledgeHit struct {
	ID       string  `json:"id"`
	Title    string  `json:"title"`
	Category string  `json:"category"`
	Score    float64 `json:"score"`
	Snippet  string  `json:"snippet"`
}

// KnowledgeResult é a saída de search_knowledge.
type KnowledgeResult struct {
	Items    []KnowledgeHit `json:"items"`
	Embedder string         `json:"embedder"`
}

// Limites de search_knowledge.
const (
	DefaultTopK       = 5
	MaxTopK           = 10
	MaxKnowledgeQuery = 500
)

// SnippetLen é o tamanho máximo do snippet.
const SnippetLen = 160

// Snippet devolve os primeiros 160 caracteres do texto.
func Snippet(text string) string {
	if len(text) <= SnippetLen {
		return text
	}
	return text[:SnippetLen]
}

// KnowledgeQuery são os argumentos de search_knowledge.
type KnowledgeQuery struct {
	Query string
	TopK  int
}

// Validate confere query (1–500) e top_k (1–10).
func (q KnowledgeQuery) Validate() error {
	if q.Query == "" {
		return invalid("query", "is required")
	}
	if len(q.Query) > MaxKnowledgeQuery {
		return invalid("query", "must have at most %d characters", MaxKnowledgeQuery)
	}
	if q.TopK < 1 || q.TopK > MaxTopK {
		return invalid("top_k", "must be between 1 and %d", MaxTopK)
	}
	return nil
}

// RankHits ordena por score desc, id asc, e corta em topK.
func RankHits(hits []KnowledgeHit, topK int) []KnowledgeHit {
	slices.SortFunc(hits, func(a, b KnowledgeHit) int {
		return cmp.Or(cmp.Compare(b.Score, a.Score), strings.Compare(a.ID, b.ID))
	})
	return hits[:min(topK, len(hits))]
}
