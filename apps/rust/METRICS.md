# Métricas — rust

Máquina: macOS arm64, 10 núcleos, rustc 1.100.1, cargo-zigbuild 0.25 + zig 0.14.1. O agente Go compilava em paralelo na mesma máquina, então os tempos de build têm ruído de CPU disputada.
D2 (esforço do agente) e D7/D14 (linhas por camada) ficam com o orquestrador.

## Tempo por fase (D1)

| fase | início (UTC) | fim (UTC) | duração | build_fail (D3) | test_fail (D4) | notas |
|---|---|---|---|---|---|---|
| F0 setup | 2026-12-16T01:04:56Z | 2026-12-16T01:06:21Z | 1m25s | 0 | 0 | workspace com 6 crates, Makefile, README esqueleto |
| F1 domínio + ports | 2026-12-16T01:06:30Z | 2026-12-16T01:08:28Z | 1m58s | 0 | 0 | 26 testes, os golden bateram de primeira |
| F2 aplicação + DI | 2026-12-16T01:08:40Z | 2026-12-16T01:11:37Z | 2m57s | 0 | 0 | use cases, adapters de memória, config, container |
| F3 MCP + HTTP | 2026-12-16T01:11:37Z | 2026-12-16T01:18:34Z | 6m57s | 0 | 1 | conformance 22/22 na 1ª rodada; o teste vermelho era expectativa minha (isError vs -32602) |
| F4 adapters AWS | 2026-12-16T01:18:50Z | 2026-12-16T01:25:27Z | 6m37s | 0 | 1 | substituição via script não casou; o teste do container pegou |
| F5 pacote + infra | 2026-12-16T01:25:27Z | 2026-12-16T01:42:17Z | 16m50s | 0 | 0 | inclui ~6 min de bench-build (3 builds limpos) e ~2 min de cross-compile |
| F6 métricas | 2026-12-16T01:42:30Z | 2026-12-16T01:43:26Z | 56s | 0 | 0 | METRICS.md; as medições rodaram dentro da janela da F5 |
| **total F0–F5** | | | **36m44s** | **0** | **2** | parede, de 01:04:56 a 01:42:17 (inclui intervalos entre fases) |

Fora dos contadores: 1 `make lint` vermelho por formatação (`cargo fmt --check`) na F3.

## Build e artefato

| métrica | valor | como medi |
|---|---|---|
| build limpo release linux/arm64 (D9), `lto="thin"` (o usado) | **96,1 s** | `make bench-build`: `rm -rf target/bench` + `cargo zigbuild --release --target aarch64-unknown-linux-musl`; crates já baixados (`cargo fetch`) |
| build limpo com `lto="off"` | 98,2 s (binário 13.672.568 B) | `LTO_COMPARE=1 make bench-build` (`CARGO_PROFILE_RELEASE_LTO=off`) |
| build limpo com `lto="fat"` | 137,1 s (binário 11.600.592 B) | idem, `lto=fat`: +41 s de build, binário 20 % menor que o thin |
| build incremental, 1 linha no domínio (D10) | **44,9 s** | `make bench-build`: acrescenta 1 linha em `crates/domain/src/simulation.rs` e recompila o release linux. Com `codegen-units=1` + LTO quase todo o codegen do binário é refeito |
| `make test` (D11) | **1,0 s** sem mudança; 7,4 s depois de alterar 1 arquivo do adapter HTTP | `time make test` (65 testes; o mais lento é `/healthz` sob 8 simulações de 2M, ~0,3 s) |
| binário linux/arm64 (D12) | **14.407.312 B** (13,7 MiB), estático, stripped | `make size` / `stat` |
| zip (D12) | **6.102.780 B** (5,8 MiB) | `make size`; conteúdo `index.js` + `bin/server` (0755) |
| binário local macOS (referência) | 14.600.624 B | `target/release/server` |
| deps diretas (D8) | **15** externas únicas (domain: 0, application: 0) | `cargo tree -p <crate> -e normal --depth 1` por crate, dedupe, sem crates do workspace |
| deps transitivas (D8) | **202** no binário (`-e normal`, alvo musl, dedupe); 247 pacotes no `Cargo.lock`; 404 com dev/build e todas as plataformas | `cargo tree -p bootstrap -e normal --prefix none --target aarch64-unknown-linux-musl \| sort -u` |
| custo de toolchain (D13) | `rustup target add aarch64-unknown-linux-musl` 16 s; `cargo install cargo-zigbuild --locked` 17 s | `date +%s` em volta |

