Agente **Go**, retomando o experimento. Raiz: `.` (raiz deste repositório)

Sua F0–F6 foi aprovada (veja `docs/communications/go/review.md`). Agora é a **F7: deploy e conformidade na AWS**. Você também fica com os pré-requisitos que seriam do orquestrador: o spike do launcher e a infra compartilhada.

**Autorização:** o Roger autorizou criar recursos na AWS **só** com o profile `roger-labs` em `us-east-1`, e **só** pelos alvos listados abaixo. Qualquer outra ação na AWS continua proibida.

## Passos (registre início e fim de cada um no `journal.md`, seção "F7")

1. `make check-aws` na raiz. Se falhar (credencial ou SSO expirados), ponha `state: blocked`, explique e devolva.
2. **Spike do launcher:**
   - rode `make -C spike/launcher-go deploy`, depois `make -C spike/launcher-go test`;
   - anote no journal: status do `/healthz`, o `/meta` (boot_id, ppid, rss, gomaxprocs) e o `x-in-flight` dos 8 `/busy`;
   - rode `make -C spike/launcher-go destroy` **sempre**, mesmo se o teste falhar;
   - se o binário não responder atrás do launcher: `state: blocked`, cole o `make -C spike/launcher-go logs` (antes do destroy) e devolva. Não tente o passo 3.
3. **Infra compartilhada e dados**, na raiz: rode `make shared-up` e depois `make seed`. Anote a linha `check` do seed (top-3 do "turn food waste into fertilizer").
4. **Deploy do Go:**
   - rode `make -C apps/go deploy` e depois `make -C apps/go smoke-aws`;
   - rode `make conformance-aws APP=go` na raiz. Esperado: 21/21 (C12a no lugar de C12; C22 não roda com a fault injection desligada).
   - Bugs do **seu app** você corrige em `apps/go/` e faz o deploy de novo. Se a falha for do harness, da infra compartilhada ou do seed, registre em `questions.md`, ponha `state: blocked` e devolva sem editar esses arquivos.
5. **Deixe no ar** a infra compartilhada e o app Go: o agente Rust depende do shared, e a carga vem depois. Não rode `destroy` nem `destroy-all`.

## Limites de custo

- No máximo 3 rodadas de `conformance-aws`.
- Sem teste de carga (`soak`, `peak`, `fault`, `probe`): isso é da F8 e precisa de outra autorização.
- Não habilite `allow_fault_injection`.

## Regras que continuam valendo

- Você pode **executar** alvos do Makefile da raiz e de `spike/`, mas não pode editá-los. Só escreve em `apps/go/` e em `docs/communications/go/`.
- Não mexa em `apps/rust/`. Sem commit, sem push, sem token, URL ou account id em arquivo (o journal pode citar o host do endpoint, que é público).

## Ao terminar

- No `status.md`: `phase: F7`, `state: gate`.
- No `METRICS.md`: o cold start do primeiro `/healthz` depois do deploy e o `init_ms` do log `boot` (`make -C apps/go logs`).
- Devolva um resumo curto: spike ok ou não, resultado do seed, resultado da conformidade AWS, correções feitas e o que ficou no ar.
