Agente **Rust**, retomando o experimento. Raiz: `.` (raiz deste repositório)

Sua F0–F6 foi aprovada (veja `docs/communications/rust/review.md`). Agora é a **F7: deploy e conformidade na AWS**.

**Autorização:** o Roger autorizou criar recursos na AWS **só** com o profile `roger-labs` em `us-east-1`, e **só** pelos alvos listados abaixo. Qualquer outra ação na AWS continua proibida.

## Pré-condição

A infra compartilhada e o seed já foram criados pelo agente Go. Confira com `tofu -chdir=infra/shared output products_table_name`. Se não houver state ou o output falhar: `state: blocked` e devolva. **Não** rode `shared-up` nem `seed`.

## Passos (registre início e fim de cada um no `journal.md`, seção "F7")

1. `make check-aws` na raiz. Se falhar: `state: blocked` e devolva.
2. Rode `make -C apps/rust deploy` e depois `make -C apps/rust smoke-aws`.
3. Rode `make conformance-aws APP=rust` na raiz. Esperado: 21/21 (C12a no lugar de C12; C22 não roda com a fault injection desligada).
   - Bugs do **seu app** você corrige em `apps/rust/` e faz o deploy de novo.
   - Se a falha for do harness, da infra compartilhada ou do seed, registre em `questions.md`, ponha `state: blocked` e devolva sem editar esses arquivos.
4. Confira o cold start em modo aws (o risco que você levantou do `rustls-native-certs`): o `init_ms` do log `boot` (`make -C apps/rust logs`) e o tempo do primeiro `/healthz` depois do deploy.
5. **Deixe no ar.** Não rode `destroy` nem `destroy-all`.

## Limites de custo

- No máximo 3 rodadas de `conformance-aws`.
- Sem teste de carga (`soak`, `peak`, `fault`, `probe`): isso é da F8 e precisa de outra autorização.
- Não habilite `allow_fault_injection`.

## Regras que continuam valendo

- Você pode **executar** alvos do Makefile da raiz, mas não pode editá-los. Só escreve em `apps/rust/` e em `docs/communications/rust/`.
- Não mexa em `apps/go/`, `infra/shared/` nem no seed. Sem commit, sem push, sem token, URL ou account id em arquivo (o journal pode citar o host do endpoint, que é público).

## Ao terminar

- No `status.md`: `phase: F7`, `state: gate`.
- No `METRICS.md`: o cold start na AWS (`init_ms` e o primeiro `/healthz`).
- Devolva um resumo curto: resultado da conformidade AWS, correções feitas, cold start e o que ficou no ar.