Diretas por crate: adapters-memory (serde, serde_json); adapters-aws (aws-config, aws-sdk-dynamodb, aws-sdk-s3vectors, aws-sdk-bedrockruntime, aws-smithy-types, serde, serde_json); adapters-http (axum, rmcp, schemars, serde, serde_json, tokio, tokio-util, tower-http, futures); bootstrap (axum, tokio, tokio-util, serde_json, mimalloc só no musl).

## Local (L1–L4)

| métrica | valor | como medi |
|---|---|---|
| L1 tempo até escutar | **init_ms 0,7–0,9 ms**; spawn até 1º `/healthz` 200: **7,5–9,0 ms** (1ª amostra 26 ms, cache frio) | 5 amostras: script Node faz `spawn` do binário release macOS e pollinga `/healthz` a cada 1 ms; `init_ms` do log `boot` |
| L1 em `APP_MODE=aws` (sem rede) | init_ms ~137 ms no macOS (keychain do `rustls-native-certs`); 3,8–4,5 ms no AL2023 em Docker (mínimo) | log `boot`; no Docker a variação foi 2–107 ms por CPU disputada, então só o mínimo é indicativo |
| L2 RSS ocioso | **10,4 MB** (macOS); **17,6 MB** no AL2023 arm64 (Docker, musl + mimalloc, via launcher) | `ps -o rss` no macOS; `/meta.rss_bytes` (VmRSS) no Linux |
| L3 RSS sob 64 `price_simulation` concorrentes (200k) | **pico 12,5 MB** (macOS); as 64 terminaram em 51,7 ms de parede | `ps -o rss` a cada 20 ms durante a rajada |
| L4 throughput `price_simulation` 200k, 2 workers | **2.512 req/s**; p50 0,77 ms, p95 0,90 ms, p99 1,06 ms (25.122 requests em 10 s) | 2 clientes Node sequenciais por 10 s contra `POST /mcp`. Limitado pelo cliente/ida e volta: o semáforo do compute pool tem 10 permissões nesta máquina (1 por núcleo); na AWS serão 2 |

Conformidade local: **22/22** (`results/conformance-rust-local.json`).

## Atrito (D13)

- **rmcp 3.15**: a versão é mais nova que o meu conhecimento prévio, então li o fonte em `~/.cargo/registry` antes de escrever (config do `StreamableHttpService`, macros `#[tool]`, testes de structured output e de JSON response). Custou alguns minutos e evitou tentativa e erro: o adapter MCP compilou e passou 22/22 de primeira. Achados: `allowed_hosts` default só aceita loopback (precisa `disable_allowed_hosts()` na AWS) e erro de desserialização de argumento vira `isError`, não `-32602`.
- **Ports async com `dyn`**: `BoxFuture` escrito à mão em vez de `async-trait`. Custo: assinaturas com lifetime explícito (`fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, …>`) e `Box::pin(async move { … })` em cada impl. Nenhum erro de compilação por causa disso.
- **Cross-compile**: sem drama. musl + zig compilou aws-lc-sys (C) e mimalloc de primeira (1m58s). O único problema foi o `cargo-zigbuild` escolher um `ziglang` 0.10 de um pacote Python antes do zig 0.14 do PATH. Resolvido com duas variáveis de ambiente no Makefile, ~10 min contando o rebuild limpo.
- **Tempo de compilação** é o atrito dominante do Rust aqui: primeiro build com os 3 SDKs AWS 47 s (debug) e 1m41s (release local); build limpo linux 96 s; incremental release 45 s por causa de `codegen-units=1` + LTO. Para iterar usei `cargo test` em debug (1–8 s).
- **Medição local de init em Docker** é ruidosa com outro agente compilando ao lado; os números de cold start valem na AWS (R1/R2).

## AWS — F7

Primeiro /healthz após deploy: **2,835738 s** de tempo total medido pelo curl no cliente, incluindo rede e inicialização. Log do primeiro boot: **init_ms 24,709 ms**; platform initReport: **393 ms**. Amostra única: o init observado não mostrou o custo de ~137 ms visto no macOS, mas não isola o tempo do rustls-native-certs nem caracteriza sua variabilidade. Conformidade AWS: **21/21**.
