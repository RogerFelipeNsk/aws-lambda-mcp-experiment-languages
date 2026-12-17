// Package ports declara as interfaces de saída que a aplicação consome.
// Depende só do domínio e da stdlib.
package ports

import (
	"context"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
)

// ProductRepository busca produtos. O filtro de texto, preço e estoque roda no
// domínio; o repositório só reduz candidatos por categoria quando puder.
type ProductRepository interface {
	// Get devolve o produto ou um erro que satisfaz errors.Is(err, domain.ErrNotFound).
	Get(ctx context.Context, id string) (domain.Product, error)
	// Candidates devolve todos os produtos da categoria (ou todos, se vazia).
	Candidates(ctx context.Context, category string) ([]domain.Product, error)
	// Name identifica o adapter em runtime_info (memory, dynamodb).
	Name() string
}

// Embedder transforma texto em vetor.
type Embedder interface {
	Embed(ctx context.Context, text string) ([]float32, error)
	Name() string // hashing, bedrock
}

// VectorStore busca os documentos mais próximos de um vetor.
type VectorStore interface {
	// Query devolve até topK hits com score (cosseno) já calculado, em qualquer ordem.
	Query(ctx context.Context, vector []float32, topK int) ([]domain.KnowledgeHit, error)
	Name() string // memory, s3vectors
}

// Clock abstrai o tempo para testes.
type Clock interface {
	NowUnixMilli() int64
}

// RuntimeStats expõe a introspecção do processo para runtime_info.
type RuntimeStats interface {
	Snapshot() RuntimeSnapshot
}

// RuntimeSnapshot é o estado do processo num instante.
type RuntimeSnapshot struct {
	BootID       string
	PID          int
	UptimeMS     int64
	InitMS       float64
	InFlight     int64
	PeakInFlight int64
	RSSBytes     int64
	LangVersion  string
	GoMaxProcs   int
}
