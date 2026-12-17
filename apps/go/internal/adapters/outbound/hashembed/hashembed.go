// Package hashembed adapta o embedder de hashing do domínio à port Embedder.
package hashembed

import (
	"context"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// Embedder é determinístico e sem I/O.
type Embedder struct{}

var _ ports.Embedder = Embedder{}

func (Embedder) Name() string { return "hashing" }

func (Embedder) Embed(_ context.Context, text string) ([]float32, error) {
	return domain.HashEmbed(text), nil
}
