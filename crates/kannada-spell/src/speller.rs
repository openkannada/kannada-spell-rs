// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The speller: a compiled lexicon of stems with inflection classes, the suffix rules of
//! each class, and word frequencies, with analysis and checking by suffix stripping.
//!
//! A word is correct when it splits into a stem the lexicon lists and a suffix that the
//! stem's class allows, so ಮರಗಳಲ್ಲಿ is correct because ಮರ is a noun of a class that takes
//! ಗಳಲ್ಲಿ, not because ಮರಗಳಲ್ಲಿ is listed anywhere. Stems are stored in a finite-state map
//! keyed by aksharas, as the "bases" they take before a suffix (ಕಾಡು before ಇನಲ್ಲಿ is
//! ಕಾಡ), and suffixes in a second map keyed by their reversed bytes, so 1 pass over the
//! end of a word finds every suffix it could end in.

use std::collections::{HashMap, HashSet};

use fst::Map;
use fst::raw::Output;

use crate::alphabet::Alphabet;
use crate::format::{FormatError, Reader, Writer};
use crate::text::{has_doubled_mark, key};

const MAGIC: &[u8] = b"KSPELL";
/// The version of the speller file format. A build reads only files of its own version.
pub const FORMAT_VERSION: u8 = 2;

/// Counted words store their frequency as a level: the count rounded to a power of this.
/// Ranking needs only its logarithm, and small levels keep the map small.
const LEVEL_BASE: f64 = 1.25;

/// The level stored for a count.
#[cfg(feature = "build")]
pub(crate) fn count_level(n: u64) -> u64 {
    ((n.max(1) as f64).ln() / LEVEL_BASE.ln()).round() as u64
}

/// The count a level stands for.
pub(crate) fn level_count(level: u64) -> f64 {
    LEVEL_BASE.powi(i32::try_from(level).unwrap_or(i32::MAX))
}

/// 1 suffix rule: drop `strip` from the end of a stem of class `flag` and add `add`,
/// when the stem ends as `cond` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub flag: u16,
    pub strip: u16,
    pub add: u32,
    pub cond: u16,
    pub morph: u32,
}

/// 1 lexicon entry. Its stem is not stored: it is the key of its posting with no strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub flagset: u32,
    pub morph: u32,
    /// How often the entry's forms occur in the training text.
    pub freq: u32,
    /// Which source dictionary the entry came from.
    pub source: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagInfo {
    pub name: String,
    pub cross: bool,
    pub comment: String,
}

/// Everything a speller file holds, before the lookup tables are derived from it.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// The affix file's settings, for writing it back.
    pub header: String,
    pub sources: Vec<String>,
    pub alphabet: Vec<String>,
    pub flags: Vec<FlagInfo>,
    pub strips: Vec<String>,
    pub adds: Vec<String>,
    pub conds: Vec<String>,
    pub morphs: Vec<String>,
    pub rules: Vec<Rule>,
    pub flagsets: Vec<Vec<u16>>,
    pub entries: Vec<Entry>,
    pub bases: Vec<u8>,
    pub post_start: Vec<u32>,
    pub post_entry: Vec<u32>,
    pub post_strip: Vec<u16>,
    pub forms: Vec<u8>,
    pub add_freq: Vec<u32>,
    pub total: u64,
}

/// A Hunspell suffix condition: what the last characters of a stem must be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cond(Vec<(bool, Vec<char>)>);

impl Cond {
    /// Parses `.`, `ಕ`, `[ಕಖ]` and `[^ಕಖ]` items.
    pub fn parse(text: &str) -> Self {
        let mut items = Vec::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '.' => items.push((true, Vec::new())),
                '[' => {
                    let mut set = Vec::new();
                    let mut negated = false;
                    for (i, c) in chars.by_ref().enumerate() {
                        match c {
                            '^' if i == 0 => negated = true,
                            ']' => break,
                            _ => set.push(c),
                        }
                    }
                    items.push((negated, set));
                }
                _ => items.push((false, vec![c])),
            }
        }
        Cond(items)
    }

    #[cfg(feature = "build")]
    pub(crate) fn matches_str(&self, stem: &str) -> bool {
        self.matches(stem.chars().rev())
    }

    /// True when `stem`, given as its characters from last to first, ends as required.
    fn matches(&self, mut reversed: impl Iterator<Item = char>) -> bool {
        self.0.iter().rev().all(|(negated, set)| {
            reversed
                .next()
                .is_some_and(|c| set.contains(&c) != *negated)
        })
    }
}

