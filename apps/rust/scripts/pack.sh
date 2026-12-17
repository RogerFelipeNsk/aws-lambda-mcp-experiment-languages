#!/usr/bin/env bash
# Monta dist/rust.zip: index.js (launcher do orquestrador, sem editar) + bin/server (0755).
# Uso: scripts/pack.sh <caminho do binário linux/arm64>
set -euo pipefail
cd "$(dirname "$0")/.."
BIN="${1:?uso: pack.sh <binario linux arm64>}"
LAUNCHER=../../shared/launcher/index.js
OUT=dist/rust.zip

[ -f "$BIN" ] || { echo "pack: binário $BIN não existe (rode make build-linux)" >&2; exit 1; }
[ -f "$LAUNCHER" ] || { echo "pack: launcher $LAUNCHER não existe" >&2; exit 1; }

desc=$(file -b "$BIN")
case "$desc" in
  *"ELF 64-bit LSB"*"ARM aarch64"*) ;;
  *) echo "pack: $BIN não é ELF aarch64: $desc" >&2; exit 1 ;;
esac
case "$desc" in
  *"statically linked"*|*"static-pie linked"*) ;;
  *) echo "pack: $BIN não é estático: $desc" >&2; exit 1 ;;
esac

rm -rf dist/pack "$OUT"
mkdir -p dist/pack/bin
cp "$LAUNCHER" dist/pack/index.js
cp "$BIN" dist/pack/bin/server
chmod 0644 dist/pack/index.js
chmod 0755 dist/pack/bin/server
(cd dist/pack && zip -qrXD ../rust.zip .)

listing=$(zipinfo "$OUT")
echo "$listing"
echo "$listing" | grep -E '^-rwxr-xr-x .* bin/server$' >/dev/null \
  || { echo "pack: bin/server saiu sem -rwxr-xr-x no zip" >&2; exit 1; }
entries=$(zipinfo -1 "$OUT" | grep -v '/$' | sort | tr '\n' ' ')
[ "$entries" = "bin/server index.js " ] \
  || { echo "pack: conteúdo inesperado no zip: $entries" >&2; exit 1; }
cmp -s "$LAUNCHER" dist/pack/index.js || { echo "pack: index.js difere do launcher" >&2; exit 1; }

echo "pack: $desc"
printf 'pack: %s = %s bytes (binário %s bytes)\n' "$OUT" "$(stat -f %z "$OUT" 2>/dev/null || stat -c %s "$OUT")" \
  "$(stat -f %z "$BIN" 2>/dev/null || stat -c %s "$BIN")"
