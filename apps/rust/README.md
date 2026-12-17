# apps/rust: MCP server em Rust para Lambda Web Functions

Servidor **MCP** (transporte Streamable HTTP, **stateless**, resposta `application/json`) com 5 tools sobre um catálogo de produtos e uma base de conhecimento. Ele roda numa **Lambda Web Function** (`nodejs24.x`) como binário nativo Linux arm64, iniciado pelo launcher Node compartilhado (`shared/launcher/index.js`). O binário escuta direto em `AWS_LAMBDA_HTTP_ENDPOINT` e o Node não faz proxy.

| tool | o que faz | adapter local | adapter AWS |
| --- | --- | --- | --- |
| `search_products` | filtro por texto, categoria, preço e estoque; ordena por preço e depois id | memória (seed) | DynamoDB (Scan paginado ou Query no GSI `category-index`) |
| `get_product` | produto completo por id | memória | DynamoDB `GetItem` |
| `search_knowledge` | busca vetorial top-k | hashing FNV-1a + cosseno bruto | Bedrock Titan v2 (256 dims) + S3 Vectors |
| `price_simulation` | CPU pura, splitmix64 em `u64` | `spawn_blocking` + semáforo por vCPU | igual |
| `runtime_info` | boot_id, in_flight, RSS, init_ms, adapters | | |

Fora do MCP: `GET /healthz`, `GET /meta`, `GET /busy?ms=`, `GET /fail?mode=http500|panic|crash`. O contrato completo está em [`docs/plans/01-contrato-mcp.md`](../../docs/plans/01-contrato-mcp.md).

## Arquitetura

Hexagonal (ports & adapters), com um container de DI no boot. As fronteiras são **crates** do workspace, então o compilador impede que o domínio importe infraestrutura, e o `make lint` confere isso de novo com `cargo tree` (`scripts/check-layers.sh`).

```mermaid
flowchart LR
  subgraph inbound[adapters-http]
    MCP["/mcp (rmcp StreamableHttpService, stateless)"]
    HTTP["/healthz /meta /busy /fail"]
    MW["instrument -> CatchPanicLayer -> auth"]
  end
  subgraph core[núcleo]
    APP["application: App (use cases) + ports"]
    DOM["domain: tokenizer, filtro, embedder hashing, cosseno, simulação (só std)"]
  end
  subgraph outbound[adapters de saída]
    MEM["adapters-memory: catálogo, vetores, HashingEmbedder"]
    AWS["adapters-aws: DynamoDB, S3 Vectors, Bedrock"]
    RT["bootstrap: TokioComputePool, ProcessStats"]
  end
  C{{"bootstrap::Container (DI)"}}
  MW --> MCP & HTTP
  MCP --> APP
  HTTP --> APP
  APP --> DOM
  APP -.ports.-> MEM & AWS & RT
  C -. monta .-> inbound & APP & outbound
```

```
apps/rust/
  Cargo.toml                 workspace + [profile.release] (panic = "unwind", lto thin)
  crates/domain/             entidades e regras puras. ZERO dependências (nem serde)
  crates/application/        ports (traits com BoxFuture) + App (5 use cases). Só depende de domain
  crates/adapters-memory/    seed JSON -> entidades; repositório, vector store, embedder hashing
  crates/adapters-aws/       DynamoDB, S3 Vectors, Bedrock atrás de traits finos (testáveis com fakes)
  crates/adapters-http/      router axum, middleware, DTOs, servidor MCP (rmcp), log JSON, contadores
  crates/bootstrap/          bin `server`: config, container, compute pool, stats, main, SIGTERM
  scripts/                   pack.sh, bench-build.sh, check-layers.sh, smoke-aws.sh
  infra/                     OpenTofu do app (lê infra/shared por remote state)
```

| crate | depende de | não pode depender de |
| --- | --- | --- |
| `domain` | `std` | qualquer crate externo |
| `application` | `domain` | `tokio`, `axum`, `rmcp`, `aws-*`, `hyper`, `tower` |
| `adapters-*` | `application`, `domain` | `bootstrap` |
| `bootstrap` | tudo | |

### Ports

| port | implementações |
| --- | --- |
| `ProductRepository` (`get`, `list(category)`) | `MemoryProductRepository`, `DynamoProductRepository<SdkDynamo>` |
| `Embedder` | `HashingEmbedder`, `BedrockEmbedder<SdkBedrock>` |
| `VectorStore` | `MemoryVectorStore`, `S3VectorStore<SdkS3Vectors>` |
| `ComputePool` | `TokioComputePool` (CPU fora do event loop) |
| `RuntimeStats` | `ProcessStats` (contadores atômicos + RSS + uptime) |

