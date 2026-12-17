#!/usr/bin/env bash
# D9: build limpo release linux/arm64 (cache de build do Go isolado e vazio).
# D10: build incremental depois de alterar 1 arquivo do domínio.
# Usa um GOCACHE temporário para não apagar o cache global; o cache de módulos
# (download) é mantido, como num CI com deps já baixadas.
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$APP_DIR"

TMP="$(mktemp -d)"
trap 'chmod -R u+w "$TMP" 2>/dev/null; rm -rf "$TMP"' EXIT
export GOCACHE="$TMP/gocache" CGO_ENABLED=0 GOOS=linux GOARCH=arm64
OUT="$TMP/server"
FLAGS=(-trimpath -buildvcs=false -ldflags="-s -w" -o "$OUT" ./cmd/server)

now() { python3 -c 'import time; print(time.time())'; }
elapsed() { python3 -c "print(f'{$2 - $1:.2f}')"; }

t0=$(now); go build "${FLAGS[@]}"; t1=$(now)
clean=$(elapsed "$t0" "$t1")

# alteração de 1 linha no domínio (arquivo temporário, removido no fim)
TOUCH="internal/domain/zz_bench_touch.go"
trap 'rm -f "$APP_DIR/$TOUCH"; chmod -R u+w "$TMP" 2>/dev/null; rm -rf "$TMP"' EXIT
printf 'package domain\n\nconst benchTouch = %s\n' "$(date +%s%N)" > "$TOUCH"
t0=$(now); go build "${FLAGS[@]}"; t1=$(now)
incr=$(elapsed "$t0" "$t1")
rm -f "$TOUCH"

echo "build limpo release linux/arm64 (D9):      ${clean} s"
echo "build incremental, 1 arquivo do domínio (D10): ${incr} s"
