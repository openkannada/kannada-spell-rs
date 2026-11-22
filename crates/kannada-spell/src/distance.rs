// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Akshara-level edit distance, and the search of a finite-state map for every key within
//! a cost budget of a misspelled word.
//!
//! The distance aligns whole aksharas. Adding or dropping an akshara costs 1. Replacing
//! one akshara with another costs the confusion model's character distance between the
//! 2, at most 1, so ಕಿ for ಕೀ costs 0.3 and ಕ for ಮ costs 1. Swapping 2 neighbors costs
//! 0.8. A slip that moves a character across an akshara boundary, such as a dropped
//! virama (ಕನನಡ for ಕನ್ನಡ) or ಸನ್ದ for ಸಂದ, is priced as 1 edit of a 2-akshara block.
//!
//! At most 1 edit may cost 0.75 or more (a "hard" edit: an akshara added, dropped or
//! replaced by an unrelated one); any number of cheaper confusions may join it within the
//! budget. Writers make 1 slip far more often than 2, and the limit keeps the search from
//! visiting every 2-akshara prefix of the lexicon.
//!
//! The search walks the map's automaton 1 akshara at a time, keeping 1 row of the
//! distance table per depth, and leaves a branch as soon as no extension can come in
//! under budget. This is the Levenshtein-automaton method, with SymSpell's goal of
//! never enumerating the dictionary, but it needs no index of deletions: the map that
//! answers exact lookups also answers fuzzy ones.

use fst::raw::{Fst, Node, Output};

use crate::alphabet::{Alphabet, aksharas};
use crate::cost::{char_distance, cheap_variants, one_edit};

const INDEL: f32 = 1.0;
const SWAP: f32 = 0.8;
/// Edits that cost at least this are hard; a path may take only 1.
pub const HARD: f32 = 0.75;
const NONE: f32 = f32::INFINITY;

/// The cost of a cell: the cheapest path with no hard edit, and with 1.
pub type Cell = [f32; 2];

/// What [`Query::walk`] calls at each key: its aksharas, its value and the table rows.
pub type Found<'f> = dyn FnMut(&[u16], u64, &[Vec<Cell>]) + 'f;

fn relax(to: &mut Cell, from: Cell, cost: f32) {
    if cost < HARD {
        to[0] = to[0].min(from[0] + cost);
        to[1] = to[1].min(from[1] + cost);
    } else {
        to[1] = to[1].min(from[0] + cost);
    }
}

fn best(c: Cell) -> f32 {
    c[0].min(c[1])
}
/// The cheapest edit that skips a row: every rewrite of a 2-akshara block costs at least this.
const CHEAPEST_BLOCK: f32 = 0.2;

/// A misspelled word, ready to be compared with many candidates.
pub struct Query<'a> {
    alphabet: &'a Alphabet,
    aks: Vec<String>,
    /// The texts of neighboring pairs: `pairs[i]` is aksharas `i - 1` and `i` together.
    pairs: Vec<String>,
    /// The alphabet id of each query akshara, when it has one.
    ids: Vec<Option<u16>>,
    /// For each query position, the aksharas that replace it for less than a hard edit.
    cheap: Vec<Vec<(u16, f32)>>,
    /// The first and last characters of each akshara and each pair.
    ak_ends: Vec<Ends>,
    pair_ends: Vec<Ends>,
    /// For each query position, the first characters a candidate akshara can have and
    /// still match it with only cheap edits.
    firsts: Vec<Vec<char>>,
}

/// An akshara of a candidate: its id when the alphabet has it, and its text.
#[derive(Clone, Copy)]
pub struct Ak<'t> {
    pub id: Option<u16>,
    pub text: &'t str,
}