O único estado mutável global é `Counters` (`AtomicI64` de `in_flight` e `peak`, com `fetch_max`), incrementado por um guard RAII no middleware. O decremento acontece no `Drop`, inclusive quando há panic.

## Decisões e por quê

| tema | decisão | motivo |
| --- | --- | --- |
| SDK MCP | `rmcp` 3.15 (oficial), `StreamableHttpService` com `legacy_session_mode(false)` e `json_response(true)` | stateless sem `Mcp-Session-Id`, e `tools/list` e `tools/call` funcionam sem `initialize`; resposta JSON em vez de SSE |
| Host header | `disable_allowed_hosts()` | o default do rmcp só aceita Host loopback (proteção contra DNS rebinding), o que quebraria no domínio da AWS. A proteção aqui é o Bearer |
| Async em ports | `BoxFuture` escrito à mão (`Pin<Box<dyn Future + Send>>`) | `async fn` em trait não é dyn-compatible e o container escolhe o adapter em runtime (`APP_MODE`). Escrito à mão, `application` não precisa de `async-trait` |
| Tools | DTOs `serde` + `schemars`, `CallToolResult::structured`, `outputSchema` declarado | `structuredContent` e `content[0].text` com o mesmo JSON |
| Erros | `InvalidArgument` -> JSON-RPC `-32602`; `NotFound`/`Upstream` -> `isError: true` | segue o contrato. Argumento com tipo errado (`limit: "x"`) o rmcp já devolve como `isError` |
| Panic | `panic = "unwind"` + `CatchPanicLayer` no router inteiro + `catch_unwind` em cada tool (`guard_tool`) | panic vira 500 (ou `-32603` dentro do MCP) e o processo e as outras requests em voo continuam vivos |
| CPU | `price_simulation` em `spawn_blocking`, com semáforo de 1 permissão por vCPU | os 2 workers do Tokio nunca ficam presos em CPU: `/healthz` fica < 50 ms com 8 simulações de 2M rodando (teste). O excesso espera na fila do semáforo em vez de disputar timeslice |
| AWS | SDK Rust oficial, clientes criados uma vez no container a partir de uma única `SdkConfig`; cada serviço atrás de um trait fino | testes de mapeamento, paginação, `score = 1 - distance` e corpo do Titan sem rede |
| TLS | rustls + aws-lc-rs (default dos SDKs), `rustls-native-certs` | sem OpenSSL. No AL2023 lê `/etc/pki/tls/certs/ca-bundle.crt` |
| Cross-compile | `aarch64-unknown-linux-musl` estático via `cargo-zigbuild` + zig 0.14 do sistema; `mimalloc` só no alvo musl | binário único sem dependência de glibc; o malloc do musl é lento com várias threads |
| Release | `opt-level=3`, `lto="thin"`, `codegen-units=1`, `strip`, `panic="unwind"` | efeito do LTO no build e no binário: ver `METRICS.md` |
| Log | JSON por linha no stdout, escrito à mão (sem `tracing`) | contrato fixo de 3 formatos; timestamp RFC 3339 sem crate de data |
| boot_id | 16 bytes de `/dev/urandom` em hex | sem crate de `uuid`/`rand` |
| RSS | Linux: `VmRSS` de `/proc/self/status`; macOS: `0` | o número que importa é o da AWS |
| JSON | `serde_json` com `preserve_order` | as chaves saem na ordem do contrato (o harness hoje canonicaliza, então isso é só estética) |

## Rodar local

```bash
make run-local            # APP_MODE=local, porta 8082, token local-dev-token (foreground)
ALLOW_FAULT_INJECTION=1 make run-local   # libera /fail?mode=panic|crash

curl -s localhost:8082/meta | jq
curl -s -X POST localhost:8082/mcp \
  -H 'Authorization: Bearer local-dev-token' -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search_products","arguments":{"query":"tent","limit":3}}}' | jq
```

Variáveis: as do contrato (`APP_MODE`, `SEED_DIR`, `MCP_API_TOKEN` obrigatória, `PORT`, `AWS_LAMBDA_HTTP_ENDPOINT`, `ALLOW_FAULT_INJECTION`, `LOG_LEVEL`, e em aws `PRODUCTS_TABLE`, `VECTOR_BUCKET`, `VECTOR_INDEX`, `EMBEDDING_MODEL_ID`, `EMBEDDING_DIMENSIONS`, `AWS_REGION`). Config inválida dá log `fatal` e exit 1 no boot.

## Testes

```bash
make test                 # 65 testes (unitários + integração), ~1 s depois de compilado
make lint                 # fmt --check, clippy -D warnings, check-layers
make conformance-local    # harness do orquestrador (sobe, roda 22 casos, derruba)
```

