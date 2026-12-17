#!/usr/bin/env bash
# D7 (LOC por camada), D8 (deps), D12 (tamanhos), D14 (config/infra). Dono: orquestrador.
# LOC = linhas nao-vazias que nao sao so comentario de linha (// ou #). Aproximado, igual para todos.
# Uso: tools/metrics/code-stats.sh go|rust   -> imprime markdown e grava results/code-stats-<lang>.json
set -euo pipefail
APP="${1:?uso: code-stats.sh go|rust}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIR="$ROOT/apps/$APP"
[ -d "$DIR" ] || { echo "sem $DIR" >&2; exit 1; }

loc() { # loc <find args...>  (le arquivos do find, conta linhas de codigo)
  find "$@" -type f 2>/dev/null | while read -r f; do
    grep -vE '^\s*$|^\s*(//|#)' "$f" || true
  done | wc -l | tr -d ' '
}

declare -a NAMES VALUES
add() { NAMES+=("$1"); VALUES+=("$2"); }

case "$APP" in
  go)
    I="$DIR/internal"
    add domain      "$(loc "$I/domain" -name '*.go' ! -name '*_test.go')"
    add ports       "$(loc "$I/ports" -name '*.go' ! -name '*_test.go')"
    add application "$(loc "$I/application" -name '*.go' ! -name '*_test.go')"
    add inbound     "$(loc "$I/adapters/inbound" -name '*.go' ! -name '*_test.go')"
    add outbound    "$(loc "$I/adapters/outbound" -name '*.go' ! -name '*_test.go')"
    add bootstrap   "$(( $(loc "$DIR/cmd" -name '*.go' ! -name '*_test.go') + $(loc "$I/container" -name '*.go' ! -name '*_test.go') + $(loc "$I/config" -name '*.go' ! -name '*_test.go') + $(loc "$I/runtimeinfo" -name '*.go' ! -name '*_test.go') ))"
    add tests       "$(loc "$DIR" -name '*_test.go')"
    deps_direct=$(cd "$DIR" && go list -m -f '{{if not .Indirect}}{{if not .Main}}{{.Path}}{{end}}{{end}}' all 2>/dev/null | grep -c . || true)
    deps_all=$(cd "$DIR" && go list -m all 2>/dev/null | tail -n +2 | grep -c . || true)
    bin=$(ls "$DIR"/dist/pack/bin/server 2>/dev/null || true)
    ;;
  rust)
    C="$DIR/crates"
    add domain      "$(loc "$C/domain/src" -name '*.rs')"
    add application "$(loc "$C/application/src" -name '*.rs')"
    add inbound     "$(loc "$C/adapters-http/src" -name '*.rs')"
    add outbound    "$(( $(loc "$C/adapters-memory/src" -name '*.rs') + $(loc "$C/adapters-aws/src" -name '*.rs') ))"
    add bootstrap   "$(loc "$C/bootstrap/src" -name '*.rs')"
    add tests_dirs  "$(loc "$C" -path '*/tests/*' -name '*.rs')"
    add inline_test_blocks "$(grep -rc '#\[cfg(test)\]' "$C" --include='*.rs' 2>/dev/null | awk -F: '{s+=$2} END {print s+0}')"
    deps_direct=$(cd "$DIR" && cargo tree --workspace -e normal --depth 1 --prefix none 2>/dev/null | grep -v '(\*)' | grep -vE '^(domain|application|adapters-|bootstrap)' | sed 's/ (.*//' | sort -u | grep -c . || true)
    deps_all=$(cd "$DIR" && cargo tree --workspace -e normal --prefix none 2>/dev/null | sed 's/ (.*//' | sort -u | grep -c . || true)
    bin=$(ls "$DIR"/dist/pack/bin/server 2>/dev/null || true)
    ;;
  *) echo "app desconhecido" >&2; exit 2 ;;
esac

add makefile "$(loc "$DIR/Makefile")"
add infra    "$(loc "$DIR/infra" -name '*.tf')"
add scripts  "$(loc "$DIR/scripts")"

size() { [ -n "${1:-}" ] && [ -f "$1" ] && stat -f %z "$1" 2>/dev/null || { [ -n "${1:-}" ] && [ -f "$1" ] && stat -c %s "$1"; } || echo 0; }
bin_bytes=$(size "$bin")
zip_bytes=$(size "$DIR/dist/$APP.zip")

echo "## code-stats — $APP"
echo
echo "| métrica | valor |"
echo "|---|---:|"
json="{\"app\":\"$APP\",\"generated_at\":\"$(date -u +%FT%TZ)\""
for i in "${!NAMES[@]}"; do
  echo "| loc.${NAMES[$i]} | ${VALUES[$i]} |"
  json+=",\"loc_${NAMES[$i]}\":${VALUES[$i]}"
done
echo "| deps diretas | $deps_direct |"
echo "| deps transitivas (únicas) | $deps_all |"
echo "| binário (bytes) | $bin_bytes |"
echo "| zip (bytes) | $zip_bytes |"
json+=",\"deps_direct\":$deps_direct,\"deps_all\":$deps_all,\"bin_bytes\":$bin_bytes,\"zip_bytes\":$zip_bytes}"
mkdir -p "$ROOT/results"
echo "$json" > "$ROOT/results/code-stats-$APP.json"