impl<'a> Query<'a> {
    pub fn new(alphabet: &'a Alphabet, word: &str) -> Self {
        let aks: Vec<String> = aksharas(word).into_iter().map(str::to_string).collect();
        let pairs: Vec<String> = (0..aks.len())
            .map(|i| {
                if i == 0 {
                    String::new()
                } else {
                    format!("{}{}", aks[i - 1], aks[i])
                }
            })
            .collect();
        let firsts = (0..aks.len())
            .map(|i| {
                let chars: Vec<char> = aks[i].chars().collect();
                let mut f = vec!['ರ'];
                f.extend(chars.first().copied());
                f.extend(chars.first().into_iter().flat_map(|&c| cheap_partners(c)));
                if chars.get(1) == Some(&'\u{0CCD}') {
                    f.extend(chars.get(2).copied());
                }
                if aks[i].starts_with("ಜ್ಞ") {
                    f.push('ಗ');
                }
                if aks[i].starts_with("ಗ್ನ") {
                    f.push('ಜ');
                }
                if i > 0 && aks[i - 1].ends_with('ಂ') {
                    f.extend(['ನ', 'ಮ', 'ಣ', 'ಙ', 'ಞ']);
                }
                f.sort_unstable();
                f.dedup();
                f
            })
            .collect();
        let ids = aks.iter().map(|a| alphabet.id(a)).collect();
        let cheap = aks
            .iter()
            .map(|a| {
                let mut list: Vec<(u16, f32)> = cheap_variants(a, HARD)
                    .into_iter()
                    .filter_map(|(v, c)| Some((alphabet.id(&v)?, c)))
                    .collect();
                list.sort_unstable_by_key(|&(id, _)| id);
                list.dedup_by_key(|&mut (id, _)| id);
                list
            })
            .collect();
        Self {
            alphabet,
            ak_ends: aks.iter().map(|a| ends(a)).collect(),
            pair_ends: pairs.iter().map(|p: &String| ends(p)).collect(),
            aks,
            pairs,
            ids,
            cheap,
            firsts,
        }
    }

    pub fn len(&self) -> usize {
        self.aks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.aks.is_empty()
    }

    /// True when a child starting with `c` can match a query position live in `row`.
    fn allows_first(&self, row: &[Cell], c: char) -> bool {
        (0..self.aks.len()).any(|i| row[i][1].is_finite() && self.firsts[i].contains(&c))
    }

    /// The query's aksharas.
    pub fn aksharas(&self) -> &[String] {
        &self.aks
    }

    fn sub(&self, i: usize, y: Ak) -> f32 {
        match y.id {
            Some(id) if self.ids[i] == Some(id) => 0.0,
            Some(id) => self.cheap[i]
                .binary_search_by_key(&id, |&(k, _)| k)
                .map_or(1.0, |k| self.cheap[i][k].1),
            None if self.aks[i] == y.text => 0.0,
            None => char_distance(&self.aks[i], y.text).min(1.0),
        }
    }

    /// The first row of the table: the cost of dropping the first `i` aksharas.
    pub fn first_row(&self) -> Vec<Cell> {
        (0..=self.aks.len())
            .map(|i| match i {
                0 => [0.0, NONE],
                1 => [NONE, INDEL],
                _ => [NONE, NONE],
            })
            .collect()
    }

