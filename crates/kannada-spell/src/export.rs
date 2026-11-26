// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writing a speller back out as a Hunspell affix file and word lists, for LibreOffice,
//! Firefox and anything else that loads Hunspell dictionaries.

use fst::Streamer;

use crate::speller::Speller;

/// A Hunspell dictionary: the affix file, and 1 word list per source (or 1 in all).
pub struct Hunspell {
    pub aff: String,
    /// (source name, `.dic` text).
    pub dics: Vec<(String, String)>,
}

/// Writes the speller's rules and stems. With `merge`, all sources go in 1 word list,
/// as Firefox needs; otherwise each source keeps its own file, and its own license.
pub fn hunspell(speller: &Speller, merge: bool) -> Hunspell {
    let p = speller.parts();
    let mut aff = p.header.clone();
    for (f, info) in p.flags.iter().enumerate() {
        let rules: Vec<_> = p.rules.iter().filter(|r| r.flag as usize == f).collect();
        if !info.comment.is_empty() {
            aff.push_str(&info.comment);
            aff.push('\n');
        }
        let yn = if info.cross { "Y" } else { "N" };
        aff.push_str(&format!("SFX {} {yn} {}\n", info.name, rules.len()));
        for r in rules {
            let zero = |s: &str| {
                if s.is_empty() {
                    "0".to_string()
                } else {
                    s.to_string()
                }
            };
            let morph = &p.morphs[r.morph as usize];
            let mut line = format!(
                "SFX {} {} {} {}",
                info.name,
                zero(&p.strips[r.strip as usize]),
                zero(&p.adds[r.add as usize]),
                p.conds[r.cond as usize]
            );
            if !morph.is_empty() {
                line.push(' ');
                line.push_str(morph);
            }
            aff.push_str(&line);
            aff.push('\n');
        }
    }

    let mut stems: Vec<(u32, String)> = Vec::with_capacity(p.entries.len());
    let mut stream = speller.bases.stream();
    while let Some((k, v)) = stream.next() {
        let v = v as usize;
        for i in p.post_start[v] as usize..p.post_start[v + 1] as usize {
            if p.post_strip[i] == 0 {
                stems.push((p.post_entry[i], speller.alphabet().decode(k)));
            }
        }
    }
    stems.sort_unstable();
    let groups = if merge { 1 } else { p.sources.len().max(1) };
    let mut dics: Vec<(String, Vec<String>)> = (0..groups)
        .map(|g| {
            let name = if merge {
                p.sources.join("+")
            } else {
                p.sources.get(g).cloned().unwrap_or_default()
            };
            (name, Vec::new())
        })
        .collect();
    for (e, stem) in stems {
        let entry = &p.entries[e as usize];
        let flags: String = p.flagsets[entry.flagset as usize]
            .iter()
            .map(|&f| p.flags[f as usize].name.as_str())
            .collect();
        let mut line = stem;
        if !flags.is_empty() {
            line.push('/');
            line.push_str(&flags);
        }
        let morph = &p.morphs[entry.morph as usize];
        if !morph.is_empty() {
            line.push(' ');
            line.push_str(morph);
        }
        let g = if merge { 0 } else { entry.source as usize };
        dics[g].1.push(line);
    }
    Hunspell {
        aff,
        dics: dics
            .into_iter()
            .map(|(name, lines)| (name, format!("{}\n{}\n", lines.len(), lines.join("\n"))))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::{DicSource, Options, compile};

    const AFF: &str = "SET UTF-8\nFLAG long\n\n# Noun(Tree)\nSFX Na Y 2\nSFX Na 0 ವನ್ನು . is:+acc\nSFX Na 0 ದಲ್ಲಿ . is:+loc\n\n# Noun(Forest)\nSFX Nf Y 1\nSFX Nf ು ಿನಲ್ಲಿ ು is:+loc\n";

    #[test]
    fn round_trips_the_affix_file_and_word_lists() {
        let a = DicSource {
            name: "a",
            text: "2\nಮರ/Na po:n\nಕಾಡು/Nf po:n\n",
        };
        let b = DicSource {
            name: "b",
            text: "1\nಮತ್ತು po:x\n",
        };
        let s = compile(AFF, &[a, b], None, Options::default()).unwrap();
        let h = hunspell(&s, false);
        assert_eq!(h.aff, AFF);
        assert_eq!(
            h.dics[0],
            ("a".to_string(), "2\nಮರ/Na po:n\nಕಾಡು/Nf po:n\n".to_string())
        );
        assert_eq!(h.dics[1], ("b".to_string(), "1\nಮತ್ತು po:x\n".to_string()));
        let merged = hunspell(&s, true);
        assert_eq!(merged.dics.len(), 1);
        assert!(merged.dics[0].1.starts_with("3\n"));
    }
}