| camada | onde | o que cobre |
| --- | --- | --- |
| domínio | `crates/domain` | tokenizer, FNV-1a e buckets (golden), filtro e ordenação, simulação (3 golden), validação |
| aplicação | `crates/application` | use cases com fakes: not found, categoria empurrada ao repositório, ranking e corte, validação antes de I/O |
| seed | `crates/adapters-memory/tests` | golden de busca do contrato contra o seed real |
| AWS | `crates/adapters-aws` | item <-> Product, paginação do Scan, Query no GSI, `1 - distance`, corpo e resposta do Titan |
| container/config | `crates/bootstrap` | local monta com seed, aws monta sem rede, falta de config falha com mensagem clara |
| HTTP/MCP | `crates/bootstrap/tests/http.rs` | 401 com `WWW-Authenticate`, headers `x-*` em 200/401/404/500, panic mantém `boot_id`, `/busy` 20x300 ms < 1 s, 32 chamadas MCP concorrentes com peak > 1, `/healthz` < 50 ms sob CPU, stateless (`initialize`, 202, `tools/list` com schemas) |

## Empacotar

```bash
make build-linux          # target/aarch64-unknown-linux-musl/release/server
make pack                 # dist/rust.zip = index.js + bin/server (0755), auditado
make size
make bench-build          # D9/D10; LTO_COMPARE=1 mede lto off e fat também
```

`scripts/pack.sh` falha se o binário não for `ELF 64-bit … ARM aarch64` estático, se `bin/server` não sair com `-rwxr-xr-x`, se houver algo além de `index.js` e `bin/server`, ou se o `index.js` diferir do launcher.

Pré-requisitos: `rustup target add aarch64-unknown-linux-musl`, `cargo install cargo-zigbuild` e `zig` (0.14) no PATH (`make deps` cuida do target).

## Deploy e destroy

Só depois do gate de deploy, com `infra/shared` aplicado e o seed carregado (na raiz: `make shared-up && make seed`).

```bash
make validate             # tofu init -backend=false + validate (não toca a AWS)
make deploy               # pack + tofu apply + urls
make smoke-aws            # /healthz + tools/list (token lido do state do shared)
make logs
make destroy
```

A infra (`infra/`) cria bucket de código próprio (versionado, privado, SSE AES256, policy só para `lambda.amazonaws.com` com `aws:SourceArn` da revision), role com o mínimo (`dynamodb:GetItem/Query/Scan` na tabela e índices, `s3vectors:QueryVectors/GetVectors` no índice, `bedrock:InvokeModel` só no Titan v2) e `aws_lambdaweb_function` + `_revision` (`nodejs24.x`) + `_endpoint` (`ApplicationManaged`, `max_environments=2`). Outputs: `endpoint_url`, `function_name`, `log_group`.

## Armadilhas encontradas

1. **Host allowlist do rmcp**: por padrão só aceita `localhost`/`127.0.0.1`/`::1`. Na AWS isso viraria 4xx em todo `/mcp`. Desligado de propósito (o Bearer protege).
2. **Erro de desserialização de argumento** vira `isError: true`, não `-32602`. O contrato aceita os dois.
3. **`cargo-zigbuild` procura `python3 -m ziglang` antes do `zig` do PATH**. Nesta máquina ele achou um ziglang 0.10 antigo de um pacote Python. O Makefile força `CARGO_ZIGBUILD_PYTHON_PATH=/nonexistent CARGO_ZIGBUILD_ZIG_PATH=zig`.
4. **`aws-lc-sys` (C) no cross-compile**: compilou de primeira com zig, sem cmake.
5. **`init_ms` em modo aws no macOS ~137 ms**: é o `rustls-native-certs` lendo o keychain. Em Linux (AL2023 em Docker) o mínimo foi ~4 ms. Medições locais em Docker variaram muito (CPU disputada); o número de verdade é o R1 na AWS.
6. **Overflow em debug**: a simulação usa `wrapping_add`/`wrapping_mul` explícitos; os testes golden rodam em debug e pegariam um `+` comum.

## Links

- Contrato: [`../../docs/plans/01-contrato-mcp.md`](../../docs/plans/01-contrato-mcp.md)
- Plano geral: [`../../docs/plans/00-plano-geral.md`](../../docs/plans/00-plano-geral.md)
- Plano Rust: [`../../docs/plans/rust/plano.md`](../../docs/plans/rust/plano.md)
- Interface do app: [`../../docs/plans/04-interface-app.md`](../../docs/plans/04-interface-app.md)
- Métricas deste app: [`METRICS.md`](METRICS.md)
