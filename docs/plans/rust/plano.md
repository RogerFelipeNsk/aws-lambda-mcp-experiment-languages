# Plano — agente Rust (`apps/rust`)

Leia antes, nesta ordem: `../00-plano-geral.md`, `../01-contrato-mcp.md`, `../04-interface-app.md`, `../02-plano-de-testes.md`, `../03-metricas.md`, `../../communications/PROTOCOLO.md`.

## Toolchain (já instalado na máquina)

Rust **1.100.1**, rustup com `aarch64-unknown-linux-gnu`. Também tem `zig 0.14.1` e Docker. **Não tem** `cargo-zigbuild` nem `cross`: instale o que escolher (`cargo install cargo-zigbuild` ou `rustup target add aarch64-unknown-linux-musl`) e registre o custo de tempo no journal (D13).

## Stack sugerida (confirme versões atuais em docs.rs e registre no README)

| peça | escolha | por quê |
| --- | --- | --- |
| HTTP | `axum` + `tokio` (multi-thread) + `tower-http` (`CatchPanicLayer`) | padrão de mercado; `CatchPanicLayer` transforma panic em 500 |
| MCP | SDK oficial `rmcp` (features de servidor + `transport-streamable-http-server` + macros) | `StreamableHttpService` montado no axum com **`stateful_mode: false`**. Confira no docs.rs se existe opção de resposta JSON; se só houver SSE, tudo bem, porque o harness aceita |
| Schema | `schemars` (o que o `rmcp` usar) | inputSchema e outputSchema das tools |
| AWS | `aws-config`, `aws-sdk-dynamodb`, `aws-sdk-s3vectors`, `aws-sdk-bedrockruntime` | com **rustls** (default dos SDKs); nada de OpenSSL |
| JSON | `serde`, `serde_json` | |
| Alocador | `mimalloc` se o alvo for musl | o malloc do musl é lento sob várias threads (armadilha conhecida) |

## Layout: workspace com crates (o compilador impõe as fronteiras)

```
apps/rust/
  Cargo.toml                 [workspace] + [profile.release]
  crates/domain/             entidades, tokenizer, filtro, simulação, embedder de hashing, erros. ZERO dependências externas (no máximo `thiserror`)
  crates/application/        ports (traits) + use cases. Depende só de domain (e de `async-trait` se você escolher)
  crates/adapters-memory/    repositório e vector store em memória (carrega o seed)
  crates/adapters-aws/       DynamoDB, S3 Vectors, Bedrock
  crates/adapters-http/      axum router, middleware (auth, instrumentação, log), healthz/meta/busy/fail, MCP (rmcp)
  crates/bootstrap/          bin `server`: config, container (DI), runtime info, main, SIGTERM
  scripts/pack.sh
  infra/
```

`domain` e `application` não podem ter `aws-*`, `axum`, `rmcp` ou `tokio` em `[dependencies]` (`tokio` só em `[dev-dependencies]`, se precisar). Um teste ou um passo do `make lint` confere isso com `cargo tree -p domain -e normal`.

## Pontos de atenção específicos de Rust

1. **`panic = "unwind"` explícito** no `[profile.release]`. Com `abort`, qualquer panic mata o processo e as até 128 requests do environment. Aplique `CatchPanicLayer` em todo o router, incluindo `/mcp`, e confira se o panic dentro de uma tool do `rmcp` também vira erro sem derrubar o processo. Isso é parte da medição.
2. **CPU no runtime async**: `price_simulation` com 5M iterações num worker do Tokio trava o worker. Com 2 vCPU, duas simulações param o servidor inteiro, `/healthz` incluído. Rode a simulação fora do event loop (`spawn_blocking`, ou um pool limitado por semáforo). Teste: `/healthz` responde em < 50 ms enquanto 8 simulações de 2M rodam. Registre a escolha e por quê.
3. Ports async com `dyn Trait`: `async fn` em trait não é *dyn-compatible* sem boxing. Escolha (`async-trait`, `Pin<Box<dyn Future>>`, generics no container) e registre o custo em atrito (D13).
4. Aritmética: `wrapping_add` e `wrapping_mul` em `u64`; em debug, `+` estoura e dá panic. Os testes de golden rodam em debug, então vão pegar isso.
5. `in_flight` com `AtomicI64`; `peak` com `fetch_max`.
6. RSS: `/proc/self/statm` no Linux; no macOS, 0 ou melhor esforço (documente).
7. Vector store em memória: `Vec<f32>` com inteiros exatos; cosseno em `f64`.
8. Cross-compile: prefira `aarch64-unknown-linux-musl` estático (via `cargo zigbuild` ou o linker do zig) + `mimalloc`. Se for `gnu`, fixe glibc ≤ 2.34 (`aarch64-unknown-linux-gnu.2.34` no zigbuild), porque o runtime Node 24 roda em Amazon Linux 2023. Confira com `file`.
9. Profile release: `opt-level = 3`, `lto = "thin"` ou `"fat"`, `codegen-units = 1`, `strip = true`. Meça o efeito de `lto` no tempo de build (D9) e registre.

## Fases (registre início e fim de cada uma no `journal.md`)

- **F0 setup**: workspace, Makefile com todos os alvos (os de AWS podem ser stub até a F5), README esqueleto, `make build` e `make test` rodando vazios.
- **F1 domínio**: tokenizer, FNV-1a, embedder de hashing, filtro e ordenação, simulação. Testes com os golden do contrato e do plano de testes.
- **F2 aplicação + DI**: ports, use cases, adapters de memória, config, container, checagem de dependências das crates.
- **F3 entrada**: MCP stateless + HTTP + middleware + shutdown gracioso. `make run-local` em uma aba e `make conformance-local` com **100 %**. Se um caso do harness parecer errado, registre em `questions.md` e não altere o harness.
- **F4 AWS**: adapters DynamoDB, S3 Vectors e Bedrock atrás das ports, testados com fakes. Sem chamar a AWS de verdade.
- **F5 pacote + infra**: `build-linux`, `pack`, `infra/`, `make validate`. **Não rode `plan`, `apply` nem `deploy`.**
- **F6 métricas**: `METRICS.md` preenchido (D1, D3, D4, D8–D13, L1–L4).

Ao terminar a F6: `status.md` com `state: gate` e um resumo. Pare e devolva o resultado.
