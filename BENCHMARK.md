# A spell-checker benchmark for Kannada

This is the method behind the numbers in the README, written so that others can rerun it on their own Kannada checker, or adapt it to another Indic script. As far as we know, no Indic spell-checker benchmark with misspelling pairs had been published before this one. It measures 3 things: how much correct text a checker accepts, how many misspellings it lets through, and whether its suggestions contain the word the writer meant.

## 1. Split the text before building anything

Take a large body of edited text and split it by document, not by sentence. We use the Kannada Wikipedia dump of 1 November 2026: every 10th article is held out, and the other 9 are the training text. Everything a checker learns from, such as its word list, its frequencies or the tuning of its ranking, comes from the training text only. Every measure below uses the held-out text.

Count word tokens with 1 tokenizer and 1 normalization for all checkers. Ours (`kannada-spell counts`):

- A word is a run of Kannada letters, signs and joiners that starts with a letter.
- A run written straight after a digit or a Latin letter (೧೯೯೦ರಲ್ಲಿ, BBCಯ) is a suffix on something else and is skipped.
- Words are compared in the kannadi canonical form ([NORMALIZATION.md](https://github.com/openkannada/kannadi/blob/main/NORMALIZATION.md)) without zero-width joiners, because joiners change how a word is drawn, not how it is spelled.

A second, independent text guards against fitting 1 source. We use the main namespace of Kannada Wikisource, which is transcribed books and documents.

## 2. Coverage

The share of held-out running words (tokens) the checker accepts, and the share of word types seen 5 or more times. Coverage on edited text is an upper bound on correctness, not a measure of it: edited text has its own misspellings (ವಿರುದ್ದ for ವಿರುದ್ಧ), and a checker that accepts them scores higher. Report the most frequent rejected words, so readers can see whether they are names, loanwords, abbreviations, old spellings or real errors.

## 3. Misspellings

A misspelling is a correct held-out word with 1 error (2 for the "2 errors" kind). Draw words in proportion to their frequency in the held-out text, so common words count more, as they do in writing. Keep a misspelling only when:

- the result is well-formed script (no vowel sign after a space, no 2 vowel signs on 1 consonant), because a malformed string is trivially rejected and flatters every checker;
- it occurs nowhere in the training or held-out text, so it is not a real word or a common variant;
- its normalized form differs from the correct word (a doubled sign collapses under normalization).

We make 300 misspellings of each of 11 kinds, from a list of errors Kannada writers make (`crates/kannada-spell-cli/src/typos.rs`):

| Kind | What changes | Example |
| --- | --- | --- |
| length | a short vowel for a long one or the reverse, or ಾ dropped or added | ಹಸಿಮೆಣಸಿನಕಾಯಿ to ಹಸಿಮೆಣಸೀನಕಾಯಿ |
| aspiration | ಕ ಖ, ಗ ಘ, ಚ ಛ, ಜ ಝ, ಟ ಠ, ಡ ಢ, ತ ಥ, ದ ಧ, ಪ ಫ, ಬ ಭ | ಶತಮಾನ to ಶಥಮಾನ |
| na-nna | ನ and ಣ | ನೀಡಿ to ಣೀಡಿ |
| la-lla | ಲ and ಳ | ಸಾಮಗ್ರಿಗಳು to ಸಾಮಗ್ರಿಗಲು |
| sibilant | ಶ, ಷ and ಸ | ಹೆಸರಿಸಲಾಯಿತು to ಹೆಶರಿಸಲಾಯಿತು |
| retroflex | ತ ಟ and ದ ಡ | ಹಿಡಿದುಕೊಂಡರು to ಹಿಡಿಡುಕೊಂಡರು |
| nasal | an anusvara for a nasal and virama, or the reverse | ಸಂದರ್ಶನ to ಸಮ್ದರ್ಶನ |
| vocalic-r | ೃ written as ್ರು or ರು | ಅದೃಷ್ಟ to ಅದರುಷ್ಟ |
| arkavattu | ರ್ before a consonant dropped, or moved after it | ನಿರ್ಮಾಣ to ನಿಮಾಣ, ಧರ್ಮ to ಧಮ್ರ |
| slip | 1 character deleted, doubled or swapped with the next, or a vowel sign replaced | ಔಷಧ to ಔಷಧಧ |
| double | 2 of the above | ಉಳಿದುಕೊಂಡು to ಉಳಿದುಕೊಮ್ಢು |

Zero-width joiners are not a kind: normalization removes them, so a joiner must never make a word wrong. Test that separately.

Make a second, development set the same way from training-text words, and tune on it only.

The kinds are hypotheses about how Kannada is mistyped, drawn from experience and from legacy-keyboard habits, not measured from real typing. A checker whose ranking was designed around the same list scores well on it partly by construction, so also report random slips (the "slip" kind alone, or an independent set) and, when it exists, a set of real corrections mined from Wikipedia edit history.

## 4. Scoring suggestions

For each checker:

1. Count the misspellings it accepts. Some are rare real words (ತಿವಿ, ರಜನ), so this is not all error, but a checker that accepts many lets errors through.
2. Of the misspellings it rejects, take the first 2,000 in file order and ask for suggestions.
3. Report the share where the intended word is the first suggestion, and where it is among the first 5, overall and by kind.

Each checker is scored on its own first 2,000 rejected misspellings, so a checker that rejects more is not penalized for it. Report the time per suggestion, and the machine and its load, since shared machines vary by 2 times or more.

## 5. Rerun it

```sh
kannada-spell counts < held-out.txt > held-out.tsv
kannada-spell typos --from held-out.tsv --exclude train.tsv --n 3300 --seed 1 > typos-test.tsv
kannada-spell typos --from train.tsv --exclude held-out.tsv --n 2200 --seed 2 > typos-dev.tsv
kannada-spell coverage --counts held-out.tsv --hunspell "Other=path/to/other_dic"
kannada-spell accuracy --pairs typos-test.tsv --by-kind --hunspell "Other=path/to/other_dic"
```

`--hunspell LABEL=PATH` runs any Hunspell dictionary through the same protocol; any other checker can be added by implementing the `Checker` trait in `crates/kannada-spell-cli/src/eval.rs`. `typos` needs a speller to confirm that each source word is correct; pass the checker's own `.kspell` file with `--data` if you want the source words drawn from what it accepts. `data/eval/typos-test.tsv` is our test set, made from held-out Kannada Wikipedia words, under CC BY 4.0.

## Related work

- [mlmorph](https://github.com/smc/mlmorph) (SMC, Malayalam) is the precedent for a finite-state analyzer that drives a spell checker and reports coverage on a fixed corpus. Its spell checker publishes no suggestion accuracy; this benchmark adds that.
- [apertium-kan](https://github.com/apertium/apertium-kan) is a Kannada morphological transducer under GPL-3.0. It is not used here; comparing its analyses with ours on the held-out words is planned, as a test oracle only.
- [SymSpell](https://github.com/wolfgarbe/SymSpell) and Levenshtein automata are the methods the suggestion search builds on.
