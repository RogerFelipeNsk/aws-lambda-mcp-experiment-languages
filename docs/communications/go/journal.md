# Journal — Go


## F0 — setup
- início: 2026-12-16T01:04:59Z
- fim:    2026-12-16T01:05:46Z
- build_fail: 0
- test_fail: 0
- conformance: n/a
- decisões: módulo github.com/rogerfelipe/mcp-lang-exp/apps/go, go 1.26.2; Makefile com todos os alvos da interface (AWS só executáveis após F5/gate); release com -trimpath -buildvcs=false -ldflags "-s -w", CGO_ENABLED=0.
- atrito: o Makefile foi escrito via ferramenta de arquivo porque um heredoc com `rm -rf` no conteúdo foi barrado pelo safety check do shell (não conta como build_fail).

## F1 — domínio + ports
- início: 2026-12-16T01:05:46Z
- fim:    2026-12-16T01:07:25Z
- build_fail: 0
- test_fail: 1
- conformance: n/a
- decisões: domínio só com stdlib (strings, slices, cmp, math, fmt, errors). Embeddings como []float32 com inteiros exatos e cosseno em float64. Simulação em uint64 nativo (wrap grátis). ProductRepository expõe Get + Candidates(category): o filtro completo roda no domínio, o repositório só pré-filtra por categoria (GSI no Dynamo). Erro de argumento tipado (InvalidArgumentError) e ErrNotFound sentinela.
- atrito: test_fail=1 foi o meu teste do golden de score usando 0.4352 como piso; a referência dá 0.43519… (Q-1).

## F2 — aplicação + container + adapters de memória
- início: 2026-12-16T01:07:25Z
- fim:    2026-12-16T01:09:47Z
- build_fail: 0
- test_fail: 0
- conformance: n/a
- decisões: um struct por use case (SearchProducts, GetProduct, SearchKnowledge, PriceSimulation, RuntimeInfo) agrupados em application.App; inputs com ponteiro para distinguir ausente de zero. Container = struct montada à mão (sem wire/fx: 5 dependências não justificam gerador). init_ms medido dentro de container.Build. Config valida tudo e junta os erros com errors.Join (mensagem clara e determinística). archtest com go/build (sem dependência externa). Logger slog JSON com "time" renomeado para "ts". runtimeinfo: atomic.Int64 + CAS para o pico; RSS via /proc/self/statm no Linux e getrusage (máximo) fora dele.
- atrito: nenhum.

## F3 — adapter MCP + HTTP
- início: 2026-12-16T01:09:47Z
- fim:    2026-12-16T01:13:24Z
- build_fail: 0
- test_fail: 1
- conformance: 22/22 (1ª rodada 18/22)
- decisões: go-sdk v1.9.1 (`mcp.NewStreamableHTTPHandler` com Stateless + JSONResponse). `DisableLocalhostProtection: true`: na Lambda o processo escuta em 127.0.0.1 com Host público e o SDK devolveria 403 (anti DNS-rebinding); o Bearer protege. Tools com `Out = any` para manter a ordem das chaves (Q-2), por isso sem outputSchema. DTOs de entrada no adapter (tags jsonschema) convertidos por conversão de tipo direta para os inputs da aplicação. Recover em dois níveis: middleware HTTP (500 internal error, re-panic só para http.ErrAbortHandler) e dentro de cada tool (o SDK pode despachar fora da goroutine da request). in_flight/peak com atomic + CAS, headers x-* setados antes do handler (saem em 401/404/500). Shutdown: signal.NotifyContext + Server.Shutdown(800 ms), exit 0 conferido manualmente com /busy em voo. /fail?mode=crash chama Deps.Exit (os.Exit em produção, trocável em teste).
- atrito: (1) test_fail=1: a 1ª rodada do harness deu 18/22 por ordem de chaves (Q-2), ~3 min para achar no fonte do SDK. (2) um heredoc meu criou `mcpserver/` e `httpapi/` dentro de docs/communications/ por um cd que falhou; movi imediatamente para apps/go (nada do orquestrador foi tocado). (3) teste de /healthz < 50 ms com 8×2M: 0,6 ms sem -race; com -race o limite foi relaxado para 250 ms.

