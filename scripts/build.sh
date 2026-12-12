#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 The Open Kannada Authors
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Builds dist/kn_IN.kspell from the committed Hunspell dictionary and word frequencies,
# and dist/kn_IN-web.kspell, which counts only words seen 10 or more times, for the web.
#   scripts/build.sh [kannada-spell binary]
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${1:-${CARGO_TARGET_DIR:-target}/release/kannada-spell}
"$bin" build \
  --aff data/dict/kn_IN.aff \
  --dic kn_IN=data/dict/kn_IN.dic \
  --dic wikipedia=data/dict/kn_IN-wikipedia.dic \
  --dic government=data/dict/kn_IN-government.dic \
  --counts data/freq/kn-wiki-train.tsv \
  --out dist/kn_IN.kspell
"$bin" build \
  --aff data/dict/kn_IN.aff \
  --dic kn_IN=data/dict/kn_IN.dic \
  --dic wikipedia=data/dict/kn_IN-wikipedia.dic \
  --dic government=data/dict/kn_IN-government.dic \
  --counts data/freq/kn-wiki-train.tsv \
  --min-count 10 \
  --out dist/kn_IN-web.kspell
