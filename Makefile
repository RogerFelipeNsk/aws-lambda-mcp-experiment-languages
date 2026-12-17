# Orquestra o experimento: apps/<lang>, infra compartilhada, seed, conformidade e carga.
# Uso: make <alvo> APP=go|rust|all   (sem alvo = help)
# Credenciais: AWS_PROFILE / SSO / ~/.aws. Nunca no Git.

.DEFAULT_GOAL := help

ROOT   := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
SHARED := $(ROOT)/infra/shared
TOFU_SHARED := tofu -chdir="$(SHARED)"
APPS   := go rust
APP    ?= all
SEL    := $(if $(filter all,$(APP)),$(APPS),$(APP))

export AWS_PROFILE ?= roger-labs
export AWS_REGION  ?= us-east-1
export TF_VAR_aws_profile ?= $(AWS_PROFILE)
export TF_VAR_aws_region  ?= $(AWS_REGION)

.PHONY: help status seed-generate test build pack size bench-build validate \
	conformance-local conformance-aws check-aws shared-init shared-up shared-down seed \
	deploy destroy urls destroy-all metrics clean

help: ## lista os alvos
	@echo "MCP em Lambda Web Functions, uma linguagem por app — make <alvo> APP=go|rust|all"
	@echo
	@awk 'BEGIN {FS = ":.*## "}; /^[a-zA-Z0-9_ -]+:.*## / {printf "  %-20s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@echo
	@echo "APP=$(APP)  AWS_PROFILE=$(AWS_PROFILE)  AWS_REGION=$(AWS_REGION)"

status: ## estado dos agentes (docs/communications/*/status.md)
	@for a in $(APPS); do echo "== $$a"; sed -n '2,5p' "$(ROOT)/docs/communications/$$a/status.md"; done

# --- por app (delegam para apps/<lang>/Makefile) ---

test build pack size bench-build validate: ## (por app) delega para apps/<lang>
	@for a in $(SEL); do echo "== $$a: $@"; $(MAKE) -C "$(ROOT)/apps/$$a" $@ || exit 1; done

conformance-local: ## sobe cada app local e roda o harness (tests/conformance)
	@for a in $(SEL); do echo "== $$a: conformance-local"; bash "$(ROOT)/tests/conformance/local.sh" $$a || exit 1; done

conformance-aws: ## harness contra o endpoint da AWS (depois do deploy)
	@for a in $(SEL); do \
	  url="$$(tofu -chdir="$(ROOT)/apps/$$a/infra" output -raw endpoint_url)"; \
	  tok="$$($(TOFU_SHARED) output -raw mcp_api_token)"; \
	  echo "== $$a: conformance-aws"; \
	  APP=$$a MODE=aws BASE_URL="$$url" MCP_API_TOKEN="$$tok" node "$(ROOT)/tests/conformance/run.mjs" || exit 1; \
	done

# --- seed ---

seed-generate: ## regera data/seed/products.json (deterministico)
	python3 -I "$(ROOT)/tools/seed/generate_products.py"

# --- AWS (só com aprovação: cria recursos que custam) ---

check-aws: ## sts get-caller-identity
	aws sts get-caller-identity --region "$(AWS_REGION)"

shared-init:
	$(TOFU_SHARED) init -input=false

shared-up: check-aws shared-init ## cria DynamoDB + S3 Vectors + token (infra/shared)
	$(TOFU_SHARED) apply -input=false -auto-approve

seed: ## carrega produtos no DynamoDB e embeddings Titan no S3 Vectors
	cd "$(ROOT)/tools/seed" && uv run --quiet seed_aws.py \
	  --table "$$($(TOFU_SHARED) output -raw products_table_name)" \
	  --vector-bucket "$$($(TOFU_SHARED) output -raw vector_bucket_name)" \
	  --vector-index "$$($(TOFU_SHARED) output -raw vector_index_name)" \
	  --model "$$($(TOFU_SHARED) output -raw embedding_model_id)" \
	  --dimensions "$$($(TOFU_SHARED) output -raw embedding_dimensions)"

deploy: ## deploy do(s) app(s): pack + tofu apply
	@for a in $(SEL); do echo "== $$a: deploy"; $(MAKE) -C "$(ROOT)/apps/$$a" deploy || exit 1; done

urls: ## endpoints no ar
	@for a in $(SEL); do printf "%-5s " $$a; tofu -chdir="$(ROOT)/apps/$$a/infra" output -raw endpoint_url 2>/dev/null || echo "(sem deploy)"; echo; done

