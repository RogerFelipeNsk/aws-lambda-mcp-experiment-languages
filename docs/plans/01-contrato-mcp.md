# Contrato — MCP server (igual em todas as linguagens)

Fonte da verdade do comportamento. A implementação de referência executável está em `tests/conformance/lib/reference.mjs`. Se este texto e a referência divergirem, **a referência ganha** e o agente registra a divergência em `questions.md`.

## 1. Processo

| item | valor |
| --- | --- |
| endereço | `AWS_LAMBDA_HTTP_ENDPOINT` (`host:port`). Se vazio, `0.0.0.0:$PORT`; se `PORT` vazio, `127.0.0.1:8080` |
| startup | escutar em < 10 s (alvo: < 300 ms em `APP_MODE=local`) |
| shutdown | SIGTERM/SIGINT: parar de aceitar, drenar em voo por até 800 ms, sair 0 |
| `boot_id` | UUID v4 (ou 16 hex aleatórios) gerado **uma vez** no boot |
| log | JSON por linha no stdout (seção 6) |

### Variáveis de ambiente

| var | default | uso |
| --- | --- | --- |
| `APP_MODE` | `local` | `local` = memória + hashing; `aws` = DynamoDB + S3 Vectors + Bedrock |
| `SEED_DIR` | `../../data/seed` | só `local`: diretório com `products.json` e `knowledge.json` |
| `MCP_API_TOKEN` | **obrigatória** | token Bearer. Sem ela o processo **não sobe** (log de erro, exit 1) |
| `PRODUCTS_TABLE` | — | `aws`: nome da tabela |
| `VECTOR_BUCKET` / `VECTOR_INDEX` | — | `aws`: S3 Vectors |
| `EMBEDDING_MODEL_ID` | `amazon.titan-embed-text-v2:0` | `aws` |
| `EMBEDDING_DIMENSIONS` | `256` | `aws` |
| `AWS_REGION` | (do runtime) | `aws` |
| `ALLOW_FAULT_INJECTION` | `0` | `1` libera `panic` e `crash` em `/fail` |
| `LOG_LEVEL` | `info` | |

Em `APP_MODE=aws` falta de config obrigatória = erro claro no boot, não no primeiro request.

## 2. Endpoints HTTP

| método e path | auth | resposta |
| --- | --- | --- |
| `POST /mcp` | Bearer | MCP Streamable HTTP (seção 3) |
| `GET /mcp`, `DELETE /mcp` | Bearer | `405` (stateless, sem stream de servidor) |
| `GET /healthz` | não | `200 {"ok":true}` |
| `GET /meta` | não | `200` com o mesmo objeto de `runtime_info` |
| `GET /busy?ms=N` | Bearer | dorme `N` ms (0–10000, default 200; fora → 400) sem bloquear thread; `200 {"boot_id","in_flight","slept_ms"}` |
| `GET /fail?mode=http500` | Bearer | `500 {"error":"injected http500"}`; o processo vive |
| `GET /fail?mode=panic` | Bearer | se `ALLOW_FAULT_INJECTION=1`: **panic** dentro do handler. Esperado: o middleware recupera, responde `500 {"error":"internal error"}` e o processo **vive**. Se a flag estiver off: `403` |
| `GET /fail?mode=crash` | Bearer | se flag on: `exit(1)` imediato (sem drenar); senão `403` |
| qualquer outro | — | `404 {"error":"not found"}` |

Auth: header `Authorization: Bearer <MCP_API_TOKEN>`, comparação em **tempo constante**. Falhou → `401 {"error":"unauthorized"}` com `WWW-Authenticate: Bearer`.

### Headers de instrumentação (em **toda** resposta, inclusive 401/404/500)

| header | valor |
| --- | --- |
| `x-lang` | `go` / `rust` |
| `x-boot-id` | boot_id do processo |
| `x-in-flight` | requests em voo neste processo **no início** desta request (incluindo ela) |
| `x-peak-in-flight` | maior `in_flight` já visto pelo processo |

`in_flight` é um contador atômico: incrementa ao entrar no middleware e decrementa ao sair (inclusive em erro ou panic).

## 3. MCP

