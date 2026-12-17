#!/usr/bin/env bash
# Confere as fronteiras da arquitetura hexagonal: domain e application não podem
# depender (em [dependencies] normais) de AWS SDK, axum, rmcp, tokio, hyper ou tower.
set -euo pipefail
cd "$(dirname "$0")/.."
FORBIDDEN='^(aws-|axum|rmcp|tokio|hyper|tower|reqwest)'
fail=0
for crate in domain application; do
  bad=$(cargo tree -p "$crate" -e normal --prefix none --format '{p}' 2>/dev/null \
        | awk '{print $1}' | sort -u | grep -E "$FORBIDDEN" || true)
  if [ -n "$bad" ]; then
    echo "check-layers: $crate depende de: $bad" >&2
    fail=1
  fi
done
# domain: zero dependências externas (só ele mesmo)
extra=$(cargo tree -p domain -e normal --prefix none --format '{p}' | awk '{print $1}' | sort -u | grep -v '^domain$' || true)
if [ -n "$extra" ]; then echo "check-layers: domain tem dependências externas: $extra" >&2; fail=1; fi
[ $fail -eq 0 ] && echo "check-layers: ok (domain sem deps externas; application sem infra)"
exit $fail
