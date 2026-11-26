#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Builds the WebAssembly package into dist/wasm and prints its sizes.
#   scripts/wasm.sh
set -euo pipefail
cd "$(dirname "$0")/.."
target=${CARGO_TARGET_DIR:-target}
cargo build --locked --profile wasm --target wasm32-unknown-unknown -p kannada-spell-wasm
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir dist/wasm "$target/wasm32-unknown-unknown/wasm/kannada_spell_wasm.wasm"
if command -v wasm-opt > /dev/null; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int -o dist/wasm/kannada_spell_wasm_bg.wasm dist/wasm/kannada_spell_wasm_bg.wasm
fi
for f in dist/wasm/kannada_spell_wasm_bg.wasm dist/wasm/kannada_spell_wasm.js; do
  printf '%s: %s bytes, %s gzipped\n' "$f" "$(wc -c < "$f" | tr -d ' ')" "$(gzip -9 -c "$f" | wc -c | tr -d ' ')"
done
