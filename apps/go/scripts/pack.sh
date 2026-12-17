#!/usr/bin/env bash
# Monta dist/go.zip = index.js (launcher do orquestrador, sem edição) + bin/server (linux/arm64, 0755).
# Pré-requisito: make build-linux (o alvo pack já chama).
set -euo pipefail

APP_DIR="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(cd "$APP_DIR/../.." && pwd)"
BIN="$APP_DIR/dist/linux-arm64/server"
LAUNCHER="$ROOT/shared/launcher/index.js"
PACK="$APP_DIR/dist/pack"
ZIP="$APP_DIR/dist/go.zip"

[[ -f "$BIN" ]] || { echo "binário ausente: $BIN (rode make build-linux)" >&2; exit 1; }
[[ -f "$LAUNCHER" ]] || { echo "launcher ausente: $LAUNCHER" >&2; exit 1; }

# 1. staging limpo
rm -rf "$PACK" "$ZIP"
mkdir -p "$PACK/bin"
cp "$LAUNCHER" "$PACK/index.js"
cp "$BIN" "$PACK/bin/server"

# 2. bit de execução
chmod 0755 "$PACK/bin/server"
chmod 0644 "$PACK/index.js"

# 3. zip (-X: sem atributos extras do macOS)
(cd "$PACK" && zip -qrX "$ZIP" .)

# 4. auditoria: modo do binário dentro do zip
mode="$(zipinfo "$ZIP" bin/server | awk '{print $1}')"
if [[ "$mode" != "-rwxr-xr-x" ]]; then
  echo "FALHA: bin/server no zip saiu com modo $mode (esperado -rwxr-xr-x)" >&2
  exit 1
fi

# conteúdo exato: index.js + bin/server (diretório bin/ é aceito)
extra="$(zipinfo -1 "$ZIP" | grep -vxE 'index.js|bin/|bin/server' || true)"
if [[ -n "$extra" ]]; then
  echo "FALHA: arquivos inesperados no zip:" >&2
  echo "$extra" >&2
  exit 1
fi

# 5. ELF aarch64 estático
desc="$(file -b "$PACK/bin/server")"
if [[ "$desc" != *"ELF 64-bit LSB"* || "$desc" != *"aarch64"* || "$desc" != *"statically linked"* ]]; then
  echo "FALHA: binário não é ELF aarch64 estático: $desc" >&2
  exit 1
fi

# o launcher precisa ser cópia fiel
cmp -s "$LAUNCHER" "$PACK/index.js" || { echo "FALHA: index.js difere do launcher" >&2; exit 1; }

echo "ok: $ZIP"
zipinfo "$ZIP"
echo "bin/server: $desc"
