# apps/go — MCP server em Go (Lambda Web Functions via launcher Node)
SHELL := /bin/bash
.DEFAULT_GOAL := help

PORT        ?= 8081
# respeita o ambiente (tests/conformance/local.sh exporta os dois)
MCP_API_TOKEN         ?= local-dev-token
ALLOW_FAULT_INJECTION ?= 0
BIN_LOCAL   := bin/server
BIN_LINUX   := dist/linux-arm64/server
ZIP         := dist/go.zip
GOFLAGS_REL := -trimpath -buildvcs=false
LDFLAGS_REL := -s -w

export AWS_PROFILE ?= roger-labs
export AWS_REGION  ?= us-east-1
export TF_VAR_aws_profile := $(AWS_PROFILE)
export TF_VAR_aws_region  := $(AWS_REGION)

TOFU := tofu -chdir=infra

.PHONY: help deps fmt lint test build run-local conformance-local build-linux pack bench-build size \
        init validate plan deploy destroy urls logs smoke-aws clean

help: ## lista os alvos
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | awk 'BEGIN{FS=":.*?## "}{printf "  %-18s %s\n",$$1,$$2}'

deps: ## baixa dependências
	go mod download

fmt: ## gofmt -w
	gofmt -w ./cmd ./internal

lint: ## gofmt -l (falha se houver diff) + go vet
	@out=$$(gofmt -l ./cmd ./internal); if [ -n "$$out" ]; then echo "gofmt pendente:"; echo "$$out"; exit 1; fi
	go vet ./...

test: ## testes unitários e de integração (com -race)
	go test -race -count=1 ./...

build: ## binário nativo local em bin/server
	go build -o $(BIN_LOCAL) ./cmd/server

run-local: build ## sobe local na porta 8081 em foreground (APP_MODE=local)
	APP_MODE=local SEED_DIR=../../data/seed MCP_API_TOKEN=$(MCP_API_TOKEN) ALLOW_FAULT_INJECTION=$(ALLOW_FAULT_INJECTION) \
	PORT=$(PORT) exec ./$(BIN_LOCAL)

conformance-local: ## harness de conformidade da raiz contra o app local
	$(MAKE) -C ../.. conformance-local APP=go

build-linux: ## binário release linux/arm64 estático
	CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build $(GOFLAGS_REL) -ldflags="$(LDFLAGS_REL)" -o $(BIN_LINUX) ./cmd/server
	@file $(BIN_LINUX)

pack: build-linux ## monta dist/go.zip (launcher + bin/server)
	./scripts/pack.sh

bench-build: ## mede build limpo e incremental (D9, D10)
	./scripts/bench-build.sh

size: ## tamanho do binário e do zip
	@for f in $(BIN_LINUX) $(ZIP); do if [ -f $$f ]; then printf "%-28s %10d bytes (%s)\n" $$f $$(stat -f%z $$f 2>/dev/null || stat -c%s $$f) "$$(du -h $$f | cut -f1)"; else echo "$$f ausente (rode make pack)"; fi; done

init: ## tofu init (exige infra/shared aplicada para plan/apply)
	$(TOFU) init

validate: ## tofu init -backend=false + validate
	$(TOFU) init -backend=false -input=false >/dev/null
	$(TOFU) fmt -check
	$(TOFU) validate

plan: ## tofu plan (exige infra/shared aplicada)
	$(TOFU) plan -out=tfplan

deploy: pack ## SÓ DEPOIS DO GATE: pack + apply + urls
	$(TOFU) apply -auto-approve
	@$(MAKE) --no-print-directory urls

destroy: ## tofu destroy
	$(TOFU) destroy -auto-approve

urls: ## imprime endpoint_url
	@$(TOFU) output -raw endpoint_url; echo

logs: ## tail do log group (últimos 15 min)
	aws logs tail "$$($(TOFU) output -raw log_group)" --since 15m --format short

smoke-aws: ## /healthz + tools/list no endpoint
	./scripts/smoke-aws.sh

clean: ## remove dist/, bin/, tfplan
	rm -rf dist bin infra/tfplan
