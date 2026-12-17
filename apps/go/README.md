# apps/go: MCP server em Go para AWS Lambda Web Functions

Implementação Go do experimento "MCP server em Lambda Web Functions, uma linguagem por app". Ela expõe o mesmo contrato de todas as linguagens ([`01-contrato-mcp.md`](../../docs/plans/01-contrato-mcp.md)): MCP Streamable HTTP **stateless** com 5 tools (`search_products`, `get_product`, `search_knowledge`, `price_simulation`, `runtime_info`), mais `/healthz`, `/meta`, `/busy` e `/fail`.

Na AWS o zip roda com runtime `nodejs24.x`. O `index.js` é o launcher do orquestrador ([`shared/launcher/index.js`](../../shared/launcher/index.js)): ele faz `spawn` de `bin/server`, um binário Go linux/arm64 estático que escuta direto em `AWS_LAMBDA_HTTP_ENDPOINT`. O Node não faz proxy.

## Arquitetura

Hexagonal (ports & adapters), com um composition root montado à mão.

```mermaid
flowchart LR
  subgraph inbound[Adapters de entrada]
    HTTP[httpapi: router, middleware instrument/recover/auth, healthz/meta/busy/fail]
    MCP[mcpserver: go-sdk Streamable HTTP stateless, 5 tools]
  end
  subgraph core[Núcleo]
    APP[application: 5 use cases]
    DOM[domain: Product, tokenizer, filtro, FNV-1a + hashing embedder, cosseno, splitmix64]
    PORTS[[ports: ProductRepository, VectorStore, Embedder, RuntimeStats]]
  end
  subgraph outbound[Adapters de saída]
    MEM[(memory: seed JSON)]
    HASH[hashembed]
    DDB[(dynamo: GetItem / Query GSI / Scan)]
    S3V[(s3vectors: QueryVectors)]
    BR[bedrock: Titan v2]
  end
  HTTP --> MCP --> APP
  HTTP --> APP
  APP --> DOM
  APP --> PORTS
  PORTS -.local.-> MEM & HASH
  PORTS -.aws.-> DDB & S3V & BR
  C{{container.Build}} -. monta .-> inbound & APP & outbound
```

```
apps/go/
  cmd/server/main.go                      config → container → listen → SIGTERM (drena 800 ms)
  internal/domain/                        só stdlib: regras do contrato + golden tests
  internal/ports/                         interfaces de saída
  internal/application/                   use cases (stdlib + domain + ports)
  internal/adapters/inbound/httpapi/      router + middleware + testes de integração
  internal/adapters/inbound/mcpserver/    registro das tools no go-sdk
  internal/adapters/outbound/memory/      repositório e vector store em memória
  internal/adapters/outbound/hashembed/   embedder de hashing (embrulha o domínio)
  internal/adapters/outbound/dynamo/      ProductRepository DynamoDB
  internal/adapters/outbound/s3vectors/   VectorStore S3 Vectors
  internal/adapters/outbound/bedrock/     Embedder Titan v2
  internal/config/                        env → Config validada (erros juntos, claros)
  internal/container/                     composition root (DI), mede init_ms
  internal/runtimeinfo/                   boot_id, in_flight/peak atômicos, RSS
  internal/logging/                       slog JSON (time → ts)
  internal/archtest/                      falha se domain/ports/application importarem o que não podem
  scripts/{pack,bench-build,smoke-aws}.sh
  infra/                                  OpenTofu do app
```

As regras de camada não são impostas pelo compilador Go, então `internal/archtest` as impõe: `domain` só importa a stdlib (e nada de I/O: `net`, `os`, `encoding/json`, `log/slog`), `ports` importa stdlib e `domain`, e `application` importa stdlib, `domain` e `ports`.

## Decisões

| tema | escolha | por quê |
| --- | --- | --- |
| HTTP | `net/http` da stdlib, padrões `METHOD /path` | zero dependência; cada conexão ganha uma goroutine |
| MCP | `github.com/modelcontextprotocol/go-sdk` v1.9.1 | SDK oficial. `NewStreamableHTTPHandler` com `Stateless: true` e `JSONResponse: true`; `mcp.AddTool` tipado gera `inputSchema` e `outputSchema` |
| proteção localhost do SDK | `DisableLocalhostProtection: true` | na Lambda o processo escuta em 127.0.0.1 e o `Host` é o domínio público, então a proteção anti DNS-rebinding devolveria 403 em toda request. O Bearer protege o endpoint |
| DI | struct montada à mão em `internal/container` | são 5 dependências; wire ou fx não se pagam. Um lugar só cria os clientes AWS, uma vez |
| AWS | aws-sdk-go-v2 (dynamodb, s3vectors, bedrockruntime, config) | `LoadDefaultConfig` não faz rede no boot; transporte com `MaxIdleConnsPerHost=128` (o environment empilha até 128) |
| DynamoDB → entidade | `attributevalue` com `TagKey = "json"` | o domínio não ganha tags `dynamodbav` |
| log | `log/slog` `JSONHandler`, chave `time` renomeada para `ts` | stdlib; os campos do contrato saem em toda linha |
| panic | recover no middleware HTTP **e** dentro de cada tool | `net/http` derruba a conexão em vez de devolver 500, e o SDK pode despachar o handler fora da goroutine da request. Panic solto derruba o processo e todas as requests em voo |
| in_flight | `atomic.Int64` + CAS para o pico | os únicos estados mutáveis globais |
| RSS | `/proc/self/statm` no Linux; `getrusage` (máximo, não o atual) no macOS | o macOS não expõe o RSS atual sem cgo |
| GOMAXPROCS | sem ajuste | desde o Go 1.25 ele respeita a cota do cgroup; aparece em `runtime_info.gomaxprocs` |
| cross-compile | `CGO_ENABLED=0 GOOS=linux GOARCH=arm64 -trimpath -buildvcs=false -ldflags "-s -w"` | ELF aarch64 estático e stripped, sem toolchain extra |

