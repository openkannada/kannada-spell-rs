// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The confusion model: what each edit to a Kannada spelling costs.
//!
//! Edits that writers make often cost less than 1: vowel length, aspiration, ಣ and ನ, ಳ and
//! ಲ, the sibilants, retroflex and dental stops, an anusvara for a nasal and virama, a
//! dropped arkavattu or ya and ra subscript, ಋ written as ರು. Any other change costs 1.

/// Pairs of characters writers confuse, with the cost of writing one for the other.
const SUBSTITUTIONS: &[(char, char, f32)] = &[
    // Vowel length, as signs and as letters.
    ('ಿ', 'ೀ', 0.3),
    ('ು', 'ೂ', 0.3),
    ('ೆ', 'ೇ', 0.3),
    ('ೊ', 'ೋ', 0.3),
    ('ಇ', 'ಈ', 0.3),
    ('ಉ', 'ಊ', 0.3),
    ('ಎ', 'ಏ', 0.3),
    ('ಒ', 'ಓ', 0.3),
    ('ಅ', 'ಆ', 0.3),
    ('ೆ', 'ೈ', 0.6),
    ('ೊ', 'ೌ', 0.6),
    ('ಎ', 'ಐ', 0.6),
    ('ಒ', 'ಔ', 0.6),
    ('ು', 'ೃ', 0.6),
    // Aspiration.
    ('ಕ', 'ಖ', 0.3),
    ('ಗ', 'ಘ', 0.3),
    ('ಚ', 'ಛ', 0.3),
    ('ಜ', 'ಝ', 0.3),
    ('ಟ', 'ಠ', 0.3),
    ('ಡ', 'ಢ', 0.3),
    ('ತ', 'ಥ', 0.3),
    ('ದ', 'ಧ', 0.3),
    ('ಪ', 'ಫ', 0.3),
    ('ಬ', 'ಭ', 0.3),
    // Retroflex and dental, and the laterals and nasals.
    ('ಣ', 'ನ', 0.3),
    ('ಳ', 'ಲ', 0.3),
    ('ತ', 'ಟ', 0.5),
    ('ದ', 'ಡ', 0.5),
    ('ಥ', 'ಠ', 0.6),
    ('ಧ', 'ಢ', 0.6),
    // Sibilants.
    ('ಶ', 'ಷ', 0.35),
    ('ಸ', 'ಶ', 0.4),
    ('ಸ', 'ಷ', 0.4),
    // Old letters for their modern ones.
    ('ಱ', 'ರ', 0.2),
    ('ೞ', 'ಳ', 0.2),
    // Anusvara and visarga.
    ('ಂ', 'ಃ', 0.6),
    ('ಂ', 'ಙ', 0.8),
];

/// Multi-character spellings writers confuse. Each pair works in both directions.
const REWRITES: &[(&[char], &[char], f32)] = &[
    (&['ಂ'], &['ನ', '್'], 0.3),
    (&['ಂ'], &['ಮ', '್'], 0.3),
    (&['ಂ'], &['ಣ', '್'], 0.3),
    (&['ಂ'], &['ಙ', '್'], 0.3),
    (&['ಂ'], &['ಞ', '್'], 0.3),
    (&['ೃ'], &['್', 'ರ', 'ು'], 0.4),
    (&['ೃ'], &['್', 'ರ', 'ಿ'], 0.4),
    (&['ೃ'], &['ರ', 'ು'], 0.5),
    (&['ಋ'], &['ರ', 'ು'], 0.4),
    (&['ಋ'], &['ರ', 'ಿ'], 0.4),
    (&['ಜ', '್', 'ಞ'], &['ಗ', '್', 'ನ'], 0.4),
    (&['ಕ', '್', 'ಷ'], &['ಕ', '್', 'ಶ'], 0.35),
    (&['ರ', '್'], &[], 0.5),
    (&['್', 'ಯ'], &[], 0.5),
    (&['್', 'ರ'], &[], 0.5),
    (&['್', 'ವ'], &[], 0.6),
];

/// The cost of writing ರ್ after a consonant instead of before it: ಧಮ್ರ for ಧರ್ಮ, as
/// legacy keyboards that type the arkavattu after its consonant lead writers to do.
const ARKAVATTU_MOVED: f32 = 0.5;

