// Package s3vectors implementa VectorStore sobre Amazon S3 Vectors (QueryVectors).
package s3vectors

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/s3vectors"
	"github.com/aws/aws-sdk-go-v2/service/s3vectors/types"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// API é o subconjunto do cliente S3 Vectors usado.
type API interface {
	QueryVectors(ctx context.Context, in *s3vectors.QueryVectorsInput, optFns ...func(*s3vectors.Options)) (*s3vectors.QueryVectorsOutput, error)
}

// Store consulta um índice de vetores (métrica cosine).
type Store struct {
	api    API
	bucket string
	index  string
}

var _ ports.VectorStore = (*Store)(nil)

// New cria o store. O cliente é criado uma vez no container.
func New(api API, bucket, index string) *Store { return &Store{api: api, bucket: bucket, index: index} }

func (s *Store) Name() string { return "s3vectors" }

// metadata lê os metadados via MarshalSmithyDocument + encoding/json. O
// UnmarshalSmithyDocument do documento "lazy" (o que os testes conseguem criar)
// falha para qualquer destino; o caminho por bytes funciona nos dois tipos.
func metadata(doc interface{ MarshalSmithyDocument() ([]byte, error) }) (vectorMetadata, error) {
	var md vectorMetadata
	raw, err := doc.MarshalSmithyDocument()
	if err != nil {
		return md, err
	}
	return md, json.Unmarshal(raw, &md)
}

type vectorMetadata struct {
	Title    string `json:"title"`
	Category string `json:"category"`
	Snippet  string `json:"snippet"`
}

// Query devolve os topK vizinhos com score = 1 - distance (cosine).
func (s *Store) Query(ctx context.Context, vector []float32, topK int) ([]domain.KnowledgeHit, error) {
	out, err := s.api.QueryVectors(ctx, &s3vectors.QueryVectorsInput{
		VectorBucketName: aws.String(s.bucket),
		IndexName:        aws.String(s.index),
		TopK:             aws.Int32(int32(topK)),
		QueryVector:      &types.VectorDataMemberFloat32{Value: vector},
		ReturnDistance:   true,
		ReturnMetadata:   true,
	})
	if err != nil {
		return nil, fmt.Errorf("s3vectors QueryVectors: %w", err)
	}
	hits := make([]domain.KnowledgeHit, 0, len(out.Vectors))
	for _, v := range out.Vectors {
		var md vectorMetadata
		if v.Metadata != nil {
			if md, err = metadata(v.Metadata); err != nil {
				return nil, fmt.Errorf("decode metadata of %s: %w", aws.ToString(v.Key), err)
			}
		}
		hits = append(hits, domain.KnowledgeHit{
			ID:       aws.ToString(v.Key),
			Title:    md.Title,
			Category: md.Category,
			Score:    1 - float64(aws.ToFloat32(v.Distance)),
			Snippet:  domain.Snippet(md.Snippet),
		})
	}
	return hits, nil
}
