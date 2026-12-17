# Catálogo de métricas

Cada métrica tem **quem coleta** e **como**. Métrica sem método de coleta não entra no relatório.

## A. Desenvolvimento

| id | métrica | coleta |
| --- | --- | --- |
| D1 | tempo de parede por fase (F0…F6) | agente registra `início`/`fim` UTC (`date -u +%FT%TZ`) no `journal.md` |
| D2 | esforço do agente: tokens, tool calls, duração | orquestrador copia o `usage` que o harness de agentes devolve a cada execução para `docs/communications/<lang>/usage.md` |
| D3 | ciclos de compilação que falharam, por fase | agente conta no journal (`build_fail: n`) |
| D4 | rodadas de teste vermelhas até ficar verde, por fase | agente conta no journal (`test_fail: n`) |
| D5 | perguntas e bloqueios | número de entradas em `questions.md` |
| D6 | retrabalho pedido no review | número de itens em `review.md` |
| D7 | linhas de código por camada (domain, application, adapters, container, testes) | `tools/metrics/code-stats.sh` (orquestrador) |
| D8 | dependências diretas e transitivas | Go: `go list -m all`; Rust: `cargo tree --prefix none -e normal` com dedupe |
| D9 | build limpo (release, linux/arm64) | `make bench-build` no app: `rm -rf` do cache do target + `time` |
| D10 | build incremental (1 linha alterada no domínio) | idem, tocando um arquivo do domínio |
| D11 | tempo de teste (`make test`) | `time` |
| D12 | tamanho do binário e do zip | `stat` do binário e do `dist/<lang>.zip` |
| D13 | atrito de cross-compile | texto livre no journal: o que quebrou e como resolveu |
| D14 | linhas de config e infra (Makefile, tofu) | `code-stats.sh` |

Viés declarado: os agentes são o mesmo modelo, com o mesmo plano. O que medimos é o custo **para um agente** produzir o mesmo contrato em cada linguagem, que é um proxy, não a velocidade de um time humano. O relatório diz isso.

## B. Execução (local, antes da AWS)

| id | métrica | coleta |
| --- | --- | --- |
| L1 | tempo até escutar (local) | `boot.init_ms` + harness mede do spawn ao primeiro `/healthz` 200 |
| L2 | RSS ocioso | `/meta.rss_bytes` (Linux) ou `ps -o rss` (macOS) |
| L3 | RSS sob 64 concorrentes de `price_simulation` | idem, durante o teste |
| L4 | throughput local de `price_simulation` 200k iter | `tests/load/local-cpu.mjs`: req/s com 2 workers |

## C. Execução (AWS)

| id | métrica | coleta |
| --- | --- | --- |
| R1 | cold start, revisão nova | `coldstart.mjs`: deploy até o 1º 200; `init_ms` do log `boot` |
| R2 | cold start depois de scale to zero | idem, depois de 15 min ociosos |
| R3 | latência p50/p95/p99 por tool e degrau | `soak.mjs` |
| R4 | máximo `in_flight` por `boot_id` sem 429 | `soak.mjs` |
| R5 | 429 da plataforma por degrau | `soak.mjs` (status + `lambda-web-error-type`) |
| R6 | CPU-ms por request | CloudWatch `EnvironmentCPUTime` / nº de requests da janela |
| R7 | memória cobrada | CloudWatch `EnvironmentMaxMemoryUsage` |
| R8 | RSS do binário | `rss_bytes` no log `http` |
| R9 | requests em voo perdidas por modo de falha | `fault.mjs` |
| R10 | custo por milhão (shape I/O e shape CPU) | fórmula do plano de testes + CloudWatch |

## D. Formato de saída

- Bruto: `results/*.json` (um arquivo por teste e linguagem).
- Por app: `apps/<lang>/METRICS.md` (D1–D14 e L1–L4, preenchido pelo agente na F6; D2 e D7 pelo orquestrador).
- Consolidado: `results/RELATORIO.md`, com tabela lado a lado e leitura.
