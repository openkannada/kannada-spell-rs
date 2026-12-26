#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Fails unless the engine and Hunspell, with the engine's own Hunspell export, accept
# exactly the same words: the correct and misspelled words of the evaluation sets, and the
# frequency list. The export differs from data/dict/ only in stems normalized on the way in.
#   scripts/agreement.sh [kannada-spell binary]
set -euo pipefail
# In a UTF-8 locale, sort -u on macOS drops most Kannada words as duplicates.
export LC_ALL=C
cd "$(dirname "$0")/.."
bin=${1:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
{
  grep -hv '^#' data/eval/*.tsv | cut -f1,2 | tr '\t' '\n'
  grep -v '^#' data/freq/kn-wiki-train.tsv | cut -f1
} | "$bin" counts | cut -f1 | sort -u > "$tmp/words"
"$bin" check --data dist/kn_IN.kspell < "$tmp/words" | cut -f3 | sort -u > "$tmp/engine"
"$bin" export --data dist/kn_IN.kspell --out "$tmp/kn_IN" > /dev/null
hunspell -i utf-8 -d "$tmp/kn_IN,$tmp/kn_IN-wikipedia,$tmp/kn_IN-government" -l < "$tmp/words" | sort -u > "$tmp/hunspell"
words=$(wc -l < "$tmp/words" | tr -d " ")
if ! diff "$tmp/engine" "$tmp/hunspell" > "$tmp/diff"; then
  echo "The engine and Hunspell disagree on $(grep -c '^[<>]' "$tmp/diff") of $words words (< engine rejects, > Hunspell rejects):"
  head -40 "$tmp/diff"
  exit 1
fi
echo "The engine and Hunspell agree on all $words words ($(wc -l < "$tmp/engine" | tr -d " ") rejected)."
