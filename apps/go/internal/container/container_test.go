package container

import (
	"io"
	"strings"
	"testing"
	"time"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/application"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/config"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/logging"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/runtimeinfo"
)

func TestBuildLocal(t *testing.T) {
	cfg, err := config.Load(func(k string) string {
		return map[string]string{"MCP_API_TOKEN": "t", "SEED_DIR": "../../../../data/seed"}[k]
	})
	if err != nil {
		t.Fatal(err)
	}
	stats := runtimeinfo.New(time.Now())
	c, err := Build(t.Context(), cfg, stats, logging.New(io.Discard, "info"))
	if err != nil {
		t.Fatal(err)
	}
	info := c.App.RuntimeInfo.Execute(t.Context())
	if info.AppMode != "local" || info.Adapters != (application.Adapters{Products: "memory", Vectors: "memory", Embedder: "hashing"}) {
		t.Fatalf("%+v", info)
	}
	if info.InitMS <= 0 {
		t.Fatalf("init_ms = %v", info.InitMS)
	}
	r, err := c.App.SearchProducts.Execute(t.Context(), application.SearchProductsInput{})
	if err != nil || r.TotalMatched != 500 || len(r.Items) != 10 {
		t.Fatalf("search all: %v %d %d", err, r.TotalMatched, len(r.Items))
	}
}

func TestBuildLocalBadSeedDir(t *testing.T) {
	cfg, _ := config.Load(func(k string) string {
		return map[string]string{"MCP_API_TOKEN": "t", "SEED_DIR": "/nonexistent"}[k]
	})
	_, err := Build(t.Context(), cfg, runtimeinfo.New(time.Now()), logging.New(io.Discard, "info"))
	if err == nil || !strings.Contains(err.Error(), "read seed") {
		t.Fatalf("err = %v", err)
	}
}

func TestBuildAWSWithoutNetwork(t *testing.T) {
	env := map[string]string{"MCP_API_TOKEN": "t", "APP_MODE": "aws", "AWS_REGION": "us-east-1",
		"PRODUCTS_TABLE": "tbl", "VECTOR_BUCKET": "vb", "VECTOR_INDEX": "vi"}
	cfg, err := config.Load(func(k string) string { return env[k] })
	if err != nil {
		t.Fatal(err)
	}
	c, err := Build(t.Context(), cfg, runtimeinfo.New(time.Now()), logging.New(io.Discard, "info"))
	if err != nil {
		t.Fatal(err)
	}
	info := c.App.RuntimeInfo.Execute(t.Context())
	want := application.Adapters{Products: "dynamodb", Vectors: "s3vectors", Embedder: "bedrock"}
	if info.AppMode != "aws" || info.Adapters != want {
		t.Fatalf("%+v", info)
	}
}

func TestBuildAWSMissingTable(t *testing.T) {
	_, err := config.Load(func(k string) string {
		return map[string]string{"MCP_API_TOKEN": "t", "APP_MODE": "aws", "AWS_REGION": "us-east-1"}[k]
	})
	if err == nil || !strings.Contains(err.Error(), "PRODUCTS_TABLE is required") {
		t.Fatalf("err = %v", err)
	}
}
