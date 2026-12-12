# Data license

The code in this repository is under the MIT License or the Apache License 2.0, at your option (see `LICENSE-MIT` and `LICENSE-APACHE`). The data files are not. Each has 1 license:

| File | License | What it is |
| --- | --- | --- |
| `data/dict/kn_IN.dic` | Open Database License 1.0 | Stems and inflection classes from Alar, copied from [kannada-spell](https://github.com/openkannada/kannada-spell) |
| `data/dict/kn_IN-wikipedia.dic` | CC BY 4.0 | Names, loanwords and other stems induced from Kannada Wikipedia, copied from kannada-spell |
| `data/dict/kn_IN-government.dic` | CC BY 4.0 | Office titles, scheme names, loanwords and other words induced from Government of Karnataka publications, copied from kannada-spell |
| `data/dict/kn_IN.aff` | MIT OR Apache-2.0 | The suffix rules kannada-spell generates from its paradigms; no Alar, Wikipedia or government text |
| `data/freq/kn-wiki-train.tsv` | CC BY 4.0 | Counts of words seen 3 or more times in the training split of Kannada Wikipedia |
| `data/eval/typos-test.tsv` | CC BY 4.0 | Held-out Wikipedia words with generated misspellings, for testing suggestions |

The full license texts are in `LICENSES/`. The Alar entries, the Wikipedia words and the government words stay in separate files, so each list can be used on its own under its own license.

## The compiled speller

`kannada-spell build` compiles the affix file, the 3 word lists and the frequencies into 1 file, `dist/kn_IN.kspell`. It is a database derived from Alar, so the file as a whole is licensed under the ODbL 1.0, with credit to Alar, Kannada Wikipedia and the government publications. CC BY 4.0 allows the Wikipedia and government words and the counts to be shared this way, as long as the credit is kept. The same holds for `dist/kn_IN-web.kspell`, the smaller build for web pages. Both are build outputs and are not stored in the repository. Anyone who ships it, for example to a web page, ships these notices with it:

> Contains information from Alar by V. Krishna (https://alar.ink), made available under the Open Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/).

> Includes words counted in Kannada Wikipedia (https://kn.wikipedia.org), written by its contributors, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).

> Includes words counted in publications of the Government of Karnataka, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).

The same holds for a Hunspell dictionary written with `kannada-spell export --merge`. Without `--merge`, the export writes the 3 word lists as separate files again, each under its own license.

## Word counts

Single words and their counts are facts, so the counts carry no share-alike obligation from Wikipedia's CC BY-SA text. They are offered under CC BY 4.0 with credit to Kannada Wikipedia and its contributors. The held-out counts used for testing, and the Kannada Wikisource counts, are not stored here; `scripts/evaluate.sh` takes them as inputs.
