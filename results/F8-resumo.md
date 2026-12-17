# F8 — Resumo da carga baixa (Go × Rust)

- **Região / profile**: `us-east-1` / `roger-labs`
- **Janela `go`**: `2026-12-16T06:26:24Z` → `2026-12-16T06:31:54Z` (`mcp-lang-exp-go`)
- **Janela `rust`**: `2026-12-16T06:34:06Z` → `2026-12-16T06:39:29Z` (`mcp-lang-exp-rust`, após pausa de 2 min)
- **Regra de 429**: apenas o burst frio inicial de `probe` (8 simultâneos logo após o idle) teve 429 `Platform.EndpointMaxEnvThrottle` (4/8 em ambos os apps). Todos os degraus de `soak-*` rodaram com `fail=0` (0% de 429); nenhum degrau precisou ser pulado.

## 1. Resultados por teste e degrau (Go × Rust)

| Teste | Degrau | Go ok/fail | Go RPS | Go p50 / p95 / p99 (ms) | Go envs | Go max `in_flight`/env | Rust ok/fail | Rust RPS | Rust p50 / p95 / p99 (ms) | Rust envs | Rust max `in_flight`/env |
|---|---|---|---|---:|---:|---:|---|---:|---:|---:|---:|
| `probe` (`/busy?ms=500`) | n=8 (burst) | 4/4 | — | — (wall 3522.7 ms) | 2 | 2 | 4/4 | — | — (wall 3598.0 ms) | 2 | 2 |
| `soak-busy` (`sleep=400ms`, 20s) | n=4 | 142/0 | 7.0 | 559.3 / 569.9 / 895.7 | 2 | 3 | 142/0 | 6.9 | 559.6 / 570.1 / 900.2 | 2 | 2 |
| `soak-busy` | n=8 | 289/0 | 14.1 | 552.0 / 581.2 / 859.2 | 2 | 8 | 287/0 | 14.0 | 558.8 / 582.2 / 883.3 | 2 | 8 |
| `soak-busy` | n=16 | 567/0 | 27.6 | 559.3 / 611.0 / 881.7 | 1 | 16 | 579/0 | 28.2 | 551.2 / 573.4 / 857.0 | 1 | 16 |
| `soak-busy` | n=32 | 1138/0 | 55.4 | 554.5 / 639.6 / 896.7 | 1 | 32 | 1159/0 | 56.5 | 551.4 / 567.5 / 906.4 | 1 | 32 |
| `soak-search` (`search_products`, 20s) | n=4 | 463/0 | 23.1 | 169.2 / 180.3 / 509.7 | 1 | 4 | 487/0 | 24.2 | 160.1 / 179.6 / 480.0 | 1 | 4 |
| `soak-search` | n=8 | 902/0 | 44.9 | 171.6 / 201.2 / 467.4 | 1 | 8 | 961/0 | 47.7 | 160.7 / 198.1 / 257.6 | 1 | 7 |
| `soak-search` | n=16 | 1786/0 | 89.2 | 174.3 / 196.6 / 517.6 | 1 | 16 | 1970/0 | 97.7 | 159.7 / 174.3 / 220.4 | 1 | 8 |
| `soak-cpu` (`price_simulation` 200k, 20s) | n=2 | 220/0 | 11.0 | 171.2 / 219.1 / 505.1 | 1 | 2 | 251/0 | 12.5 | 151.2 / 173.3 / 463.0 | 1 | 2 |
| `soak-cpu` | n=4 | 466/0 | 23.2 | 161.4 / 199.0 / 291.4 | 1 | 4 | 503/0 | 25.1 | 152.3 / 169.4 / 445.4 | 1 | 4 |
| `soak-cpu` | n=8 | 993/0 | 49.4 | 158.5 / 177.5 / 481.5 | 1 | 6 | 1019/0 | 50.7 | 151.6 / 165.3 / 194.9 | 1 | 6 |
| `soak-cpu` | n=16 | 2029/0 | 100.7 | 151.9 / 169.5 / 205.4 | 1 | 8 | 2060/0 | 102.2 | 151.3 / 164.4 / 190.3 | 1 | 6 |
| `soak-knowledge` (`search_knowledge`, 20s) | n=2 | 121/0 | 6.0 | 319.7 / 369.7 / 713.6 | 1 | 2 | 123/0 | 6.1 | 318.6 / 369.9 / 652.6 | 1 | 2 |
| `soak-knowledge` | n=4 | 249/0 | 12.3 | 318.3 / 350.0 / 637.5 | 1 | 4 | 257/0 | 12.7 | 310.0 / 337.5 / 618.9 | 1 | 4 |

