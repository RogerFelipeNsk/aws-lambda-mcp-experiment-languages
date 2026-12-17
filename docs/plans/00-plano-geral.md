# Plano geral — MCP server em Lambda Web Functions, uma linguagem por app

Data de abertura: 2026-12-15. Região: `us-east-1`. Profile AWS: `roger-labs`.

## 1. O que queremos responder

> Vale a pena escrever um MCP server em uma linguagem mais robusta (Rust) se isso demora mais para desenvolver, ou uma linguagem mais ágil (Go) entrega o mesmo resultado mais rápido e com números de produção parecidos?

O experimento compara as linguagens em dois eixos, com **a mesma arquitetura, o mesmo contrato e os mesmos testes**:

| eixo | perguntas |
| --- | --- |
| **Desenvolvimento** | Quanto tempo até cada fase passar no gate? Quantas iterações de compilação e teste? Quantas dependências? Quantas linhas por camada? Quanto demora o build limpo e o incremental? Quanto atrito teve o cross-compile para Linux arm64? |
| **Execução** | Cold start (tempo até escutar e primeira resposta), memória (RSS do processo e memória cobrada do environment), CPU por request, latência p50/p95/p99 por tool, quantas requests simultâneas cada environment empilha, comportamento sob falha (panic e crash) e custo por milhão de requests. |

Começamos com **Go** e **Rust**. A estrutura (`apps/<linguagem>`) aceita outras depois (Node e Python, que rodam nativamente no Web Functions, viram o grupo de controle).

## 2. Restrição de plataforma: Go e Rust não têm runtime em Web Functions

Conferido na documentação em 2026-12-15 (`web-functions-runtimes.html` e `web-functions-code-s3.md`):

- runtimes aceitos: `nodejs24.x`, `nodejs26.x` (GA) e `python3.15` (preview);
- sem runtime de SO (`provided.al2023`) e sem imagem de container;
- código só como `.zip` no S3;
- o servidor precisa escutar em `AWS_LAMBDA_HTTP_ENDPOINT` em até 10 s; SIGTERM dá 1 s para limpar.

O schema do provider `hashicorp/aws` 6.74 confirma: `aws_lambdaweb_function_revision.build_config` só tem `runtime_config.runtime` e `code_config.s3_object`.

### Estratégia: launcher Node + binário nativo

O zip vai com runtime `nodejs24.x`, e o `index.js` é um **launcher** de ~40 linhas (`shared/launcher/index.js`, do orquestrador, igual para todos):

1. `spawn("./bin/server")` herdando env e stdio;
2. o binário Go ou Rust (Linux arm64, estático) escuta **direto** em `AWS_LAMBDA_HTTP_ENDPOINT`. O Node não faz proxy, então o caminho da request não passa por ele;
3. repassa SIGTERM e SIGINT ao filho;
4. se o filho morre, o launcher sai com o mesmo código para a plataforma trocar o environment. Um Node vivo sem servidor seria um zumbi que só devolve 503.

Não é um caminho documentado pela AWS. Por isso a **Fase 0 (spike)** valida isso na AWS antes do deploy dos apps. Custo do launcher a medir: RSS do Node ocioso (~40 MB) somado à memória do environment e tempo de spawn somado ao cold start. A mesma sobrecarga vale para Go e Rust, então a comparação entre os dois continua justa. Contra Node nativo, ela é um viés conhecido e vai declarado.

**Plano B** (se o spike falhar): o adapter de entrada HTTP continua igual; muda só o empacotamento. As opções são (a) Lambda clássica `provided.al2023` + Function URL + adapter de evento (1 request por invoke, perde o empilhamento) e (b) avaliar Lambda Managed Instances. A decisão fica com o Roger. Com arquitetura hexagonal, trocar o adapter de entrada não toca domínio nem aplicação. Isso também é uma medida.

## 3. O que cada app entrega

