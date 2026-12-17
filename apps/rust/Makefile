# apps/rust: MCP server (Rust) para Lambda Web Functions.
# Uso: make <alvo>. Rode `make help` para a lista.

SHELL := /bin/bash
.DEFAULT_GOAL := help

LANG_NAME      := rust
PORT           ?= 8082
SEED_DIR       ?= ../../data/seed
MCP_API_TOKEN  ?= local-dev-token
ALLOW_FAULT_INJECTION ?= 0
TARGET_LINUX   ?= aarch64-unknown-linux-musl
LINUX_BIN      := target/$(TARGET_LINUX)/release/server
LOCAL_BIN      := target/release/server
ZIP            := dist/$(LANG_NAME).zip
INFRA          := infra

export AWS_PROFILE ?= roger-labs
export AWS_REGION  ?= us-east-1
export TF_VAR_aws_profile := $(AWS_PROFILE)
export TF_VAR_aws_region  := $(AWS_REGION)

.PHONY: help deps fmt lint check-layers test build run-local conformance-local build-linux pack \
        bench-build size init validate plan deploy destroy urls logs smoke-aws clean

help: ## lista os alvos
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

deps: ## baixa dependências (cargo fetch) e o target musl
	cargo fetch
	rustup target add $(TARGET_LINUX)

fmt: ## cargo fmt
	cargo fmt --all

lint: check-layers ## cargo fmt --check + clippy -D warnings + checagem de camadas
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings

check-layers: ## domain/application sem aws-*, axum, rmcp, tokio em [dependencies]
	@./scripts/check-layers.sh

test: ## testes unitários e de integração
	cargo test --workspace

build: ## binário nativo local (release) em target/release/server
	cargo build --release -p bootstrap

run-local: build ## sobe local na porta 8082 (foreground; respeita MCP_API_TOKEN e ALLOW_FAULT_INJECTION do env)
	APP_MODE=local SEED_DIR=$(SEED_DIR) MCP_API_TOKEN=$(MCP_API_TOKEN) PORT=$(PORT) \
	ALLOW_FAULT_INJECTION=$(ALLOW_FAULT_INJECTION) exec ./$(LOCAL_BIN)

conformance-local: ## harness de conformidade (Makefile da raiz)
	$(MAKE) -C ../.. conformance-local APP=$(LANG_NAME)

# cargo-zigbuild procura `python3 -m ziglang` antes do `zig` do PATH; nesta máquina isso
# pegava um ziglang 0.10 de um pacote Python. Força o zig do sistema (0.14.x).
ZIGBUILD_ENV := CARGO_ZIGBUILD_PYTHON_PATH=/nonexistent CARGO_ZIGBUILD_ZIG_PATH=zig

build-linux: ## binário release linux/arm64 estático (musl via cargo-zigbuild + zig do sistema)
	$(ZIGBUILD_ENV) cargo zigbuild --release -p bootstrap --target $(TARGET_LINUX)

pack: build-linux ## build-linux + scripts/pack.sh -> dist/rust.zip
	./scripts/pack.sh $(LINUX_BIN)

bench-build: ## build limpo e incremental (D9, D10), em segundos (LTO_COMPARE=1 mede lto off/thin/fat)
	@$(ZIGBUILD_ENV) ./scripts/bench-build.sh $(TARGET_LINUX)

size: ## tamanho do binário e do zip
	@for f in $(LINUX_BIN) $(LOCAL_BIN) $(ZIP); do \
	  if [ -f $$f ]; then printf "%-55s %10s bytes\n" $$f $$(stat -f %z $$f 2>/dev/null || stat -c %s $$f); \
	  else printf "%-55s (não existe)\n" $$f; fi; done

init: ## tofu init em infra/
	cd $(INFRA) && tofu init

validate: ## tofu validate (init sem backend)
	cd $(INFRA) && tofu init -backend=false -input=false >/dev/null && tofu validate

plan: ## tofu plan (só depois do gate de deploy)
	cd $(INFRA) && tofu plan -out=tfplan

deploy: pack ## pack + tofu apply + urls (SÓ depois do gate de deploy)
	cd $(INFRA) && tofu apply -auto-approve
	$(MAKE) urls

destroy: ## tofu destroy
	cd $(INFRA) && tofu destroy -auto-approve

urls: ## imprime endpoint_url
	@cd $(INFRA) && tofu output -raw endpoint_url; echo

logs: ## últimos 15 min do log group
	aws logs tail "$$(cd $(INFRA) && tofu output -raw log_group)" --since 15m --format short

smoke-aws: ## /healthz + tools/list no endpoint
	@./scripts/smoke-aws.sh

clean: ## apaga dist/, binários e tfplan
	rm -rf dist $(INFRA)/tfplan
	cargo clean
