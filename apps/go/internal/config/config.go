// Package config converte variáveis de ambiente numa Config validada.
package config

import (
	"cmp"
	"errors"
	"fmt"
	"net"
	"slices"
	"strconv"
	"strings"
)

// Modos de execução.
const (
	ModeLocal = "local"
	ModeAWS   = "aws"
)

// Config é a configuração do processo, validada no boot.
type Config struct {
	AppMode             string
	ListenAddr          string
	SeedDir             string
	Token               string `json:"-"`
	ProductsTable       string
	VectorBucket        string
	VectorIndex         string
	EmbeddingModelID    string
	EmbeddingDimensions int
	AWSRegion           string
	AllowFaultInjection bool
	LogLevel            string
}

// Load lê a config a partir de getenv (os.Getenv em produção).
func Load(getenv func(string) string) (Config, error) {
	c := Config{
		AppMode:             strings.ToLower(cmp.Or(getenv("APP_MODE"), ModeLocal)),
		SeedDir:             cmp.Or(getenv("SEED_DIR"), "../../data/seed"),
		Token:               getenv("MCP_API_TOKEN"),
		ProductsTable:       getenv("PRODUCTS_TABLE"),
		VectorBucket:        getenv("VECTOR_BUCKET"),
		VectorIndex:         getenv("VECTOR_INDEX"),
		EmbeddingModelID:    cmp.Or(getenv("EMBEDDING_MODEL_ID"), "amazon.titan-embed-text-v2:0"),
		AWSRegion:           cmp.Or(getenv("AWS_REGION"), getenv("AWS_DEFAULT_REGION")),
		AllowFaultInjection: getenv("ALLOW_FAULT_INJECTION") == "1",
		LogLevel:            strings.ToLower(cmp.Or(getenv("LOG_LEVEL"), "info")),
	}
	c.ListenAddr = listenAddr(getenv)

	var errs []error
	if c.Token == "" {
		errs = append(errs, errors.New("MCP_API_TOKEN is required"))
	}
	dims, err := strconv.Atoi(cmp.Or(getenv("EMBEDDING_DIMENSIONS"), "256"))
	if err != nil || dims <= 0 {
		errs = append(errs, fmt.Errorf("EMBEDDING_DIMENSIONS must be a positive integer"))
	}
	c.EmbeddingDimensions = dims

	switch c.AppMode {
	case ModeLocal:
	case ModeAWS:
		for name, v := range map[string]string{
			"PRODUCTS_TABLE": c.ProductsTable, "VECTOR_BUCKET": c.VectorBucket,
			"VECTOR_INDEX": c.VectorIndex, "AWS_REGION": c.AWSRegion,
		} {
			if v == "" {
				errs = append(errs, fmt.Errorf("%s is required when APP_MODE=aws", name))
			}
		}
	default:
		errs = append(errs, fmt.Errorf("APP_MODE must be %q or %q, got %q", ModeLocal, ModeAWS, c.AppMode))
	}
	if len(errs) > 0 {
		return Config{}, fmt.Errorf("invalid config: %w", errors.Join(sortErrs(errs)...))
	}
	return c, nil
}

// listenAddr: AWS_LAMBDA_HTTP_ENDPOINT, senão 0.0.0.0:$PORT, senão 127.0.0.1:8080.
func listenAddr(getenv func(string) string) string {
	if ep := getenv("AWS_LAMBDA_HTTP_ENDPOINT"); ep != "" {
		// aceita "host:port" e, por robustez, "http://host:port"
		ep = strings.TrimPrefix(strings.TrimPrefix(ep, "http://"), "https://")
		return strings.TrimSuffix(ep, "/")
	}
	if port := getenv("PORT"); port != "" {
		return net.JoinHostPort("0.0.0.0", port)
	}
	return "127.0.0.1:8080"
}

// sortErrs deixa a mensagem determinística (o map de vars não tem ordem).
func sortErrs(errs []error) []error {
	slices.SortFunc(errs, func(a, b error) int { return strings.Compare(a.Error(), b.Error()) })
	return errs
}