Um **MCP server** via transporte **Streamable HTTP**, em **modo stateless** (sem afinidade de sessão: a request seguinte pode cair em outro environment), com 5 tools:

| tool | o que exercita |
| --- | --- |
| `search_products` | I/O no DynamoDB (Scan/Query) + filtro no domínio |
| `get_product` | I/O curto (GetItem) |
| `search_knowledge` | embedding (Bedrock Titan v2) + busca vetorial (S3 Vectors) |
| `price_simulation` | **CPU pura**, inteiros, determinística: é onde a linguagem aparece |
| `runtime_info` | introspecção: boot_id, in_flight, RSS, init_ms, adapters |

Mais endpoints HTTP fora do MCP: `GET /healthz`, `GET /meta`, `GET /busy?ms=` (continuidade com o experimento anterior) e `GET /fail?mode=` (injeção de falha). Contrato exato em [`01-contrato-mcp.md`](01-contrato-mcp.md).

## 4. Arquitetura (igual nas duas linguagens)

Hexagonal (ports & adapters) com **composition root / container de DI** na inicialização.

```mermaid
flowchart LR
  subgraph inbound[Adapters de entrada]
    MCP[MCP Streamable HTTP]
    HTTP[HTTP: healthz, meta, busy, fail]
  end
  subgraph core[Núcleo]
    APP[Application / use cases]
    DOM[Domain: entidades, tokenizer, filtros, simulação, embedder de hashing]
    PORTS[[Ports: ProductRepository, VectorStore, Embedder, Clock, RuntimeStats]]
  end
  subgraph outbound[Adapters de saída]
    MEM[(memória + seed JSON)]
    DDB[(DynamoDB)]
    S3V[(S3 Vectors)]
    BR[Bedrock Titan v2]
    HASH[Embedder hashing]
  end
  MCP --> APP
  HTTP --> APP
  APP --> DOM
  APP --> PORTS
  PORTS -.-> MEM & DDB & S3V & BR & HASH
  C{{Container DI}} -. monta .-> inbound & APP & outbound
```

Regras que o orquestrador **verifica** no review:

1. `domain` não importa nada de fora da stdlib: nem AWS SDK, nem MCP SDK, nem framework HTTP, nem serde para I/O (em Rust, `serde` com derive é aceito no domínio só para DTOs; o ideal é ficar fora).
2. `application` depende só de `domain` e das ports.
3. Adapters dependem das ports, nunca o contrário.
4. **Um** lugar monta tudo: o container. Ele lê a config (`APP_MODE=local|aws`), cria os clientes AWS **uma vez** e injeta as implementações. Tempo de montagem logado como `init_ms`.
5. Nenhum estado mutável global além dos contadores atômicos de instrumentação.

## 5. Dados

- `data/seed/products.json`: 500 produtos fictícios, 10 categorias, ASCII puro. Gerado por `tools/seed/generate_products.py` (determinístico).
- `data/seed/knowledge.json`: 32 documentos curtos de uma loja fictícia (frete, troca, garantia, cuidados, programa de pontos...).

| | local (`APP_MODE=local`) | AWS (`APP_MODE=aws`) |
| --- | --- | --- |
| produtos | memória, carregado do JSON | DynamoDB on-demand, tabela compartilhada, GSI `category-index` |
| vetores | memória, busca bruta por cosseno | **S3 Vectors** (vector bucket + index, 256 dims, cosine) |
| embedding | **hashing determinístico** (especificado no contrato) | **Bedrock `amazon.titan-embed-text-v2:0`**, 256 dims, normalizado |

Por que S3 Vectors: serverless, sem cluster, cobra por uso, tem recurso no OpenTofu (`aws_s3vectors_vector_bucket` e `aws_s3vectors_index`), some com `tofu destroy` e tem SDK em Go e Rust. OpenSearch Serverless cobra OCU mínimo por hora e pgvector exige um banco ligado. Os dois ficam fora.

