# Journal — Rust


## F0 — setup
- início: 2026-12-16T01:04:56Z
- fim:    2026-12-16T01:06:21Z
- build_fail: 0
- test_fail: 0
- conformance: n/a
- decisões: workspace com 6 crates (domain, application, adapters-memory, adapters-aws, adapters-http, bootstrap); edition 2024; profile release com panic="unwind", lto="thin", codegen-units=1, strip. MCP via rmcp 3.15.0 (conferido no fonte: StreamableHttpServerConfig tem legacy_session_mode=false + json_response=true; allowed_hosts default só loopback, precisa ser desligado na AWS). Alvo linux: aarch64-unknown-linux-musl via cargo-zigbuild. `make lint` roda scripts/check-layers.sh (cargo tree) para impedir infra em domain/application.
- atrito: nenhum. Makefile e harness da raiz ainda não existem.

## F1 — domínio + ports
- início: 2026-12-16T01:06:30Z
- fim:    2026-12-16T01:08:28Z
- build_fail: 0
- test_fail: 0
- conformance: n/a
- decisões: domain com zero dependências (nem serde nem thiserror): tokenizer, FNV-1a/bucket/hash_embed/cosine, Product + ProductQuery::parse (validação de limit/preço) + search (filtro, ordenação preço+id, total antes do limit), KnowledgeQuery::parse + snippet + rank, simulate (splitmix64 com wrapping_*). 26 testes unitários, incluindo os 3 golden da simulação, FNV e buckets. Ports no crate application com `BoxFuture` escrito à mão (Pin<Box<dyn Future + Send>>), em vez de `async-trait`, para application continuar só com `domain`. Port extra `ComputePool` para tirar a simulação do event loop sem acoplar o use case ao tokio.
- atrito: nenhum; tudo compilou e passou na primeira rodada.

## F2 — aplicação + container + adapters de memória
- início: 2026-12-16T01:08:40Z
- fim:    2026-12-16T01:11:37Z
- build_fail: 0
- test_fail: 0
- conformance: n/a
- decisões: `App` (application) é a fachada dos 5 use cases, recebe as ports por `Arc<dyn …>`; validação de argumento antes do lookup (price_simulation com iterations=0 em id inexistente = erro de argumento). Adapters de memória: catálogo `Vec<Arc<Product>>` + índice por id (list devolve Arcs, sem clonar produto); vetores dos docs calculados uma vez na montagem. Mapeamento JSON->entidade fica no adapter (serde só lá). Config via `from_lookup` (testável sem mexer no env do processo); Debug da Config esconde o token. Container é o único que conhece implementações; `init_ms` medido nele. `TokioComputePool`: spawn_blocking + semáforo com 1 permissão por vCPU. boot_id = 16 bytes de /dev/urandom em hex (sem crate de rand/uuid). build.rs injeta versão do rustc e do rmcp (lida do Cargo.lock) em runtime_info. Golden de busca do contrato (seção 5) testados contra o seed real. 46 testes no total.
- atrito: nenhum. Testes dos use cases usam executor de 1 poll (Waker::noop) para não puxar tokio para application.

