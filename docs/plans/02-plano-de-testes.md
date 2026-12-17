# Plano de testes (o mesmo para todos os agentes)

Quatro camadas. As duas primeiras são de cada app. As outras são do orquestrador e rodam **idênticas** contra qualquer linguagem.

| camada | dono | onde | quando |
| --- | --- | --- | --- |
| 1. Unitário (domínio e aplicação) | agente | `apps/<lang>/…` | F1, F2, F4 |
| 2. Integração do adapter HTTP/MCP | agente | `apps/<lang>/…` | F3 |
| 3. Conformidade MCP (caixa-preta) | orquestrador | `tests/conformance/` | F3 (local), F7 (AWS) |
| 4. Carga, falha e cold start | orquestrador | `tests/load/` | F8 (AWS) |

## 1. Unitários (obrigatórios em cada linguagem)

| alvo | casos mínimos |
| --- | --- |
| tokenizer | exemplo do contrato; string vazia; só stopwords; dígitos; pontuação colada |
| FNV-1a | `wireless` → `0x7735b4f1`; `tent` → `0xaa134e60`; `a1` → `0x1c24b8a7` |
| embedder de hashing | `wireless` cai em `idx 241`, sinal `+1`; `tent` em `idx 96`, sinal `-1` |
| filtro de produtos | cada filtro isolado; combinação; ordenação preço+id; `limit`; `total_matched` antes do limit |
| `price_simulation` | as 3 linhas golden do contrato; `iterations=0` e `iterations>5M` rejeitados |
| use cases | com repositório fake: produto inexistente vira erro de domínio "not found" |
| container | `APP_MODE=local` monta com seed; `APP_MODE=aws` sem `PRODUCTS_TABLE` falha com mensagem clara |
| adapters AWS | com fake ou stub do cliente: mapeamento item ↔ entidade, paginação do Scan, `score = 1 - distance`, corpo do request do Titan |

Rodar com o detector de corrida/concorrência da linguagem quando houver (`go test -race`). Em Rust, um teste que dispara N chamadas concorrentes no router e confere `peak_in_flight`.

## 2. Integração HTTP/MCP (no app)

Subir o router em memória ou numa porta efêmera e testar: 401 sem token; headers `x-*` presentes em 200/401/404; `/fail?mode=panic` com flag on devolve 500 e o próximo request responde com o **mesmo** `boot_id`; `/busy` concorrente (20 × 300 ms) termina em ~300 ms de parede, não 6 s.

## 3. Conformidade (harness do orquestrador)

```bash
make conformance-local APP=go      # sobe o app local, roda, derruba
make conformance-aws APP=rust      # contra o endpoint do tofu output
```

`tests/conformance/run.mjs` (Node 24, sem dependências) faz JSON-RPC por `fetch` e aceita resposta `application/json` ou `text/event-stream`. Ele calcula o esperado a partir de `data/seed/*.json` com `lib/reference.mjs`. Resultado em `results/conformance-<lang>-<local|aws>.json`.

