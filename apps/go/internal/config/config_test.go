package config

import (
	"strings"
	"testing"
)

func env(m map[string]string) func(string) string { return func(k string) string { return m[k] } }

func TestLocalDefaults(t *testing.T) {
	c, err := Load(env(map[string]string{"MCP_API_TOKEN": "x"}))
	if err != nil {
		t.Fatal(err)
	}
	if c.AppMode != "local" || c.ListenAddr != "127.0.0.1:8080" || c.EmbeddingDimensions != 256 || c.AllowFaultInjection {
		t.Fatalf("%+v", c)
	}
}

func TestListenAddr(t *testing.T) {
	c, _ := Load(env(map[string]string{"MCP_API_TOKEN": "x", "PORT": "8081"}))
	if c.ListenAddr != "0.0.0.0:8081" {
		t.Fatal(c.ListenAddr)
	}
	c, _ = Load(env(map[string]string{"MCP_API_TOKEN": "x", "PORT": "8081", "AWS_LAMBDA_HTTP_ENDPOINT": "127.0.0.1:9001"}))
	if c.ListenAddr != "127.0.0.1:9001" {
		t.Fatal(c.ListenAddr)
	}
}

func TestTokenRequired(t *testing.T) {
	if _, err := Load(env(nil)); err == nil || !strings.Contains(err.Error(), "MCP_API_TOKEN") {
		t.Fatalf("err = %v", err)
	}
}

func TestAWSRequiresTable(t *testing.T) {
	_, err := Load(env(map[string]string{"MCP_API_TOKEN": "x", "APP_MODE": "aws", "AWS_REGION": "us-east-1",
		"VECTOR_BUCKET": "b", "VECTOR_INDEX": "i"}))
	if err == nil || !strings.Contains(err.Error(), "PRODUCTS_TABLE is required when APP_MODE=aws") {
		t.Fatalf("err = %v", err)
	}
}

func TestBadMode(t *testing.T) {
	if _, err := Load(env(map[string]string{"MCP_API_TOKEN": "x", "APP_MODE": "prod"})); err == nil {
		t.Fatal("expected error")
	}
}