## F4 — adapters AWS
- início: 2026-12-16T01:13:24Z
- fim:    2026-12-16T01:16:04Z
- build_fail: 0
- test_fail: 2
- conformance: n/a (local segue 22/22; nada de AWS real)
- decisões: aws-sdk-go-v2 (core v1.51.0; dynamodb v1.76.1, s3vectors v1.21.1, bedrockruntime v1.66.1, config v1.34.1). Cada adapter declara uma interface mínima do cliente (API) para aceitar fakes. DynamoDB: Query no GSI category-index com paginator quando há categoria, Scan paginado completo sem categoria; decode com attributevalue TagKey=json (o domínio não ganha tags dynamodbav). S3 Vectors: QueryVectors topK + returnDistance + returnMetadata, score = 1 - distance. Bedrock: body {"inputText","dimensions","normalize":true} e checagem do nº de dims. Container: LoadDefaultConfig uma vez, transporte HTTP com MaxIdleConnsPerHost=128 (o environment empilha até 128). Conferido: binário em APP_MODE=aws sobe em ~2 ms sem rede e /meta mostra dynamodb/s3vectors/bedrock; sem PRODUCTS_TABLE etc. sai com exit 1 e mensagem listando as vars.
- atrito: test_fail=2 no adapter S3 Vectors: `document.NewLazyDocument(...).UnmarshalSmithyDocument` falha para qualquer destino (struct e map: o marshaler lazy do SDK decodifica em `&v` local). Troquei para `MarshalSmithyDocument()` + encoding/json, que funciona com o documento lazy (teste) e com o documento da resposta real. ~4 min.

## F5 — empacotamento + infra do app
- início: 2026-12-16T01:16:04Z
- fim:    2026-12-16T01:18:05Z
- build_fail: 0
- test_fail: 0
- conformance: 22/22 (re-rodado após voltar o Out tipado)
- decisões: build-linux com CGO_ENABLED=0 GOOS=linux GOARCH=arm64 -trimpath -buildvcs=false -ldflags "-s -w" → ELF aarch64 estático, stripped. pack.sh audita modo -rwxr-xr-x no zipinfo, conteúdo exato (index.js, bin/, bin/server), `file` (ELF aarch64 static) e `cmp` do launcher. infra/: bucket de código próprio (versionado, SSE AES256, public access block, force_destroy para o destroy não travar em versões antigas), policy só para lambda.amazonaws.com com SourceArn `<fn>/revision/*`, role com AWSLambdaBasicExecutionRole + inline só leitura (GetItem/Query/Scan na tabela e índices, QueryVectors/GetVectors no índice, InvokeModel no ARN do Titan v2), revision nodejs24.x com create_before_destroy, endpoint HomeRegion/ApplicationManaged/LatestRevision, validação max_environments >= 2. `make validate` = init -backend=false + fmt -check + validate.
- validate sem o state do shared: funciona (validate não lê data source) e funciona até sem o zip (filemd5 não é avaliado no validate). plan/apply exigem infra/shared aplicado e make pack antes.
- atrito: nenhum de cross-compile (Go puro, zero ajuste). 
- atrito_harness (Q-2, causado pelo harness, conta separado): detectar no fonte do SDK, workaround com Out=any, registrar Q-2 e depois reverter para Out tipado ≈ 6 min de parede (01:11→01:13 workaround; 01:16→01:17 revert + re-rodar harness), 1 test_fail (contado na F3).

## F6 — métricas de desenvolvimento
- início: 2026-12-16T01:18:05Z
- fim:    2026-12-16T01:20:42Z
- build_fail: 0
- test_fail: 0
- conformance: 22/22 (rodada final)
- decisões: METRICS.md com D1, D3, D4, D8–D13 e L1–L4; README completo. D9/D10 por scripts/bench-build.sh (GOCACHE temporário vazio, módulos já baixados). L1–L4 medidos com um script descartável no scratchpad (spawn direto do binário, ps -o rss, 2 clientes por 10 s), com GOMAXPROCS=2 para imitar o box de 2 vCPU. `go mod tidy` corrigiu as deps AWS que estavam como indirect.
- números: build limpo 9,7–10,0 s; incremental 0,6–1,0 s; make test 2,9 s; binário 12,6 MB; zip 4,3 MB; 7 deps diretas / 34 módulos; init_ms ~3 ms; RSS ocioso ~17 MB; pico 21 MB com 64×200k; 1.828 req/s de price_simulation 200k com 2 clientes.
- atrito: nenhum.
- total F0–F6: 01:04:59 → 01:20:42 = 15m43s; build_fail 0; test_fail 4.

