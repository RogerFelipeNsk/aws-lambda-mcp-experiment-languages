# Métricas: go

Máquina: macOS darwin/arm64 (Apple Silicon), Go 1.26.2, OpenTofu 1.9.0. Os timestamps vêm do `journal.md` (`date -u`). D2 (tokens e tool calls) e D7 (LOC oficial) ficam com o orquestrador.

## Tempo por fase (D1)

| fase | início (UTC) | fim (UTC) | duração | build_fail (D3) | test_fail (D4) | notas |
|---|---|---|---|---|---|---|
| F0 setup | 2026-12-16T01:04:59Z | 2026-12-16T01:05:46Z | 0m47s | 0 | 0 | go mod, Makefile, README esqueleto |
| F1 domínio + ports | 2026-12-16T01:05:46Z | 2026-12-16T01:07:25Z | 1m39s | 0 | 1 | o golden de score do meu teste estava como piso 0.4352 (Q-1) |
| F2 aplicação + DI | 2026-12-16T01:07:25Z | 2026-12-16T01:09:47Z | 2m22s | 0 | 0 | |
| F3 MCP + HTTP | 2026-12-16T01:09:47Z | 2026-12-16T01:13:24Z | 3m37s | 0 | 1 | harness 18/22 na 1ª rodada (ordem de chaves, Q-2), depois 22/22 |
| F4 adapters AWS | 2026-12-16T01:13:24Z | 2026-12-16T01:16:04Z | 2m40s | 0 | 2 | documento lazy do S3 Vectors não desserializa |
| F5 pacote + infra | 2026-12-16T01:16:04Z | 2026-12-16T01:18:05Z | 2m01s | 0 | 0 | inclui voltar o `Out` tipado depois da correção do harness |
| F6 métricas | 2026-12-16T01:18:05Z | 2026-12-16T01:20:42Z | 2m37s | 0 | 0 | |
| **total F0–F5** | | | **13m06s** | **0** | **4** | |

`atrito_harness` (causado pelo harness, contado à parte): cerca de 6 min de parede, somando a investigação no fonte do SDK, o workaround, a Q-2 e a reversão.

## Build e artefato

| métrica | valor | como medi |
|---|---|---|
| build limpo release linux/arm64 (D9) | **9,7–10,0 s** | `make bench-build` (2 rodadas): `go build` com `GOCACHE` temporário vazio e módulos já baixados |
| build incremental, 1 arquivo do domínio (D10) | **0,6–1,0 s** | `make bench-build`: adiciona um arquivo ao pacote `domain` e recompila |
| make test (D11) | **2,9 s** de parede (cache de build quente, `-race -count=1`, 11 pacotes) | `/usr/bin/time -p make -s test` |
| binário (D12) | **12.648.610 B (12 MB)**, ELF aarch64, estático, stripped | `make size` |
| zip (D12) | **4.488.317 B (4,3 MB)** | `make size` |
| deps diretas / transitivas (D8) | **7 diretas / 34 módulos** em `go list -m all` (30 linkados no binário) | `go list -m -f '{{if not .Indirect}}…'`, `go list -m all`, `go version -m bin` |

Deps diretas: `modelcontextprotocol/go-sdk v1.9.1`, `aws-sdk-go-v2 v1.51.0`, `config v1.34.1`, `feature/dynamodb/attributevalue v1.21.31`, `service/dynamodb v1.76.1`, `service/s3vectors v1.21.1`, `service/bedrockruntime v1.66.1`.

Linhas (aproximadas, `wc -l`; a contagem oficial D7 é do orquestrador):

| camada | produção | testes |
|---|---:|---:|
| domain | 391 | 228 |
| ports | 56 | 0 |
| application | 209 | 132 |
| adapters inbound (http + mcp) | 284 | 252 |
| adapters outbound (memory, hash, dynamo, s3vectors, bedrock) | 376 | 218 |
| config + container + runtimeinfo + logging + main | ~470 | 159 |
| archtest | 0 | 60 |

