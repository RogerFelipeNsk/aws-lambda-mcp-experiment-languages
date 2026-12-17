#!/usr/bin/env bash
# D9 (build limpo release linux/arm64) e D10 (incremental, 1 linha no domínio).
# Usa um target dir separado (target/bench) para não apagar os builds de dev.
# Downloads de crates ficam fora (cargo fetch antes). LTO_COMPARE=1 repete o limpo com lto off/fat.
set -euo pipefail
cd "$(dirname "$0")/.."
TARGET="${1:-aarch64-unknown-linux-musl}"
export CARGO_TARGET_DIR=target/bench
FILE=crates/domain/src/simulation.rs

cargo fetch -q
now() { python3 -c 'import time; print(time.time())'; }
secs() { python3 -c "print(f'{$2 - $1:.1f}')"; }
build() { cargo zigbuild -q --release -p bootstrap --target "$TARGET" 2>/dev/null; }

clean_build() {
  rm -rf "$CARGO_TARGET_DIR"
  local t0 t1; t0=$(now); build; t1=$(now)
  secs "$t0" "$t1"
}

lto_now=$(grep -E '^lto' Cargo.toml | head -1 | cut -d'"' -f2)
echo "D9  build limpo (release, $TARGET, lto=$lto_now): $(clean_build) s"

cp "$FILE" "$FILE.bench-bak"
trap 'mv -f "$FILE.bench-bak" "$FILE"' EXIT
echo "// bench-build: linha alterada $(date +%s)" >> "$FILE"
t0=$(now); build; t1=$(now)
echo "D10 build incremental (1 linha em $FILE): $(secs "$t0" "$t1") s"
mv -f "$FILE.bench-bak" "$FILE"; trap - EXIT

if [ "${LTO_COMPARE:-0}" = "1" ]; then
  for lto in off fat; do
    export CARGO_PROFILE_RELEASE_LTO=$lto
    echo "D9  build limpo com lto=$lto: $(clean_build) s ($(stat -f %z "$CARGO_TARGET_DIR/$TARGET/release/server" 2>/dev/null || stat -c %s "$CARGO_TARGET_DIR/$TARGET/release/server") bytes)"
  done
fi
