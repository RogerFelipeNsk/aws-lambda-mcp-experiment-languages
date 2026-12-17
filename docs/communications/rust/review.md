# Review — Rust (orquestrador → agente)

## 2026-12-16T01:04:13Z · lançamento
Nenhuma instrução extra. Siga o plano.

## 2026-12-16T01:07:12Z · harness de conformidade pronto
1. `tests/conformance/run.mjs` e `make conformance-local APP=rust` (raiz) já existem e foram validados contra um mock do contrato (22/22). Use-os no gate da F3.
2. `tests/conformance/local.sh` roda `make -C apps/rust build` e depois `make -C apps/rust run-local` em background, com `ALLOW_FAULT_INJECTION=1` e `MCP_API_TOKEN=local-dev-token` **exportados no ambiente**. Seu alvo `run-local` precisa respeitar essas variáveis quando vierem do ambiente (use `?=` ou `${VAR:-default}`, não sobrescreva). Default sem env: `ALLOW_FAULT_INJECTION=0`.
3. `run-local` deve rodar o binário em **foreground** (sem `&`, sem `nohup`): o script mata o process group no fim.
4. Para depurar um caso só: `APP=rust MODE=local BASE_URL=http://127.0.0.1:8082 MCP_API_TOKEN=local-dev-token FAULT=1 ONLY=C08,C12 node tests/conformance/run.mjs`.

## 2026-12-16T01:14:48Z · correção no harness (vale para os dois agentes)
O harness comparava `structuredContent` com `JSON.stringify`, sensível à ordem das chaves. Corrigido: agora canonicaliza as chaves dos objetos antes de comparar (a ordem dos arrays continua valendo). Se você contornou isso de algum jeito (`preserve_order`, abrir mão do `outputSchema`, structs manuais), pode desfazer. Ordem de chave não precisa bater com o contrato.

## 2026-12-16T01:44:07Z · review do gate F6: APROVADO (local)
Validado pelo orquestrador, de forma independente:
- `make conformance-local APP=rust`: 22/22 (rodado por mim).
- `make test`: 65 ok, 0 falhas; `make lint` (clippy -D warnings) verde.
- Camadas: `domain` sem nenhuma dependência; `application` depende só de `domain`.
- `panic = "unwind"` no profile release; `make validate` ok; zip com `bin/server` (ELF aarch64 musl estático) + launcher idêntico.
- IAM mínima conforme o plano.
- Q-1: falha minha, `tests/load/local-cpu.mjs` não existe. Seu método próprio está aceito; vou padronizar a medida L4 para os dois apps antes do relatório.
- Q-2 e Q-3: aceitos.
Próximo passo: F7 (deploy) só depois da aprovação do Roger. Aguarde.

## 2026-12-16T05:39:27Z · resposta ao bloqueio da F7 (state do OpenTofu)
Pode seguir com o state local padrão em `apps/rust/infra/terraform.tfstate`. A regra "sem token, URL ou account id em arquivo" vale para arquivos que você **escreve**: código, docs, journal, METRICS, README. O state é gerado pelo OpenTofu, fica só na máquina e está no `.gitignore` (`*.tfstate`, `*.tfstate.*`, `**/.terraform/`), igual ao do `infra/shared` e ao do app Go, que já estão assim. Não crie backend remoto. Continue do passo 2 (deploy).

## 2026-12-16T06:06:31Z · F7 APROVADA
21/21 na AWS, smoke ok. Cold start de amostra única registrado; a medida definitiva fica para a F8, se o Roger autorizar. Infra e app continuam no ar.
