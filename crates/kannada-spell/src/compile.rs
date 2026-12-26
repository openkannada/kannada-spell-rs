// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compiling Hunspell suffix rules, word lists and corpus counts into a speller.
//!
//! The rules and stems come from Hunspell files because that is the form the Kannada
//! paradigms already take: kannada-morph writes `kn_IN.aff` and `kn_IN.dic` from its
//! description of noun and verb inflection. Reading them keeps 1 description of Kannada
//! inflection. The Hunspell export gives the same files back, with stems in the
//! kannadi canonical form.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use fst::MapBuilder;

use crate::alphabet::Alphabet;
use crate::speller::{Entry, FlagInfo, Parts, Rule, Speller};
use crate::text::key;

#[derive(Debug)]
pub struct CompileError(pub String);

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CompileError {}

fn err<T>(msg: impl Into<String>) -> Result<T, CompileError> {
    Err(CompileError(msg.into()))
}

/// A source dictionary: its name, kept for export, and its `.dic` text.
pub struct DicSource<'a> {
    pub name: &'a str,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Words seen at least this often in the counts, and correct, are stored with their count.
    pub min_form_count: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self { min_form_count: 3 }
    }
}

#[derive(Default)]
struct Interner {
    list: Vec<String>,
    ids: HashMap<String, u32>,
}

impl Interner {
    fn id(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.ids.get(s) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(s.to_string());
        self.ids.insert(s.to_string(), i);
        i
    }
}

struct Aff {
    header: String,
    flags: Vec<FlagInfo>,
    flag_ids: HashMap<String, u16>,
    long_flags: bool,
    ignore: Vec<char>,
    /// (flag, strip, add, cond, morph) as text.
    rules: Vec<(u16, String, String, String, String)>,
}

fn parse_aff(text: &str) -> Result<Aff, CompileError> {
    let mut aff = Aff {
        header: String::new(),
        flags: Vec::new(),
        flag_ids: HashMap::new(),
        long_flags: false,
        ignore: Vec::new(),
        rules: Vec::new(),
    };
    let mut pending: Vec<&str> = Vec::new();
    let mut in_rules = false;
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.first().copied() {
            Some("PFX") => return err("prefix rules (PFX) are not supported"),
            Some("SFX")
                if fields.len() == 4
                    && matches!(fields[2], "Y" | "N")
                    && fields[3].parse::<u32>().is_ok() =>
            {
                in_rules = true;
                let id = u16::try_from(aff.flags.len())
                    .map_err(|_| CompileError("too many flags".into()))?;
                aff.flag_ids.insert(fields[1].to_string(), id);
                aff.flags.push(FlagInfo {
                    name: fields[1].to_string(),
                    cross: fields[2] == "Y",
                    comment: pending.join("\n"),
                });
                pending.clear();
            }
            Some("SFX") => {
                if fields.len() < 5 {
                    return err(format!("short suffix rule: {line}"));
                }
                let Some(&flag) = aff.flag_ids.get(fields[1]) else {
                    return err(format!("rule before its flag header: {line}"));
                };
                if fields[3].contains('/') {
                    return err(format!("continuation classes are not supported: {line}"));
                }
                let zero = |s: &str| {
                    if s == "0" {
                        String::new()
                    } else {
                        s.to_string()
                    }
                };
                aff.rules.push((
                    flag,
                    zero(fields[2]),
                    zero(fields[3]),
                    fields[4].to_string(),
                    fields[5..].join(" "),
                ));
            }
            Some(c) if c.starts_with('#') => pending.push(line),
            _ => {
                if in_rules {
                    if !line.trim().is_empty() {
                        return err(format!(
                            "settings after the suffix rules are not supported: {line}"
                        ));
                    }
                    pending.push(line);
                    continue;
                }
                for p in pending.drain(..) {
                    aff.header.push_str(p);
                    aff.header.push('\n');
                }
                match fields.first().copied() {
                    Some("FLAG") => match fields.get(1).copied() {
                        Some("long") => aff.long_flags = true,
                        Some(other) => return err(format!("FLAG {other} is not supported")),
                        None => {}
                    },
                    Some("IGNORE") => {
                        aff.ignore = fields.get(1).map_or(Vec::new(), |s| s.chars().collect())
                    }
                    Some(
                        "NEEDAFFIX" | "COMPOUNDFLAG" | "COMPOUNDBEGIN" | "ONLYINCOMPOUND"
                        | "CIRCUMFIX" | "AF" | "AM",
                    ) => {
                        return err(format!("{} is not supported", fields[0]));
                    }
                    _ => {}
                }
                aff.header.push_str(line);
                aff.header.push('\n');
            }
        }
    }
    if pending.iter().any(|l| !l.trim().is_empty()) {
        return err("comments after the last suffix rule are not supported");
    }
    Ok(aff)
}

