# Plano — agente Go (`apps/go`)

Leia antes, nesta ordem: `../00-plano-geral.md`, `../01-contrato-mcp.md`, `../04-interface-app.md`, `../02-plano-de-testes.md`, `../03-metricas.md`, `../../communications/PROTOCOLO.md`.

## Toolchain (já instalado na máquina)

Go **1.26.2** darwin/arm64. Alvo: `CGO_ENABLED=0 GOOS=linux GOARCH=arm64`. Antes de escrever Go, invoque a skill `modern-go-guidelines:use-modern-go` (se estiver disponível para você) e siga as orientações para a versão do `go.mod`.

## Stack sugerida (confirme versões atuais e registre no README)

| peça | escolha | por quê |
| --- | --- | --- |
| HTTP | `net/http` da stdlib (roteamento por padrão `METHOD /path`) | zero dependência; o servidor é goroutine por conexão |
| MCP | SDK oficial `github.com/modelcontextprotocol/go-sdk` (`mcp` package) | `mcp.NewStreamableHTTPHandler(…, &mcp.StreamableHTTPOptions{Stateless: true, JSONResponse: true})`, `mcp.AddTool` tipado com schema gerado da struct. **Confirme a API real com `go doc`**; o nome dos campos muda entre versões |
| AWS | `aws-sdk-go-v2`: `config`, `service/dynamodb`, `service/s3vectors`, `service/bedrockruntime` | clientes criados uma vez no container |
| Log | `log/slog` com `JSONHandler` no stdout | campos extras são aceitos; os do contrato são obrigatórios |
| Testes | `testing` + `net/http/httptest`; `go test -race` | |

Sem framework de DI: o container é uma struct montada à mão em `internal/container`. Se você achar que um gerador (wire, fx) compensa, registre a decisão e por quê. A expectativa é que não compense.

## Layout

```
apps/go/
  go.mod                       module github.com/rogerfelipe/mcp-lang-exp/apps/go
  cmd/server/main.go           lê config, monta o container, sobe o servidor, trata SIGTERM
  internal/domain/             entidades, tokenizer, filtro, simulação, embedder de hashing, erros (só stdlib)
  internal/ports/              interfaces de saída: ProductRepository, VectorStore, Embedder
  internal/application/        use cases: SearchProducts, GetProduct, SearchKnowledge, PriceSimulation, RuntimeInfo
  internal/adapters/inbound/httpapi/    router, middleware (auth, instrumentação, recover, log), healthz/meta/busy/fail
  internal/adapters/inbound/mcpserver/  registro das 5 tools → use cases
  internal/adapters/outbound/memory/    repositório e vector store em memória (carrega o seed)
  internal/adapters/outbound/dynamo/    ProductRepository DynamoDB
  internal/adapters/outbound/s3vectors/ VectorStore S3 Vectors
  internal/adapters/outbound/bedrock/   Embedder Titan v2
  internal/adapters/outbound/hashembed/ Embedder de hashing (embrulha a função do domínio)
  internal/config/             env → struct Config validada
  internal/container/          composition root (DI)
  internal/runtimeinfo/        boot_id, contadores atômicos, rss, uptime
  internal/archtest/           teste que falha se domain/application importarem pacote proibido
  scripts/pack.sh
  infra/
```

O **teste de arquitetura** (`internal/archtest`) usa `go/build` ou `golang.org/x/tools/go/packages` para listar os imports de `internal/domain` (só stdlib) e de `internal/application` (stdlib + domain + ports). Em Go essa regra não é imposta pelo compilador, então o teste a impõe.

## Pontos de atenção específicos de Go

1. **Panic**: `net/http` recupera panic no handler e **derruba a conexão** em vez de devolver 500. O contrato exige `500 {"error":"internal error"}`, então use um middleware de `recover` próprio. Panic em goroutine solta derruba o processo inteiro e, com ele, todas as requests do environment. Não crie goroutines sem `recover`.
2. `GOMAXPROCS` respeita a cota de CPU do cgroup desde o Go 1.25. Não force um valor. Registre no `runtime_info` o que ficou.
3. `/busy` com `time.Sleep` está certo em Go (goroutine barata). `price_simulation` é CPU pura e o scheduler preemptivo dá conta; mesmo assim teste que `/healthz` responde em < 50 ms enquanto 8 simulações de 2M iterações rodam.
4. Aritmética `uint64` com wrap é nativa em Go. Cuidado ao converter para `int` na saída JSON.
5. `in_flight` com `atomic.Int64`; `peak` com loop de CAS.
6. RSS: `/proc/self/statm` (páginas × `os.Getpagesize()`) no Linux; no macOS devolva 0 ou use `syscall.Getrusage` (é o máximo, não o atual; documente).
7. Vector store em memória: embeddings como `[]float32` com inteiros exatos; cosseno em `float64` para bater com a referência.
8. Build: `-trimpath -ldflags="-s -w" -buildvcs=false`. Confira com `file` que saiu `statically linked`.

## Fases (registre início e fim de cada uma no `journal.md`)

- **F0 setup**: `go mod init`, Makefile com todos os alvos (os de AWS podem ser stub até a F5), README esqueleto, `make build` e `make test` rodando vazios.
- **F1 domínio**: tokenizer, FNV-1a, embedder de hashing, filtro e ordenação, simulação. Testes com os golden do contrato e do plano de testes.
- **F2 aplicação + DI**: ports, use cases, adapters de memória, config, container, teste de arquitetura.
- **F3 entrada**: MCP stateless + HTTP + middleware + shutdown gracioso. `make run-local` em uma aba e `make conformance-local` com **100 %**. Se um caso do harness parecer errado, registre em `questions.md` e não altere o harness.
- **F4 AWS**: adapters DynamoDB, S3 Vectors e Bedrock atrás das ports, testados com fakes. Sem chamar a AWS de verdade.
- **F5 pacote + infra**: `build-linux`, `pack`, `infra/`, `make validate` (`tofu init -backend=false` + `validate` funciona sem o state do shared? Se não funcionar, registre como resolveu). **Não rode `plan`, `apply` nem `deploy`.**
- **F6 métricas**: `METRICS.md` preenchido (D1, D3, D4, D8–D13, L1–L4).

Ao terminar a F6: `status.md` com `state: gate` e um resumo. Pare e devolva o resultado.