/// 1 reading of a word, written `lemma+pos+tags` as in ಮರ+n+pl+loc.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Analysis {
    pub lemma: String,
    pub pos: String,
    pub tags: String,
    pub stem: String,
}

impl std::fmt::Display for Analysis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}+{}{}", self.lemma, self.pos, self.tags)
    }
}

/// Drops "they are a strike" from ಬಂದಿದ್ದಾರೆ, "they have come": ಇದ್ದಾರೆ and ಇದ್ದರು are said of people,
/// and the verb is meant wherever it fits, as in ಬರಲಿದ್ದಾರೆ, "they will come", and ಕಾಣದಿದ್ದರು,
/// "they did not see".
fn drop_nouns_as_people(found: &mut Vec<Analysis>) {
    let people = |a: &Analysis, pos: &str, forms: &[&str]| {
        a.pos == pos
            && a.tags.split_once("|ಇರು+v").is_some_and(|(form, is)| {
                forms.contains(&form) && matches!(is, "+pres.3p" | "+past.3p")
            })
    };
    if found
        .iter()
        .any(|a| people(a, "v", &["+cp", "+inf", "+neg.cp"]))
    {
        found.retain(|a| !people(a, "n", &[""]));
    }
}

/// Drops "sugar" as people addressed: ರೆ also ends ಸಕ್ಕರೆ, "sugar", and ಅಂದರೆ, "that is", and any
/// other reading is the likelier one.
fn drop_unlikely_address(found: &mut Vec<Analysis>) {
    let address = |a: &Analysis| a.tags.ends_with("+voc");
    if !found.iter().all(address) {
        found.retain(|a| !address(a));
    }
}

/// How a word split: an entry, the strip its base took, and the rule, or none for the bare stem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Split {
    pub entry: u32,
    pub strip: u16,
    pub rule: Option<u32>,
    pub base_len: usize,
}

/// Reads the `REP ^miss$ word` lines of an affix file's settings, keyed and in order.
fn whole_word_reps(header: &str) -> HashMap<String, Vec<String>> {
    let mut reps: HashMap<String, Vec<String>> = HashMap::new();
    for line in header.lines() {
        let mut fields = line.split_whitespace();
        if let (Some("REP"), Some(from), Some(to)) = (fields.next(), fields.next(), fields.next())
            && let Some(miss) = from.strip_prefix('^').and_then(|f| f.strip_suffix('$'))
        {
            reps.entry(crate::text::key(miss))
                .or_default()
                .push(crate::text::key(to));
        }
    }
    reps
}

pub struct Speller {
    pub(crate) parts: Parts,
    pub(crate) alphabet: Alphabet,
    pub(crate) bases: Map<Vec<u8>>,
    pub(crate) forms: Map<Vec<u8>>,
    conds: Vec<Cond>,
    /// Reversed suffix bytes to suffix id.
    add_index: Map<Vec<u8>>,
    by_add: Vec<Vec<u32>>,
    /// Rules by class and strip, then by the length of their suffix in characters.
    pub(crate) by_flag_strip: HashMap<(u16, u16), Vec<Vec<u32>>>,
    /// The affix file's whole-word `REP ^miss$ word` rules: each misspelling's words, in order.
    pub(crate) whole_word_reps: HashMap<String, Vec<String>>,
    user: HashSet<String>,
}