## Rodar local

```bash
make run-local          # APP_MODE=local, porta 8081, token local-dev-token (foreground)
curl -s localhost:8081/healthz
curl -s localhost:8081/mcp -H 'Authorization: Bearer local-dev-token' \
  -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"price_simulation","arguments":{"product_id":"p-0001"}}}'
```

`MCP_API_TOKEN` e `ALLOW_FAULT_INJECTION` (default `0`) são respeitados quando vêm do ambiente.

## Testes

```bash
make test               # go test -race ./... (unitários, adapters com fakes, integração HTTP/MCP, archtest)
make lint               # gofmt -l + go vet
make conformance-local  # harness do orquestrador (tests/conformance): 22/22
```

Cobertura: os golden do contrato (tokenizer, FNV-1a, embedder, as 3 simulações, buscas no seed), filtros isolados e combinados, use cases com fakes, config e container nos dois modos, mapeamento e paginação do DynamoDB, `score = 1 - distance` no S3 Vectors, corpo do request do Titan, 401/404/405 com headers `x-*`, panic recuperado com o mesmo `boot_id`, `/busy` 20×300 ms empilhando e `/healthz` < 50 ms com 8 simulações de 2M em curso.

## Empacotar e validar

```bash
make pack       # build-linux + scripts/pack.sh → dist/go.zip (audita modo 0755, conteúdo, ELF aarch64 estático, launcher idêntico)
make size
make validate   # tofu init -backend=false + fmt -check + validate (não precisa do state do shared nem do zip)
make bench-build
```

## Deploy e destroy (só depois do gate de deploy)

Pré-requisitos: `make shared-up` e `make seed` na raiz.

```bash
make deploy     # pack + tofu apply + urls
make smoke-aws  # /healthz + tools/list (token lido do state, nunca impresso)
make logs
make destroy
```

O `infra/` lê o shared por `terraform_remote_state` (state local em `infra/shared`) e cria bucket de código próprio (versionado, SSE, public access block, `force_destroy`), role com `AWSLambdaBasicExecutionRole` e uma inline só de leitura (DynamoDB tabela e índices, `s3vectors:QueryVectors`/`GetVectors` no índice, `bedrock:InvokeModel` no ARN do Titan v2), além de `aws_lambdaweb_function`, `_revision` (`nodejs24.x`, `create_before_destroy`) e `_endpoint` (`HomeRegion`, `ApplicationManaged`, `LatestRevision`, `max_environments >= 2`).

## Armadilhas encontradas

1. **Proteção de localhost do go-sdk**: ela é ligada por padrão e responderia 403 atrás do endpoint da Lambda. Ver Decisões.
2. **Ordem de chaves no `structuredContent`**: com `Out` tipado, o go-sdk valida a saída passando por `map[string]any` e reserializa com as chaves em ordem alfabética. O JSON continua correto, mas um comparador sensível à ordem falha (Q-2, harness corrigido pelo orquestrador).
3. **`document.NewLazyDocument` do S3 Vectors**: o `UnmarshalSmithyDocument` dele falha para qualquer destino. O adapter lê os metadados por `MarshalSmithyDocument()` + `encoding/json`, que funciona com o documento lazy e com o da resposta real.
4. `net/http` recupera panic sozinho, mas derruba a conexão em vez de devolver 500, por isso o middleware de recover próprio. `http.ErrAbortHandler` é repassado.

## Links

- Contrato: [`docs/plans/01-contrato-mcp.md`](../../docs/plans/01-contrato-mcp.md)
- Plano geral: [`docs/plans/00-plano-geral.md`](../../docs/plans/00-plano-geral.md)
- Plano Go: [`docs/plans/go/plano.md`](../../docs/plans/go/plano.md)
- Métricas: [`METRICS.md`](METRICS.md)
