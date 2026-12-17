# MCP server em Lambda Web Functions: uma linguagem por app

Projeto **de teste**. O mesmo MCP server (busca de produtos, busca semântica, uma simulação que só gasta CPU e introspecção do runtime) implementado em várias linguagens, com **a mesma arquitetura hexagonal, o mesmo contrato e os mesmos testes**, implantado em **AWS Lambda Web Functions**: o modelo em que um execution environment atende várias requests ao mesmo tempo.

A pergunta:

> Uma linguagem mais robusta (Rust) faz demorar mais para desenvolver? E uma linguagem mais ágil (Go) entrega a mesma coisa mais rápido, com números de produção parecidos? Onde cada uma compensa?

Começamos com **Go** e **Rust**. Cada app é construído por um agente independente, a partir do mesmo plano, e um orquestrador revisa e mede. Os dados são fictícios. Não aponte nada disto para dados reais.

```mermaid
flowchart LR
  C[cliente MCP / harness / carga] -->|Bearer, Streamable HTTP stateless| G[Web Function go]
  C --> R[Web Function rust]
  subgraph env[execution environment 2 vCPU / 2 GB / arm64]
    L[launcher Node nodejs24.x] -. spawn .-> B[binário Go ou Rust]
  end
  G --- env
  B --> D[(DynamoDB products)]
  B --> V[(S3 Vectors knowledge)]
  B --> T[Bedrock Titan Embeddings v2]
```

## Por que tem um launcher Node

Web Functions só aceitam `nodejs24.x`, `nodejs26.x` e `python3.15`: sem runtime de SO e sem imagem de container (documentação conferida em 2026-12-15). O zip de cada app sobe com runtime Node e um `index.js` de ~40 linhas ([`shared/launcher/index.js`](shared/launcher/index.js)) que só faz `spawn` do binário nativo. O binário escuta direto em `AWS_LAMBDA_HTTP_ENDPOINT`, sem proxy. Não é um caminho documentado pela AWS: o spike da Fase 0 valida e mede o custo (memória do Node ocioso e tempo de spawn). Detalhes e plano B em [`docs/plans/00-plano-geral.md`](docs/plans/00-plano-geral.md).

## O que o MCP expõe

| tool | exercita |
| --- | --- |
| `search_products` | DynamoDB (Scan/Query) + filtro no domínio |
| `get_product` | DynamoDB GetItem |
| `search_knowledge` | Bedrock Titan v2 (256 dims) + S3 Vectors (cosine) |
| `price_simulation` | CPU pura, aritmética inteira, determinística |
| `runtime_info` | boot_id, requests em voo, RSS, init_ms, adapters |

Contrato exato (schemas, erros, headers, logs e golden values): [`docs/plans/01-contrato-mcp.md`](docs/plans/01-contrato-mcp.md).

Localmente (`APP_MODE=local`) tudo roda em memória a partir de [`data/seed/`](data/seed), e a busca vetorial usa um embedder de hashing determinístico. Por isso os apps devolvem **exatamente** o mesmo resultado que a [implementação de referência](tests/conformance/lib/reference.mjs).

## Layout

```
Makefile                 orquestra tudo: make <alvo> APP=go|rust|all
docs/plans/              plano geral, contrato, testes, métricas, interface dos apps, plano por linguagem
docs/communications/     protocolo e arquivos de troca orquestrador <-> agentes (status, journal, review)
data/seed/               500 produtos + 32 documentos (fictícios, ASCII)
tools/seed/              gerador do seed e carga na AWS (uv + boto3)
tools/metrics/           LOC por camada, deps, tamanhos
shared/launcher/         launcher Node para binário nativo
infra/shared/            OpenTofu: DynamoDB, S3 Vectors, token MCP
tests/conformance/       harness MCP caixa-preta (juiz independente)
tests/load/              probe, soak, peak, fault, cold start
results/                 JSON bruto e relatório
apps/go/  apps/rust/     cada app: README, Makefile, infra/, código, testes, METRICS.md
```

## Rodar local

Requisitos: Go 1.26, Rust 1.100, Node 24, OpenTofu 1.9+, uv. Opcional: k6.

```bash
make help
make test APP=all
make conformance-local APP=go      # sobe o app, roda o harness, derruba
make conformance-local APP=rust
make -C apps/go run-local          # :8081, token local-dev-token
make -C apps/rust run-local        # :8082
```

## AWS (cria recursos que custam: só com o OK do dono da conta)

Profile padrão `roger-labs`, região `us-east-1`. Credenciais ficam na máquina.

```bash
make check-aws
make shared-up                     # DynamoDB + S3 Vectors + token
make seed                          # produtos no Dynamo, embeddings Titan no S3 Vectors
make deploy APP=go                 # pack arm64 + tofu apply do app
make conformance-aws APP=go
make urls
make destroy-all                   # apps e depois shared. Rodar sempre ao terminar
```

## Estado

| fase | go | rust |
| --- | --- | --- |
| planos, contrato, seed, harness | ✅ | ✅ |
| F0–F6 (local): conformidade 22/22 | ✅ | ✅ |
| F7 (deploy + conformidade AWS) | ✅ 19/21¹ | ✅ 21/21 |
| F8 (carga baixa) | ✅ | ✅ |
| F9 (destroy) | ✅ tudo destruído em 2026-12-16 | ✅ |

¹ As 2 falhas (C19, C20) eram do harness, que disparava um burst frio de 32/20 requests contra `max_environments = 2`. A plataforma devolveu 429 antes de chegar no app; o app não teve nenhum erro nos logs. O harness foi corrigido (burst de 4 em `MODE=aws`), e o Rust rodou já com a correção. Fault, cold start dedicado e peak ficaram fora da carga baixa.