/// True when 1 of the 3-character spellings is C + virama + ರ and the other ರ + virama + C.
fn arkavattu_moved(a: &[char], b: &[char]) -> bool {
    let moved = |p: &[char], q: &[char]| {
        p[1] == '\u{0CCD}'
            && q[1] == '\u{0CCD}'
            && p[2] == 'ರ'
            && q[0] == 'ರ'
            && p[0] == q[2]
            && p[0] != 'ರ'
    };
    a.len() == 3 && b.len() == 3 && (moved(a, b) || moved(b, a))
}

/// True when `c` ends a spelling in [`REWRITES`], so a rewrite may end at it.
fn ends_a_rewrite(c: char) -> bool {
    matches!(
        c,
        'ಂ' | '್' | 'ು' | 'ಿ' | 'ೃ' | 'ಋ' | 'ಞ' | 'ನ' | 'ಷ' | 'ಶ' | 'ಯ' | 'ರ' | 'ವ'
    )
}

/// Any other change of 1 character. It is under 1, the price of adding or dropping a
/// whole akshara, so a 1-key slip ranks above a word that lacks a syllable.
pub const SLIP: f32 = 0.9;

/// The cost of writing `a` where `b` belongs.
pub fn substitution(a: char, b: char) -> f32 {
    if a == b {
        return 0.0;
    }
    SUBSTITUTIONS
        .iter()
        .find(|&&(x, y, _)| (x == a && y == b) || (x == b && y == a))
        .map_or(SLIP, |&(_, _, c)| c)
}

/// Every character `c` is confused with, and the cost.
pub fn partners(c: char) -> impl Iterator<Item = (char, f32)> {
    SUBSTITUTIONS.iter().filter_map(move |&(a, b, cost)| {
        if a == c {
            Some((b, cost))
        } else if b == c {
            Some((a, cost))
        } else {
            None
        }
    })
}

const CHEAP_INDELS: &[char] = &['ಾ', '\u{0CCD}', 'ಂ', 'ಃ', '\u{0CBC}'];

/// Every spelling 1 or 2 confusions away from `s` whose [`char_distance`] is under
/// `limit`, with that distance: the spellings a fuzzy search must treat as cheap matches.
pub fn cheap_variants(s: &str, limit: f32) -> Vec<(String, f32)> {
    let mut seen: std::collections::HashSet<Vec<char>> = std::collections::HashSet::new();
    let mut frontier = vec![(s.chars().collect::<Vec<char>>(), 0.0f32)];
    for _ in 0..2 {
        let mut next = Vec::new();
        for (chars, spent) in &frontier {
            let mut push = |v: Vec<char>, c: f32| {
                let total = spent + c;
                if total < limit {
                    next.push((v, total));
                }
            };
            for i in 0..=chars.len() {
                if i < chars.len() {
                    for (p, c) in partners(chars[i]) {
                        let mut v = chars.clone();
                        v[i] = p;
                        push(v, c);
                    }
                    if indel(chars[i]) < limit {
                        let mut v = chars.clone();
                        v.remove(i);
                        push(v, indel(chars[i]));
                    }
                }
                for &c in CHEAP_INDELS {
                    let mut v = chars.clone();
                    v.insert(i, c);
                    push(v, indel(c));
                }
                if i + 3 <= chars.len() {
                    let moved = [chars[i + 2], chars[i + 1], chars[i]];
                    if arkavattu_moved(&chars[i..i + 3], &moved) {
                        let mut v = chars.clone();
                        v[i..i + 3].copy_from_slice(&moved);
                        push(v, ARKAVATTU_MOVED);
                    }
                }
                for &(a, b, c) in REWRITES {
                    for (from, to) in [(a, b), (b, a)] {
                        if !from.is_empty() && chars[i..].starts_with(from) {
                            let mut v = chars[..i].to_vec();
                            v.extend_from_slice(to);
                            v.extend_from_slice(&chars[i + from.len()..]);
                            push(v, c);
                        } else if from.is_empty() {
                            let mut v = chars[..i].to_vec();
                            v.extend_from_slice(to);
                            v.extend_from_slice(&chars[i..]);
                            push(v, c);
                        }
                    }
                }
            }
        }
        next.retain(|(v, _)| seen.insert(v.clone()));
        frontier = next;
    }
    // The distance prices each variant; a rewrite and a substitution inside it can
    // combine here but not there.
    seen.into_iter()
        .filter_map(|v| {
            let t: String = v.into_iter().collect();
            let c = char_distance(s, &t);
            (t != s && c < limit).then_some((t, c))
        })
        .collect()
}

