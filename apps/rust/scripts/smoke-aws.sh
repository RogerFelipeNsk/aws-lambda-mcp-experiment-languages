#!/usr/bin/env bash
# Smoke no endpoint AWS: /healthz e tools/list. O token vem do state do shared (nunca de arquivo do app).
set -euo pipefail
cd "$(dirname "$0")/.."
URL=$(tofu -chdir=infra output -raw endpoint_url)
TOKEN=$(tofu -chdir=../../infra/shared output -raw mcp_api_token)
echo "GET $URL/healthz"; curl -fsS "$URL/healthz"; echo
echo "POST $URL/mcp tools/list"
curl -fsS -X POST "$URL/mcp" -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | head -c 600; echo