- Transporte **Streamable HTTP** (spec 2025-06-18 ou mais nova; anunciar a mais nova que o SDK suportar). Endpoint único `POST /mcp`.
- **Stateless**: não emitir nem exigir `Mcp-Session-Id`. `tools/list` e `tools/call` funcionam sem `initialize` anterior. `notifications/initialized` → `202`.
- Resposta: preferir `application/json`. Se o SDK só fizer SSE, `text/event-stream` com um evento `message` também é aceito pelo harness.
- `initialize` → `serverInfo.name = "mcp-products-<lang>"`, `serverInfo.version = "0.1.0"`, capability `tools`.
- Toda tool devolve **`structuredContent`** (objeto JSON da seção 4) **e** `content: [{"type":"text","text": <o mesmo JSON serializado>}]`. Declarar `outputSchema` é desejável.
- Argumento inválido (tipo errado, fora de faixa, obrigatório ausente): aceito como **JSON-RPC error `-32602`** **ou** como resultado com `isError: true`. O processo nunca cai por argumento ruim.
- Erro de negócio (ex.: produto não existe): resultado com `isError: true` e `content[0].text` contendo `not found`.
- Tool inexistente: JSON-RPC error (`-32602` ou `-32601`) ou `isError: true`.

## 4. Tools

### 4.1 Tokenizer (usado em `search_products` e no embedder de hashing)

1. lowercase ASCII;
2. separar em qualquer caractere fora de `[a-z0-9]`;
3. descartar tokens com menos de 2 caracteres;
4. descartar stopwords: `a an and are as at be by for from how in is it of on or the to with what do does can my i`;
5. manter ordem e duplicatas.

Exemplo: `"How do I return Wireless-Earbuds, 2x?"` → `["return","wireless","earbuds","2x"]`.

### 4.2 `search_products`

Entrada (todos opcionais):

| campo | tipo | regra |
| --- | --- | --- |
| `query` | string | tokenizada; cada token precisa ser **substring** do *haystack* |
| `category` | string | igualdade exata |
| `min_price_cents` / `max_price_cents` | integer ≥ 0 | inclusivos |
| `in_stock_only` | boolean | default `false`; `true` exige `stock > 0` |
| `limit` | integer 1–50 | default 10 |

Haystack = lowercase de `name + " " + description + " " + tags.join(" ") + " " + category`.

Ordenação: `price_cents` asc, depois `id` asc. `total_matched` conta **antes** do `limit`.

Saída:

```json
{"items":[{"id":"p-0200","name":"Orion Tent Pro","category":"outdoor","price_cents":3090,"currency":"BRL","stock":183,"rating":2.6}],"total_matched":42}
```

Adapter DynamoDB: com `category` usa `Query` no GSI `category-index` (PK `category`, SK `price_cents`); sem `category` usa `Scan` paginado completo. O filtro de texto, preço e estoque roda no domínio, igual ao local. Os dois modos devolvem o mesmo resultado para os mesmos dados.

### 4.3 `get_product`

Entrada `{ "id": string }` (obrigatório). Saída: o produto completo (todos os campos do seed, incluindo `description` e `tags`). Não existe → `isError: true`, texto contém `not found`.

### 4.4 `search_knowledge`

Entrada `{ "query": string (obrigatório, 1–500 chars), "top_k": integer 1–10 (default 5) }`.

Saída:

```json
{"items":[{"id":"k-001","title":"Standard shipping times","category":"shipping","score":0.3405,"snippet":"..."}],"embedder":"hashing"}
```

`snippet` = os primeiros 160 caracteres de `text`. Ordem: `score` desc, `id` asc. `embedder` = `hashing` ou `bedrock`.

**Embedder de hashing (local)**, que precisa bater com a referência:

1. texto do documento = `title + " " + text`; texto da query = a query;
2. para cada token (4.1): `h = FNV-1a 32` sobre os bytes (`h=0x811c9dc5; h^=b; h=(h*0x01000193) mod 2^32`);
3. `idx = h % 256`; `sinal = -1 se (h >> 31) == 1, senão +1`; `v[idx] += sinal` (vetor de inteiros);
4. `score = dot(q,d) / (sqrt(Σq²)·sqrt(Σd²))` em float64; norma zero → `0`.

Tolerância do harness no score: `1e-6`.