impl Speller {
    pub fn from_parts(parts: Parts) -> Result<Self, FormatError> {
        let bad = |what: &str| FormatError(what.to_string());
        let alphabet = Alphabet::from_texts(parts.alphabet.clone());
        let bases = Map::new(parts.bases.clone()).map_err(|_| bad("bases map"))?;
        let forms = Map::new(parts.forms.clone()).map_err(|_| bad("forms map"))?;
        if bases.as_fst().verify().is_err() || forms.as_fst().verify().is_err() {
            return Err(bad("map checksum"));
        }
        let conds = parts.conds.iter().map(|c| Cond::parse(c)).collect();
        let mut adds: Vec<(Vec<u8>, u64)> = parts
            .adds
            .iter()
            .enumerate()
            .map(|(i, a)| (a.bytes().rev().collect(), i as u64))
            .collect();
        adds.sort();
        adds.dedup_by(|a, b| a.0 == b.0);
        let add_index = Map::from_iter(adds).map_err(|_| bad("suffix map"))?;
        let mut by_add = vec![Vec::new(); parts.adds.len()];
        let mut by_flag_strip: HashMap<(u16, u16), Vec<Vec<u32>>> = HashMap::new();
        for (i, r) in parts.rules.iter().enumerate() {
            let ok = (r.add as usize) < parts.adds.len()
                && (r.strip as usize) < parts.strips.len()
                && (r.cond as usize) < parts.conds.len()
                && (r.morph as usize) < parts.morphs.len()
                && (r.flag as usize) < parts.flags.len();
            if !ok {
                return Err(bad("rule out of range"));
            }
            by_add[r.add as usize].push(i as u32);
            let len = parts.adds[r.add as usize].chars().count();
            let buckets = by_flag_strip.entry((r.flag, r.strip)).or_default();
            if buckets.len() <= len {
                buckets.resize(len + 1, Vec::new());
            }
            buckets[len].push(i as u32);
        }
        let n_posts = parts.post_entry.len();
        if parts.post_strip.len() != n_posts
            || parts
                .post_start
                .last()
                .is_some_and(|&s| s as usize > n_posts)
            || parts.post_start.windows(2).any(|w| w[0] > w[1])
            || parts
                .post_entry
                .iter()
                .any(|&e| e as usize >= parts.entries.len())
            || parts
                .post_strip
                .iter()
                .any(|&s| s as usize >= parts.strips.len())
            || parts.entries.iter().any(|e| {
                e.flagset as usize >= parts.flagsets.len() || e.morph as usize >= parts.morphs.len()
            })
            || parts.add_freq.len() != parts.adds.len()
        {
            return Err(bad("lexicon out of range"));
        }
        let n_ids = parts.alphabet.len();
        let known = |k: &[u8]| {
            k.len().is_multiple_of(2)
                && k.as_chunks::<2>()
                    .0
                    .iter()
                    .all(|&p| usize::from(u16::from_be_bytes(p)) < n_ids)
        };
        let mut stream = bases.stream();
        while let Some((k, v)) = fst::Streamer::next(&mut stream) {
            if v as usize + 1 >= parts.post_start.len().max(1) || !known(k) {
                return Err(bad("base out of range"));
            }
        }
        let mut stream = forms.stream();
        while let Some((k, _)) = fst::Streamer::next(&mut stream) {
            if !known(k) {
                return Err(bad("counted word out of range"));
            }
        }
        if parts
            .entries
            .iter()
            .any(|e| usize::from(e.source) >= parts.sources.len().max(1))
            || parts
                .flagsets
                .iter()
                .flatten()
                .any(|&f| usize::from(f) >= parts.flags.len())
        {
            return Err(bad("entry out of range"));
        }
        Ok(Self {
            alphabet,
            bases,
            forms,
            conds,
            add_index,
            by_add,
            by_flag_strip,
            whole_word_reps: whole_word_reps(&parts.header),
            user: HashSet::new(),
            parts,
        })
    }