O embedder de hashing é especificado bit a bit (tokenizer, FNV-1a 32, sinal, cosseno) para que **os dois apps devolvam o mesmo top-k localmente**, e o harness confere contra a implementação de referência.

## 6. Layout do repositório

```
README.md                    o experimento, como rodar, resultados
Makefile                     orquestra: make <alvo> APP=go|rust|all
docs/plans/                  este plano, contrato, testes, métricas, plano por linguagem
docs/communications/         protocolo e arquivos de troca orquestrador <-> agentes
data/seed/                   products.json, knowledge.json (orquestrador)
tools/seed/                  gerador do seed + carga na AWS (orquestrador)
shared/launcher/index.js     launcher Node (orquestrador)
infra/shared/                OpenTofu: DynamoDB, S3 Vectors, bucket de código, token (orquestrador)
tests/conformance/           harness de conformidade MCP (orquestrador, juiz independente)
tests/load/                  probe, soak, peak, fault, coldstart (orquestrador)
results/                     JSON brutos + relatórios (gitignored o que tiver URL viva)
apps/go/                     app Go completo: README, Makefile, infra/, código, testes
apps/rust/                   app Rust completo: idem
```

**Propriedade:** os agentes só escrevem dentro de `apps/<linguagem>/` e de `docs/communications/<linguagem>/`. Contrato, seed, launcher, harness e infra compartilhada são do orquestrador. Se o agente achar um bug neles, registra em `questions.md` e não corrige.

## 7. Infra (OpenTofu)

Dois níveis de state, os dois locais (gitignored):

1. `infra/shared`: tabela DynamoDB `products` (+ GSI), vector bucket + index, bucket S3 versionado para os zips, `random_password` do token MCP. Outputs consumidos pelos apps.
2. `apps/<lang>/infra`: IAM role da função (logs, leitura na tabela e GSI, `s3vectors:QueryVectors`/`GetVectors` no index, `bedrock:InvokeModel` só no ARN do Titan v2), objeto S3 do zip, `aws_lambdaweb_function` + `_revision` + `_endpoint`. Lê o shared via `terraform_remote_state` (backend local, caminho relativo).

Ordem: `make shared-up` → `make seed` → `make deploy APP=go` / `APP=rust` → testes → `make destroy-all` (apps primeiro, shared por último). Destruir tudo ao terminar é requisito.

Config de referência (herdada do experimento anterior): `max_environments = 2` para medir empilhamento, `max_concurrency_per_environment = 128`, `timeout_seconds = 30`, logs JSON `INFO`, `auth_type = ApplicationManaged` (o app valida `Authorization: Bearer <token>`).

## 8. Fases e gates

| fase | dono | entrega | gate |
| --- | --- | --- | --- |
| **P** — planos, contrato, seed, harness, launcher | orquestrador | este diretório | ok |
| **0** — spike do launcher na AWS | orquestrador | hello Go via launcher respondendo, com `boot_id` e `in_flight` | **precisa de aprovação do Roger para criar recursos na AWS** |
| **F0** — setup | agente | scaffold, Makefile, README esqueleto, toolchain | `make help` e `make build` |
| **F1** — domínio + ports | agente | entidades, tokenizer, filtros, simulação, embedder de hashing, testes unitários com golden | `make test` verde, golden batendo |
| **F2** — aplicação + container + adapters de memória | agente | use cases, DI, carga do seed | testes de use case |
| **F3** — adapter MCP + HTTP | agente | MCP stateless, middleware (auth, instrumentação, log, recover), shutdown | `make conformance-local` **100 %** |
| **F4** — adapters AWS | agente | DynamoDB, S3 Vectors, Bedrock, com testes via fakes | `make test`, `APP_MODE=aws` monta sem erro de config |
| **F5** — empacotamento + infra do app | agente | zip arm64 + launcher, `infra/` do app, `tofu validate` | `make pack`, `make validate`, zip auditado |
| **F6** — métricas de desenvolvimento | agente | `apps/<lang>/METRICS.md` | preenchido |
| **GATE DE DEPLOY** | orquestrador | review do código + conformidade rodada pelo orquestrador | **aprovação do Roger** |
| **F7** — deploy + conformidade na AWS | orquestrador + agente | `make deploy APP=…`, `make conformance-aws APP=…` | 100 % |
| **F8** — carga e falha | orquestrador | probe, soak, peak, fault, coldstart (um app por vez) | JSON em `results/` |
| **F9** — relatório e destroy | orquestrador | `results/RELATORIO.md`, `make destroy-all` | nada sobrando na conta |