/// The cost of turning `a` into `b` with exactly 1 edit (a substitution, an insertion,
/// a deletion, a swap of neighbors or 1 rewrite), or `None` when 1 edit cannot do it.
/// A fast stand-in for [`char_distance`] where only single edits matter.
pub fn one_edit(a: &str, b: &str) -> Option<f32> {
    const MAX: usize = 24;
    let (mut x, mut y) = (['\0'; MAX], ['\0'; MAX]);
    let (mut n, mut m) = (0, 0);
    for c in a.chars() {
        *x.get_mut(n)? = c;
        n += 1;
    }
    for c in b.chars() {
        *y.get_mut(m)? = c;
        m += 1;
    }
    let (x, y) = (&x[..n], &y[..m]);
    let pre = x.iter().zip(y).take_while(|(p, q)| p == q).count();
    let suf = x[pre..]
        .iter()
        .rev()
        .zip(y[pre..].iter().rev())
        .take_while(|(p, q)| p == q)
        .count();
    let (xm, ym) = (&x[pre..n - suf], &y[pre..m - suf]);
    match (xm, ym) {
        ([], []) => None,
        ([c], []) | ([], [c]) => Some(indel(*c)),
        ([p], [q]) => Some(substitution(*p, *q)),
        ([p1, p2], [q1, q2]) if p1 == q2 && p2 == q1 => Some(0.8),
        (p, q) if arkavattu_moved(p, q) => Some(ARKAVATTU_MOVED),
        _ => REWRITES
            .iter()
            .find_map(|&(r, t, c)| ((xm == r && ym == t) || (xm == t && ym == r)).then_some(c)),
    }
}

/// The cost of adding or dropping `c`. Dropping ಾ or a virama is a common slip.
pub fn indel(c: char) -> f32 {
    match c {
        'ಾ' => 0.5,
        '\u{0CCD}' => 0.6,
        'ಂ' | 'ಃ' => 0.6,
        '\u{0CBC}' | '\u{200C}' | '\u{200D}' => 0.2,
        _ => SLIP,
    }
}

/// The weighted edit distance between 2 short strings: substitutions, insertions,
/// deletions, swaps of neighbors and the rewrites above. Used within and across a few
/// aksharas, so the strings are short and the table lives on the stack.
pub fn char_distance(x: &str, y: &str) -> f32 {
    const MAX: usize = 16;
    let (mut xa, mut ya) = (['\0'; MAX], ['\0'; MAX]);
    let (mut n, mut m) = (0, 0);
    for c in x.chars() {
        if n == MAX {
            return long_distance(x, y);
        }
        xa[n] = c;
        n += 1;
    }
    for c in y.chars() {
        if m == MAX {
            return long_distance(x, y);
        }
        ya[m] = c;
        m += 1;
    }
    let mut d = [0f32; (MAX + 1) * (MAX + 1)];
    table(&xa[..n], &ya[..m], &mut d, MAX + 1)
}

fn long_distance(x: &str, y: &str) -> f32 {
    let x: Vec<char> = x.chars().collect();
    let y: Vec<char> = y.chars().collect();
    let w = y.len() + 1;
    let mut d = vec![0f32; (x.len() + 1) * w];
    table(&x, &y, &mut d, w)
}

/// Fills the distance table `d`, `w` cells wide, and returns its last cell.
fn table(x: &[char], y: &[char], d: &mut [f32], w: usize) -> f32 {
    let (n, m) = (x.len(), y.len());
    for i in 0..=n {
        for j in 0..=m {
            if i == 0 && j == 0 {
                d[0] = 0.0;
                continue;
            }
            let mut v = f32::INFINITY;
            if i > 0 {
                v = v.min(d[(i - 1) * w + j] + indel(x[i - 1]));
            }
            if j > 0 {
                v = v.min(d[i * w + j - 1] + indel(y[j - 1]));
            }
            if i > 0 && j > 0 {
                v = v.min(d[(i - 1) * w + j - 1] + substitution(x[i - 1], y[j - 1]));
            }
            if i > 1 && j > 1 && x[i - 1] == y[j - 2] && x[i - 2] == y[j - 1] {
                v = v.min(d[(i - 2) * w + j - 2] + 0.8);
            }
            if i >= 3 && j >= 3 && arkavattu_moved(&x[i - 3..i], &y[j - 3..j]) {
                v = v.min(d[(i - 3) * w + j - 3] + ARKAVATTU_MOVED);
            }
            if (i > 0 && ends_a_rewrite(x[i - 1])) || (j > 0 && ends_a_rewrite(y[j - 1])) {
                for &(a, b, c) in REWRITES {
                    for (p, q) in [(a, b), (b, a)] {
                        if ends_with(&x[..i], p) && ends_with(&y[..j], q) {
                            v = v.min(d[(i - p.len()) * w + j - q.len()] + c);
                        }
                    }
                }
            }
            d[i * w + j] = v;
        }
    }
    d[n * w + m]
}

