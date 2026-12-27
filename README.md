# kannada-spell-rs

A fast, morphology-aware Kannada spell checker and suggestion engine in Rust. It runs as a Rust crate, a command-line tool and a WebAssembly package for the [openkannada.org](https://openkannada.org) editor, and writes Hunspell dictionaries for LibreOffice and Firefox.

A word is correct when it analyzes: when it splits into a known stem and a suffix that stem's class takes. ಮರಗಳಲ್ಲಿ is correct because ಮರ is a noun that takes ಗಳಲ್ಲಿ, not because ಮರಗಳಲ್ಲಿ is listed anywhere. Suggestions come from an akshara-level fuzzy search, keep the writer's suffix where they can, and are ranked by a model of common Kannada typing errors and by how often each word occurs.

```text
$ kannada-spell suggest ಮರಗಳಲ್ಲೀ ಪ್ರಾರಂಬಿಸಿದರು ವಿಶ್ವವಿದ್ಯಾಲಯಧಲ್ಲಿ ಕನನಡ ಅದರುಷ್ಟ
ಮರಗಳಲ್ಲೀ	ಮರಗಳಲ್ಲಿ, ಮರಗಳ, ಮರಗಳನ್ನು, ಮರಗಳಲ್ಲೇ, ಮನೆಗಳಲ್ಲಿ
ಪ್ರಾರಂಬಿಸಿದರು	ಪ್ರಾರಂಭಿಸಿದರು, ಪ್ರಾರಂಭಿಸಿದರೂ, ಆರಂಭಿಸಿದರು, ಪ್ರಾರಂಭಿಸಿದನು, ಪ್ರಾರಂಭಿಸಿದವು
ವಿಶ್ವವಿದ್ಯಾಲಯಧಲ್ಲಿ	ವಿಶ್ವವಿದ್ಯಾಲಯದಲ್ಲಿ, ವಿಶ್ವವಿದ್ಯಾಲಯದ, ವಿಶ್ವವಿದ್ಯಾನಿಲಯದಲ್ಲಿ, ವಿಶ್ವವಿದ್ಯಾಲಯದಲ್ಲಿನ, ವಿಶ್ವವಿದ್ಯಾಲಯದಲ್ಲೂ
ಕನನಡ	ಕನ್ನಡ, ಕಾನನದ, ಕದನದ, ಕನ್ನಡದ, ಜನನದ
ಅದರುಷ್ಟ	ಅದೃಷ್ಟ, ಆದರು, ಅದರು, ಆದರೂ, ಅದುಷ್ಟ
$ kannada-spell analyze ಮರಗಳಲ್ಲಿ ಬರುತ್ತಿದ್ದಾರೆ
ಮರಗಳಲ್ಲಿ	ಮರ+n+pl+loc
ಬರುತ್ತಿದ್ದಾರೆ	ಬರು+v+simul|ಇರು+v+pres.3p
```

## Quick start

```sh
cargo install --path crates/kannada-spell-cli
scripts/build.sh                                   # writes dist/kn_IN.kspell
kannada-spell suggest --limit 5 ಮರಗಳಲ್ಲೀ
```

## Results

[BENCHMARK.md](BENCHMARK.md) describes the method in full, so others can rerun it on their own checker. All tests use text the speller was not built from: every 10th article of the Kannada Wikipedia dump of 1 November 2026 (the dictionary and the frequencies come from the other 9), and Kannada Wikisource. Hunspell 1.7.6 runs the comparison dictionaries.

### Coverage

The share of running words accepted. The engine and Hunspell accept the same words from the same kannada-spell files (they differ only on forms of 1 stem the engine normalizes), so their rows are equal; the gain over the dictionaries Linux and LibreOffice users have today comes from the paradigms, not from this engine.

| Checker | Wikipedia, held out: tokens | types seen 5+ times | Wikisource: tokens | types seen 5+ times |
| --- | --- | --- | --- | --- |
| This engine | 90.2% | 91.7% | 86.6% | 80.2% |
| Hunspell with the same files (`kn_IN`, `kn_IN-wikipedia` and `kn_IN-government`) | 90.2% | 91.7% | 86.6% | 80.2% |
| Fedora `hunspell-kn` 1.0.3 (2009) | 65.7% | 40.0% | 58.1% | 17.9% |
| [kn-hunspell](https://github.com/mgharish/kn-hunspell) (2013) | 49.4% | 30.1% | 48.2% | 20.8% |

Wikipedia: 2,201,300 tokens, 331,936 word types. Wikisource: 8,126,242 tokens, 1,115,671 types, all of its main-namespace text: transcribed books and documents. This run does not separate pages by their proofreading status. The words rejected most often are names and loanwords (ಬ್ಯಾಪ್ಟಿಸಮ್, ಮಿನ್ನಿಯಾಪೋಲಿಸ್), abbreviations cut off at a period (ಮಿ, ಪ್ರ), Old Kannada in Wikisource (ಆಗಳ್, ಕೇಳ್ದು), and real misspellings in the text (ಹಾಗು, ವಿರುದ್ದ, ಪುರ್ಣ). None is a missing suffix chain, so the false-flag rate on Wikisource, 13.4% of tokens, is a matter of words the lexicon lacks, and of genuine errors in the text.

### Suggestions

Each set pairs a correct held-out word with 1 misspelling of it. A checker is scored on the first 2,000 misspellings it rejects: is the intended word its first suggestion, or in its first 5?

| Set | Checker | Misspellings accepted | First | Top 5 |
| --- | --- | --- | --- | --- |
| Confusion-model typos, 3,300 (`data/eval/typos-test.tsv`) | This engine | 2.3% | **95.4%** | **98.5%** |
| | Hunspell, same files | 2.3% | 80.8% | 92.5% |
| | `hunspell-kn` 1.0.3 | 0.1% | 46.9% | 53.7% |
| kannada-spell's confusions, 5,000 | This engine | 4.0% | **99.8%** | **100.0%** |
| | Hunspell, same files | 4.0% | 82.5% | 97.3% |
| | `hunspell-kn` 1.0.3 | 0.1% | 69.7% | 83.8% |
| kannada-spell's typing slips, 5,000 | This engine | 3.5% | **85.0%** | **97.3%** |
| | Hunspell, same files | 3.5% | 69.7% | 96.2% |
| | `hunspell-kn` 1.0.3 | 0.1% | 76.2% | 87.0% |

The confusion-model set has 300 misspellings of each of 11 kinds, made by `kannada-spell typos` from held-out words in proportion to their frequency, and kept only when the misspelling occurs nowhere in the corpus. Results by kind:

| Kind | Example | This engine, first / top 5 | Hunspell, same files | `hunspell-kn` 1.0.3 |
| --- | --- | --- | --- | --- |
| Vowel length | ಹಸಿಮೆಣಸೀನಕಾಯಿ | 99.4% / 100.0% | 85.5% / 100.0% | 44.0% / 53.8% |
| Aspiration | ಶಥಮಾನ | 100.0% / 100.0% | 90.7% / 100.0% | 57.1% / 67.6% |
| ಣ and ನ | ಣೀಡಿ | 99.5% / 100.0% | 85.8% / 99.5% | 57.1% / 65.4% |
| ಳ and ಲ | ಸಾಮಗ್ರಿಗಲು | 100.0% / 100.0% | 91.0% / 100.0% | 52.7% / 58.8% |
| Sibilants | ಹೆಶರಿಸಲಾಯಿತು | 98.9% / 100.0% | 89.7% / 100.0% | 54.9% / 58.2% |
| Retroflex and dental | ಹಿಡಿಡುಕೊಂಡರು | 100.0% / 100.0% | 64.1% / 92.8% | 51.6% / 67.0% |
| Anusvara and nasal | ಸಮ್ದರ್ಶನ | 100.0% / 100.0% | 100.0% / 100.0% | 41.2% / 45.1% |
| ೃ and ರು | ಅದರುಷ್ಟ | 97.3% / 100.0% | 100.0% / 100.0% | 15.5% / 16.6% |
| Arkavattu dropped or moved | ನಿಮಾಣದಲ್ಲಿ, ಧಮ್ರ | 98.4% / 99.5% | 70.3% / 81.9% | 57.7% / 62.1% |
| Typing slip | ಔಷಧಧ | 81.7% / 95.0% | 67.2% / 92.8% | 58.2% / 69.2% |
| 2 errors | ಉಳಿದುಕೊಮ್ಢು | 74.6% / 89.7% | 44.3% / 51.9% | 25.4% / 26.5% |

ZWJ and ZWNJ are not a kind here: the engine normalizes them away (and Hunspell's `IGNORE` drops them), so a joiner never makes a word wrong.

Read these numbers with 3 caveats:

- The confusion-model set comes from a list of confusions written for this project, the same errors the ranking prices cheaply. It measures how well the engine handles the errors it was designed for, not real typing. kannada-spell's sets were made earlier and independently, but its confusions are of the same kinds; its typing slips are random edits and the fairest test here.
- The first scoring of the confusion-model set gave 92.8% first and 97.5% in the top 5. After it, 5 changes came from errors in the development set (a moved arkavattu, an anusvara at the end of a word, letters swapped across aksharas, a cheaper 1-letter slip, a search gap after a hard edit), and the slip changes were also checked against kannada-spell's typing slips, whose first scoring was 70.3% and 86.7%. So the 2 rows are not clean held-out numbers; the development set rose by about as much, from 92.7% and 97.2% to 95.7% and 98.4%.
- Hunspell limits the time some of its suggestion methods may take, so its numbers move slightly between runs on a busy machine (80.3% and 80.2% first on the same set).

What each part adds, on the confusion-model set:

| Variant | First | Top 5 |
| --- | --- | --- |
| Everything | 95.4% | 98.5% |
| Without the stem walk that keeps the suffix | 95.0% | 98.0% |
| Without the suffixes of a known stem | 95.2% | 98.2% |
| Without the walk of counted words | 93.4% | 96.1% |
| Without frequency ranking | 91.5% | 97.7% |

The counted-word walk alone does most of the work; the 2 morphology-aware sources rescue inflected forms too rare to be counted. The tests also ablate each rule of the distance, the search and the compiler: removing any of 28 rules makes a test fail.

### Speed

| Measure | Result |
| --- | --- |
| Check, per word, all 331,936 held-out types | 3.1 µs mean, 6.1 µs p95 |
| Check, criterion, 5 correct words | 17 µs for all 5 |
| Suggest, per misspelling, the 2,000 scored | 13 to 28 ms mean, 11 to 17 ms median, 56 to 85 ms p95, across runs |
| Suggest, criterion, single words | 8 ms (ವಿರುದ್ದ) to 24 ms (ವಿಶ್ವವಿದ್ಯಾಲಯಧಲ್ಲಿ) |
| Load the speller | 97 ms |
| WebAssembly in Node 24: check, suggest, load | 3.5 µs, 21 ms, 162 ms |

These were taken on a 10-core Apple Silicon Mac shared with other jobs, at load averages of 35 to 140, where timings varied by 2 times from run to run, except the 2 load times and the WebAssembly times, which are medians of 5 runs at load averages of 4 to 8. Hunspell with the same files took 10 to 84 ms per suggestion in the same runs. The CI job measures on a GitHub-hosted Ubuntu runner with nothing else running (`scripts/speed-check.sh`, 300 test misspellings; these figures are from commit b54590f, before the last fix to the search, which finds a few more candidates):

| On the CI runner | Mean | Median | p95 |
| --- | --- | --- | --- |
| Check | 2.5 µs | 1.9 µs | 5.4 µs |
| Suggest | 10.9 ms | 8.2 ms | 25.5 ms |
| Suggest, WebAssembly in Node | 11.9 ms | | |

Checking is far under the 1 ms goal. Suggesting meets the 10 ms goal for the median word but not on average: long words with many possible suffix splits take 20 ms and more.

### Size

| File | Size | Gzipped | Brotli |
| --- | --- | --- | --- |
| `kannada_spell_wasm_bg.wasm` | 386 KB | 170 KB | |
| `kannada_spell_wasm.js` | 14 KB | 4 KB | |
| `kn_IN.kspell`, the full speller | 9.2 MB | 2.8 MB | 2.33 MB |
| `kn_IN-web.kspell`, for the web | 8.3 MB | 2.24 MB | 1.84 MB |

A speller holds the stems and their bases (192,237 keys, about 0.8 MB gzipped), the rules, and the counted words with their frequencies. The full speller counts the 239,892 correct words seen 3 or more times; the web speller only the 111,630 seen 10 or more times. On the sets above the web speller scores within 0.2 points of the full one: 95.2% and 98.4% on the confusion-model typos, 99.8% and 100.0% on the confusions, 85.2% and 97.5% on the slips. Frequencies are stored as powers of 1.25, which costs nothing measurable; powers of 2 saved 45 KB and cost 0.5 points.

## How it works

### The lexicon and analysis

The stems, their inflection classes and the suffix rules come from [kannada-spell](https://github.com/openkannada/kannada-spell), whose kannada-morph crate describes Kannada noun and verb inflection once, as paradigms with sandhi rules, and writes them as a Hunspell dictionary: 173,695 stems and 104,768 suffix rules in 18 classes. This engine compiles those files; it does not describe inflection a second time.

Each stem is stored in a finite-state map (the [`fst`](https://crates.io/crates/fst) crate) under every base a rule makes of it: ಕಾಡು is stored as ಕಾಡು and, for the suffixes that drop its ು, as ಕಾಡ. The suffixes are in a second map, keyed by their bytes reversed, so 1 pass over the end of a word finds every suffix it could end in. A word is checked by trying each such split: is the rest a stored base, and does a rule of that stem's class join them? The answer comes with its reading (ಮರ+n+pl+loc), and `kannada-spell analyze` prints every reading.

Words are looked up in the [kannadi](https://github.com/openkannada/kannadi) canonical form ([NORMALIZATION.md](https://github.com/openkannada/kannadi/blob/main/NORMALIZATION.md)) without zero-width joiners, so a word typed with a joiner or with a vowel sign in 2 parts is not flagged. A sign typed twice (ಮರಗಳಲ್ಲಿಿ) is flagged, because the writer sees it drawn on a dotted circle, and the word without it is the first suggestion.

The Kannada zero ೦ looks the same as the anusvara, and keyboards and OCR put it in words: ಎ೦ದು for ಎಂದು. A zero between a letter or vowel sign and a letter is read as an anusvara, so the word is flagged whole and the first suggestion is the same word with ಂ. Other zeros stay digits: ೧೦ರಂದು and ರೂ೧೦೦ are left alone. Of 462 words that Kannada Wikipedia editors corrected this way, on 3,904 pages, 99.6% are flagged and 98.9% get the editor's word first.

The maps store words as aksharas, not code points: every akshara (ಕ, ನ್ನ, ಸ್ತ್ರೀ) has a 16-bit id, 4,898 in all, and a word is its ids, 2 bytes each. The ids are sorted, so the aksharas that start with 1 letter have neighboring ids.

### Suggestions

**Distance.** The edit distance aligns whole aksharas. Adding or dropping an akshara costs 1. Replacing one akshara with another costs the character-level distance between them under the confusion model, at most 1: ಕಿ for ಕೀ costs 0.3, ಕ for ಮ costs 1. The confusion model prices the errors Kannada writers make:

| Error | Example | Cost |
| --- | --- | --- |
| Vowel length | ಕಿ for ಕೀ | 0.3 |
| Aspiration | ದ for ಧ | 0.3 |
| ಣ and ನ, ಳ and ಲ | ಣ for ನ | 0.3 |
| Anusvara for a nasal and virama | ಸಂದ for ಸನ್ದ | 0.3 |
| Sibilants | ಶ, ಷ, ಸ | 0.35 to 0.4 |
| ಋ or ೃ as ರು, ್ರು or ರಿ | ಅದರುಷ್ಟ for ಅದೃಷ್ಟ | 0.4 to 0.5 |
| A dropped arkavattu, ya or ra subscript | ಕಾಯ for ಕಾರ್ಯ | 0.5 |
| Retroflex and dental | ತ for ಟ | 0.5 |
| A dropped ಾ or virama | ಕನನಡ for ಕನ್ನಡ | 0.5, 0.6 |
| Swapped neighbors | ವ್ರಗ for ವರ್ಗ | 0.8 |
| Anything else | | 1 |

ZWJ and ZWNJ cost nothing: normalization removes them before any comparison. A slip that moves a character across an akshara boundary (a dropped virama, ಸನ್ದ for ಸಂದ, ದರು for ದೃ) is priced as 1 edit of a 2-akshara block. At most 1 edit of cost 0.75 or more is allowed, with any number of cheaper confusions, within a budget of 2 (1 for words of 1 or 2 aksharas).

**Search.** A fuzzy search walks a map's automaton 1 akshara at a time, keeping 1 row of the distance table per depth, and leaves a branch as soon as no extension can come in under budget. This is the Levenshtein-automaton method, and it serves SymSpell's purpose, never enumerating the dictionary, without SymSpell's index of deletions: the map that answers exact lookups also answers fuzzy ones, so the WebAssembly data stays small. Once a path has spent its 1 hard edit, a child akshara must match the word cheaply, which fixes its first letter to a few choices, and with sorted ids the search skips the rest of a node at once. The cheap substitutes of each akshara of the word are listed up front, in SymSpell's spirit, so the walk prices them by lookup.

**Candidates** come from 3 sources, all within budget:

1. The suffix is right and the stem is wrong (ಮಾರಗಳಲ್ಲಿ): 1 walk of the stems with the whole word. Each column of the distance table is a prefix of the word, so wherever the word could split into a base and a suffix, that column prices the stem found against the base, and the suggestion keeps the writer's suffix.
2. The stem is right and the suffix is wrong (ಮರಗಳಲ್ಲು): the forms of each stem of 2 or more aksharas that the word starts with.
3. Everything else: a walk of the 239,892 correct words seen 3 or more times in the training text.

Every candidate is a word the speller accepts. They are ranked by edit cost plus 0.08 times the negative log of their frequency, a weight chosen on misspellings of training-split words. A form too rare to be counted gets an estimate from its stem's and its suffix's frequencies. The affix file can name the words a whole misspelling gets first, as Hunspell's anchored `REP ^miss$ word` rules do; kannada-spell uses them so that ತಹಸಿಲ್ದಾರ್ and its neighbors get the standard ತಹಶೀಲ್ದಾರ್ first and the accepted ತಹಸೀಲ್ದಾರ್ second.

## Use it

### The command

```sh
cargo install --path crates/kannada-spell-cli
scripts/build.sh                                   # dist/kn_IN.kspell and the smaller dist/kn_IN-web.kspell
kannada-spell check ಮರಗಳಲ್ಲಿ ಮರಗಳಲ್ಲೀ             # ok, wrong
kannada-spell check < text.txt                     # byte offsets and each misspelled word
kannada-spell suggest --limit 5 ಮರಗಳಲ್ಲೀ
kannada-spell analyze ಮರಗಳಲ್ಲಿ
kannada-spell export --out dist/kn_IN              # dist/kn_IN.aff, kn_IN.dic, kn_IN-wikipedia.dic, kn_IN-government.dic
kannada-spell export --merge --out dist/kn-IN      # 1 word list, as Firefox needs
```

`--data` or `KANNADA_SPELL_DATA` points at another speller file.

### The crate

```rust
let speller = kannada_spell::Speller::from_bytes(&std::fs::read("dist/kn_IN.kspell")?)?;
assert!(speller.check("ಮರಗಳಲ್ಲಿ"));
let fixes: Vec<String> = speller.suggest("ಮರಗಳಲ್ಲೀ", 5);
let readings = speller.analyze("ಬಂದಿದ್ದಾರೆ");
let marks = speller.check_text("ಇದು ಮರಗಳಲ್ಲೀ ಇದೆ"); // byte and UTF-16 offsets
```

`kannada_spell::compile::compile` builds a speller from any Hunspell dictionary that uses only suffix rules without continuation classes, and `kannada_spell::export::hunspell` writes one back. Build without default features (`default-features = false`) to leave both out, as the WebAssembly package does.

### WebAssembly

```sh
scripts/wasm.sh                                    # dist/wasm/: kannada_spell_wasm.js and _bg.wasm
```

```js
import init, { Speller } from "./kannada_spell_wasm.js";
await init();
// scripts/build.sh writes dist/kn_IN-web.kspell; serve it under a name with its format version.
const file = `kn_IN-web.v${Speller.formatVersion()}.kspell`;
const speller = Speller.load(new Uint8Array(await (await fetch(file)).arrayBuffer()));
speller.check("ಮರಗಳಲ್ಲಿ");              // true
speller.suggest("ಮರಗಳಲ್ಲೀ", 5);          // ["ಮರಗಳಲ್ಲಿ", ...]
speller.analyze("ಮರಗಳಲ್ಲಿ");             // [{ lemma: "ಮರ", pos: "n", tags: "+pl+loc" }]
speller.checkText(text);                 // [{ start, end, word }], offsets in UTF-16 units for String.slice
speller.addWord("ಕನ್ನಡಿಗ");              // accept a word for this session
speller.addWords(savedWords);            // accept a saved list at once
speller.free();
```

`checkText` checks only Kannada words: a run of Kannada joined to a digit or a Latin letter (2020ರ, ಮರabc) is skipped. It returns no suggestions; ask `suggest` when a mark is opened. `Speller.load` fails with a clear message when the file's format version differs from the module's. The module touches no DOM, so it runs the same way in a module Web Worker, which keeps `checkText` on a long document off the typing thread. `node scripts/wasm-smoke.mjs` checks this API in Node. The speller file ships next to the page and is under the ODbL 1.0 as a whole; see [DATA-LICENSE.md](DATA-LICENSE.md).

### Hunspell

`kannada-spell export` writes the speller's rules and stems as Hunspell files. `scripts/export-check.sh` checks that they are the committed kannada-spell dictionary, except 1 stem that the kannadi canonical form spells differently (ಅಷರಫಿ಼, with a nukta after the vowel sign), and `scripts/agreement.sh` that Hunspell with the exported files and the engine accept exactly the same words: 374,152 of them, the frequency list and every word of the evaluation sets. With the committed files instead, they also agree on all of them. The packages for LibreOffice and Firefox are built in kannada-spell.

## Reproduce

```sh
cargo build --release
scripts/build.sh
scripts/evaluate.sh HELD_OUT WIKISOURCE MISSPELLINGS TYPOS HUNSPELL_KN_1_0_3 KN_HUNSPELL_2013
cargo bench -p kannada-spell
scripts/wasm.sh && node scripts/wasm-smoke.mjs
```

- `HELD_OUT`, `MISSPELLINGS` and `TYPOS` are `data/build/wiki-test.tsv`, `misspellings.tsv` and `typos.tsv` from a kannada-spell build of the 1 November 2026 dump (see its README).
- `WIKISOURCE` is `kannada-spell counts < text`, with the text of the Hugging Face `wikimedia/wikisource` 20231201 Kannada split.
- `HUNSPELL_KN_1_0_3` is `kn_IN` from Fedora's source, `kannada.oxt` (SHA-512 starting `f92a88cd`); `KN_HUNSPELL_2013` is `kn_IN` from [mgharish/kn-hunspell](https://github.com/mgharish/kn-hunspell).
- `data/eval/typos-test.tsv` was made with `kannada-spell typos --from HELD_OUT --exclude TRAIN --n 3300 --seed 1`, where TRAIN is kannada-spell's `wiki-train.tsv`. The development set the ranking was tuned on was made the same way from TRAIN with `--exclude HELD_OUT --n 2200 --seed 2`.

## Related

- [kannada-spell](https://github.com/openkannada/kannada-spell): the dictionary, paradigms and Hunspell packages this engine reads.
- [kannadi](https://github.com/openkannada/kannadi): the Kannada normalization profile and akshara segmentation.
- [openkannada.org/spell-check](https://openkannada.org/spell-check/): the spell checker's page, and the editor that runs the WebAssembly package.

## License

The code is under the MIT License or the Apache License 2.0, at your option. The data files have their own licenses: [DATA-LICENSE.md](DATA-LICENSE.md) lists each one, and [NOTICE.md](NOTICE.md) the third-party material.

Contains information from Alar by V. Krishna (https://alar.ink), made available under the Open Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/).

Includes words counted in Kannada Wikipedia (https://kn.wikipedia.org), written by its contributors, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).

Includes words counted in publications of the Government of Karnataka, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).

Part of [Open Kannada](https://github.com/openkannada), free and open-source tools that make Kannada work properly on computers. Open Kannada is supported by [DataRavel Inc. (dba Luminik)](https://www.luminik.io).

Open Kannada is built by its founding members, Prasad Subrahmanya and Neha Prasad.