Os dois agentes trabalham **em paralelo** de F0 a F6. A carga na AWS (F8) roda **um app de cada vez** para um não roubar limite dinâmico, quota ou throttle de Bedrock do outro.

## 9. Armadilhas já conhecidas (repo `aws-lambdas-multiple-requests-per-lambda`)

1. Web Function **não tem `memory_size`**: o box é fixo em 2 GB / 2 vCPU / arm64.
2. `max_environments` mínimo é **2**; 1 é rejeitado.
3. **Burst não mede empilhamento.** A AWS começa com limite dinâmico baixo e devolve 429 `Platform.EndpointMaxEnvThrottle` (header `lambda-web-error-type`) antes de chegar no app. Use soak em degraus segurando cada um por 35–40 s.
4. O 429 da plataforma não aparece no log do app. Conte no cliente.
5. **Crash do processo derruba todas as requests em voo no environment** (503 `Runtime.OriginRequestError`). Erro tratado ou 500 não derruba. Em Go: middleware de `recover` e nada de panic em goroutine solta. Em Rust: **nunca `panic = "abort"`** no profile; use `CatchPanicLayer`. É exatamente o que o `GET /fail?mode=panic` vai medir.
6. Scale to zero leva ~5–6 min depois do último request. Cold start de verdade exige esperar mais que isso.
7. `boot_id` identifica processo, não environment. Em Go e Rust é 1 processo por environment (o launcher Node não conta, porque o `boot_id` vem do binário).
8. Endpoint público + Bedrock = custo se alguém achar a URL. Token obrigatório, e o destroy no final é obrigatório.
9. Nada de token, tfstate, tfvars ou URL viva no Git.

Novas para este experimento:

10. O binário precisa de **bit de execução** dentro do zip (`zipinfo` para conferir) e ser **linux/arm64 estático**. Rust: TLS com `rustls`, nunca OpenSSL (o cross-compile quebra).
11. Clientes AWS SDK criados **uma vez** no container. Criar por request mata latência e conexões.
12. MCP **stateless**: sem sessão em memória. `tools/list` e `tools/call` precisam funcionar sem `initialize` anterior no mesmo processo.
13. Números JSON acima de 2^53: `checksum` vai como string hex, e o `seed` é limitado a 2^53−1.
14. Pool de threads: Go usa `GOMAXPROCS` = 2 vCPU sozinho; Tokio usa 2 workers. Não force mais que isso sem medir.

## 10. Comunicação com os agentes

Protocolo em [`../communications/PROTOCOLO.md`](../communications/PROTOCOLO.md). Um diretório por agente: `00-prompt-inicial.md`, `status.md` (estado atual), `journal.md` (diário com timestamps por fase, que vira a métrica de tempo de desenvolvimento), `questions.md` (agente → orquestrador) e `review.md` (orquestrador → agente).

## 11. Documentos

- [`01-contrato-mcp.md`](01-contrato-mcp.md): contrato exato (tools, schemas, HTTP, headers, logs, env vars, golden values)
- [`02-plano-de-testes.md`](02-plano-de-testes.md): testes unitários, conformidade, carga, falha e cold start
- [`03-metricas.md`](03-metricas.md): catálogo de métricas e como coletar cada uma
- [`go/plano.md`](go/plano.md) e [`rust/plano.md`](rust/plano.md): plano específico por linguagem