fn split_flags(flags: &str, long: bool) -> Vec<String> {
    let chars: Vec<char> = flags.chars().collect();
    if long {
        chars.chunks(2).map(|c| c.iter().collect()).collect()
    } else {
        chars.iter().map(|c| c.to_string()).collect()
    }
}

/// Builds a speller from an affix file, 1 or more word lists and optional corpus counts
/// (`word<TAB>count` lines; `#` starts a comment).
pub fn compile(
    aff_text: &str,
    dics: &[DicSource],
    counts: Option<&str>,
    options: Options,
) -> Result<Speller, CompileError> {
    let aff = parse_aff(aff_text)?;
    let strip_ignored =
        |s: &str| -> String { s.chars().filter(|c| !aff.ignore.contains(c)).collect() };
    let mut strips = Interner::default();
    strips.id("");
    let mut adds = Interner::default();
    let mut conds = Interner::default();
    let mut morphs = Interner::default();
    let mut rules = Vec::with_capacity(aff.rules.len());
    for (flag, strip, add, cond, morph) in &aff.rules {
        rules.push(Rule {
            flag: *flag,
            strip: u16::try_from(strips.id(&strip_ignored(strip)))
                .map_err(|_| CompileError("too many strips".into()))?,
            add: adds.id(&strip_ignored(add)),
            cond: u16::try_from(conds.id(cond))
                .map_err(|_| CompileError("too many conditions".into()))?,
            morph: morphs.id(morph),
        });
    }
    let mut by_flag: HashMap<u16, Vec<usize>> = HashMap::new();
    for (i, r) in rules.iter().enumerate() {
        by_flag.entry(r.flag).or_default().push(i);
    }
    let parsed_conds: Vec<crate::speller::Cond> = conds
        .list
        .iter()
        .map(|c| crate::speller::Cond::parse(c))
        .collect();

    let mut flagsets: Vec<Vec<u16>> = vec![Vec::new()];
    let mut flagset_ids: HashMap<Vec<u16>, u32> = HashMap::from([(Vec::new(), 0)]);
    let mut entries = Vec::new();
    let mut stems = Vec::new();
    let mut sources = Vec::new();
    // Hunspell takes a stem from the first word list that has it, so a stem may come from 1 list.
    let mut stem_source: HashMap<String, usize> = HashMap::new();
    for (source, dic) in dics.iter().enumerate() {
        sources.push(dic.name.to_string());
        for (n, line) in dic.text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || (n == 0 && line.parse::<u64>().is_ok()) || line.starts_with('#') {
                continue;
            }
            let (head, morph) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let (word, flags) = head.split_once('/').unwrap_or((head, ""));
            let mut ids = Vec::new();
            for f in split_flags(flags, aff.long_flags) {
                match aff.flag_ids.get(&f) {
                    Some(&id) => ids.push(id),
                    None => return err(format!("{}: unknown flag {f} in {line}", dic.name)),
                }
            }
            ids.sort_unstable();
            ids.dedup();
            let next = flagsets.len() as u32;
            let flagset = *flagset_ids.entry(ids.clone()).or_insert_with(|| {
                flagsets.push(ids);
                next
            });
            let stem = key(&strip_ignored(word));
            if stem.is_empty() {
                continue;
            }
            if *stem_source.entry(stem.clone()).or_insert(source) != source {
                return err(format!(
                    "{stem} is in more than 1 word list; Hunspell would use only the first"
                ));
            }
            entries.push(Entry {
                flagset,
                morph: morphs.id(morph.trim()),
                freq: 0,
                source: u8::try_from(source)
                    .map_err(|_| CompileError("too many word lists".into()))?,
            });
            stems.push(stem);
        }
    }

    // Each entry is stored under its stem, and under every base a suffix rule makes of it.
    let mut postings: Vec<(String, u32, u16)> = Vec::new();
    for (e, stem) in stems.iter().enumerate() {
        postings.push((stem.clone(), e as u32, 0));
        let mut seen = vec![0u16];
        for &flag in &flagsets[entries[e].flagset as usize] {
            for &r in by_flag.get(&flag).map_or(&[][..], Vec::as_slice) {
                let rule = &rules[r];
                if seen.contains(&rule.strip) {
                    continue;
                }
                let strip = &strips.list[rule.strip as usize];
                let Some(base) = stem.strip_suffix(strip.as_str()) else {
                    continue;
                };
                if base.is_empty() || !parsed_conds[rule.cond as usize].matches_str(stem) {
                    continue;
                }
                seen.push(rule.strip);
                postings.push((base.to_string(), e as u32, rule.strip));
            }
        }
    }
    let maps = Maps::build(&postings, &BTreeMap::new())?;
    let n_adds = adds.list.len();
    let parts = Parts {
        header: aff.header,
        sources,
        alphabet: maps.alphabet.clone(),
        flags: aff.flags,
        strips: strips.list,
        adds: adds.list,
        conds: conds.list,
        morphs: morphs.list,
        rules,
        flagsets,
        entries,
        bases: maps.bases,
        post_start: maps.post_start,
        post_entry: maps.post_entry,
        post_strip: maps.post_strip,
        forms: maps.forms,
        add_freq: vec![0; n_adds],
        total: 0,
    };
    let speller = Speller::from_parts(parts).map_err(|e| CompileError(e.to_string()))?;
    match counts {
        Some(counts) => with_counts(speller, &postings, counts, options),
        None => Ok(speller),
    }
}