## F3 — adapter MCP + HTTP
- início: 2026-12-16T01:11:37Z
- fim:    2026-12-16T01:18:34Z
- build_fail: 0
- test_fail: 1
- conformance: 22/22 (primeira rodada já 22/22; repetida após refatoração, 22/22)
- decisões: rmcp 3.15 `StreamableHttpService` com `legacy_session_mode=false` (stateless, sem Mcp-Session-Id), `json_response=true` (application/json), `disable_allowed_hosts()` (o default só aceita Host loopback e quebraria na AWS; a proteção é o Bearer). O service recebe um `McpServer` pré-montado e clona por request (ToolRouter montado 1 vez). Tools devolvem `CallToolResult::structured` com DTOs serde e `outputSchema` declarado via `schema_for_output`. `serde_json/preserve_order` ligado porque o harness compara `JSON.stringify` (ordem das chaves). Erro de domínio: InvalidArgument -> JSON-RPC -32602; NotFound/Upstream -> isError. Cada tool passa por `guard_tool` (catch_unwind + log `tool`), então panic dentro de tool vira -32603 sem depender de onde o rmcp roda o future. Middleware de fora para dentro: instrument (guard RAII de in_flight, headers x-*, log http) -> CatchPanicLayer (500 internal error) -> auth (route_layer só em /mcp, /busy, /fail; comparação em tempo constante) -> handlers. GET/DELETE /mcp = 405. Shutdown: graceful do axum + prazo de 800 ms via select (testado: request de 300 ms drenou, de 3 s foi cortada, exit 0). Panic hook loga JSON. Testes de integração (7) com `oneshot` no router montado pelo container real: headers em 200/401/404/500, panic mantém boot_id e in_flight volta a 1, /busy 20x300ms < 1 s, 32 chamadas MCP concorrentes com peak > 1, /healthz < 50 ms com 8 simulações de 2M em andamento (2 workers).
- atrito: 1 teste vermelho meu: assumi que argumento de tipo errado (`limit:"x"`) viraria -32602, mas o rmcp devolve `isError: true` com "failed to deserialize parameters" (aceito pelo contrato). Ajustei o teste para aceitar os dois. 1 `make lint` vermelho por formatação (cargo fmt --check), não contado como build. Nenhum atrito com a API do rmcp 3.15: li o fonte em ~/.cargo/registry antes de escrever (config, macros, testes de structured output), o que evitou tentativa e erro.

## F4 — adapters AWS
- início: 2026-12-16T01:18:50Z
- fim:    2026-12-16T01:25:27Z
- build_fail: 0
- test_fail: 1
- conformance: 22/22 (rodado de novo depois de corrigir o run-local pedido no review: respeita MCP_API_TOKEN e ALLOW_FAULT_INJECTION do env, default 0, exec em foreground)
- decisões: crate adapters-aws com aws-config 1.x (behavior-version-latest), aws-sdk-dynamodb, aws-sdk-s3vectors 1.56, aws-sdk-bedrockruntime; clientes criados uma vez em `adapters_aws::build` a partir de uma única SdkConfig (chamado só pelo container). Cada serviço fica atrás de um trait fino (`DynamoApi`, `VectorQueryApi`, `ModelInvoker`) e o adapter é genérico nele: o que tem lógica (item->Product com L/SS de tags, N->i64/f64; paginação do Scan por LastEvaluatedKey; Query no GSI category-index; score = 1 - distance; metadados title/category/snippet; corpo do Titan {inputText,dimensions,normalize:true} e checagem de dimensão) é testado com fakes (8 testes). Erros do SDK com DisplayErrorContext -> DomainError::Upstream -> isError na tool. Container: teste `aws_mode_builds_without_network` (monta, adapters dynamodb/s3vectors/bedrock, validação de argumento antes de I/O). Boot real do binário com APP_MODE=aws escuta e responde /meta; sem PRODUCTS_TABLE/VECTOR_* sai com exit 1 e mensagem listando o que falta.
- atrito: 1 teste vermelho: minha substituição por script não casou porque o rustfmt tinha quebrado a linha do stub; o teste do container pegou na hora. Primeiro build com os 3 SDKs: 47 s (debug), release 1m41s. TLS dos SDKs = rustls + aws-lc-rs + rustls-native-certs; no macOS o init em modo aws dá ~137 ms (keychain); no Linux deve ler arquivo de CA. Medir na AWS (R1). aws-lc-sys é C e é o risco do cross-compile da F5.