## Local (L1–L4)

Binário nativo darwin/arm64 em `APP_MODE=local`. Script de medição: spawn direto do binário (sem `make`) e `ps -o rss`.

| métrica | valor | como medi |
|---|---|---|
| L1 tempo até escutar | `init_ms` **3,0–4,1 ms**; spawn → 1º `/healthz` 200 com **12–15 ms** (1ª execução fria: 190 ms) | 5 boots; `init_ms` do log `boot`; parede do spawn até o 1º 200 |
| L2 RSS ocioso | **16,9–17,5 MB** | `ps -o rss` 300 ms depois do boot |
| L3 RSS sob 64 `price_simulation` 200k concorrentes | pico **21,0 MB** (GOMAXPROCS=2) / 24,2 MB (GOMAXPROCS=10); parede 49 ms / 35 ms | amostragem de `ps -o rss` a cada 5 ms durante as 64 chamadas MCP |
| L4 throughput `price_simulation` 200k, 2 workers | **1.828 req/s** (GOMAXPROCS=2) / 1.739 req/s (GOMAXPROCS=10) | 2 clientes em laço por 10 s via `POST /mcp` |
| simulação pura 200k (referência) | **1,11 ms/op** | `go test -bench Simulate200k` (`b.Loop`) |

GOMAXPROCS=2 imita o box da Web Function (2 vCPU). No macOS, `rss_bytes` de `/meta` é o máximo do `getrusage` e não o atual, por isso o L2/L3 aqui usa `ps`.

## AWS (F7 — deploy e smoke inicial)

| métrica | valor | como medi |
|---|---|---|
| cold start 1º `/healthz` pós-deploy | **2,78 s** (`2776,6 ms` de parede do cliente; `platform.initReport` `282,0 ms`, launcher `spawn_ms` `2,78 ms`) | cronometragem da linha `GET /healthz` até `HTTP/1.1 200 OK` no `make -C apps/go smoke-aws` + CloudWatch (`make -C apps/go logs`) |
| `init_ms` no log `boot` | **4,25 ms** (1º boot, `startup_ms: 5,461 ms`) / **4,871 ms** (2º boot, `startup_ms: 6,075 ms`) | CloudWatch (`make -C apps/go logs`, evento `msg: "boot"`) |
| RSS pós-boot / sob carga leve (Linux/Lambda) | **14,5 MB** no 1º `/healthz` (`14.454.784 B`) → **21,0 MB** após C01–C20 (`21.012.480 B`) | campo `rss_bytes` nos logs `http` da AWS |

## Atrito (D13)

- **Cross-compile**: nenhum. Go puro com `CGO_ENABLED=0` saiu estático de primeira, e o `file` confirmou ELF aarch64 static. Não houve ajuste de toolchain.
- **go-sdk MCP** (cerca de 3 min): a proteção anti DNS-rebinding, ligada por padrão, daria 403 atrás da Lambda. Achei lendo o `go doc` de `StreamableHTTPOptions` antes do deploy e desliguei com `DisableLocalhostProtection`. A ordem alfabética das chaves no `structuredContent` com `Out` tipado veio do harness (Q-2).
- **aws-sdk-go-v2 S3 Vectors** (cerca de 4 min, 2 test_fail): `document.NewLazyDocument(...).UnmarshalSmithyDocument` falha para struct e para map. Li o fonte do SDK e passei a decodificar por `MarshalSmithyDocument` + `encoding/json`.
- **go.mod**: o `go get` antes do uso deixou as deps AWS como `// indirect` até o `go mod tidy`. Só afeta a contagem de D8, que foi refeita depois do tidy.
- **Shell**: um `cd` que falhou fez um heredoc criar dois pacotes em `docs/communications/`. Movi na hora para `apps/go` e não foi erro de compilação.