## F7 — deploy e conformidade na AWS
- passo 1 (`make check-aws`): início 2026-12-16T04:56:52Z, fim 2026-12-16T04:56:56Z — ok (`roger-labs`, `us-east-1`).
- passo 2a (`make shared-up`): início 2026-12-16T04:57:01Z, fim 2026-12-16T04:57:51Z — ok (5 recursos criados: DynamoDB `mcp-lang-exp-products`, S3 Vectors bucket/index, token).
- passo 2b (`make seed`): início 2026-12-16T04:57:56Z, fim 2026-12-16T04:58:14Z — ok (500 produtos, 32 vetores 256 dims; check `'turn food waste into fertilizer'`: `[('k-028', 0.3202), ('k-025', 0.1655), ('k-026', 0.1611)]`).
- passo 3a (`make -C apps/go deploy`): início 2026-12-16T04:58:27Z, fim 2026-12-16T04:58:55Z — ok (13 recursos criados: `mcp-lang-exp-go`).
- passo 3b (`make -C apps/go smoke-aws`): início 2026-12-16T04:59:00Z, fim 2026-12-16T04:59:04Z — ok (`/healthz` 200 `x-lang: go`, cold start ~2,78 s; `tools/list` 5 tools).
- passo 4 (`make conformance-aws APP=go`): início 2026-12-16T04:59:10Z, fim 2026-12-16T04:59:22Z — **19/21** (`results/conformance-go-aws.json`). C01–C18 e C21 passaram (DynamoDB, S3 Vectors, Bedrock Titan v2 e `price_simulation` validados na AWS). C19 (`TypeError` sobre `r.data` `undefined`) e C20 (`status 429`) falharam por 429 de borda da plataforma AWS nos bursts frios de 32 e 20 requisições simultâneas com `max_environments = 2`; zero 429 ou erro nos logs da aplicação Go (`init_ms`: `4.25 ms` no 1º boot e `4.871 ms` no 2º boot). Registrado em `questions.md` (Q-3).
- passo 5: shared (`infra/shared`) e app Go (`mcp-lang-exp-go`) mantidos no ar, sem destroy.
- encerramento parcial F7: 2026-12-16T05:00:32Z (`state: blocked` aguardando orientação sobre Q-3).

## F8 — carga baixa (go × rust)
- início F8: 2026-12-16T06:26:24Z
- `go`: `probe` 2026-12-16T06:26:24Z → 2026-12-16T06:26:31Z (`ok=4/8`, `Platform.EndpointMaxEnvThrottle=4`, 2 envs × `in_flight=2`).
  - `soak-busy`: 2026-12-16T06:26:39Z → 2026-12-16T06:28:10Z (`fail=0` em todos os degraus 4/8/16/32; `packed=32` em 1 env no degrau 32).
  - `soak-search`: 2026-12-16T06:28:17Z → 2026-12-16T06:29:25Z (`fail=0` em 4/8/16; `rps=89.2` no degrau 16 em 1 env).
  - `soak-cpu`: 2026-12-16T06:29:31Z → 2026-12-16T06:31:02Z (`fail=0` em 2/4/8/16; `rps=100.7` no degrau 16).
  - `soak-knowledge`: 2026-12-16T06:31:08Z → 2026-12-16T06:31:54Z (`fail=0` em 2/4; `rps=12.3` no degrau 4).
  - janela total `go`: 2026-12-16T06:26:24Z → 2026-12-16T06:31:54Z. Pausa de 2 min antes do `rust`.
- `rust`: `probe` 2026-12-16T06:34:06Z → 2026-12-16T06:34:12Z (`ok=4/8`, `Platform.EndpointMaxEnvThrottle=4`, 2 envs × `in_flight=2`).
  - `soak-busy`: 2026-12-16T06:34:17Z → 2026-12-16T06:35:49Z (`fail=0` em 4/8/16/32; `packed=32` em 1 env no degrau 32).
  - `soak-search`: 2026-12-16T06:35:54Z → 2026-12-16T06:37:02Z (`fail=0` em 4/8/16; `rps=97.7` no degrau 16).
  - `soak-cpu`: 2026-12-16T06:37:07Z → 2026-12-16T06:38:38Z (`fail=0` em 2/4/8/16; `rps=102.2` no degrau 16).
  - `soak-knowledge`: 2026-12-16T06:38:43Z → 2026-12-16T06:39:29Z (`fail=0` em 2/4; `rps=12.7` no degrau 4).
  - janela total `rust`: 2026-12-16T06:34:06Z → 2026-12-16T06:39:29Z.
- CloudWatch (`AWS/Lambda/Web`, só leitura): `EnvironmentCPUTime` total `30,974 s` (Go) vs `16,132 s` (Rust); `EnvironmentMaxMemoryUsage` `214 MB` (Go) vs `220 MB` (Rust); `EnvironmentConcurrentRequests` max `32` (ambos). `soak-cpu` bruto nos buckets sobrepostos: `6,80 ms/req` (Go) vs `3,75 ms/req` (Rust).
- resumo salvo em `results/F8-resumo.md`; fim F8: 2026-12-16T06:42:55Z.
