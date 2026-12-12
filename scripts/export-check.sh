#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Fails unless exporting dist/kn_IN.kspell gives back the committed Hunspell dictionary,
# with its words in the normalized form the engine looks them up in.
#   scripts/export-check.sh [kannada-spell binary]
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${1:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$bin" export --data dist/kn_IN.kspell --out "$tmp/kn_IN"
cmp data/dict/kn_IN.aff "$tmp/kn_IN.aff"
for dic in kn_IN kn_IN-wikipedia kn_IN-government; do
  "$bin" normalize < "data/dict/$dic.dic" > "$tmp/$dic.expected"
  diff "$tmp/$dic.expected" "$tmp/$dic.dic"
  changed=$(diff "data/dict/$dic.dic" "$tmp/$dic.dic" | grep -c '^<' || true)
  echo "$dic.dic: exported unchanged except $changed words normalized"
done
