# Interface obrigatória de cada app (`apps/<lang>/`)

Tudo aqui é igual para Go e Rust, para que o `Makefile` da raiz e o harness tratem os apps do mesmo jeito.

## 1. Estrutura mínima

```
apps/<lang>/
  README.md        o que é, arquitetura (com mermaid), como rodar local, deploy, testes, decisões
  METRICS.md       métricas de desenvolvimento (template na seção 6)
  Makefile         alvos da seção 2
  infra/           OpenTofu do app (seção 4)
  scripts/pack.sh  monta dist/<lang>.zip
  …código…
```

`.gitignore` na raiz já cobre `dist/`, `target/`, `*.tfstate*`, `*.tfvars`, `.terraform/`.

## 2. Alvos do Makefile (nomes exatos)

| alvo | faz |
| --- | --- |
| `help` (default) | lista os alvos |
| `deps` | baixa dependências |
| `fmt` / `lint` | formatador e linter da linguagem (`gofmt`+`go vet`; `cargo fmt`+`cargo clippy -D warnings`) |
| `test` | todos os testes unitários e de integração do app |
| `build` | binário nativo para rodar local (`bin/` ou `target/`) |
| `run-local` | sobe em `APP_MODE=local`, `SEED_DIR=../../data/seed`, `MCP_API_TOKEN=local-dev-token`, porta **8081 (go)** / **8082 (rust)** |
| `conformance-local` | `make -C ../.. conformance-local APP=<lang>` (o harness é da raiz) |
| `build-linux` | binário release linux/arm64 estático |
| `pack` | `build-linux` + `scripts/pack.sh` → `dist/<lang>.zip` |
| `bench-build` | mede build limpo e incremental (D9, D10), imprime em segundos |
| `size` | tamanho do binário e do zip |
| `init` / `validate` / `plan` | OpenTofu em `infra/` |
| `deploy` | `pack` + `tofu apply -auto-approve` + `urls` — **só roda depois do gate de deploy** |
| `destroy` | `tofu destroy` |
| `urls` | imprime `endpoint_url` |
| `logs` | `aws logs tail` do log group, `--since 15m` |
| `smoke-aws` | `/healthz` + `tools/list` no endpoint |
| `clean` | apaga `dist/`, binários, `tfplan` |

Variáveis exportadas: `AWS_PROFILE ?= roger-labs`, `AWS_REGION ?= us-east-1`, `TF_VAR_aws_profile`, `TF_VAR_aws_region`. Credencial nunca vai no Makefile.

## 3. Zip (`dist/<lang>.zip`)

```
index.js      cópia de ../../shared/launcher/index.js (não editar a cópia)
bin/server    binário linux/arm64, modo 0755
```

Nada além disso (sem seed: em AWS os dados vêm do DynamoDB e do S3 Vectors). `scripts/pack.sh` precisa:

1. copiar o launcher e o binário para `dist/pack/`;
2. `chmod 0755 bin/server`;
3. `cd dist/pack && zip -qrX ../<lang>.zip .`;
4. conferir com `zipinfo` que `bin/server` saiu com `-rwxr-xr-x`, e falhar se não saiu;
5. conferir com `file` que é `ELF 64-bit LSB … ARM aarch64` e estático (ou só dependente de libc do AL2023, se for o caso declarado no README).

## 4. Infra do app (`apps/<lang>/infra`)

Lê o shared por `terraform_remote_state`:

```hcl
data "terraform_remote_state" "shared" {
  backend = "local"
  config  = { path = "${path.module}/../../../infra/shared/terraform.tfstate" }
}
```

Outputs do shared (estes nomes são contrato):

| output | uso |
| --- | --- |
| `project_name` | prefixo (`mcp-lang-exp`) |
| `aws_region` | região |
| `products_table_name`, `products_table_arn` | DynamoDB |
| `vector_bucket_name`, `vector_index_name`, `vector_index_arn` | S3 Vectors |
| `embedding_model_id`, `embedding_model_arn`, `embedding_dimensions` | Bedrock |
| `mcp_api_token` (sensitive) | env `MCP_API_TOKEN` |

Recursos do app (nomes com `${project_name}-<lang>`):

- `aws_s3_bucket` de código **do app** (versionado, privado, SSE AES256, public access block) + `aws_s3_object` do zip (`etag = filemd5`) + bucket policy liberando `s3:GetObject`/`GetObjectVersion` para `lambda.amazonaws.com` com `ArnLike aws:SourceArn = "${aws_lambdaweb_function.this.arn}/revision/*"`;
- `aws_iam_role` com assume role para `lambda.amazonaws.com`, `AWSLambdaBasicExecutionRole` e uma policy inline com **só**:
  - `dynamodb:GetItem`, `dynamodb:Query`, `dynamodb:Scan` na tabela e em `${table_arn}/index/*`;
  - `s3vectors:QueryVectors`, `s3vectors:GetVectors` no `vector_index_arn`;
  - `bedrock:InvokeModel` no `embedding_model_arn`;
- `aws_lambdaweb_function`, `aws_lambdaweb_function_revision` (runtime `nodejs24.x`, `create_before_destroy`, `depends_on` na bucket policy e na role policy) e `aws_lambdaweb_function_endpoint` (`HomeRegion`, `ApplicationManaged`, `LatestRevision`, `scaling_config.max_environments`).

Variáveis: `aws_profile`, `aws_region`, `max_environments` (2), `max_concurrency_per_environment` (128), `timeout_seconds` (30), `allow_fault_injection` (false), `zip_path` (`../dist/<lang>.zip`).

Env da revision: `APP_MODE=aws`, `MCP_API_TOKEN`, `PRODUCTS_TABLE`, `VECTOR_BUCKET`, `VECTOR_INDEX`, `EMBEDDING_MODEL_ID`, `EMBEDDING_DIMENSIONS`, `ALLOW_FAULT_INJECTION` (`"1"`/`"0"`), `LOG_LEVEL=info`.

Outputs: `endpoint_url` (com `https://`, ver o `locals` do repo anterior), `function_name`, `log_group` (`/aws/lambda/web/<function_name>`).

Referência funcional: `../aws-lambdas-multiple-requests-per-lambda/infra/{web_functions,iam,s3,outputs}.tf`. **Ler, não copiar cegamente**: lá o bucket era compartilhado e havia DynamoDB de escrita.

## 5. README do app

Seções: o que é · arquitetura (mermaid das camadas + árvore de pastas) · decisões e por quê (SDK MCP, DI, crates/pacotes, cross-compile) · rodar local · testes · empacotar · deploy/destroy · armadilhas encontradas · links para o contrato e o plano.

## 6. Template do `METRICS.md`

```markdown
# Métricas — <lang>

## Tempo por fase (D1)
| fase | início (UTC) | fim (UTC) | duração | build_fail (D3) | test_fail (D4) | notas |
|---|---|---|---|---|---|---|

## Build e artefato
| métrica | valor | como medi |
|---|---|---|
| build limpo release linux/arm64 (D9) | | |
| build incremental, 1 arquivo do domínio (D10) | | |
| make test (D11) | | |
| binário (D12) | | |
| zip (D12) | | |
| deps diretas / transitivas (D8) | | |

## Local (L1–L4)
| métrica | valor | como medi |
|---|---|---|

## Atrito (D13)
Texto livre: o que travou, quanto tempo custou, como resolveu.
```
