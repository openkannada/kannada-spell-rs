// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Suggestions for a misspelled word.
//!
//! Candidates come from 3 places, all within an akshara-level cost budget of the word:
//!
//! 1. The suffix is right and the stem is wrong, as in ಮಾರದಲ್ಲಿ for ಮರದಲ್ಲಿ: for each
//!    suffix the word could end in, a fuzzy search of the stems for what comes before it.
//!    The suggestion keeps the writer's suffix.
//! 2. The stem is right and the suffix is wrong, as in ಮರಡಲ್ಲಿ: every form of each stem
//!    the word starts with.
//! 3. A fuzzy search of the words seen in the training text, for everything else.
//!
//! Every candidate is a word the speller accepts. They are ranked by edit cost plus a
//! weight times the negative log of their corpus frequency.

use std::collections::HashMap;

use crate::alphabet::aksharas;
use crate::cost::char_distance;
use crate::distance::{Query, cell_cost};
use crate::speller::{Speller, Split};
use crate::text::{key, with_anusvaras};

/// Knobs for [`Speller::suggest_with`]. The defaults were tuned on typos made from the
/// training text, not on the evaluation sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The cost budget for words of 1 or 2 aksharas.
    pub short_budget: f32,
    /// The cost budget for longer words.
    pub budget: f32,
    /// How much a factor of e in frequency is worth, in edit cost.
    pub frequency_weight: f32,
    /// Look for the stem with the writer's suffix kept (source 1).
    pub stems: bool,
    /// Look for the suffix of a stem the word starts with (source 2).
    pub suffixes: bool,
    /// Look through the words of the training text (source 3).
    pub forms: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            short_budget: 1.0,
            budget: 2.0,
            frequency_weight: 0.08,
            stems: true,
            suffixes: true,
            forms: true,
        }
    }
}

/// A suggestion with its edit cost and its ranking score (lower is better).
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub word: String,
    pub cost: f32,
    pub score: f64,
}

const MAX_AKSHARAS: usize = 30;
const MAX_AKSHARA_CHARS: usize = 14;
const MAX_CHARS: usize = 80;

impl Speller {
    /// Up to `limit` corrections for `word`, best first; none when it is correct.
    pub fn suggest(&self, word: &str, limit: usize) -> Vec<String> {
        if self.check(word) {
            return Vec::new();
        }
        if let Some(word) = with_anusvaras(word) {
            return if self.check(&word) {
                vec![word]
            } else {
                self.suggest(&word, limit)
            };
        }
        self.suggest_with(word, &Tuning::default())
            .into_iter()
            .take(limit)
            .map(|s| s.word)
            .collect()
    }

