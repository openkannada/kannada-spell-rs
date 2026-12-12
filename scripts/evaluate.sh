#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Runs every measure in the README and writes the tables to dist/results/.
#   scripts/evaluate.sh HELD_OUT_COUNTS WIKISOURCE_COUNTS MISSPELLINGS TYPOS HUNSPELL_KN_1_0_3 KN_HUNSPELL_2013
# HELD_OUT_COUNTS, MISSPELLINGS and TYPOS are kannada-spell's data/build/wiki-test.tsv,
# misspellings.tsv and typos.tsv; WIKISOURCE_COUNTS comes from `kannada-spell counts`;
# the last 2 are Hunspell dictionary paths without .aff, as for `hunspell -d`.
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${KANNADA_SPELL:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
held=$1 wikisource=$2 misspellings=$3 typos=$4 old=$5 kn2013=$6
out=dist/results
mkdir -p "$out"
hs=(--hunspell "Hunspell kn_IN with both add-ons=data/dict/kn_IN,data/dict/kn_IN-wikipedia,data/dict/kn_IN-government"
    --hunspell "Fedora hunspell-kn 1.0.3 (2009)=$old"
    --hunspell "kn-hunspell (2013)=$kn2013")
"$bin" coverage --counts "$held" "${hs[@]}" > "$out/coverage-wikipedia.md"
"$bin" coverage --counts "$wikisource" "${hs[@]}" > "$out/coverage-wikisource.md"
"$bin" accuracy --pairs data/eval/typos-test.tsv --by-kind "${hs[@]:0:4}" > "$out/accuracy-typos-test.md"
"$bin" accuracy --pairs "$misspellings" "${hs[@]:0:4}" > "$out/accuracy-confusions.md"
"$bin" accuracy --pairs "$typos" "${hs[@]:0:4}" > "$out/accuracy-slips.md"
for part in stems suffixes forms frequency; do
  "$bin" accuracy --pairs data/eval/typos-test.tsv --without "$part" | tail -1 | sed "s/kannada-spell-rs/without $part/"
done > "$out/ablation.md"
"$bin" speed --counts "$held" --pairs data/eval/typos-test.tsv > "$out/speed.md"
ls -la "$out"
