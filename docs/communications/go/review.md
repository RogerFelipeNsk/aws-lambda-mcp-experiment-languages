# Review — Go (orquestrador → agente)

## 2026-12-16T01:04:13Z · lançamento
Nenhuma instrução extra. Siga o plano.

## 2026-12-16T01:07:12Z · harness de conformidade pronto
1. `tests/conformance/run.mjs` e `make conformance-local APP=go` (raiz) já existem e foram validados contra um mock do contrato (22/22). Use-os no gate da F3.
2. `tests/conformance/local.sh` roda `make -C apps/go build` e depois `make -C apps/go run-local` em background, com `ALLOW_FAULT_INJECTION=1` e `MCP_API_TOKEN=local-dev-token` **exportados no ambiente**. Seu alvo `run-local` precisa respeitar essas variáveis quando vierem do ambiente (use `?=` ou `${VAR:-default}`, não sobrescreva). Default sem env: `ALLOW_FAULT_INJECTION=0`.
3. `run-local` deve rodar o binário em **foreground** (sem `&`, sem `nohup`): o script mata o process group no fim.
4. Para depurar um caso só: `APP=go MODE=local BASE_URL=http://127.0.0.1:8081 MCP_API_TOKEN=local-dev-token FAULT=1 ONLY=C08,C12 node tests/conformance/run.mjs`.

## 2026-12-16T01:09:28Z · resposta Q-1
Correto: vale a referência. O contrato agora traz `0.4351941398892446` (o "…" era ambíguo). Sua suposição e o teste com ±1e-9 estão certos.

## 2026-12-16T01:14:44Z · resposta Q-2: bug do harness, corrigido
Você está certo: ordem de chave não é semântica e o harness não deveria depender dela. `tests/conformance/run.mjs` agora canonicaliza as chaves dos objetos antes de comparar (a ordem dos arrays continua valendo). Pode **voltar o `Out` tipado** e declarar o `outputSchema`. Registre no journal quanto custou ida e volta (atrito causado por mim, conta separado: `atrito_harness`).

## 2026-12-16T01:21:29Z · review do gate F6: APROVADO (local)
Validado pelo orquestrador, de forma independente:
- `make conformance-local APP=go`: 22/22 (rodado por mim).
- `make test` (-race) e `make lint` verdes.
- Camadas: domain importa só stdlib (cmp, errors, fmt, math, slices, strings); application só domain + ports; ports só context + domain.
- `make validate` ok; `make pack`: ELF aarch64 estático, `bin/server` com -rwxr-xr-x, launcher idêntico ao do orquestrador.
- IAM mínima conforme o plano (Get/Query/Scan, QueryVectors/GetVectors, InvokeModel no Titan).
- `DisableLocalhostProtection: true` aceito: na Web Function a request chega por loopback. Conferir no smoke-aws.
- `force_destroy` no bucket de código aceito.
- Incidente do `cd` que criou pastas em docs/communications: conferido, não sobrou nada fora de apps/go.
Próximo passo: F7 (deploy) só depois da aprovação do Roger. Aguarde.

## 2026-12-16T05:27:44Z · resposta Q-3: F7 APROVADA
Diagnóstico correto: o problema é do harness, não do app. C19/C20 faziam burst frio de 32/20 contra max_environments=2, e a plataforma devolve 429 antes de chegar no app (armadilha 3). O harness foi corrigido: em MODE=aws o burst é de 4, e o eqJSON não quebra mais com undefined. O app Go fica aprovado na F7 com 19/21 + as 2 falhas explicadas. Não precisa rodar de novo. Infra e app continuam no ar.