    /// Every candidate for `word` under `tuning`, ranked.
    pub fn suggest_with(&self, word: &str, tuning: &Tuning) -> Vec<Suggestion> {
        let k = key(word);
        let aks = aksharas(&k);
        let n = aks.len();
        // The longest aksharas in the lexicon have 11 characters (ರ್ಮ್ಸ್ಟ್ರಾಂ). Listing the cheap
        // variants of an akshara grows with the 4th power of its length, so far longer
        // ones, or many long ones, would stall.
        if n == 0
            || n > MAX_AKSHARAS
            || k.chars().count() > MAX_CHARS
            || aks.iter().any(|a| a.chars().count() > MAX_AKSHARA_CHARS)
            || !k.chars().any(crate::text::is_letter)
        {
            return Vec::new();
        }
        let budget = if n <= 2 {
            tuning.short_budget
        } else {
            tuning.budget
        };
        let q = Query::new(self.alphabet(), &k);
        let mut found: HashMap<String, (f32, f64)> = HashMap::new();
        // Prices a candidate once: its cost, when the caller does not know it, and its
        // frequency, which only a new candidate needs.
        let mut offer =
            |cand: String, cost: Option<f32>, split: Option<Split>, count: Option<f64>| {
                if cand == k || found.contains_key(&cand) {
                    return;
                }
                let cost = cost.unwrap_or_else(|| q.distance(&cand));
                if cost <= budget {
                    let f = count.unwrap_or_else(|| self.frequency(&cand, split));
                    found.insert(cand, (cost, f));
                }
            };

        if tuning.forms {
            for hit in q.search(self.forms.as_fst(), budget) {
                let cand = self.alphabet().decode_ids(&hit.ids);
                offer(
                    cand,
                    Some(hit.cost),
                    None,
                    Some(crate::speller::level_count(hit.value)),
                );
            }
        }

        if tuning.stems {
            for (cand, split, cost) in self.stem_candidates(&k, &q, budget, tuning.short_budget) {
                offer(cand, cost, Some(split), None);
            }
        }

        if tuning.suffixes {
            let total_chars = k.chars().count();
            for (i, _) in k.char_indices().skip(1) {
                let (base, rest) = k.split_at(i);
                let base_chars = base.chars().count();
                // A 1-akshara stem matches the start of too many words to be worth its forms.
                if aksharas(base).len() < 2 {
                    continue;
                }
                // Each suffix makes 1 candidate on this base, whichever entries share it.
                let mut tried: HashMap<u32, bool> = HashMap::new();
                for (entry, strip) in self.postings(base) {
                    if strip == 0 {
                        offer(
                            base.to_string(),
                            None,
                            Some(Split {
                                entry,
                                strip,
                                rule: None,
                                base_len: base.len(),
                            }),
                            None,
                        );
                    }
                    for &flag in self.flags_of(entry) {
                        let Some(buckets) = self.by_flag_strip.get(&(flag, strip)) else {
                            continue;
                        };
                        let rest_chars = total_chars - base_chars;
                        let lengths =
                            rest_chars.saturating_sub(2)..(rest_chars + 3).min(buckets.len());
                        for &r in buckets.get(lengths).into_iter().flatten().flatten() {
                            let rule = &self.parts.rules[r as usize];
                            if tried.get(&rule.add) == Some(&true) {
                                continue;
                            }
                            let add = &self.parts.adds[rule.add as usize];
                            let near = *tried
                                .entry(rule.add)
                                .or_insert_with(|| char_distance(rest, add) <= budget + 1.0);
                            if !near || !self.rule_applies(rule, entry, base) {
                                continue;
                            }
                            tried.insert(rule.add, true);
                            let split = Split {
                                entry,
                                strip,
                                rule: Some(r),
                                base_len: base.len(),
                            };
                            offer(format!("{base}{add}"), None, Some(split), None);
                        }
                    }
                }
            }
        }

        let total = self.parts.total.max(1) as f64;
        let mut out: Vec<Suggestion> = found
            .into_iter()
            .map(|(word, (cost, freq))| {
                let surprise = -((freq + 0.5) / total).ln();
                Suggestion {
                    score: f64::from(cost) + f64::from(tuning.frequency_weight) * surprise,
                    word,
                    cost,
                }
            })
            .collect();
        out.sort_by(|a, b| {
            a.score
                .total_cmp(&b.score)
                .then_with(|| a.word.cmp(&b.word))
        });
        // The affix file names the words a whole misspelling must get first, as Hunspell does.
        if let Some(words) = self.whole_word_reps.get(&k) {
            let firsts: Vec<&String> = words.iter().filter(|w| self.check_key(w)).collect();
            out.retain(|s| !firsts.contains(&&s.word));
            for (i, word) in firsts.into_iter().enumerate() {
                out.insert(
                    i,
                    Suggestion {
                        word: word.clone(),
                        cost: 0.0,
                        score: f64::NEG_INFINITY,
                    },
                );
            }
        }
        // A sign typed twice in a word that is otherwise right: the fix is the word itself.
        if crate::text::has_doubled_mark(word) && self.check_key(&k) {
            out.insert(
                0,
                Suggestion {
                    word: k,
                    cost: 0.0,
                    score: f64::NEG_INFINITY,
                },
            );
        }
        out
    }

