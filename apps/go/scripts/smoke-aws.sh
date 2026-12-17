#!/usr/bin/env bash
# Smoke no endpoint da AWS: /healthz (sem auth) + tools/list (Bearer).
# O token vem do state do shared e nunca é impresso.
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(cd "$APP_DIR/../.." && pwd)"
URL="$(tofu -chdir="$APP_DIR/infra" output -raw endpoint_url)"
TOKEN="$(tofu -chdir="$ROOT/infra/shared" output -raw mcp_api_token)"

echo "GET /healthz"
curl -fsS -D - "$URL/healthz" -o - | grep -iE '^(HTTP|x-lang|x-boot-id|x-in-flight)|ok'
echo
echo "POST /mcp tools/list"
curl -fsS "$URL/mcp" \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}' \
  | python3 -c 'import json,sys; r=json.load(sys.stdin); print([t["name"] for t in r["result"]["tools"]])'