    /// Loads a speller file made by [`Speller::to_bytes`].
    pub fn from_bytes(data: &[u8]) -> Result<Self, FormatError> {
        let mut r = Reader::new(data);
        r.tag(MAGIC)
            .map_err(|_| FormatError("not a kannada-spell speller file".into()))?;
        let version = r.byte()?;
        if version != FORMAT_VERSION {
            return Err(FormatError(format!(
                "the speller file has format version {version}, and this build reads version {FORMAT_VERSION}; build the file and the program from the same release"
            )));
        }
        let header = r.str()?.to_string();
        let sources = r.strs()?;
        let alphabet = r.strs()?;
        let n = r.length()?;
        let mut flags = Vec::with_capacity(n);
        for _ in 0..n {
            flags.push(FlagInfo {
                name: r.str()?.to_string(),
                cross: r.uint()? == 1,
                comment: r.str()?.to_string(),
            });
        }
        let strips = r.strs()?;
        let adds = r.strs()?;
        let conds = r.strs()?;
        let morphs = r.strs()?;
        let n = r.length()?;
        let mut rules = Vec::with_capacity(n);
        let mut prev_add = 0u64;
        for _ in 0..n {
            let narrow = |v: u64| u16::try_from(v).map_err(|_| FormatError("rule".into()));
            let flag = narrow(r.uint()?)?;
            let strip = narrow(r.uint()?)?;
            prev_add = prev_add.wrapping_add(r.uint()?);
            let add = u32::try_from(prev_add).map_err(|_| FormatError("rule".into()))?;
            let cond = narrow(r.uint()?)?;
            let morph = u32::try_from(r.uint()?).map_err(|_| FormatError("rule".into()))?;
            rules.push(Rule {
                flag,
                strip,
                add,
                cond,
                morph,
            });
        }
        let n = r.length()?;
        let mut flagsets = Vec::with_capacity(n);
        for _ in 0..n {
            flagsets.push(r.uints::<u16>()?);
        }
        let flagset: Vec<u32> = r.uints()?;
        let morph: Vec<u32> = r.uints()?;
        let freq: Vec<u32> = r.uints()?;
        let source: Vec<u8> = r.uints()?;
        if [morph.len(), freq.len(), source.len()]
            .iter()
            .any(|&l| l != flagset.len())
        {
            return Err(FormatError("entries".into()));
        }
        let entries = (0..flagset.len())
            .map(|i| Entry {
                flagset: flagset[i],
                morph: morph[i],
                freq: freq[i],
                source: source[i],
            })
            .collect();
        let bases = r.bytes()?.to_vec();
        let post_start = deltas(r.uints()?);
        let post_entry = undelta(r.uints()?)?;
        let post_strip: Vec<u16> = r.uints()?;
        let forms = r.bytes()?.to_vec();
        let add_freq = r.uints()?;
        let total = r.uint()?;
        Self::from_parts(Parts {
            header,
            sources,
            alphabet,
            flags,
            strips,
            adds,
            conds,
            morphs,
            rules,
            flagsets,
            entries,
            bases,
            post_start,
            post_entry,
            post_strip,
            forms,
            add_freq,
            total,
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let p = &self.parts;
        let mut w = Writer::default();
        w.0.extend_from_slice(MAGIC);
        w.0.push(FORMAT_VERSION);
        w.str(&p.header);
        w.strs(&p.sources);
        w.strs(&p.alphabet);
        w.uint(p.flags.len() as u64);
        for f in &p.flags {
            w.str(&f.name);
            w.uint(u64::from(f.cross));
            w.str(&f.comment);
        }
        w.strs(&p.strips);
        w.strs(&p.adds);
        w.strs(&p.conds);
        w.strs(&p.morphs);
        w.uint(p.rules.len() as u64);
        let mut prev_add = 0u64;
        for r in &p.rules {
            w.uint(r.flag.into());
            w.uint(r.strip.into());
            w.uint(u64::from(r.add).wrapping_sub(prev_add));
            prev_add = r.add.into();
            w.uint(r.cond.into());
            w.uint(r.morph.into());
        }
        w.uint(p.flagsets.len() as u64);
        for set in &p.flagsets {
            w.uints(set.iter().map(|&f| f.into()));
        }
        w.uints(p.entries.iter().map(|e| e.flagset.into()));
        w.uints(p.entries.iter().map(|e| e.morph.into()));
        w.uints(p.entries.iter().map(|e| e.freq.into()));
        w.uints(p.entries.iter().map(|e| e.source.into()));
        w.bytes(&p.bases);
        let mut prev = 0;
        w.uints(p.post_start.iter().map(|&s| {
            let d = s - prev;
            prev = s;
            d.into()
        }));
        // Entries come in nearly the same order as their bases, so the steps are small.
        let mut prev = 0i64;
        w.uints(p.post_entry.iter().map(|&e| {
            let d = i64::from(e) - prev;
            prev = i64::from(e);
            ((d << 1) ^ (d >> 63)) as u64
        }));
        w.uints(p.post_strip.iter().map(|&s| s.into()));
        w.bytes(&p.forms);
        w.uints(p.add_freq.iter().map(|&f| f.into()));
        w.uint(p.total);
        w.0
    }

    pub fn parts(&self) -> &Parts {
        &self.parts
    }

    pub fn alphabet(&self) -> &Alphabet {
        &self.alphabet
    }

    /// Accepts `word` from now on, as a user's own word.
    pub fn add_word(&mut self, word: &str) {
        self.user.insert(key(word));
    }

    /// True when the word is spelled correctly: it is a user's word or it analyzes, and
    /// it has no sign typed twice.
    pub fn check(&self, word: &str) -> bool {
        let k = key(word);
        !has_doubled_mark(word) && (self.user.contains(&k) || self.check_key(&k))
    }

    /// [`Speller::check`] for a word already in key form.
    pub fn check_key(&self, k: &str) -> bool {
        let mut found = false;
        self.splits(k, &mut |_| {
            found = true;
            true
        });
        found
    }

    /// Every reading of the word.
    pub fn analyze(&self, word: &str) -> Vec<Analysis> {
        let k = key(word);
        let mut splits = Vec::new();
        self.splits(&k, &mut |s| {
            splits.push(s);
            false
        });
        let mut out: Vec<Analysis> = splits.into_iter().map(|s| self.reading(&k, s)).collect();
        drop_nouns_as_people(&mut out);
        drop_unlikely_address(&mut out);
        out.sort();
        out.dedup();
        out
    }

    fn reading(&self, word: &str, s: Split) -> Analysis {
        let p = &self.parts;
        let stem = format!("{}{}", &word[..s.base_len], p.strips[s.strip as usize]);
        let entry = &p.morphs[p.entries[s.entry as usize].morph as usize];
        let field = |text: &str, name: &str| -> Option<String> {
            text.split_whitespace()
                .find_map(|f| f.strip_prefix(name).map(str::to_string))
        };
        let mut tags = field(entry, "is:").unwrap_or_default();
        if let Some(r) = s.rule {
            tags.push_str(
                &field(&p.morphs[p.rules[r as usize].morph as usize], "is:").unwrap_or_default(),
            );
        }
        Analysis {
            lemma: field(entry, "st:").unwrap_or_else(|| stem.clone()),
            pos: field(entry, "po:").unwrap_or_else(|| "x".into()),
            tags,
            stem,
        }
    }

    /// The postings of a base: (entry, strip) pairs.
    pub(crate) fn postings(&self, base: &str) -> impl Iterator<Item = (u32, u16)> + '_ {
        let range = self
            .alphabet
            .encode(base)
            .and_then(|k| self.bases.get(k))
            .map_or(0..0, |v| {
                let v = v as usize;
                self.parts.post_start[v] as usize..self.parts.post_start[v + 1] as usize
            });
        range.map(|i| (self.parts.post_entry[i], self.parts.post_strip[i]))
    }

    pub(crate) fn rules_with_add(&self, add: u32) -> &[u32] {
        &self.by_add[add as usize]
    }

    pub(crate) fn flags_of(&self, entry: u32) -> &[u16] {
        &self.parts.flagsets[self.parts.entries[entry as usize].flagset as usize]
    }

    /// True when `rule` applies to the stem `base` + its strip, for `entry`.
    pub(crate) fn rule_applies(&self, rule: &Rule, entry: u32, base: &str) -> bool {
        self.flags_of(entry).contains(&rule.flag)
            && self.conds[rule.cond as usize].matches(
                self.parts.strips[rule.strip as usize]
                    .chars()
                    .rev()
                    .chain(base.chars().rev()),
            )
    }

    /// The suffixes `word` could end in, as (length in bytes, suffix id), shortest first.
    pub(crate) fn suffixes(&self, word: &str) -> Vec<(usize, u32)> {
        let fst = self.add_index.as_fst();
        let mut node = fst.root();
        let mut out = Output::zero();
        let mut found = Vec::new();
        if node.is_final() {
            found.push((0, out.cat(node.final_output()).value() as u32));
        }
        for (k, b) in word.bytes().rev().enumerate() {
            let Some(i) = node.find_input(b) else { break };
            let t = node.transition(i);
            out = out.cat(t.out);
            node = fst.node(t.addr);
            if node.is_final() {
                found.push((k + 1, out.cat(node.final_output()).value() as u32));
            }
        }
        found
    }

    /// Calls `f` with each way `word` splits into a base and a suffix; stops when `f` says so.
    pub(crate) fn splits(&self, word: &str, f: &mut dyn FnMut(Split) -> bool) {
        if word.is_empty() {
            return;
        }
        for (entry, strip) in self.postings(word) {
            if strip == 0
                && f(Split {
                    entry,
                    strip,
                    rule: None,
                    base_len: word.len(),
                })
            {
                return;
            }
        }
        for (add_len, add) in self.suffixes(word) {
            let base = &word[..word.len() - add_len];
            if base.is_empty() {
                continue;
            }
            let rules = &self.by_add[add as usize];
            for (entry, strip) in self.postings(base) {
                for &r in rules {
                    let rule = &self.parts.rules[r as usize];
                    if rule.strip == strip
                        && self.rule_applies(rule, entry, base)
                        && f(Split {
                            entry,
                            strip,
                            rule: Some(r),
                            base_len: base.len(),
                        })
                    {
                        return;
                    }
                }
            }
        }
    }

    /// How often `word` occurs in the training text, or an estimate from its stem and
    /// suffix when it is too rare to be listed.
    pub(crate) fn frequency(&self, word: &str, split: Option<Split>) -> f64 {
        if let Some(level) = self.alphabet.encode(word).and_then(|k| self.forms.get(k)) {
            return level_count(level);
        }
        let Some(s) = split else { return 0.0 };
        let total = self.parts.total.max(1) as f64;
        let stem = f64::from(self.parts.entries[s.entry as usize].freq);
        let suffix = s.rule.map_or(total, |r| {
            f64::from(self.parts.add_freq[self.parts.rules[r as usize].add as usize])
        });
        0.1 * stem * suffix / total
    }
}

/// Reads zigzag-coded steps back into values.
fn undelta(steps: Vec<u64>) -> Result<Vec<u32>, FormatError> {
    let mut prev = 0i64;
    steps
        .into_iter()
        .map(|z| {
            prev = prev.wrapping_add(((z >> 1) as i64) ^ -((z & 1) as i64));
            u32::try_from(prev).map_err(|_| FormatError("posting out of range".into()))
        })
        .collect()
}

fn deltas(list: Vec<u32>) -> Vec<u32> {
    let mut sum = 0u32;
    list.into_iter()
        .map(|d| {
            sum = sum.saturating_add(d);
            sum
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn undelta_rejects_steps_that_overflow_instead_of_panicking() {
        assert!(super::undelta(vec![2, u64::MAX - 1]).is_err());
    }

    use super::*;

    #[test]
    fn conditions_match_stem_endings() {
        let rev = |s: &str| s.chars().rev().collect::<Vec<_>>().into_iter();
        assert!(Cond::parse(".").matches(rev("ಮರ")));
        assert!(Cond::parse("ು").matches(rev("ಕಾಡು")));
        assert!(!Cond::parse("ು").matches(rev("ಮರ")));
        assert!(Cond::parse("[ಕರ]").matches(rev("ಮರ")));
        assert!(Cond::parse("[^ು]").matches(rev("ಮರ")));
        assert!(!Cond::parse("[^ು]").matches(rev("ಕಾಡು")));
        assert!(Cond::parse("[ಡ]ು").matches(rev("ಕಾಡು")));
        assert!(!Cond::parse("..").matches(rev("ಮ")));
    }
}
