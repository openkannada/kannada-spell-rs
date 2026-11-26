#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Fails if checking or suggesting is far slower than it should be: a guard against
# regressions of 5 times or more, loose enough for a shared CI machine.
#   scripts/speed-check.sh [kannada-spell binary]
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${1:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
head -n 20000 data/freq/kn-wiki-train.tsv > "$tmp/counts.tsv"
"$bin" speed --data dist/kn_IN.kspell --counts "$tmp/counts.tsv" --pairs data/eval/typos-test.tsv --limit 300 | tee "$tmp/speed.md"
awk -F'|' '
  $2 ~ /check/   { gsub(/[^0-9.]/, "", $4); if ($4 + 0 > 50)    { print "check is slow: " $4 " µs mean"; bad = 1 } }
  $2 ~ /suggest/ { gsub(/[^0-9.]/, "", $4); if ($4 + 0 > 50000) { print "suggest is slow: " $4 " µs mean"; bad = 1 } }
  END { exit bad }
' "$tmp/speed.md"