fn ends_with(s: &[char], p: &[char]) -> bool {
    s.ends_with(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn confusions_cost_less_than_other_edits() {
        assert!(close(char_distance("ಕಿ", "ಕೀ"), 0.3));
        assert!(close(char_distance("ದ", "ಧ"), 0.3));
        assert!(close(char_distance("ನ", "ಣ"), 0.3));
        assert!(close(char_distance("ಕ", "ಮ"), SLIP));
        assert!(close(char_distance("ಮರ", "ಮರ"), 0.0));
    }

    #[test]
    fn rewrites_cover_anusvara_and_vocalic_r() {
        assert!(close(char_distance("ಸಂದ", "ಸನ್ದ"), 0.3));
        assert!(close(char_distance("ಕೃ", "ಕ್ರು"), 0.4));
        assert!(close(char_distance("ಕಾರ್ಯ", "ಕಾಯ"), 0.5));
    }

    #[test]
    fn a_moved_arkavattu_is_a_confusion() {
        assert!(close(char_distance("ಧಮ್ರ", "ಧರ್ಮ"), 0.5));
        assert!(close(char_distance("ರ್ಮ", "ಮ್ರ"), 0.5));
        assert_eq!(one_edit("ಧಮ್ರ", "ಧರ್ಮ"), Some(0.5));
        assert!(cheap_variants("ಮ್ರ", 0.75).iter().any(|(v, _)| v == "ರ್ಮ"));
    }

    #[test]
    fn swaps_and_dropped_signs() {
        assert!(close(char_distance("ವರ್ಗ", "ವ್ರಗ"), 0.8));
        assert!(close(char_distance("ಮಾರ", "ಮರ"), 0.5));
        assert!(close(char_distance("ಕನ್ನಡ", "ಕನನಡ"), 0.6));
    }

    #[test]
    fn long_strings_give_the_same_answer() {
        let a = "ಅ".repeat(20);
        let b = format!("{}ಆ", "ಅ".repeat(19));
        assert!(close(char_distance(&a, &b), 0.3));
    }

    #[test]
    fn cheap_variants_are_what_char_distance_calls_cheap() {
        let v = cheap_variants("ಸಂ", 0.75);
        let has = |t: &str| v.iter().any(|(s, _)| s == t);
        assert!(has("ಸನ್") && has("ಶಂ") && has("ಸ") && has("ಷಂ"));
        for (t, c) in &v {
            assert!(close(char_distance("ಸಂ", t), *c) && *c < 0.75, "{t}");
        }
        for t in ["ಸಾಂ", "ಸಃ"] {
            assert!(char_distance("ಸಂ", t) < 0.75 && has(t), "{t}");
        }
        assert!(!has("ಮಂ") && !has("ಶ"));
    }

    #[test]
    fn one_edit_matches_the_distance_for_single_edits() {
        for (a, b) in [
            ("ದರು", "ದೃ"),
            ("ಸಂದ", "ಸನ್ದ"),
            ("ವರ್ಗ", "ವ್ರಗ"),
            ("ನನ", "ನ್ನ"),
            ("ವ್ನು", "ವನ್ನು"),
            ("ಕಿ", "ಕೀ"),
        ] {
            let one = one_edit(a, b).unwrap_or_else(|| panic!("{a} {b}"));
            assert!(close(one, char_distance(a, b)), "{a} {b}");
        }
        assert_eq!(one_edit("ಕನ್ನಡ", "ಕನ್ನಡ"), None);
        assert_eq!(one_edit("ಕನ್ನಡ", "ಮರ"), None);
    }

    #[test]
    fn is_symmetric() {
        for (a, b) in [("ಸಂದರ್ಭ", "ಸನ್ಧರ್ಬ"), ("ಕೃಷಿ", "ಕ್ರುಶಿ"), ("ಮನೆ", "ಮನೇಯ")]
        {
            assert!(close(char_distance(a, b), char_distance(b, a)), "{a} {b}");
        }
    }
}
