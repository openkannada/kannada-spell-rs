// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Realistic Kannada misspellings for testing suggestions: the confusions writers make,
//! typing slips, and pairs of both.
//!
//! These lists are written separately from the ranking costs in the library. Each
//! misspelling is labeled with the kind of error, so results can be read per kind.

/// Letters and signs writers confuse, by kind. Each pair is used in both directions.
const CONFUSIONS: &[(&str, &str, &str)] = &[
    ("length", "ಿ", "ೀ"),
    ("length", "ು", "ೂ"),
    ("length", "ೆ", "ೇ"),
    ("length", "ೊ", "ೋ"),
    ("length", "ಾ", ""),
    ("length", "ಇ", "ಈ"),
    ("length", "ಉ", "ಊ"),
    ("length", "ಎ", "ಏ"),
    ("length", "ಒ", "ಓ"),
    ("aspiration", "ಕ", "ಖ"),
    ("aspiration", "ಗ", "ಘ"),
    ("aspiration", "ಚ", "ಛ"),
    ("aspiration", "ಜ", "ಝ"),
    ("aspiration", "ಟ", "ಠ"),
    ("aspiration", "ಡ", "ಢ"),
    ("aspiration", "ತ", "ಥ"),
    ("aspiration", "ದ", "ಧ"),
    ("aspiration", "ಪ", "ಫ"),
    ("aspiration", "ಬ", "ಭ"),
    ("na-nna", "ನ", "ಣ"),
    ("la-lla", "ಲ", "ಳ"),
    ("sibilant", "ಶ", "ಷ"),
    ("sibilant", "ಸ", "ಶ"),
    ("sibilant", "ಸ", "ಷ"),
    ("retroflex", "ತ", "ಟ"),
    ("retroflex", "ದ", "ಡ"),
    ("nasal", "ಂ", "ನ್"),
    ("nasal", "ಂ", "ಮ್"),
    ("vocalic-r", "ೃ", "್ರು"),
    ("vocalic-r", "ೃ", "ರು"),
];

const VOWEL_SIGNS: &[char] = &['ಾ', 'ಿ', 'ೀ', 'ು', 'ೂ', 'ೆ', 'ೇ', 'ೈ', 'ೊ', 'ೋ', 'ೌ'];

pub const KINDS: &[&str] = &[
    "length",
    "aspiration",
    "na-nna",
    "la-lla",
    "sibilant",
    "retroflex",
    "nasal",
    "vocalic-r",
    "arkavattu",
    "slip",
    "double",
];

/// A small deterministic random number generator, so runs are repeatable.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Every misspelling of `word` of the given kind.
pub fn errors_of_kind(word: &str, kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |s: String| {
        if s != word && !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    match kind {
        "arkavattu" => {
            let chars: Vec<char> = word.chars().collect();
            for i in 0..chars.len().saturating_sub(2) {
                // ರ್ before a consonant: dropped, or moved after it (ಧರ್ಮ written ಧಮ್ರ).
                if chars[i] == 'ರ' && chars[i + 1] == '\u{0CCD}' && is_consonant(chars[i + 2]) {
                    let mut dropped = chars.clone();
                    dropped.drain(i..i + 2);
                    push(dropped.into_iter().collect());
                    let mut moved: Vec<char> = chars[..i].to_vec();
                    moved.push(chars[i + 2]);
                    moved.extend(['\u{0CCD}', 'ರ']);
                    moved.extend(&chars[i + 3..]);
                    push(moved.into_iter().collect());
                }
            }
        }
        "slip" => {
            let chars: Vec<char> = word.chars().collect();
            for i in 1..chars.len() {
                let mut d = chars.clone();
                d.remove(i);
                push(d.into_iter().collect());
                let mut d = chars.clone();
                d.insert(i, chars[i]);
                push(d.into_iter().collect());
                if i + 1 < chars.len() {
                    let mut d = chars.clone();
                    d.swap(i, i + 1);
                    push(d.into_iter().collect());
                }
                if VOWEL_SIGNS.contains(&chars[i]) {
                    for &v in VOWEL_SIGNS {
                        let mut d = chars.clone();
                        d[i] = v;
                        push(d.into_iter().collect());
                    }
                }
            }
        }
        _ => {
            for &(k, a, b) in CONFUSIONS {
                if k != kind {
                    continue;
                }
                for (from, to) in [(a, b), (b, a)] {
                    if from.is_empty() {
                        continue;
                    }
                    for (i, _) in word.match_indices(from) {
                        push(format!("{}{to}{}", &word[..i], &word[i + from.len()..]));
                    }
                }
            }
        }
    }
    out.retain(|s| kannada_spell::text::is_well_formed(s));
    out
}

fn is_consonant(c: char) -> bool {
    kannada_spell::text::is_consonant(c)
}

/// 1 random misspelling of `word` of `kind`; "double" applies 2 confusions or a confusion
/// and a slip.
pub fn misspell(word: &str, kind: &str, rng: &mut Rng) -> Option<String> {
    if kind == "double" {
        let first_kinds: Vec<&str> = KINDS[..KINDS.len() - 2]
            .iter()
            .copied()
            .filter(|k| !errors_of_kind(word, k).is_empty())
            .collect();
        let k1 = *first_kinds.get(rng.below(first_kinds.len()))?;
        let once = pick(errors_of_kind(word, k1), rng)?;
        let k2 = KINDS[rng.below(KINDS.len() - 1)];
        let twice = pick(errors_of_kind(&once, k2), rng)?;
        return (twice != word).then_some(twice);
    }
    pick(errors_of_kind(word, kind), rng)
}

fn pick(options: Vec<String>, rng: &mut Rng) -> Option<String> {
    (!options.is_empty()).then(|| options[rng.below(options.len())].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_each_kind_of_error() {
        assert!(errors_of_kind("ಕೀರ್ತಿ", "length").contains(&"ಕಿರ್ತಿ".to_string()));
        assert!(errors_of_kind("ಸಂಬಂಧ", "aspiration").contains(&"ಸಂಬಂದ".to_string()));
        assert!(errors_of_kind("ಸಂಬಂಧ", "nasal").contains(&"ಸಮ್ಬಂಧ".to_string()));
        assert!(errors_of_kind("ಧರ್ಮ", "arkavattu").contains(&"ಧಮ".to_string()));
        assert!(errors_of_kind("ಧರ್ಮ", "arkavattu").contains(&"ಧಮ್ರ".to_string()));
        assert!(errors_of_kind("ಕೃಷಿ", "vocalic-r").contains(&"ಕ್ರುಷಿ".to_string()));
        assert!(errors_of_kind("ಮನೆ", "slip").iter().all(|s| s != "ಮನೆ"));
    }

    #[test]
    fn errors_are_well_formed_and_repeatable() {
        let mut a = Rng::new(9);
        let mut b = Rng::new(9);
        for kind in KINDS {
            let x = misspell("ಪ್ರಾರ್ಥನೆಯಲ್ಲಿ", kind, &mut a);
            let y = misspell("ಪ್ರಾರ್ಥನೆಯಲ್ಲಿ", kind, &mut b);
            assert_eq!(x, y);
            if let Some(x) = x {
                assert!(kannada_spell::text::is_well_formed(&x), "{kind} {x}");
                assert_ne!(x, "ಪ್ರಾರ್ಥನೆಯಲ್ಲಿ");
            }
        }
    }
}
