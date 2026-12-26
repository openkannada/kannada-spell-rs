// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The front end: Kannada word tokens with their offsets, and the lookup key of a word.

pub const VIRAMA: char = '\u{0CCD}';
pub const ANUSVARA: char = '\u{0C82}';
pub const DIGIT_ZERO: char = '\u{0CE6}';
pub const ZWNJ: char = '\u{200C}';
pub const ZWJ: char = '\u{200D}';

/// A consonant letter, which carries an inherent "a" unless a sign follows.
pub fn is_consonant(c: char) -> bool {
    matches!(c, '\u{0C95}'..='\u{0CB9}' | '\u{0CDE}')
}

/// A dependent vowel sign such as "ಿ" or "ೊ".
pub fn is_vowel_sign(c: char) -> bool {
    matches!(c, '\u{0CBE}'..='\u{0CCC}' | '\u{0CE2}' | '\u{0CE3}') && c != VIRAMA
}

/// An independent vowel letter such as "ಅ" or "ಊ".
pub fn is_independent_vowel(c: char) -> bool {
    matches!(c, '\u{0C85}'..='\u{0C94}' | '\u{0CE0}' | '\u{0CE1}')
}

pub fn is_letter(c: char) -> bool {
    is_consonant(c) || is_independent_vowel(c)
}

/// A character that can stand inside a Kannada word.
pub fn is_word_char(c: char) -> bool {
    is_letter(c)
        || is_vowel_sign(c)
        || matches!(
            c,
            VIRAMA
                | ANUSVARA
                | '\u{0C83}'
                | '\u{0CBC}'
                | '\u{0CD5}'
                | '\u{0CD6}'
                | '\u{0CF3}'
                | '\u{0C81}'
                | '\u{0CBD}'
                | '\u{0CDD}'
                | '\u{0CF1}'
                | '\u{0CF2}'
                | ZWNJ
                | ZWJ
        )
}

/// True for a Kannada zero typed for the anusvara, which looks the same: ಸ೦ಗೀತ for ಸಂಗೀತ. It
/// stands where an anusvara can, and a letter follows, so it cannot be part of a number.
fn is_zero_for_anusvara(previous: char, c: char, next: Option<char>) -> bool {
    c == DIGIT_ZERO
        && (is_letter(previous) || is_vowel_sign(previous))
        && next.is_some_and(is_letter)
}

/// `word` with each zero typed for an anusvara replaced, or `None` when it has none.
///
/// ```
/// use kannada_spell::text::with_anusvaras;
/// assert_eq!(with_anusvaras("ಸ\u{0CE6}ಗೀತ").as_deref(), Some("ಸಂಗೀತ"));
/// assert_eq!(with_anusvaras("ಸಂಗೀತ"), None);
/// ```
pub fn with_anusvaras(word: &str) -> Option<String> {
    let mut previous = ' ';
    let mut chars = word.chars().peekable();
    let mut out = String::with_capacity(word.len());
    while let Some(c) = chars.next() {
        let zero = is_zero_for_anusvara(previous, c, chars.peek().copied());
        previous = if zero { ANUSVARA } else { c };
        out.push(previous);
    }
    (out != word).then_some(out)
}

/// The key a word is looked up by: the kannadi canonical form without zero-width joiners.
/// Joiners choose how a word is drawn, not how it is spelled, so Hunspell ignores them too.
///
/// ```
/// use kannada_spell::text::key;
/// assert_eq!(key("ಕಿ\u{0CD5}ರ್ತಿ"), "ಕೀರ್ತಿ");
/// assert_eq!(key("ರಾಜ್\u{200D}ಕುಮಾರ್"), "ರಾಜ್ಕುಮಾರ್");
/// ```
pub fn key(word: &str) -> String {
    if word.is_ascii() {
        return word.to_string();
    }
    kannadi::normalize(word)
        .chars()
        .filter(|&c| c != ZWNJ && c != ZWJ)
        .collect()
}

/// True when a sign is typed twice in a row (ಮರಗಳಲ್ಲಿಿ), joiners aside. The canonical form
/// keeps 1 copy, but the text the writer sees still has both, drawn on a dotted circle.
pub fn has_doubled_mark(word: &str) -> bool {
    let mut previous = None;
    for c in word.chars().filter(|&c| c != ZWNJ && c != ZWJ) {
        let mark = is_vowel_sign(c)
            || matches!(
                c,
                VIRAMA | ANUSVARA | '\u{0C83}' | '\u{0CBC}' | '\u{0CD5}' | '\u{0CD6}'
            );
        if mark && previous == Some(c) {
            return true;
        }
        previous = Some(c);
    }
    false
}

/// True when every sign in `word` sits where Kannada script allows it.
pub fn is_well_formed(word: &str) -> bool {
    let mut previous: Option<char> = None;
    for c in word.chars() {
        let ok = match c {
            '\u{0CBC}' => previous.is_some_and(is_consonant),
            VIRAMA => previous.is_some_and(|p| is_consonant(p) || p == '\u{0CBC}'),
            _ if is_vowel_sign(c) => previous.is_some_and(|p| is_consonant(p) || p == '\u{0CBC}'),
            ANUSVARA | '\u{0C83}' => previous.is_some_and(|p| is_letter(p) || is_vowel_sign(p)),
            _ => is_letter(c) || c == ZWNJ || c == ZWJ,
        };
        if !ok {
            return false;
        }
        previous = Some(c);
    }
    previous.is_some()
}