## F5 — empacotamento + infra do app
- início: 2026-12-16T01:25:27Z
- fim:    2026-12-16T01:42:17Z
- build_fail: 0
- test_fail: 0
- conformance: 22/22 (rodado de novo com o binário final)
- decisões: alvo aarch64-unknown-linux-musl estático via cargo-zigbuild 0.25 + zig 0.14.1 do Homebrew; mimalloc como global_allocator só em target_env=musl. scripts/pack.sh audita: ELF aarch64 estático (`file`), bin/server -rwxr-xr-x (`zipinfo`), conteúdo exatamente {index.js, bin/server} (zip -D, sem entrada de diretório), index.js idêntico ao launcher (`cmp`). infra/: bucket de código próprio (versionado, privado, SSE, policy com aws:SourceArn da revision, force_destroy), role com GetItem/Query/Scan na tabela e índices, QueryVectors/GetVectors no índice, InvokeModel só no ARN do Titan, aws_lambdaweb_function + revision (nodejs24.x, create_before_destroy, depends_on policy) + endpoint (HomeRegion, ApplicationManaged, LatestRevision, max_environments com validação >= 2). Outputs endpoint_url/function_name/log_group. smoke-aws lê o token do state do shared (o app não reexporta o token). `make validate` ok na primeira. Teste extra (local, sem AWS): zip rodado dentro de public.ecr.aws/lambda/nodejs:24 (AL2023 arm64) via launcher: spawn 3.9 ms, RSS 17.6 MB, panic recuperado, SIGTERM repassado pelo launcher, drenagem e exit 0, CA bundle em /etc/pki presente.
- atrito (D13): instalar target musl 16 s + `cargo install cargo-zigbuild` 17 s. Cross-compile (incluindo aws-lc-sys em C e mimalloc) passou de primeira em 1m58s. Único tropeço: o cargo-zigbuild prefere `python3 -m ziglang` ao zig do PATH e pegou um ziglang 0.10 de um pacote Python (warning de linker em rcrt1.c, binário saiu ok); fixei CARGO_ZIGBUILD_PYTHON_PATH=/nonexistent e CARGO_ZIGBUILD_ZIG_PATH=zig no Makefile e refiz do zero. ~10 min. A janela da F5 inclui ~6 min do `make bench-build` com LTO_COMPARE=1 (3 builds limpos), cujos números vão para a F6. Medições de init em Docker oscilaram 2–107 ms por CPU disputada (o outro agente compila em paralelo): não usei como métrica.

## F6 — métricas de desenvolvimento
- início: 2026-12-16T01:42:30Z
- fim:    2026-12-16T01:43:26Z
- build_fail: 0
- test_fail: 0
- conformance: 22/22
- decisões: METRICS.md com D1, D3, D4, D8–D13 e L1–L4. D9 thin 96,1 s / off 98,2 s / fat 137,1 s (fat: binário 20 % menor); D10 44,9 s; D11 1,0 s quente; binário 14,4 MB, zip 6,1 MB; 15 deps diretas externas, 202 transitivas no binário. L1 init 0,7–0,9 ms e spawn->healthz 7,5–9 ms; L2 10,4 MB (macOS) / 17,6 MB (AL2023); L3 pico 12,5 MB; L4 2.512 req/s. `make lint`, `make test` (65), `make validate`, `make conformance-local` verdes no fim.
- atrito: nenhum novo. Q-1 registrada (script L4 do orquestrador não existe; usei um próprio).

## F7 — deploy e validação AWS
- Pré-condição: products_table_name disponível.
- check-aws início: 2026-12-16T05:38:15Z
- check-aws fim: 2026-12-16T05:38:22Z — sucesso com o profile e a região autorizados.
- deploy início: 2026-12-16T05:38:22Z — inspeção da persistência de state antes da execução.
- deploy fim: 2026-12-16T05:38:22Z — bloqueado: backend local gravaria state contendo identificadores e URL; o remote state shared também fornece outputs sensíveis. Nenhum deploy executado.
- deploy retomado início: 2026-12-16T05:55:01Z — state local autorizado no review.
- deploy fim: 2026-12-16T05:55:30Z — sucesso, 13 recursos criados.
- smoke-aws início: 2026-12-16T05:55:30Z.
- smoke-aws fim: 2026-12-16T05:55:37Z — sucesso; primeiro /healthz: 2,835738 s de tempo total HTTP.
- conformance-aws início: 2026-12-16T05:55:37Z.
- conformance-aws fim: 2026-12-16T05:55:53Z — 21/21.
- métricas de boot início: 2026-12-16T05:55:53Z.
- métricas de boot fim: 2026-12-16T05:56:01Z — init_ms 24,709 ms; primeiro /healthz 2,835738 s (tempo HTTP observado pelo cliente).
