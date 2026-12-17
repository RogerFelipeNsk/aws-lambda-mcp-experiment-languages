// Package bedrock implementa Embedder com Amazon Titan Text Embeddings v2.
package bedrock

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/bedrockruntime"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// API é o subconjunto do cliente bedrock-runtime usado.
type API interface {
	InvokeModel(ctx context.Context, in *bedrockruntime.InvokeModelInput, optFns ...func(*bedrockruntime.Options)) (*bedrockruntime.InvokeModelOutput, error)
}

// Embedder chama InvokeModel com {"inputText", "dimensions", "normalize": true}.
type Embedder struct {
	api   API
	model string
	dims  int
}

var _ ports.Embedder = (*Embedder)(nil)

// New cria o embedder. O cliente é criado uma vez no container.
func New(api API, model string, dims int) *Embedder {
	return &Embedder{api: api, model: model, dims: dims}
}

func (e *Embedder) Name() string { return "bedrock" }

type titanRequest struct {
	InputText  string `json:"inputText"`
	Dimensions int    `json:"dimensions"`
	Normalize  bool   `json:"normalize"`
}

type titanResponse struct {
	Embedding []float32 `json:"embedding"`
}

func (e *Embedder) Embed(ctx context.Context, text string) ([]float32, error) {
	body, err := json.Marshal(titanRequest{InputText: text, Dimensions: e.dims, Normalize: true})
	if err != nil {
		return nil, err
	}
	out, err := e.api.InvokeModel(ctx, &bedrockruntime.InvokeModelInput{
		ModelId:     aws.String(e.model),
		Body:        body,
		ContentType: aws.String("application/json"),
		Accept:      aws.String("application/json"),
	})
	if err != nil {
		return nil, fmt.Errorf("bedrock InvokeModel: %w", err)
	}
	var resp titanResponse
	if err := json.Unmarshal(out.Body, &resp); err != nil {
		return nil, fmt.Errorf("decode titan response: %w", err)
	}
	if len(resp.Embedding) != e.dims {
		return nil, fmt.Errorf("titan returned %d dims, want %d", len(resp.Embedding), e.dims)
	}
	return resp.Embedding, nil
}
