# Working on kannada-spell-rs

Instructions for anyone changing this repository, human or AI agent.

## What this is

A Kannada spell checker and suggestion engine in Rust, with a command-line tool, a WebAssembly package for the openkannada.org editor, and Hunspell export. It compiles the Hunspell dictionary of [kannada-spell](https://github.com/openkannada/kannada-spell) (stems with inflection classes, and the suffix rules kannada-morph generates) into finite-state maps keyed by aksharas, and adds akshara-level fuzzy search, a confusion model and frequency ranking.

## Commands

```sh
cargo test                                          # unit tests and doc tests, under 5 seconds
cargo fmt --all && cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo build --release && scripts/build.sh           # dist/kn_IN.kspell from data/
scripts/agreement.sh                                # the engine and Hunspell accept the same words
scripts/export-check.sh                             # the Hunspell export is the committed dictionary
scripts/speed-check.sh                              # a loose guard against slowdowns
scripts/wasm.sh && node scripts/wasm-smoke.mjs      # the WebAssembly package and its JS API
cargo bench -p kannada-spell                        # criterion, on dist/kn_IN.kspell
uvx reuse lint                                      # every file has a license
```

`scripts/evaluate.sh` reproduces every table in the README; it needs the held-out counts and generated misspellings from a kannada-spell build, Wikisource counts and the 2 older Hunspell dictionaries (see the README).

## Architecture

```text
crates/kannada-spell/        the library
  text.rs                    tokens with byte and UTF-16 offsets; the lookup key (kannadi canonical form, no joiners)
  alphabet.rs                aksharas as 16-bit ids, sorted so 1 first letter is 1 run of ids
  format.rs                  the binary encoding of a speller file
  speller.rs                 the compiled lexicon; analysis and checking by suffix stripping
  cost.rs                    the confusion model: substitution, insertion and rewrite costs
  distance.rs                akshara-level edit distance, and the fuzzy walk of a finite-state map
  suggest.rs                 the 3 candidate sources and the ranking
  compile.rs                 Hunspell .aff and .dic plus counts to a speller (feature "build")
  export.rs                  a speller back to Hunspell files (feature "build")
crates/kannada-spell-cli/    the kannada-spell command, including the evaluation
crates/kannada-spell-wasm/   wasm-bindgen bindings: the Speller class
data/dict/                   the Hunspell dictionary, copied from kannada-spell
data/freq/                   training word counts, for ranking
data/eval/                   the test set of misspellings
```

## Rules

- Inflection is described once, in kannada-spell. Do not edit `data/dict/`; change the paradigms there, rebuild, and copy the new files here with their commit in NOTICE.md.
- The engine must accept exactly what Hunspell accepts with the files `kannada-spell export` writes; `scripts/agreement.sh` checks it. Those files differ from `data/dict/` only in stems normalized on the way in (`scripts/export-check.sh`). The engine also rejects a sign typed twice, which normalization would otherwise hide.
- Every behavior change gets a test. For each new rule, remove it, confirm a test fails, then restore it. Run each such check on a scratch copy, under a timeout.
- Tune on `data/build/typos-dev.tsv` (made from the training split with `kannada-spell typos --from <train counts> --seed 2`), never on `data/eval/typos-test.tsv` or the held-out counts.
- Keep Alar entries (ODbL), Wikipedia-derived entries (CC BY) and government-derived entries (CC BY) in separate files in the repository. The compiled speller merges them and is a build output, ODbL as a whole.
- New files get SPDX headers or a `REUSE.toml` entry; `uvx reuse lint` must pass.
- Comments only for what the code cannot say.

## Commits

Sign your commits and sign off on them for the DCO (`git commit -S -s`); see CONTRIBUTING.md. Add no AI attribution lines such as Co-Authored-By trailers.

## Writing

Plain short sentences, American spelling, digits for numbers, no em dashes, no hype.
