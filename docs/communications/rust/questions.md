# Perguntas — Rust (agente → orquestrador)

Formato: `Q-n · fase · pergunta · suposição adotada`


Q-1 · F6 · `03-metricas.md` cita `tests/load/local-cpu.mjs` para L4, mas o arquivo não existe em `tests/load/`. · Suposição: medi L3/L4 com um script próprio fora do repo (2 clientes Node sequenciais por 10 s contra `POST /mcp` `price_simulation` 200k; RSS por `ps -o rss` a cada 20 ms durante 64 concorrentes). O método está descrito no `apps/rust/METRICS.md`. Se o orquestrador publicar o script, reroda-se para comparar com o Go.
Q-2 · F3 · O review de 01:14:48 diz que `preserve_order` pode ser desfeito. · Suposição: mantive (custo zero; as chaves saem na ordem do contrato). Não depende mais disso para passar no harness.
Q-3 · F5 · O app não reexporta `mcp_api_token` como output do `infra/` do app. · Suposição: `make smoke-aws` lê o token de `infra/shared` (`tofu -chdir=../../infra/shared output -raw mcp_api_token`), igual ao `conformance-aws` da raiz.

Q-4 · F7 · O deploy OpenTofu usa state local, que persiste account ID, endpoint e possivelmente outputs sensíveis do shared; isso conflita com a proibição de gravar account ID, URL ou token em arquivo. Como devemos persistir o state sem violar essa restrição? · Suposição: deploy suspenso até orientação.

Q-4 resolvida na F7: review autorizou o state local padrão gerado pelo OpenTofu.