**AWS**: `bedrock-runtime InvokeModel` com `{"inputText": q, "dimensions": 256, "normalize": true}` → `QueryVectors` no S3 Vectors com `topK`, `returnMetadata=true`, `returnDistance=true`; `score = 1 - distance` (cosine). Metadados no vetor: `title`, `category`, `snippet` (não filtráveis).

### 4.5 `price_simulation` (CPU pura, só inteiros)

Entrada:

| campo | tipo | regra |
| --- | --- | --- |
| `product_id` | string | obrigatório; não existe → `isError` `not found` |
| `iterations` | integer | 1–5 000 000, default 100 000 |
| `seed` | integer | 0–9007199254740991, default 42 |

Algoritmo (aritmética `u64` com wrap; divisão inteira com floor):

```
state = seed
next():
  state = state + 0x9E3779B97F4A7C15
  z = state
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
  z = (z ^ (z >> 27)) * 0x94D049BB133111EB
  return z ^ (z >> 31)

para i em 0..iterations:
  r = next()
  discount_bps = r % 3001
  units        = ((r >> 32) % 100) + 1
  unit_price   = price_cents * (10000 - discount_bps) / 10000
  revenue      = unit_price * units
  total += revenue; min = min(min, revenue); max = max(max, revenue); checksum ^= r
```

Saída:

```json
{"product_id":"p-0001","iterations":100000,"seed":42,"total_revenue_cents":95750959896,"mean_revenue_cents":957509,"min_revenue_cents":15603,"max_revenue_cents":2228700,"checksum":"7aa70686f7b287ae"}
```

`mean = total / iterations` (inteiro). `checksum` = hex minúsculo com 16 dígitos.

**Golden values** (use nos testes unitários):

| price_cents | iterations | seed | total | mean | min | max | checksum |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 10000 | 1 | 0 | 257958 | 257958 | 257958 | 257958 | `e220a8397b1dcdaf` |
| 10000 | 10 | 42 | 4521836 | 452183 | 25698 | 951936 | `6fc003a061eb5326` |
| 22290 (p-0001) | 100000 | 42 | 95750959896 | 957509 | 15603 | 2228700 | `7aa70686f7b287ae` |

### 4.6 `runtime_info`

Entrada `{}`. Saída:

```json
{
  "lang": "go", "lang_version": "go1.26.2", "mcp_sdk": "github.com/modelcontextprotocol/go-sdk v1.x.y",
  "boot_id": "…", "pid": 7, "uptime_ms": 1234, "init_ms": 3.2,
  "in_flight": 1, "peak_in_flight": 12, "rss_bytes": 23456789,
  "app_mode": "local",
  "adapters": {"products": "memory", "vectors": "memory", "embedder": "hashing"}
}
```

`rss_bytes`: Linux lê `/proc/self/statm` ou `/proc/self/status` (`VmRSS`); no macOS, local, pode ser o melhor esforço ou `0`. `init_ms` = tempo de montagem do container (config + clientes + seed), em ms com fração.

## 5. Golden values de busca (seed atual)

| chamada | esperado |
| --- | --- |
| `search_products {"query":"zzzz"}` | `items: []`, `total_matched: 0` |
| `search_products {"category":"outdoor","max_price_cents":50000,"limit":3}` | ids `p-0200, p-0188, p-0198` |
| `search_knowledge {"query":"compost kitchen scraps","top_k":3}` (hashing) | `k-028` (0.4351941398892446), `k-016`, `k-010` |
| `search_knowledge {"query":"how long does shipping take","top_k":3}` (hashing) | `k-001`, `k-003`, `k-006` |

O harness calcula o resto a partir do seed com a referência.

## 6. Logs (JSON por linha, stdout)

Boot:

```json
{"msg":"boot","lang":"go","boot_id":"…","init_ms":3.2,"listen":"127.0.0.1:8080","app_mode":"local"}
```

Por request HTTP (no fim):

```json
{"msg":"http","ts":"2026-12-15T22:00:00.000Z","lang":"go","boot_id":"…","method":"POST","path":"/mcp","status":200,"duration_ms":1.84,"in_flight":3,"rss_bytes":23456789}
```

Por tool call (dentro do handler MCP):

```json
{"msg":"tool","lang":"go","boot_id":"…","tool":"price_simulation","duration_ms":12.7,"is_error":false}
```

Nunca logar o token nem o header `Authorization`.
