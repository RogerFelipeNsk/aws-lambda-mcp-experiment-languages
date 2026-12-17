package s3vectors

import (
	"context"
	"math"
	"testing"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/s3vectors"
	"github.com/aws/aws-sdk-go-v2/service/s3vectors/document"
	"github.com/aws/aws-sdk-go-v2/service/s3vectors/types"
)

type fake struct{ in *s3vectors.QueryVectorsInput }

func (f *fake) QueryVectors(_ context.Context, in *s3vectors.QueryVectorsInput, _ ...func(*s3vectors.Options)) (*s3vectors.QueryVectorsOutput, error) {
	f.in = in
	return &s3vectors.QueryVectorsOutput{Vectors: []types.QueryOutputVector{
		{Key: aws.String("k-001"), Distance: aws.Float32(0.25), Metadata: document.NewLazyDocument(map[string]any{
			"title": "Shipping", "category": "shipping", "snippet": "Standard shipping..."})},
		{Key: aws.String("k-002"), Distance: aws.Float32(0.5)},
	}}, nil
}

func TestQueryMapsScoreAndMetadata(t *testing.T) {
	f := &fake{}
	hits, err := New(f, "bucket", "idx").Query(t.Context(), []float32{0.1, 0.2}, 3)
	if err != nil {
		t.Fatal(err)
	}
	if aws.ToInt32(f.in.TopK) != 3 || aws.ToString(f.in.VectorBucketName) != "bucket" || aws.ToString(f.in.IndexName) != "idx" ||
		!f.in.ReturnDistance || !f.in.ReturnMetadata {
		t.Fatalf("input %+v", f.in)
	}
	if v := f.in.QueryVector.(*types.VectorDataMemberFloat32).Value; len(v) != 2 {
		t.Fatalf("vector %v", v)
	}
	if len(hits) != 2 || hits[0].ID != "k-001" || math.Abs(hits[0].Score-0.75) > 1e-9 || hits[0].Title != "Shipping" ||
		hits[0].Category != "shipping" || hits[0].Snippet != "Standard shipping..." || math.Abs(hits[1].Score-0.5) > 1e-9 {
		t.Fatalf("%+v", hits)
	}
}