/// A Kannada word in a text, with its place in bytes and in UTF-16 code units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token<'a> {
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
    pub start16: usize,
    pub end16: usize,
}

/// The Kannada words of `text` that a spell checker should look at. A run of Kannada
/// written straight after a digit or a Latin letter is a suffix on a number or a
/// foreign word (೧೯೯೦ರಲ್ಲಿ, 2020ರ), so it is skipped; leading signs and joiners are
/// dropped. A zero typed for an anusvara stays inside its word. Otherwise these are the
/// tokens the word counts in the evaluation were made from.
pub fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut previous = ' ';
    let mut start: Option<(usize, usize, char)> = None;
    let mut pos16 = 0;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let next = || text[i..].chars().nth(1);
        let word = i < text.len() && (is_word_char(c) || is_zero_for_anusvara(previous, c, next()));
        match (word, start) {
            (true, None) => start = Some((i, pos16, previous)),
            (false, Some((s, s16, before))) => {
                start = None;
                if before.is_alphanumeric() && !is_word_char(before) {
                } else if let Some(offset) = text[s..i].find(is_letter) {
                    let skipped16: usize = text[s..s + offset].chars().map(char::len_utf16).sum();
                    out.push(Token {
                        text: &text[s + offset..i],
                        start: s + offset,
                        end: i,
                        start16: s16 + skipped16,
                        end16: pos16,
                    });
                }
            }
            _ => {}
        }
        if i < text.len() {
            pos16 += c.len_utf16();
        }
        previous = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<&str> {
        tokens(text).into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn splits_on_punctuation_and_spaces() {
        assert_eq!(words("ಮರ, ಮನೆ. ನಾಡು!"), ["ಮರ", "ಮನೆ", "ನಾಡು"]);
    }

    #[test]
    fn skips_suffixes_on_numbers_and_latin_words() {
        assert_eq!(words("೧೯೯೦ರಲ್ಲಿ 2020ರ BBCಯ ಮರ"), ["ಮರ"]);
    }

    #[test]
    fn a_zero_typed_for_an_anusvara_stays_in_the_word() {
        assert_eq!(words("ಎ೦ದು ಹಿ೦ದೂ"), ["ಎ೦ದು", "ಹಿ೦ದೂ"]);
        assert_eq!(words("೧೦ರ ರೂ೦೫ ಮರ೦ ೨೦೦೦ದ"), ["ರೂ", "ಮರ"]);
        assert_eq!(with_anusvaras("ಸ೦ಬ೦ಧ").as_deref(), Some("ಸಂಬಂಧ"));
        assert_eq!(with_anusvaras("೧೦ರ"), None);
    }

    #[test]
    fn drops_leading_signs() {
        assert_eq!(words("\u{200C}ಾಮರ"), ["ಮರ"]);
    }

    #[test]
    fn offsets_count_utf16_units() {
        let text = "a ಮರ 😀 ಮನೆ";
        let t = tokens(text);
        assert_eq!(t[0].start16, 2);
        assert_eq!(t[0].end16, 4);
        assert_eq!(t[1].start16, 8);
        let utf16: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(
            String::from_utf16(&utf16[t[1].start16..t[1].end16]).unwrap(),
            "ಮನೆ"
        );
        assert_eq!(&text[t[1].start..t[1].end], "ಮನೆ");
    }

    #[test]
    fn key_folds_joiners_and_split_vowel_signs() {
        assert_eq!(key("ಆಫ್\u{200C}"), "ಆಫ್");
        // The canonical form keeps a ZWNJ that shows the virama; the key drops it too.
        assert_eq!(key("ಕನ್\u{200C}ನಡ"), "ಕನ್ನಡ");
        assert_eq!(key("ಕೆ\u{0CD5}ರಿ"), "ಕೇರಿ");
        assert_eq!(key("ಮರ"), "ಮರ");
    }

    #[test]
    fn finds_doubled_marks() {
        assert!(has_doubled_mark("ಮರಗಳಲ್ಲಿಿ"));
        assert!(has_doubled_mark("ಮರ್\u{200C}್"));
        assert!(!has_doubled_mark("ಮರಗಳಲ್ಲಿ"));
        assert!(!has_doubled_mark("ಕಿ\u{0CD5}ರ್ತಿ"));
    }

    #[test]
    fn keeps_rare_signs_inside_words() {
        assert_eq!(words("ಸೋಽಹಂ"), ["ಸೋಽಹಂ"]);
    }

    #[test]
    fn well_formed_rejects_stray_signs() {
        assert!(is_well_formed("ಕನ್ನಡ"));
        assert!(!is_well_formed("ಕಾೀ"));
        assert!(!is_well_formed("ಾಕ"));
    }
}