    /// Fills `row` for candidate akshara `y`, given the row for the candidate's aksharas
    /// before it and, from the second akshara on, the row before that and the akshara
    /// before `y`. Returns the row minimum.
    pub fn step(
        &self,
        prev: &[Cell],
        prev2: Option<(&[Cell], Ak)>,
        y: Ak,
        row: &mut [Cell],
    ) -> f32 {
        let n = self.aks.len();
        row[0] = [NONE, NONE];
        relax(&mut row[0], prev[0], INDEL);
        let mut least = best(row[0]);
        let y_ends = ends(y.text);
        let before_ends = prev2.map(|(_, b)| ends(b.text));
        let mut pair: Option<String> = None;
        for i in 1..=n {
            let mut v = [NONE, NONE];
            relax(&mut v, prev[i], INDEL);
            relax(&mut v, row[i - 1], INDEL);
            if live(prev[i - 1]) {
                relax(&mut v, prev[i - 1], self.sub(i - 1, y));
            }
            // A 2-akshara block of the query for 1 of the candidate, as in ಕನನ for ಕನ್ನ.
            if i >= 2
                && live(prev[i - 2])
                && close_in_length(&self.pairs[i - 1], y.text)
                && same_ends(self.pair_ends[i - 1], y_ends)
            {
                relax(&mut v, prev[i - 2], block(&self.pairs[i - 1], y.text));
            }
            if let Some((p2, before)) = prev2 {
                let same = |k: usize, a: Ak| match (self.ids[k], a.id) {
                    (Some(x), Some(y)) => x == y,
                    _ => self.aks[k] == a.text,
                };
                let swapped = i >= 2 && live(p2[i - 2]) && same(i - 1, before) && same(i - 2, y);
                if swapped {
                    relax(&mut v, p2[i - 2], SWAP);
                }
                let pair_ends = (before_ends.and_then(|b| b.0), y_ends.1);
                for (span, span_ends, from) in [
                    (&self.pairs[i - 1], self.pair_ends[i - 1], i.wrapping_sub(2)),
                    (&self.aks[i - 1], self.ak_ends[i - 1], i - 1),
                ] {
                    // 2 consonants swapped across the boundary start the 2 sides crosswise.
                    let crossed = i >= 2
                        && from == i - 2
                        && before_ends.and_then(|b| b.0) == self.ak_ends[i - 1].0
                        && y_ends.0 == self.ak_ends[i - 2].0;
                    // So do 2 characters swapped across it: the sides have 1 length.
                    let swapped_chars = i >= 2
                        && from == i - 2
                        && span_ends.0 == pair_ends.0
                        && span.len() == before.text.len() + y.text.len();
                    if from > i
                        || !live(p2[from])
                        || span.len().abs_diff(before.text.len() + y.text.len()) > 3
                        || !(same_ends(span_ends, pair_ends) || crossed || swapped_chars)
                    {
                        continue;
                    }
                    let pair = pair.get_or_insert_with(|| format!("{}{}", before.text, y.text));
                    relax(&mut v, p2[from], block(span, pair));
                }
            }
            row[i] = v;
            least = least.min(best(v));
        }
        least
    }

    /// The distance from the query to `word`; infinite with more than 1 hard edit.
    pub fn distance(&self, word: &str) -> f32 {
        let ys: Vec<&str> = aksharas(word);
        let n = self.aks.len();
        let mut rows: Vec<Vec<Cell>> = vec![self.first_row()];
        for (j, y) in ys.iter().enumerate() {
            let y = Ak {
                id: self.alphabet.id(y),
                text: y,
            };
            let mut row = vec![[NONE, NONE]; n + 1];
            let prev2 = (j >= 1).then(|| {
                (
                    rows[j - 1].as_slice(),
                    Ak {
                        id: self.alphabet.id(ys[j - 1]),
                        text: ys[j - 1],
                    },
                )
            });
            self.step(&rows[j], prev2, y, &mut row);
            rows.push(row);
        }
        best(rows[ys.len()][n])
    }

    /// Every key of `fst` within `budget` of the query, with its value and distance.
    pub fn search<D: AsRef<[u8]>>(&self, fst: &Fst<D>, budget: f32) -> Vec<Hit> {
        let n = self.len();
        let mut hits = Vec::new();
        self.walk(fst, budget, &mut |ids, value, rows| {
            let cost = best(rows[ids.len()][n]);
            if cost <= budget {
                hits.push(Hit {
                    ids: ids.to_vec(),
                    value,
                    cost,
                });
            }
        });
        hits
    }

    /// Walks `fst` and calls `found` at every key whose last row or the row before it has
    /// a cell within `budget`, with the key's aksharas, its value and the table rows for
    /// it (`rows[j]` is the row after its first `j` aksharas). Every column of a row is a
    /// prefix of the query, so 1 walk answers for all of them.
    pub fn walk<D: AsRef<[u8]>>(&self, fst: &Fst<D>, budget: f32, found: &mut Found) {
        let mut walk = Walk {
            rows: vec![self.first_row()],
            path: Vec::new(),
            budget,
            allowed: Vec::new(),
        };
        walk.node(self, fst, fst.root(), Output::zero(), found);
    }
}