Acompanhamento por agente: `docs/communications/<lang>/` (prompt, status, journal, questions, review, usage).

## Resultados

Mesmo modelo de agente (Opus 5.5), mesmo plano, mesmo contrato, mesmos testes. Dados brutos em `results/` e `apps/<lang>/METRICS.md`.

### Desenvolvimento (local)

| métrica | Go | Rust |
| --- | ---: | ---: |
| tempo F0→F6 (parede, do journal) | **15m43s** | **~39 min**² |
| esforço do agente | 233 mil tokens, 71 tool calls | 289 mil tokens, 98 tool calls |
| falhas de build / rodadas de teste vermelhas | 0 / 4³ | 0 / 2 |
| build limpo release linux/arm64 | **~10 s** | **96 s** (lto thin) |
| build incremental (1 linha do domínio) | **~1 s** | **45 s** |
| dependências diretas / total | 7 / 34 | 14 / 206 |
| binário / zip | 12,6 / 4,5 MB | 14,4 / 6,1 MB |
| LOC domínio / adapters / bootstrap | 314 / 526 / 351 | 681 / 1.613 / 603⁴ |
| atrito de cross-compile | nenhum | target musl + cargo-zigbuild; conflito de versão do zig |
| fronteira hexagonal imposta por | teste de arquitetura | compilador (uma crate por camada) |

² ~6 min disso foram benchmark de build. ³ 1 rodada veio de um bug do harness (ordem de chaves no JSON), ~6 min de atrito causado pelo orquestrador. ⁴ No Rust a contagem inclui testes inline (`#[cfg(test)]`) nos mesmos arquivos.

Diferença de desenho que só o Rust precisou tratar: tirar a simulação de CPU do event loop (`spawn_blocking` + semáforo), senão 2 simulações travavam o servidor inteiro. Em Go o scheduler preemptivo resolve.

### Execução local

| métrica | Go | Rust |
| --- | ---: | ---: |
| `init_ms` (montagem do container de DI) | 3–4 ms | 0,7–0,9 ms |
| RSS ocioso | ~17 MB | ~10 MB (macOS) / 17,6 MB (AL2023) |
| RSS com 64 simulações concorrentes | 21 MB | 12,5 MB |
| `price_simulation` 200k, 2 clientes | 1.828 req/s | 2.512 req/s |

### AWS (Web Function, 2 vCPU / arm64, `max_environments = 2`, carga baixa)

| métrica | Go | Rust |
| --- | ---: | ---: |
| launcher Node + binário nativo | ✅ funciona | ✅ funciona |
| cold start: 1º `/healthz` no cliente | ~2,78 s | ~2,84 s |
| `init_ms` do binário na AWS (amostra única) | 4,25 ms | 24,7 ms |
| erros nos soaks | 0 | 0 |
| maior `in_flight` num environment | 32 | 32 |
| `soak-search` n=16: req/s · p99 | 89,2 · 518 ms | 97,7 · 220 ms |
| `soak-cpu` n=16: req/s · p99 | 100,7 · 205 ms | 102,2 · 190 ms |
| **CPU por request no `soak-cpu`** (CloudWatch) | **6,8 ms** | **3,75 ms** |
| **CPU total da bateria** | **31,0 s** (9.369 req) | **16,1 s** (9.802 req) |
| memória máxima do environment | 214 MB | 220 MB |

O CloudWatch publica `EnvironmentCPUTime` a cada ~2 min, então a divisão de CPU por teste é aproximada; o total da bateria é mais confiável. Detalhe em `results/F8-resumo.md`.

### Leitura

- **Cold start é da plataforma, não da linguagem.** ~2,8 s nos dois; o binário sobe em milissegundos.
- **Latência e empilhamento empatam** com carga baixa: a rede (~150–170 ms) domina, e quantas requests cabem por environment é decisão da plataforma.
- **CPU é onde a linguagem aparece:** o Rust gastou ~48% menos CPU servindo ~5% mais requests.
- **Memória empata** (~215 MB por environment), porque a maior parte é o launcher Node e o runtime; os binários ficam em ~30 MB.
- **Custo de desenvolvimento:** o Rust levou ~2,5× mais tempo, tem build ~10× mais lento e 6× mais dependências.

**Vale a pena?** A Web Function cobra $0,30 por milhão de requests mais a CPU ativa. Numa API dominada por espera de I/O (DynamoDB, Bedrock), a linha de requests domina a conta, e o Go entrega o mesmo resultado em menos da metade do tempo. Em tools pesadas em CPU, a CPU passa a pesar na conta e o Rust começa a compensar.

**Limites:** carga baixa (≤ 32 em voo, degraus de 20 s), amostras únicas de cold start, um modelo de agente só. É um proxy do custo para um agente, não para um time humano. Não foram medidos: fault injection na AWS, peak/push, cold start depois de scale to zero, carga alta.

## Segurança

- `.gitignore` cobre tfstate, tfvars, `.env`, zips, `target/`, `results/*.json`.
- O token MCP só existe no state do OpenTofu e no env das funções. Endpoint público + Bedrock custa dinheiro se a URL vazar: `make destroy-all` ao terminar.
- IAM mínimo por app: leitura na tabela, query no índice vetorial e `InvokeModel` só no Titan v2.

## Antecedente

[`aws-lambdas-multiple-requests-per-lambda`](../aws-lambdas-multiple-requests-per-lambda): Node e Python no mesmo modelo. Daí vêm as armadilhas que este plano já evita: burst não mede empilhamento, `max_environments` mínimo 2, 429 da plataforma antes do app e crash derrubando todas as requests em voo.
