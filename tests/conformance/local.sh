#!/usr/bin/env bash
# Sobe apps/<lang> localmente (make run-local), espera /healthz, roda o harness e derruba.
# Uso: tests/conformance/local.sh go|rust
set -euo pipefail
set -m  # job em background ganha process group proprio (para matar make + binario juntos)

APP="${1:?uso: local.sh go|rust}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
case "$APP" in
  go) PORT=8081 ;;
  rust) PORT=8082 ;;
  *) echo "app desconhecido: $APP" >&2; exit 2 ;;
esac
BASE="http://127.0.0.1:${PORT}"
LOG="$ROOT/results/conformance-${APP}-local.server.log"
mkdir -p "$ROOT/results"

if curl -fsS "$BASE/healthz" >/dev/null 2>&1; then
  echo "porta $PORT ocupada: ja existe algo respondendo /healthz. Derrube antes." >&2
  exit 1
fi

echo "build $APP..."
make -s -C "$ROOT/apps/$APP" build

export ALLOW_FAULT_INJECTION=1 MCP_API_TOKEN=local-dev-token
t0=$(node -e 'console.log(Date.now())')
make -s -C "$ROOT/apps/$APP" run-local >"$LOG" 2>&1 &
PID=$!
cleanup() { kill -TERM -- "-$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; }
trap cleanup EXIT

for _ in $(seq 1 300); do
  if curl -fsS "$BASE/healthz" >/dev/null 2>&1; then break; fi
  if ! kill -0 "$PID" 2>/dev/null; then echo "app morreu no boot; log:" >&2; tail -50 "$LOG" >&2; exit 1; fi
  sleep 0.1
done
t1=$(node -e 'console.log(Date.now())')
echo "healthz ok em $((t1 - t0)) ms (inclui o make; init_ms real no log 'boot')"

APP="$APP" MODE=local BASE_URL="$BASE" FAULT=1 node "$ROOT/tests/conformance/run.mjs"