destroy: ## destroy do(s) app(s)
	@for a in $(SEL); do echo "== $$a: destroy"; $(MAKE) -C "$(ROOT)/apps/$$a" destroy || exit 1; done

shared-down: ## destroy da infra compartilhada (depois dos apps)
	$(TOFU_SHARED) destroy -input=false -auto-approve

destroy-all: ## apps e depois shared: nada fica na conta
	@for a in $(APPS); do \
	  if [ -f "$(ROOT)/apps/$$a/infra/terraform.tfstate" ]; then \
	    echo "== $$a: destroy"; tofu -chdir="$(ROOT)/apps/$$a/infra" destroy -input=false -auto-approve || exit 1; \
	  fi; \
	done
	@if [ -f "$(SHARED)/terraform.tfstate" ]; then $(MAKE) shared-down; fi

# --- carga (AWS, um app por vez: APP=go ou APP=rust) ---
# BASE_URL vazio = endpoint do tofu output do app. Token vem do shared.
define LOAD
	@test "$(APP)" != "all" || { echo "carga roda um app por vez: APP=go ou APP=rust" >&2; exit 2; }
	@url="$(BASE_URL)"; [ -n "$$url" ] || url="$$(tofu -chdir="$(ROOT)/apps/$(APP)/infra" output -raw endpoint_url)"; \
	  tok="$(MCP_API_TOKEN)"; [ -n "$$tok" ] || tok="$$($(TOFU_SHARED) output -raw mcp_api_token)"; \
	  APP=$(APP) BASE_URL="$$url" MCP_API_TOKEN="$$tok" $(1) node "$(ROOT)/tests/load/$(2)"
endef

STEPS_BUSY      ?= 8,16,32,64,96,128,160,200,256
STEPS_SEARCH    ?= 8,16,32,64,96,128
STEPS_KNOWLEDGE ?= 4:30000,8:30000,16:30000,32:30000
STEPS_CPU       ?= 2,4,8,16,32,64,128
STEPS_PREWARM   ?= 8:20000,64:25000

.PHONY: probe soak-busy soak-search soak-knowledge soak-cpu peak fault coldstart load-all

probe: ## sanidade: 8 /busy simultâneos
	$(call LOAD,,probe.mjs)

soak-busy: ## empilhamento puro (sleep 400 ms) até 256 em voo
	$(call LOAD,TARGET=busy STEPS=$(STEPS_BUSY) NAME=soak-busy,soak.mjs)

soak-search: ## search_products (DynamoDB) até 128
	$(call LOAD,TARGET=search_products STEPS=$(STEPS_SEARCH) NAME=soak-search,soak.mjs)

soak-knowledge: ## search_knowledge (Bedrock + S3 Vectors), limitado: 32 em voo, ~2 min
	$(call LOAD,TARGET=search_knowledge STEPS=$(STEPS_KNOWLEDGE) NAME=soak-knowledge,soak.mjs)

soak-cpu: ## price_simulation 200k iterações até 128 (CPU)
	$(call LOAD,TARGET=price_simulation ITER=200000 STEPS=$(STEPS_CPU) NAME=soak-cpu,soak.mjs)

peak: ## herd: push (64 seco) e prewarm (8 por 20 s -> 64)
	$(call LOAD,TARGET=busy SLEEP_MS=250 STEPS=64:25000 NAME=peak-push,soak.mjs)
	@sleep 600
	$(call LOAD,TARGET=busy SLEEP_MS=250 STEPS=$(STEPS_PREWARM) NAME=peak-prewarm,soak.mjs)

fault: ## http500, panic e crash (crash/panic exigem allow_fault_injection=true no app)
	$(call LOAD,MODE=http500,fault.mjs)
	$(call LOAD,MODE=panic,fault.mjs)
	$(call LOAD,MODE=crash,fault.mjs)

coldstart: ## 1ª request vs quentes (rodar após >= 15 min ocioso; LABEL=idle|deploy)
	$(call LOAD,LABEL=$${LABEL:-idle},coldstart.mjs)

# --- métricas ---

metrics: ## LOC por camada, deps, tamanhos (tools/metrics/code-stats.sh)
	@for a in $(SEL); do bash "$(ROOT)/tools/metrics/code-stats.sh" $$a; done

clean: ## limpa artefatos de todos os apps
	@for a in $(SEL); do $(MAKE) -C "$(ROOT)/apps/$$a" clean; done