/// The cost of a table cell: the cheaper of its 2 layers.
pub fn cell_cost(c: Cell) -> f32 {
    best(c)
}

/// A key found by [`Query::search`]: its akshara ids, its value and its distance.
#[derive(Clone, Debug)]
pub struct Hit {
    pub ids: Vec<u16>,
    pub value: u64,
    pub cost: f32,
}

struct Walk {
    rows: Vec<Vec<Cell>>,
    path: Vec<u16>,
    budget: f32,
    /// Per depth, the id ranges a child may take (reused buffers).
    allowed: Vec<Vec<(u16, u16)>>,
}

fn row_min(row: &[Cell]) -> f32 {
    row.iter().map(|&c| best(c)).fold(NONE, f32::min)
}

impl Walk {
    fn node<D: AsRef<[u8]>>(
        &mut self,
        q: &Query,
        fst: &Fst<D>,
        node: Node,
        out: Output,
        found: &mut Found,
    ) {
        let n = q.len();
        let j = self.path.len() + 1;
        if self.rows.len() <= j {
            self.rows.push(vec![[NONE, NONE]; n + 1]);
        }
        if self.allowed.len() < j {
            self.allowed.push(Vec::new());
        }
        // Once every live path has spent its hard edit, a child must match a live query
        // position cheaply, which fixes its first character to a few choices, and in a
        // sorted alphabet those are a few runs of ids.
        // A hard block edit can still start from the row before the last one, when the
        // last akshara starts as a live query akshara or pair does.
        let open = self.rows[j - 1].iter().any(|c| c[0].is_finite())
            || self.path.last().is_some_and(|&b| {
                let first = q.alphabet.text(b).chars().next();
                (0..n).any(|k| {
                    live(self.rows[j - 2][k])
                        && (q.ak_ends[k].0 == first
                            || q.ak_ends.get(k + 1).is_some_and(|e| e.0 == first))
                })
            });
        let mut allowed = std::mem::take(&mut self.allowed[j - 1]);
        allowed.clear();
        let alphabet = q.alphabet;
        let sorted = alphabet.is_sorted();
        if !open {
            for i in 0..n {
                if self.rows[j - 1][i][1].is_finite() {
                    if !sorted {
                        allowed.push((0, u16::MAX));
                        break;
                    }
                    allowed.extend(q.firsts[i].iter().filter_map(|&c| alphabet.first_range(c)));
                }
            }
            if allowed.is_empty() {
                self.allowed[j - 1] = allowed;
                return;
            }
        }
        let prev_min = row_min(&self.rows[j - 1]);
        for t1 in node.transitions() {
            if !open
                && !allowed
                    .iter()
                    .any(|&(lo, hi)| (lo >> 8) as u8 <= t1.inp && t1.inp <= (hi >> 8) as u8)
            {
                continue;
            }
            let half = fst.node(t1.addr);
            let out1 = out.cat(t1.out);
            // Past the hard edit, look up the allowed ids in this half node directly when
            // there are fewer of them than transitions.
            let (lo_id, hi_id) = (u16::from(t1.inp) << 8, u16::from(t1.inp) << 8 | 0xff);
            let overlaps = allowed.iter().filter_map(|&(lo, hi)| {
                let (a, b) = (lo.max(lo_id), hi.min(hi_id));
                (a <= b).then_some((a, b))
            });
            let width: usize = overlaps.clone().map(|(a, b)| usize::from(b - a) + 1).sum();
            let wanted: Vec<usize> = if !open && width < half.len() {
                let mut w: Vec<usize> = overlaps
                    .flat_map(|(a, b)| a..=b)
                    .filter_map(|id| half.find_input((id & 0xff) as u8))
                    .collect();
                w.sort_unstable();
                w.dedup();
                w
            } else {
                (0..half.len()).collect()
            };
            for t2 in wanted.into_iter().map(|k| half.transition(k)) {
                let id = u16::from_be_bytes([t1.inp, t2.inp]);
                if !open && !allowed.iter().any(|&(lo, hi)| lo <= id && id <= hi) {
                    continue;
                }
                let text = alphabet.text(id);
                if !open
                    && !sorted
                    && !text
                        .chars()
                        .next()
                        .is_some_and(|c| q.allows_first(&self.rows[j - 1], c))
                {
                    continue;
                }
                let y = Ak { id: Some(id), text };
                let (done, rest) = self.rows.split_at_mut(j);
                let prev2 = self.path.last().map(|&b| {
                    (
                        done[j - 2].as_slice(),
                        Ak {
                            id: Some(b),
                            text: alphabet.text(b),
                        },
                    )
                });
                let least = q.step(&done[j - 1], prev2, y, &mut rest[0]);
                let next = fst.node(t2.addr);
                self.path.push(id);
                if next.is_final() && (least <= self.budget || prev_min <= self.budget) {
                    found(
                        &self.path,
                        out1.cat(t2.out).cat(next.final_output()).value(),
                        &self.rows[..=j],
                    );
                }
                if least <= self.budget || prev_min + CHEAPEST_BLOCK <= self.budget {
                    self.node(q, fst, next, out1.cat(t2.out), found);
                }
                self.path.pop();
            }
        }
        self.allowed[j - 1] = allowed;
    }
}

