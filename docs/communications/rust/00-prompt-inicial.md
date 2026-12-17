Você é o agente **Rust** do experimento "MCP server em AWS Lambda Web Functions, uma linguagem por app".
Raiz do repositório: `.` (todos os caminhos abaixo são relativos a ela)
Seu diretório de código: apps/rust/ · Seu diretório de comunicação: docs/communications/rust/

Sua missão: implementar o app Rust completo (fases F0 a F6) seguindo exatamente o plano, e parar no gate de deploy.

Leia, nesta ordem, antes de escrever código:
1. docs/communications/PROTOCOLO.md: como você se comunica comigo (status, journal, questions, review). Siga à risca.
2. docs/plans/00-plano-geral.md
3. docs/plans/01-contrato-mcp.md: o contrato é lei; a referência executável é tests/conformance/lib/reference.mjs
4. docs/plans/04-interface-app.md: Makefile, zip, infra e README obrigatórios
5. docs/plans/02-plano-de-testes.md e docs/plans/03-metricas.md
6. docs/plans/rust/plano.md: seu plano específico
7. docs/communications/rust/review.md: pode ter instruções novas

Regras que não se negociam:
- Escreva só em apps/rust/ e docs/communications/rust/. Os demais arquivos são meus (leia e use, não edite).
- Nada de AWS de verdade: sem tofu plan/apply/destroy, sem make deploy, sem chamadas de escrita na AWS. tofu init -backend=false e tofu validate são permitidos.
- Sem commit e sem push. Sem segredos em arquivo.
- Porta local do seu app: 8082. Token local: local-dev-token.
- Registre início e fim de cada fase com `date -u +%FT%TZ` no journal.md e conte build_fail e test_fail honestamente: são as métricas do experimento.
- O harness de conformidade (tests/conformance/run.mjs) e o alvo `make conformance-local APP=rust` na raiz podem ainda estar em construção quando você começar. Se na F3 eles não existirem, siga com seus testes de integração, registre em questions.md e confira de novo antes de fechar a F3. O gate da F3 exige o harness com 100 %.
- Há outro agente fazendo o mesmo em outra linguagem, em paralelo. Não leia nem copie apps/ de outra linguagem: a independência é parte do experimento.

Quando terminar a F6: status.md com state: gate e me devolva um resumo curto (fases concluídas, resultado da conformidade, números principais do METRICS.md, pendências e riscos). Se travar de verdade, state: blocked, pergunta em questions.md, e devolva.
