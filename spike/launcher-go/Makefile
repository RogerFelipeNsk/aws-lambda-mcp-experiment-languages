# Spike Fase 0 — launcher Node + binário Go em Lambda Web Function.
# Só com aprovação: cria recursos na AWS. spike-destroy apaga tudo.
ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
TOFU := tofu -chdir="$(ROOT)/infra"
export AWS_PROFILE ?= roger-labs
export AWS_REGION  ?= us-east-1
export TF_VAR_aws_profile ?= $(AWS_PROFILE)
export TF_VAR_aws_region  ?= $(AWS_REGION)

.PHONY: pack validate deploy test logs destroy

pack:
	rm -rf "$(ROOT)/dist" && mkdir -p "$(ROOT)/dist/pack/bin"
	cd "$(ROOT)" && CGO_ENABLED=0 GOOS=linux GOARCH=arm64 go build -trimpath -ldflags='-s -w' -o dist/pack/bin/server .
	cp "$(ROOT)/../../shared/launcher/index.js" "$(ROOT)/dist/pack/index.js"
	chmod 0755 "$(ROOT)/dist/pack/bin/server"
	cd "$(ROOT)/dist/pack" && zip -qrX ../spike.zip .
	zipinfo "$(ROOT)/dist/spike.zip" | grep -q -- '-rwxr-xr-x.*bin/server' || { echo "bin/server sem +x no zip" >&2; exit 1; }
	@zipinfo "$(ROOT)/dist/spike.zip"

validate: pack
	$(TOFU) init -backend=false -input=false >/dev/null && $(TOFU) validate

deploy: pack
	$(TOFU) init -input=false
	$(TOFU) apply -input=false -auto-approve
	@$(TOFU) output -raw endpoint_url; echo

test:
	@url="$$($(TOFU) output -raw endpoint_url)"; \
	  t0=$$(date +%s%3N 2>/dev/null || python3 -c 'import time;print(int(time.time()*1000))'); \
	  for i in $$(seq 1 60); do code=$$(curl -s -o /dev/null -w '%{http_code}' "$$url/healthz"); [ "$$code" = 200 ] && break; sleep 2; done; \
	  echo "healthz: $$code"; curl -s -i "$$url/meta"; echo; \
	  echo "8 x /busy?ms=500 simultâneos:"; \
	  for i in $$(seq 1 8); do curl -s -D - -o /dev/null "$$url/busy?ms=500" | grep -iE '^x-(boot-id|in-flight)' | tr -d '\r' | paste -sd' ' - & done; wait

logs:
	aws logs tail "/aws/lambda/web/$$($(TOFU) output -raw function_name)" --since 30m

destroy:
	$(TOFU) destroy -input=false -auto-approve