## 2. CloudWatch (`AWS/Lambda/Web`) e CPU-ms por request

| Métrica | Go (`mcp-lang-exp-go`) | Rust (`mcp-lang-exp-rust`) | Observações |
|---|---:|---:|---|
| **CPU-s total (`EnvironmentCPUTime` Sum)** | **30,974 s** (`30.974 ms`, buckets `06:26`–`06:37`) | **16,132 s** (`16.132 ms`, buckets `06:34`–`06:41`) | Inclui flush pós-teste até `06:37` (Go) e `06:41` (Rust). Apenas na janela imediata: `30,674 s` (Go `06:26`–`06:33`) vs `15,600 s` (Rust `06:34`–`06:39`). |
| **Memória máxima (`EnvironmentMaxMemoryUsage` Max)** | **214 MB** | **220 MB** | RSS reportado no `/meta` ao final da bateria: `29,7 MB` (Go) vs `31,4 MB` (Rust); a diferença até ~214–220 MB inclui o launcher Node e o runtime do environment. |
| **Concorrência máxima (`EnvironmentConcurrentRequests` Max)** | **32** | **32** | Bate com `packed=32` em `soak-busy` n=32. |
| **Requests ok totais na suíte** | **9.369** (`3.708` no `soak-cpu`) | **9.802** (`3.833` no `soak-cpu`) | Além de 5 chamadas `/meta` (1 por script). |
| **CPU-ms por request no `soak-cpu`** | **6,80 ms/req** (buckets `06:30`+`06:31`: `25.211 ms / 3.708`) | **3,75 ms/req** (buckets `06:37`+`06:39`: `14.363 ms / 3.833`) | Ver nota abaixo sobre granularidade de emissão do CloudWatch (~2 min). |

### Nota sobre os datapoints do CloudWatch (`period = 60 s`)
A plataforma Lambda Web Functions publica `EnvironmentCPUTime` em cadência aproximada de ~2 minutos (não emite a cada minuto fechado):
- **Go**: `06:26` (`380 ms`), `06:27` (`1.028 ms`), `06:28` (`3.184 ms`), `06:30` (`17.524 ms`), `06:31` (`7.687 ms`), `06:33` (`871 ms`), `06:35` (`153 ms`), `06:36` (`79 ms`), `06:37` (`68 ms`). Os buckets `06:30+06:31` (`25.211 ms`) cobrem o `soak-cpu` (`06:29:31Z`–`06:31:02Z`) com sobreposição parcial das bordas de `soak-search`/`soak-knowledge`.
- **Rust**: `06:34` (`344 ms`), `06:35` (`893 ms`), `06:37` (`7.734 ms`), `06:39` (`6.629 ms`), `06:41` (`532 ms`). Os buckets `06:37+06:39` (`14.363 ms`) cobrem `soak-cpu` (`06:37:07Z`–`06:38:38Z`) e também agregam parte de `soak-search` (`06:35:54Z`–`06:37:02Z`) e `soak-knowledge` (`06:38:43Z`–`06:39:29Z`), pois `06:36` e `06:38` não tiveram emissão própria.

## 3. Leitura rápida
- **Empilhamento e estabilidade**: ambos os apps empilharam até **32 em voo** em 1 environment com **0 erros** em todos os degraus de `soak-*` (apenas o burst frio do `probe` teve 4/8 `Platform.EndpointMaxEnvThrottle` nos dois).
- **Latência e vazão**: na carga baixa (`<= 16` em voo para `search`/`cpu`, `<= 4` para `knowledge`), as latências ficaram dominadas pelo RTT cliente–AWS (~150–170 ms por chamada), com Rust ligeiramente à frente em `soak-search` (`97,7` vs `89,2` RPS no n=16) e `soak-cpu` (`102,2` vs `100,7` RPS no n=16).
- **CPU e memória**: Rust consumiu **~48% menos CPU total** no CloudWatch (`16,132 s` contra `30,974 s` do Go, mesmo servindo 4,6% mais requests) e teve memória máxima ligeiramente maior (`220 MB` vs `214 MB`).