| id | caso | passa se |
| --- | --- | --- |
| C01 | `GET /healthz` | 200, `ok:true`, headers `x-lang`, `x-boot-id`, `x-in-flight`, `x-peak-in-flight` |
| C02 | `GET /meta` | 200, campos do `runtime_info`, `lang` certo |
| C03 | `POST /mcp` sem token | 401 + `WWW-Authenticate` |
| C04 | token errado | 401 |
| C05 | `initialize` | `serverInfo.name = mcp-products-<lang>`, capability `tools`, sem exigir sessão |
| C06 | `notifications/initialized` | 202 (ou 200 sem corpo) |
| C07 | `tools/list` **sem** initialize | as 5 tools com `inputSchema` |
| C08 | `search_products` — 12 combinações | `items` e `total_matched` iguais à referência |
| C09 | `search_products` `limit: 0` / `51` / `"x"` | erro de argumento, processo vivo |
| C10 | `get_product` existente | igual ao seed |
| C11 | `get_product` inexistente | `isError` + `not found` |
| C12 | `search_knowledge` — 6 queries (local) | ids **e** scores (±1e-6) iguais à referência |
| C12a | `search_knowledge` — 6 queries (AWS) | id esperado no top-3 (`tests/conformance/expectations-aws.json`) |
| C13 | `search_knowledge` sem `query` / `top_k: 11` | erro de argumento |
| C14 | `price_simulation` — 3 golden + 2 aleatórias | todos os campos iguais à referência |
| C15 | `price_simulation` `iterations: 0` / `5000001` | erro de argumento |
| C16 | `runtime_info` | campos e `adapters` coerentes com o modo |
| C17 | tool inexistente | erro, processo vivo |
| C18 | JSON inválido no corpo | 400 ou JSON-RPC `-32700`, processo vivo |
| C19 | 32 `tools/call` concorrentes misturadas | todas corretas; `x-peak-in-flight` > 1 |
| C20 | `/busy?ms=300` × 20 concorrentes | parede < 1,5 s |
| C21 | `/fail?mode=http500` | 500 e o mesmo `boot_id` depois |
| C22 | `/fail?mode=panic` (local, flag on) | 500 e o **mesmo** `boot_id` depois (o processo não caiu) |

Gate F3: **100 % dos casos locais**. Gate F7: 100 % dos casos AWS (C12a no lugar de C12; C22 só se a flag estiver on).

## 4. Carga, falha e cold start (AWS, orquestrador, um app de cada vez)

Herdado do experimento anterior: **nunca medir empilhamento com burst**.

| teste | script | o que mede |
| --- | --- | --- |
| `probe` | `tests/load/probe.mjs` | sanidade: boot_ids e in_flight com 8 simultâneas |
| `soak-busy` | `soak.mjs TARGET=busy` | empilhamento puro (sleep 400 ms), degraus 8→16→32→64→96→128→160→200→256, HOLD 35 s. Compara com Node/Python do experimento anterior |
| `soak-search` | `soak.mjs TARGET=search_products` | I/O DynamoDB via MCP, degraus até 128 |
| `soak-knowledge` | `soak.mjs TARGET=search_knowledge` | Bedrock + S3 Vectors; **limitado a 32 em voo e 2 min** (custo e throttle do Bedrock) |
| `soak-cpu` | `soak.mjs TARGET=price_simulation ITER=200000` | CPU. Aqui Go e Rust divergem: latência, CPU-ms/request e quantas cabem por environment antes de a latência explodir |
| `peak` | `peak.mjs SCENARIO=push|prewarm` | herd tipo push: 64 de uma vez, com e sem aquecimento |
| `fault` | `fault.mjs MODE=http500|panic|crash` | 16 `/busy` em voo + 4 falhas: quantas em voo sobrevivem, se o `boot_id` muda |
| `coldstart` | `coldstart.mjs` | (a) revisão nova: tempo até o 1º 200 e `init_ms`; (b) depois de 15 min sem tráfego. 5 amostras cada |
| `cw` | `cw-snap.sh` | CloudWatch `AWS/Lambda/Web`: `EnvironmentCPUTime`, `EnvironmentMaxMemoryUsage`, `EnvironmentConcurrentRequests`, `EnvironmentActiveTime` |

Para todo teste: JSON bruto em `results/<teste>-<lang>.json` e leitura em `results/RELATORIO.md`.

### Critérios de leitura

- Empilhamento: o máximo de `in_flight` por `boot_id` com zero 429, por degrau.
- Latência: p50/p95/p99 por tool **no mesmo degrau** entre linguagens.
- CPU: `EnvironmentCPUTime / requests` na janela do soak de CPU.
- Memória: `EnvironmentMaxMemoryUsage` (cobrada) e `rss_bytes` do binário. A diferença é o launcher Node somado ao runtime.
- Falha: requests em voo perdidas por modo e por linguagem.
- Custo: fórmula do experimento anterior ($0,30/M req + $0,0000276944/vCPU-s + $0,0000036667/GB-s), mais DynamoDB, Bedrock e S3 Vectors medidos.