/// The characters that replace `c` for less than a hard edit.
fn cheap_partners(c: char) -> impl Iterator<Item = char> {
    crate::cost::partners(c).filter_map(|(p, cost)| (cost < HARD).then_some(p))
}

/// Block edits move or change 1 character across an akshara boundary, so the 2 sides
/// differ in length by 1 character (3 bytes in UTF-8) at most.
fn close_in_length(a: &str, b: &str) -> bool {
    a.len().abs_diff(b.len()) <= 3
}

fn live(c: Cell) -> bool {
    c[0].is_finite() || c[1].is_finite()
}

/// The cost of rewriting a block of aksharas with 1 edit, or infinity when it takes more.
fn block(a: &str, b: &str) -> f32 {
    one_edit(a, b).unwrap_or(NONE)
}

type Ends = (Option<char>, Option<char>);

fn ends(s: &str) -> Ends {
    (s.chars().next(), s.chars().next_back())
}

/// A cheap test before pricing a block edit: the 2 spellings start with the same
/// character and end with the same one, or both end in a sign (ದೃ and ದರು, ಷಂ and ಷನ್).
fn same_ends(a: Ends, b: Ends) -> bool {
    let sign = |c: char| crate::text::is_vowel_sign(c) || matches!(c, '\u{0CCD}' | 'ಂ' | 'ಃ');
    a.0 == b.0 && (a.1 == b.1 || (a.1.is_some_and(sign) && b.1.is_some_and(sign)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fst::MapBuilder;

    fn alphabet(words: &[&str]) -> Alphabet {
        let mut a = Alphabet::default();
        for w in words {
            a.add_word(w).unwrap();
        }
        a
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn counts_akshara_edits() {
        let a = alphabet(&["ಕನ್ನಡ", "ಮರ"]);
        let q = Query::new(&a, "ಕನ್ನಡ");
        assert!(close(q.distance("ಕನ್ನಡ"), 0.0));
        assert!(close(q.distance("ಕನ್ನ"), 1.0));
        assert!(close(q.distance("ಕನ್ಣಡ"), 0.3));
        assert!(close(q.distance("ಕನನಡ"), 0.6));
        assert!(q.distance("ಮರ").is_infinite());
        assert!(close(q.distance("ಕನ್ನಡವ"), 1.0));
        assert!(q.distance("ಕನ್ನಡವನ").is_infinite());
        assert!(close(q.distance("ಕನ್ಣಡವ"), 1.3));
    }

    #[test]
    fn prices_anusvara_and_swaps_across_aksharas() {
        let a = alphabet(&["ಸಂದರ್ಭ"]);
        let q = Query::new(&a, "ಸನ್ದರ್ಭ");
        assert!(close(q.distance("ಸಂದರ್ಭ"), 0.3));
        let q = Query::new(&a, "ವ್ರಗ");
        assert!(close(q.distance("ವರ್ಗ"), 0.8));
        let q = Query::new(&a, "ಮರಕ");
        assert!(close(q.distance("ಮಕರ"), 0.8));
        // Consonants, or a sign and a letter, swapped across 2 aksharas.
        assert!(close(Query::new(&a, "ಜನರವಿ").distance("ಜನವರಿ"), 0.8));
        assert!(close(Query::new(&a, "ಸ್ಥಳಯೀ").distance("ಸ್ಥಳೀಯ"), 0.8));
        // 1 letter dropped costs less than a whole akshara.
        assert!(close(Query::new(&a, "ಪ್ರೇಶ").distance("ಪ್ರದೇಶ"), 0.9));
    }

    #[test]
    fn prices_a_final_anusvara_for_a_nasal() {
        let a = alphabet(&["ಆಪರೇಷನ್"]);
        assert!(close(Query::new(&a, "ಆಪರೇಷಂ").distance("ಆಪರೇಷನ್"), 0.3));
    }

    #[test]
    fn prices_vocalic_r_written_as_ru() {
        let a = alphabet(&["ಅದೃಷ್ಟ", "ಜರುಗಿತು"]);
        assert!(close(Query::new(&a, "ಅದರುಷ್ಟ").distance("ಅದೃಷ್ಟ"), 0.5));
        assert!(close(Query::new(&a, "ಜೃಗಿತು").distance("ಜರುಗಿತು"), 0.5));
    }

    #[test]
    fn search_finds_what_distance_allows() {
        let words = ["ಕನ್ನಡ", "ಕನ್ನಡಿ", "ಮರ", "ಮನೆ", "ಮಾರ", "ಸಂದರ್ಭ", "ಪ್ರದೇಶ", "ಭಾರತ"];
        let mut sorted: Vec<String> = words
            .iter()
            .flat_map(|w| aksharas(w))
            .map(String::from)
            .collect();
        sorted.sort();
        sorted.dedup();
        let a = Alphabet::from_texts(sorted);
        assert!(a.is_sorted());
        let mut keys: Vec<(Vec<u8>, u64)> = words
            .iter()
            .enumerate()
            .map(|(i, w)| (a.encode(w).unwrap(), i as u64))
            .collect();
        keys.sort();
        let mut b = MapBuilder::memory();
        for (k, v) in &keys {
            b.insert(k, *v).unwrap();
        }
        let map = fst::Map::new(b.into_inner().unwrap()).unwrap();
        // ಮಕನ್ನಢಿ: a hard edit first, then a confusion that changes a first letter.
        // ಪ್ರೇಶ: a letter dropped that splits 1 akshara of ಪ್ರದೇಶ from 2.
        // ನಾರ್ತ: a hard edit, then a cheap block edit from 2 rows back (ಭಾರತ).
        for (query, budget) in [
            ("ಮರ", 1.0),
            ("ಕನ್ಣಡ", 1.5),
            ("ಸನ್ದರ್ಬ", 1.0),
            ("ಮ", 2.0),
            ("ಮಕನ್ನಢಿ", 2.0),
            ("ಪ್ರೇಶ", 1.0),
            ("ನಾರ್ತ", 2.0),
        ] {
            let q = Query::new(&a, query);
            let mut found: Vec<String> = q
                .search(map.as_fst(), budget)
                .into_iter()
                .map(|h| a.decode_ids(&h.ids))
                .collect();
            found.sort();
            let q2 = Query::new(&a, query);
            let mut expected: Vec<String> = words
                .iter()
                .filter(|w| q2.distance(w) <= budget)
                .map(|w| w.to_string())
                .collect();
            expected.sort();
            assert_eq!(found, expected, "{query}");
            assert!(!found.is_empty(), "{query}");
        }
    }
}
