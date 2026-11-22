#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Fails unless the engine and Hunspell, with the committed dictionary, accept exactly the
# same words: the correct and misspelled words of the evaluation sets, and the frequency list.
#   scripts/agreement.sh [kannada-spell binary]
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${1:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
{
  grep -hv '^#' data/eval/*.tsv | cut -f1,2 | tr '\t' '\n'
  grep -v '^#' data/freq/kn-wiki-train.tsv | cut -f1
} | "$bin" counts | cut -f1 | sort -u > "$tmp/words"
"$bin" check --data dist/kn_IN.kspell < "$tmp/words" | cut -f3 | sort -u > "$tmp/engine"
hunspell -d data/dict/kn_IN,data/dict/kn_IN-wikipedia -l < "$tmp/words" | sort -u > "$tmp/hunspell"
words=$(wc -l < "$tmp/words")
if ! diff "$tmp/engine" "$tmp/hunspell" > "$tmp/diff"; then
  echo "The engine and Hunspell disagree on $(grep -c '^[<>]' "$tmp/diff") of $words words (< engine rejects, > Hunspell rejects):"
  head -40 "$tmp/diff"
  exit 1
fi
echo "The engine and Hunspell agree on all $words words ($(wc -l < "$tmp/engine") rejected)."
