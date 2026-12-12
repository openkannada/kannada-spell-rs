# Notice

kannada-spell-rs. Copyright 2026 The Open Kannada Authors. The code is under the MIT License or the Apache License 2.0, at your option. Docs and data written for this project are under CC BY 4.0.

This repository includes or is built from the third-party material below. [DATA-LICENSE.md](DATA-LICENSE.md) says which license applies to each data file, and `REUSE.toml` covers every file.

| Material | License | How it is used | In this repository |
| --- | --- | --- | --- |
| [kannada-spell](https://github.com/openkannada/kannada-spell) commit `ec9dc73c20016b10a62580ed9e409a7c1c41783c` | MIT OR Apache-2.0 for the rules; data as below | Its Hunspell files are the lexicon and suffix rules this engine compiles | Yes, as `data/dict/` |
| [Alar](https://github.com/alar-dict/data) by V. Krishna, commit `8651ccf8e92184ca17e234eeb6c947d8d52dd5c4`, through kannada-spell | ODbL 1.0 | Headwords and parts of speech are the stems of `data/dict/kn_IN.dic` | Yes, as `data/dict/kn_IN.dic` (ODbL 1.0) |
| [Kannada Wikipedia](https://kn.wikipedia.org), dump of 1 November 2026, by its contributors | CC BY-SA 4.0 | Induced stems; word counts rank suggestions; held-out words make the tests | Yes, as `data/dict/kn_IN-wikipedia.dic`, `data/freq/kn-wiki-train.tsv` and `data/eval/typos-test.tsv`: single words and counts, offered under CC BY 4.0 with credit to Kannada Wikipedia. The dump itself is not stored. |
| 774 Kannada publications of the Government of Karnataka, from state, district and department websites, through kannada-spell | Copyright of the Government of Karnataka | Induced words | Yes, as `data/dict/kn_IN-government.dic`: single words, which are facts, offered under CC BY 4.0 with credit to the Government of Karnataka publications. The documents are not stored. |
| [Kannada Wikisource](https://kn.wikisource.org), Hugging Face `wikimedia/wikisource` 20231201 | CC BY-SA 4.0, and public domain works | Coverage test only | No |
| [kannadi](https://github.com/openkannada/kannadi) | MIT OR Apache-2.0 | Normalization and akshara segmentation, as a dependency | No |
| Fedora `hunspell-kn` 1.0.3 and [kn-hunspell](https://github.com/mgharish/kn-hunspell) | Their own licenses | Benchmark comparison only | No |
| [SymSpell](https://github.com/wolfgarbe/SymSpell), [mlmorph](https://github.com/smc/mlmorph), Levenshtein automata | MIT, MIT, published method | Ideas only: no code is copied | No |
| Rust crates in `Cargo.lock` | MIT, Apache-2.0 and other permissive licenses | Build dependencies | No |

Contains information from Alar by V. Krishna (https://alar.ink), made available under the Open Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/).

Includes words counted in Kannada Wikipedia (https://kn.wikipedia.org), written by its contributors, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).

Includes words counted in publications of the Government of Karnataka, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).
