// Package container é o composition root: lê a config, cria adapters e
// clientes AWS uma única vez e injeta tudo nos use cases e adapters de entrada.
package container

import (
	"context"
	"fmt"
	"log/slog"
	"net/http"
	"time"

	awshttp "github.com/aws/aws-sdk-go-v2/aws/transport/http"
	awsconfig "github.com/aws/aws-sdk-go-v2/config"
	"github.com/aws/aws-sdk-go-v2/service/bedrockruntime"
	"github.com/aws/aws-sdk-go-v2/service/dynamodb"
	awss3vectors "github.com/aws/aws-sdk-go-v2/service/s3vectors"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/inbound/httpapi"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/inbound/mcpserver"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/outbound/bedrock"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/outbound/dynamo"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/outbound/hashembed"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/outbound/memory"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/outbound/s3vectors"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/application"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/config"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/runtimeinfo"
)

// MCPSDKModule é o módulo do SDK MCP, usado em runtime_info.mcp_sdk.
const MCPSDKModule = "github.com/modelcontextprotocol/go-sdk"

// Container guarda tudo o que foi montado no boot.
type Container struct {
	Config config.Config
	Stats  *runtimeinfo.Stats
	Logger *slog.Logger
	App    *application.App
	// Handler é o adapter de entrada HTTP completo (MCP + endpoints + middleware).
	Handler http.Handler
}

type outbound struct {
	products ports.ProductRepository
	vectors  ports.VectorStore
	embedder ports.Embedder
}

// Build monta o container e registra o tempo de montagem em stats (init_ms).
func Build(ctx context.Context, cfg config.Config, stats *runtimeinfo.Stats, logger *slog.Logger) (*Container, error) {
	start := time.Now()
	var (
		out outbound
		err error
	)
	switch cfg.AppMode {
	case config.ModeLocal:
		out, err = buildLocal(ctx, cfg)
	case config.ModeAWS:
		out, err = buildAWS(ctx, cfg)
	default:
		err = fmt.Errorf("unknown APP_MODE %q", cfg.AppMode)
	}
	if err != nil {
		return nil, fmt.Errorf("build container (%s): %w", cfg.AppMode, err)
	}
	app := application.New(out.products, out.embedder, out.vectors, stats, cfg.AppMode,
		runtimeinfo.ModuleVersion(MCPSDKModule))
	handler := httpapi.NewRouter(httpapi.Deps{
		App: app, Stats: stats, Logger: logger, Token: cfg.Token,
		AllowFaultInjection: cfg.AllowFaultInjection,
		MCP:                 mcpserver.Handler(mcpserver.New(app, logger)),
	})
	c := &Container{Config: cfg, Stats: stats, Logger: logger, App: app, Handler: handler}
	stats.SetInit(time.Since(start))
	return c, nil
}

func buildLocal(ctx context.Context, cfg config.Config) (outbound, error) {
	products, err := memory.LoadProducts(cfg.SeedDir)
	if err != nil {
		return outbound{}, err
	}
	docs, err := memory.LoadKnowledge(cfg.SeedDir)
	if err != nil {
		return outbound{}, err
	}
	emb := hashembed.Embedder{}
	vs, err := memory.NewVectorStore(ctx, docs, emb)
	if err != nil {
		return outbound{}, err
	}
	return outbound{products: memory.NewProductRepo(products), vectors: vs, embedder: emb}, nil
}

// buildAWS cria os três clientes AWS uma única vez. LoadDefaultConfig não faz
// chamada de rede: credenciais são resolvidas na primeira request.
func buildAWS(ctx context.Context, cfg config.Config) (outbound, error) {
	httpClient := awshttp.NewBuildableClient().WithTransportOptions(func(t *http.Transport) {
		// o environment empilha até 128 requests: evita abrir conexão nova a cada pico
		t.MaxIdleConns = 256
		t.MaxIdleConnsPerHost = 128
	})
	awsCfg, err := awsconfig.LoadDefaultConfig(ctx,
		awsconfig.WithRegion(cfg.AWSRegion),
		awsconfig.WithHTTPClient(httpClient),
	)
	if err != nil {
		return outbound{}, fmt.Errorf("load aws config: %w", err)
	}
	return outbound{
		products: dynamo.New(dynamodb.NewFromConfig(awsCfg), cfg.ProductsTable),
		vectors:  s3vectors.New(awss3vectors.NewFromConfig(awsCfg), cfg.VectorBucket, cfg.VectorIndex),
		embedder: bedrock.New(bedrockruntime.NewFromConfig(awsCfg), cfg.EmbeddingModelID, cfg.EmbeddingDimensions),
	}, nil
}