/// The finite-state maps and the alphabet their keys are written in.
struct Maps {
    alphabet: Vec<String>,
    bases: Vec<u8>,
    post_start: Vec<u32>,
    post_entry: Vec<u32>,
    post_strip: Vec<u16>,
    forms: Vec<u8>,
}

impl Maps {
    /// The alphabet is sorted, so the aksharas that start with 1 letter have neighboring
    /// ids, and a search that wants only those can skip the rest of a node at once.
    fn build(
        postings: &[(String, u32, u16)],
        forms: &BTreeMap<String, u64>,
    ) -> Result<Self, CompileError> {
        let mut texts = std::collections::BTreeSet::new();
        for w in postings.iter().map(|p| &p.0).chain(forms.keys()) {
            texts.extend(crate::alphabet::aksharas(w).into_iter().map(str::to_string));
        }
        if texts.len() > usize::from(u16::MAX) + 1 {
            return err("more than 65,536 distinct aksharas");
        }
        let alphabet = Alphabet::from_texts(texts.into_iter().collect());
        let mut grouped: BTreeMap<Vec<u8>, Vec<(u32, u16)>> = BTreeMap::new();
        for (base, e, s) in postings {
            let k = alphabet
                .encode(base)
                .expect("every base is in the alphabet");
            grouped.entry(k).or_default().push((*e, *s));
        }
        let mut builder = MapBuilder::memory();
        let (mut post_start, mut post_entry, mut post_strip) = (vec![0u32], Vec::new(), Vec::new());
        for (i, (k, list)) in grouped.into_iter().enumerate() {
            builder
                .insert(k, i as u64)
                .map_err(|e| CompileError(e.to_string()))?;
            for (e, s) in list {
                post_entry.push(e);
                post_strip.push(s);
            }
            post_start.push(post_entry.len() as u32);
        }
        let bases = builder
            .into_inner()
            .map_err(|e| CompileError(e.to_string()))?;
        let mut keyed: Vec<(Vec<u8>, u64)> = forms
            .iter()
            .map(|(w, &n)| {
                (
                    alphabet.encode(w).expect("every form is in the alphabet"),
                    n,
                )
            })
            .collect();
        keyed.sort();
        let mut builder = MapBuilder::memory();
        for (k, n) in keyed {
            builder
                .insert(k, crate::speller::count_level(n))
                .map_err(|e| CompileError(e.to_string()))?;
        }
        let forms = builder
            .into_inner()
            .map_err(|e| CompileError(e.to_string()))?;
        Ok(Self {
            alphabet: alphabet.texts().to_vec(),
            bases,
            post_start,
            post_entry,
            post_strip,
            forms,
        })
    }
}