    /// Source 1: 1 walk of the stems with the whole word. Each column of the distance
    /// table is a prefix of the word, so where the word could split into a base and a
    /// suffix, the column at the split prices the stem found against the base.
    fn stem_candidates(
        &self,
        k: &str,
        q: &Query,
        budget: f32,
        short_budget: f32,
    ) -> Vec<(String, Split, Option<f32>)> {
        let aks: Vec<&str> = aksharas(k);
        let n = aks.len();
        let mut starts = Vec::with_capacity(n + 1);
        let mut pos = 0;
        for a in &aks {
            starts.push(pos);
            pos += a.len();
        }
        starts.push(pos);
        // Where each suffix leaves the base: after akshara i, or inside akshara i.
        let mut splits: Vec<(usize, bool, u32, usize)> = Vec::new();
        for (add_len, add) in self.suffixes(k) {
            let base_len = k.len() - add_len;
            if add_len == 0 || base_len == 0 {
                continue;
            }
            match starts.binary_search(&base_len) {
                Ok(i) => splits.push((i, true, add, base_len)),
                Err(i) => splits.push((i - 1, false, add, base_len)),
            }
        }
        // (stem ids, its value, the suffix kept, the cost when the walk knows it)
        type Stem = (Vec<u16>, u64, Option<u32>, Option<f32>);
        let mut found: Vec<Stem> = Vec::new();
        q.walk(self.bases.as_fst(), budget, &mut |ids, value, rows| {
            let j = ids.len();
            let whole_word = cell_cost(rows[j][n]);
            if whole_word <= budget {
                found.push((ids.to_vec(), value, None, Some(whole_word)));
            }
            for &(i, whole, add, _) in &splits {
                let cost = if whole {
                    cell_cost(rows[j][i])
                } else {
                    cell_cost(rows[j - 1][i])
                };
                // A stem of 1 or 2 aksharas gets the budget of a word that short.
                if cost
                    <= if i <= 2 {
                        short_budget.min(budget)
                    } else {
                        budget
                    }
                {
                    found.push((ids.to_vec(), value, Some(add), whole.then_some(cost)));
                }
            }
        });
        let p = &self.parts;
        let mut out = Vec::new();
        for (ids, value, add, cost) in found {
            let base = self.alphabet().decode_ids(&ids);
            let v = value as usize;
            for i in p.post_start[v] as usize..p.post_start[v + 1] as usize {
                let (entry, strip) = (p.post_entry[i], p.post_strip[i]);
                match add {
                    None if strip == 0 => {
                        out.push((
                            base.clone(),
                            Split {
                                entry,
                                strip,
                                rule: None,
                                base_len: base.len(),
                            },
                            cost,
                        ));
                    }
                    None => {}
                    Some(add) => {
                        for &r in self.rules_with_add(add) {
                            let rule = &p.rules[r as usize];
                            if rule.strip == strip && self.rule_applies(rule, entry, &base) {
                                let cand = format!("{base}{}", p.adds[add as usize]);
                                out.push((
                                    cand,
                                    Split {
                                        entry,
                                        strip,
                                        rule: Some(r),
                                        base_len: base.len(),
                                    },
                                    cost,
                                ));
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

#[cfg(all(test, feature = "build"))]
mod tests {
    use super::*;
    use crate::compile::{DicSource, Options, compile};

    const AFF: &str = "SET UTF-8\nFLAG long\nSFX Na Y 4\nSFX Na 0 ಗಳಲ್ಲಿ . is:+pl+loc\nSFX Na 0 ದಲ್ಲಿ . is:+loc\nSFX Na 0 ವನ್ನು . is:+acc\nSFX Na 0 ಗಳು . is:+pl\nSFX Nf Y 1\nSFX Nf ು ಿನಲ್ಲಿ ು is:+loc\n";
    const DIC: &str =
        "7\nಮರ/Na po:n\nಕರ/Na po:n\nಖರ/Na po:n\nಮನೆ po:n\nಸರ po:n\nಕಾಡು/Nf po:n\nಆರ್ಮ್ಸ್ಟ್ರಾಂಗ್ po:x\n";
    const COUNTS: &str = "ಮರ\t50\nಖರ\t100\nಕರ\t3\nಮನೆ\t40\nಸರ\t2\n";

    fn speller() -> Speller {
        compile(
            AFF,
            &[DicSource {
                name: "t",
                text: DIC,
            }],
            Some(COUNTS),
            Options { min_form_count: 1 },
        )
        .unwrap()
    }

    #[test]
    fn a_whole_word_rule_puts_the_standard_spelling_first() {
        let dic = "2\nತಹಶೀಲ್ದಾರ್ po:n\nತಹಸೀಲ್ದಾರ್ po:n\n";
        let counts = "ತಹಸೀಲ್ದಾರ್\t18\nತಹಶೀಲ್ದಾರ್\t6\n";
        let rules = "REP 3\nREP ^ತಹಸಿಲ್ದಾರ್$ ತಹಶೀಲ್ದಾರ್\nREP ^ತಹಸಿಲ್ದಾರ್$ ತಹಸೀಲ್ದಾರ್\nREP ^ತಹಸಿಲ್ದಾರ್$ ತಹಸಿಲ್\n";
        let build = |aff: &str| {
            compile(
                aff,
                &[DicSource {
                    name: "t",
                    text: dic,
                }],
                Some(counts),
                Options { min_form_count: 1 },
            )
            .unwrap()
        };
        let plain = build("SET UTF-8\nFLAG long\n");
        assert_eq!(plain.suggest("ತಹಸಿಲ್ದಾರ್", 2), ["ತಹಸೀಲ್ದಾರ್", "ತಹಶೀಲ್ದಾರ್"]);
        let ruled = build(&format!("SET UTF-8\nFLAG long\n{rules}"));
        assert_eq!(ruled.suggest("ತಹಸಿಲ್ದಾರ್", 2), ["ತಹಶೀಲ್ದಾರ್", "ತಹಸೀಲ್ದಾರ್"]);
        assert!(ruled.check("ತಹಸೀಲ್ದಾರ್"));
        assert_eq!(ruled.suggest("ತಹಸಿಲ್ದಾರ್", 10), ["ತಹಶೀಲ್ದಾರ್", "ತಹಸೀಲ್ದಾರ್"]);
        assert_eq!(ruled.suggest("ತಹಶಿಲ್ದಾರ್", 1), ["ತಹಶೀಲ್ದಾರ್"]);
    }

    fn words(s: &Speller, word: &str, tuning: Tuning) -> Vec<String> {
        s.suggest_with(word, &tuning)
            .into_iter()
            .map(|s| s.word)
            .collect()
    }

    #[test]
    fn keeps_the_writers_suffix_on_a_misspelled_stem() {
        let s = speller();
        // ಮರಗಳಲ್ಲಿ is not in the counts, so only the stem search can build it.
        assert_eq!(
            words(&s, "ಮಾರಗಳಲ್ಲಿ", Tuning::default())
                .first()
                .map(String::as_str),
            Some("ಮರಗಳಲ್ಲಿ")
        );
        let no_stems = Tuning {
            stems: false,
            ..Tuning::default()
        };
        assert!(!words(&s, "ಮಾರಗಳಲ್ಲಿ", no_stems).contains(&"ಮರಗಳಲ್ಲಿ".to_string()));
    }

    #[test]
    fn keeps_a_suffix_that_starts_inside_an_akshara() {
        // ಕಾಡು + ಿನಲ್ಲಿ: the suffix starts with a vowel sign, inside the akshara ಡಿ.
        let s = speller();
        assert_eq!(s.suggest("ಖಾಡಿನಲ್ಲಿ", 1), ["ಕಾಡಿನಲ್ಲಿ"]);
    }

    #[test]
    fn fixes_a_misspelled_suffix_on_a_known_stem() {
        let s = speller();
        assert_eq!(
            words(&s, "ಮರಗಳಲ್ಲು", Tuning::default())
                .first()
                .map(String::as_str),
            Some("ಮರಗಳಲ್ಲಿ")
        );
        let no_suffixes = Tuning {
            suffixes: false,
            ..Tuning::default()
        };
        assert!(!words(&s, "ಮರಗಳಲ್ಲು", no_suffixes).contains(&"ಮರಗಳಲ್ಲಿ".to_string()));
    }

    #[test]
    fn frequency_breaks_ties_in_cost() {
        let s = speller();
        // ಘ is 1 edit from ಕ, ಖ and ಮ: frequency orders ಖರ (100), ಮರ (50), ಕರ (3).
        assert_eq!(words(&s, "ಘರ", Tuning::default())[..3], ["ಖರ", "ಮರ", "ಕರ"]);
        let flat = Tuning {
            frequency_weight: 0.0,
            ..Tuning::default()
        };
        assert_eq!(words(&s, "ಘರ", flat)[..3], ["ಕರ", "ಖರ", "ಮರ"]);
    }

    #[test]
    fn a_confusion_beats_a_more_frequent_unrelated_word() {
        let s = speller();
        assert_eq!(s.suggest("ಮನೇ", 1), ["ಮನೆ"]);
        assert_eq!(s.suggest("ಸಾರ", 1), ["ಸರ"]);
    }

    #[test]
    fn a_doubled_sign_is_wrong_and_its_fix_comes_first() {
        let s = speller();
        assert!(!s.check("ಮರಗಳಲ್ಲಿಿ"));
        assert_eq!(s.suggest("ಮರಗಳಲ್ಲಿಿ", 1), ["ಮರಗಳಲ್ಲಿ"]);
        assert_eq!(s.check_text("ಮರ ಮರಗಳಲ್ಲಿಿ").len(), 1);
    }

    #[test]
    fn a_zero_typed_for_an_anusvara_is_marked_and_corrected() {
        let dic = "2\nಸಂಗೀತ po:n\nಸರಗೀತ po:n\n";
        let s = compile(
            AFF,
            &[DicSource {
                name: "t",
                text: dic,
            }],
            None,
            Options { min_form_count: 1 },
        )
        .unwrap();
        let marked = s.check_text("ಸಂಗೀತ ಸ೦ಗೀತ");
        assert_eq!(marked.len(), 1);
        assert_eq!(marked[0].word, "ಸ೦ಗೀತ");
        assert_eq!(s.suggest("ಸ೦ಗೀತ", 5), ["ಸಂಗೀತ"]);
        assert_eq!(s.suggest("ಸ೦ಗಿತ", 1), ["ಸಂಗೀತ"]);
    }

    #[test]
    fn check_text_skips_mixed_tokens_and_knows_added_words() {
        let mut s = speller();
        let found = |s: &Speller, t: &str| {
            s.check_text(t)
                .into_iter()
                .map(|m| m.word)
                .collect::<Vec<_>>()
        };
        assert_eq!(found(&s, "ಮರಕ abc ಮರಕabc 2020ಮರಕ ಮರಕ."), ["ಮರಕ", "ಮರಕ"]);
        s.add_words(["ಮರಕ", "ಖರಕ"]);
        assert!(found(&s, "ಮರಕ ಖರಕ").is_empty());
    }

    #[test]
    fn odd_input_returns_quickly_with_nothing() {
        let s = speller();
        let started = std::time::Instant::now();
        assert!(s.suggest(&format!("{}ಕ", "ಕ್".repeat(40)), 5).is_empty());
        assert!(s.suggest("😀", 5).is_empty());
        assert!(s.suggest(&"ಕ್ಷಿ".repeat(30), 5).is_empty());
        // An 11-character akshara, ರ್ಮ್ಸ್ಟ್ರಾಂ, is real and still gets a suggestion.
        assert_eq!(s.suggest("ಆರ್ಮ್ಸ್ಟ್ರಾಂಗ", 1), ["ಆರ್ಮ್ಸ್ಟ್ರಾಂಗ್"]);
        assert!(started.elapsed().as_secs() < 2);
    }

    #[test]
    fn correct_words_and_empty_input_get_nothing() {
        let s = speller();
        assert!(s.suggest("ಮರಗಳಲ್ಲಿ", 5).is_empty());
        assert!(s.suggest("", 5).is_empty());
        assert!(s.suggest("abc", 5).is_empty());
    }
}