/// Adds corpus frequencies: per entry, per suffix, and per correct word seen often enough.
fn with_counts(
    speller: Speller,
    postings: &[(String, u32, u16)],
    counts: &str,
    options: Options,
) -> Result<Speller, CompileError> {
    let mut parts = speller.parts().clone();
    let mut forms: BTreeMap<String, u64> = BTreeMap::new();
    let mut entry_freq = vec![0u64; parts.entries.len()];
    let mut add_freq = vec![0u64; parts.adds.len()];
    let mut total = 0u64;
    for line in counts.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let Some((word, n)) = line.split_once('\t') else {
            continue;
        };
        let Ok(n) = n.trim().parse::<u64>() else {
            continue;
        };
        let word = key(word);
        total += n;
        let mut splits = Vec::new();
        speller.splits(&word, &mut |s| {
            splits.push(s);
            false
        });
        if splits.is_empty() {
            continue;
        }
        let mut entries: Vec<u32> = splits.iter().map(|s| s.entry).collect();
        entries.sort_unstable();
        entries.dedup();
        for e in entries {
            entry_freq[e as usize] += n;
        }
        let mut suffixes: Vec<u32> = splits
            .iter()
            .filter_map(|s| s.rule.map(|r| parts.rules[r as usize].add))
            .collect();
        suffixes.sort_unstable();
        suffixes.dedup();
        for a in suffixes {
            add_freq[a as usize] += n;
        }
        if n >= options.min_form_count {
            *forms.entry(word).or_default() += n;
        }
    }
    let clamp = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    for (e, f) in parts.entries.iter_mut().zip(entry_freq) {
        e.freq = clamp(f);
    }
    parts.add_freq = add_freq.into_iter().map(clamp).collect();
    parts.total = total;
    let maps = Maps::build(postings, &forms)?;
    parts.alphabet = maps.alphabet;
    parts.bases = maps.bases;
    parts.post_start = maps.post_start;
    parts.post_entry = maps.post_entry;
    parts.post_strip = maps.post_strip;
    parts.forms = maps.forms;
    Speller::from_parts(parts).map_err(|e| CompileError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const AFF: &str = "SET UTF-8\nFLAG long\nIGNORE \u{200C}\u{200D}\n\n# Noun(Tree)\nSFX Na Y 3\nSFX Na 0 ವನ್ನು . is:+acc\nSFX Na 0 ಗಳಲ್ಲಿ . is:+pl+loc\nSFX Na 0 ದಲ್ಲಿ . is:+loc\n# Noun(Forest)\nSFX Nf Y 2\nSFX Nf ು ಿನಲ್ಲಿ ು is:+loc\nSFX Nf ು ನ್ನು ು is:+acc\n";
    pub(crate) const DIC: &str = "3\nಮರ/Na po:n\nಕಾಡು/Nf po:n\nಮತ್ತು po:x\n";

    #[test]
    fn compiles_and_checks() {
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            None,
            Options::default(),
        )
        .unwrap();
        for w in [
            "ಮರ",
            "ಮರವನ್ನು",
            "ಮರಗಳಲ್ಲಿ",
            "ಕಾಡಿನಲ್ಲಿ",
            "ಕಾಡನ್ನು",
            "ಮತ್ತು",
            "ಮರ\u{200C}ವನ್ನು",
        ] {
            assert!(s.check(w), "{w}");
        }
        for w in ["ಮರಿನಲ್ಲಿ", "ಕಾಡುವನ್ನು", "ಮತ್ತುವನ್ನು", "ವನ್ನು", "ಕಾಡ"]
        {
            assert!(!s.check(w), "{w}");
        }
    }

    #[test]
    fn analyzes_with_lemma_and_tags() {
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            None,
            Options::default(),
        )
        .unwrap();
        let a = s.analyze("ಕಾಡಿನಲ್ಲಿ");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].to_string(), "ಕಾಡು+n+loc");
    }

    #[test]
    fn a_verb_joined_to_to_be_wins_over_a_noun() {
        let aff = "SET UTF-8\nFLAG long\n# Noun(Loan)\nSFX Nl Y 3\n\
            SFX Nl ್ ಿದ್ದಾರೆ ್ is:|ಇರು+v+pres.3p\nSFX Nl ್ ಿದ್ದರು ್ is:|ಇರು+v+past.3p\n\
            SFX Nl ್ ಿದೆ ್ is:|ಇರು+v+pres.3sn\n# VerbParticiple\nSFX Vc Y 3\n\
            SFX Vc ು ಿದ್ದಾರೆ ು is:+cp|ಇರು+v+pres.3p\nSFX Vc ು ಿದ್ದರು ು is:+cp|ಇರು+v+past.3p\n\
            SFX Vc ು ಿದೆ ು is:+cp|ಇರು+v+pres.3sn\n\
            # Verb\nSFX Vb Y 2\nSFX Vb ು ಲಿದ್ದಾರೆ ು is:+inf|ಇರು+v+pres.3p\n\
            SFX Vb ು ದಿದ್ದರು ು is:+neg.cp|ಇರು+v+past.3p\n";
        let source = DicSource {
            name: "test",
            text: "6\nಬಂದ್/Nl po:n\nಡಾಕ್ಟರ್/Nl po:n\nಬಂದು/Vc st:ಬರು po:v\n\
                ಕಾಣು/Vb po:v\nಕಾಣಲ್/Nl po:n\nಕಾಣದ್/Nl po:n\n",
        };
        let s = compile(aff, &[source], None, Options::default()).unwrap();
        let readings = |word: &str| -> Vec<String> {
            s.analyze(word).iter().map(ToString::to_string).collect()
        };
        assert_eq!(readings("ಬಂದಿದ್ದಾರೆ"), ["ಬರು+v+cp|ಇರು+v+pres.3p"]);
        assert_eq!(readings("ಬಂದಿದ್ದರು"), ["ಬರು+v+cp|ಇರು+v+past.3p"]);
        assert_eq!(readings("ಡಾಕ್ಟರಿದ್ದಾರೆ"), ["ಡಾಕ್ಟರ್+n|ಇರು+v+pres.3p"]);
        assert_eq!(readings("ಬಂದಿದೆ").len(), 2);
        assert_eq!(readings("ಕಾಣಲಿದ್ದಾರೆ"), ["ಕಾಣು+v+inf|ಇರು+v+pres.3p"]);
        assert_eq!(readings("ಕಾಣದಿದ್ದರು"), ["ಕಾಣು+v+neg.cp|ಇರು+v+past.3p"]);
    }

    #[test]
    fn addressing_people_is_the_last_reading() {
        let aff = "SET UTF-8\nFLAG long\n# Noun(Boy)\nSFX Nm Y 1\nSFX Nm 0 ರೆ . is:+pl+voc\n";
        let source = DicSource {
            name: "test",
            text: "3\nಸಕ್ಕ/Nm po:n\nಸಕ್ಕರೆ po:n\nಮಾನ್ಯ/Nm po:n\n",
        };
        let s = compile(aff, &[source], None, Options::default()).unwrap();
        let readings = |word: &str| -> Vec<String> {
            s.analyze(word).iter().map(ToString::to_string).collect()
        };
        assert_eq!(readings("ಸಕ್ಕರೆ"), ["ಸಕ್ಕರೆ+n"]);
        assert_eq!(readings("ಮಾನ್ಯರೆ"), ["ಮಾನ್ಯ+n+pl+voc"]);
    }

    #[test]
    fn counts_give_frequencies() {
        let counts = "# test\nಮರವನ್ನು\t10\nಮರ\t5\nಕಾಡನ್ನು\t2\nಗಗಗ\t7\n";
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            Some(counts),
            Options { min_form_count: 3 },
        )
        .unwrap();
        assert_eq!(s.parts().total, 24);
        assert_eq!(s.parts().entries[0].freq, 15);
        // Counts are kept as powers of 1.25: 10 is stored as 1.25^10, about 9.3.
        assert!((s.frequency("ಮರವನ್ನು", None) - 1.25f64.powi(10)).abs() < 1e-9);
        assert_eq!(s.frequency("ಕಾಡನ್ನು", None), 0.0);
    }

    #[test]
    fn survives_a_round_trip_through_bytes() {
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            Some("ಮರವನ್ನು\t10\n"),
            Options::default(),
        )
        .unwrap();
        let t = Speller::from_bytes(&s.to_bytes()).unwrap();
        assert_eq!(t.to_bytes(), s.to_bytes());
        assert!(t.check("ಮರಗಳಲ್ಲಿ"));
    }

    #[test]
    fn rejects_damaged_speller_files() {
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            Some("ಮರವನ್ನು\t10\n"),
            Options::default(),
        )
        .unwrap();
        let bytes = s.to_bytes();
        assert!(Speller::from_bytes(&bytes[..bytes.len() / 2]).is_err());
        assert!(Speller::from_bytes(b"not a speller").is_err());
        let mut other_version = bytes.clone();
        other_version[6] = 1;
        let error = Speller::from_bytes(&other_version)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("format version 1"), "{error}");
        let mut flipped = bytes.clone();
        let at = flipped.len() - 40;
        flipped[at] ^= 0xff;
        assert!(Speller::from_bytes(&flipped).is_err());
    }

    #[test]
    fn rejects_ids_out_of_range() {
        let s = compile(
            AFF,
            &[DicSource {
                name: "test",
                text: DIC,
            }],
            None,
            Options::default(),
        )
        .unwrap();
        let mut bad_source = s.parts().clone();
        bad_source.entries[0].source = 9;
        assert!(Speller::from_parts(bad_source).is_err());
        let mut bad_flag = s.parts().clone();
        bad_flag.flagsets.push(vec![99]);
        assert!(Speller::from_parts(bad_flag).is_err());
        let mut bad_akshara = s.parts().clone();
        bad_akshara.forms = fst::Map::from_iter([(vec![0xff, 0xff], 1u64)])
            .unwrap()
            .into_fst()
            .into_inner();
        assert!(Speller::from_parts(bad_akshara).is_err());
        assert!(Speller::from_parts(s.parts().clone()).is_ok());
    }

    #[test]
    fn rejects_unsupported_affix_files() {
        let dics = [DicSource {
            name: "t",
            text: DIC,
        }];
        assert!(compile("PFX A Y 1\n", &dics, None, Options::default()).is_err());
        assert!(compile("FLAG num\n", &dics, None, Options::default()).is_err());
        assert!(
            compile(
                "FLAG long\nSFX Na Y 1\nSFX Na 0 ಅ/Nb .\n",
                &dics,
                None,
                Options::default()
            )
            .is_err()
        );
        assert!(compile(&format!("{AFF}# end\n"), &dics, None, Options::default()).is_err());
        let twice = [
            DicSource {
                name: "a",
                text: DIC,
            },
            DicSource {
                name: "b",
                text: "1\nಮರ/Na po:n\n",
            },
        ];
        assert!(compile(AFF, &twice, None, Options::default()).is_err());
        let unknown = [DicSource {
            name: "t",
            text: "1\nಮರ/Zz\n",
        }];
        assert!(compile(AFF, &unknown, None, Options::default()).is_err());
    }
}
