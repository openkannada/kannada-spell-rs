// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Measures: coverage of held-out text, acceptance of misspellings, suggestion accuracy and
//! speed, for this speller and for Hunspell dictionaries run through the `hunspell` command.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use kannada_spell::{Speller, Tuning};

/// Word counts, most frequent first.
pub struct Counts(pub Vec<(String, u64)>);

impl Counts {
    pub fn read(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut list: Vec<(String, u64)> = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (w, n) = l.split_once('\t')?;
                Some((w.to_string(), n.trim().parse().ok()?))
            })
            .collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(Self(list))
    }

    pub fn words(&self) -> HashSet<&str> {
        self.0.iter().map(|(w, _)| w.as_str()).collect()
    }
}

/// A correct word, a misspelling of it, and the kind of error.
pub struct Pair {
    pub good: String,
    pub bad: String,
    pub kind: String,
}

pub fn read_pairs(path: &Path) -> Result<Vec<Pair>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            let good = f.next()?.to_string();
            let bad = f.next()?.to_string();
            let kind = f.next().unwrap_or("").to_string();
            Some(Pair { good, bad, kind })
        })
        .collect())
}

/// Something that checks and suggests: this speller, or a Hunspell dictionary.
pub trait Checker {
    fn name(&self) -> String;
    /// Which of the words are accepted.
    fn accepts(&self, words: &[&str]) -> Result<Vec<bool>>;
    /// Suggestions for each word, and the time per word.
    fn suggestions(&self, words: &[&str]) -> Result<(Vec<Vec<String>>, Duration)>;
}

pub struct Engine<'a> {
    pub speller: &'a Speller,
    pub tuning: Tuning,
    pub label: String,
}

impl Checker for Engine<'_> {
    fn name(&self) -> String {
        self.label.clone()
    }

    fn accepts(&self, words: &[&str]) -> Result<Vec<bool>> {
        Ok(words.iter().map(|w| self.speller.check(w)).collect())
    }

    fn suggestions(&self, words: &[&str]) -> Result<(Vec<Vec<String>>, Duration)> {
        let start = Instant::now();
        let out: Vec<Vec<String>> = words
            .iter()
            .map(|w| {
                self.speller
                    .suggest_with(w, &self.tuning)
                    .into_iter()
                    .take(10)
                    .map(|s| s.word)
                    .collect()
            })
            .collect();
        Ok((out, start.elapsed() / words.len().max(1) as u32))
    }
}

pub struct Hunspell {
    pub dictionary: String,
    pub label: String,
}

impl Hunspell {
    fn run(&self, args: &[&str], input: String) -> Result<(String, Duration)> {
        let start = Instant::now();
        let mut child = Command::new("hunspell")
            .args(args)
            .arg("-d")
            .arg(&self.dictionary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("running hunspell; is it installed?")?;
        let mut stdin = child.stdin.take().context("hunspell stdin")?;
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let output = child.wait_with_output()?;
        writer
            .join()
            .map_err(|_| anyhow::anyhow!("writer thread"))??;
        if !output.status.success() {
            bail!("hunspell failed on {}", self.dictionary);
        }
        Ok((String::from_utf8(output.stdout)?, start.elapsed()))
    }
}

impl Checker for Hunspell {
    fn name(&self) -> String {
        self.label.clone()
    }

    fn accepts(&self, words: &[&str]) -> Result<Vec<bool>> {
        let input: String = words.iter().map(|w| format!("{w}\n")).collect();
        let (out, _) = self.run(&["-l"], input)?;
        let wrong: HashSet<&str> = out.lines().collect();
        Ok(words.iter().map(|w| !wrong.contains(w)).collect())
    }

    fn suggestions(&self, words: &[&str]) -> Result<(Vec<Vec<String>>, Duration)> {
        let (_, startup) = self.run(&["-a"], String::new())?;
        let input: String = words.iter().map(|w| format!("^{w}\n")).collect();
        let (text, elapsed) = self.run(&["-a"], input)?;
        let mut results = Vec::new();
        for line in text.lines().skip(1) {
            if line.is_empty() {
                continue;
            }
            results.push(match line.split_once(": ") {
                Some((_, list)) if line.starts_with('&') => {
                    list.split(", ").map(str::to_string).collect()
                }
                _ => Vec::new(),
            });
        }
        if results.len() != words.len() {
            bail!(
                "hunspell answered {} of {} words",
                results.len(),
                words.len()
            );
        }
        Ok((
            results,
            elapsed.saturating_sub(startup) / words.len().max(1) as u32,
        ))
    }
}

pub struct Coverage {
    pub tokens: u64,
    pub accepted_tokens: u64,
    pub types: usize,
    pub accepted_types: usize,
    pub frequent: usize,
    pub accepted_frequent: usize,
    pub top_rejected: Vec<(String, u64)>,
}

pub fn coverage(checker: &dyn Checker, counts: &Counts, show: usize) -> Result<Coverage> {
    let words: Vec<&str> = counts.0.iter().map(|(w, _)| w.as_str()).collect();
    let ok = checker.accepts(&words)?;
    let mut c = Coverage {
        tokens: 0,
        accepted_tokens: 0,
        types: 0,
        accepted_types: 0,
        frequent: 0,
        accepted_frequent: 0,
        top_rejected: Vec::new(),
    };
    for ((w, n), ok) in counts.0.iter().zip(ok) {
        c.tokens += n;
        c.types += 1;
        if *n >= 5 {
            c.frequent += 1;
            c.accepted_frequent += usize::from(ok);
        }
        if ok {
            c.accepted_tokens += n;
            c.accepted_types += 1;
        } else if c.top_rejected.len() < show {
            c.top_rejected.push((w.clone(), *n));
        }
    }
    Ok(c)
}

#[derive(Default, Clone)]
pub struct Score {
    pub tried: usize,
    pub accepted: usize,
    pub scored: usize,
    pub first: usize,
    pub top5: usize,
}

impl Score {
    pub fn pct(n: usize, d: usize) -> String {
        if d == 0 {
            "n/a".into()
        } else {
            format!("{:.1}%", 100.0 * n as f64 / d as f64)
        }
    }
}

pub struct SuggestReport {
    /// Misspellings whose intended word was not in the top 5: (intended, misspelled, kind, offered).
    pub misses: Vec<(String, String, String, Vec<String>)>,
    pub all: Score,
    pub by_kind: BTreeMap<String, Score>,
    pub per_word: Duration,
}

/// Scores suggestions on the first `limit` pairs whose misspelling the checker rejects,
/// after counting how many misspellings it accepts.
pub fn suggestions(checker: &dyn Checker, pairs: &[Pair], limit: usize) -> Result<SuggestReport> {
    let bad: Vec<&str> = pairs.iter().map(|p| p.bad.as_str()).collect();
    let ok = checker.accepts(&bad)?;
    let mut all = Score::default();
    let mut by_kind: BTreeMap<String, Score> = BTreeMap::new();
    let mut rejected = Vec::new();
    for (p, ok) in pairs.iter().zip(ok) {
        all.tried += 1;
        let k = by_kind.entry(p.kind.clone()).or_default();
        k.tried += 1;
        if ok {
            all.accepted += 1;
            k.accepted += 1;
        } else if rejected.len() < limit {
            rejected.push(p);
        }
    }
    let words: Vec<&str> = rejected.iter().map(|p| p.bad.as_str()).collect();
    let (offered, per_word) = checker.suggestions(&words)?;
    let mut misses = Vec::new();
    for (p, offered) in rejected.iter().zip(&offered) {
        let first = offered.first() == Some(&p.good);
        let top5 = offered.iter().take(5).any(|o| *o == p.good);
        if !first {
            misses.push((
                p.good.clone(),
                p.bad.clone(),
                p.kind.clone(),
                offered.iter().take(5).cloned().collect(),
            ));
        }
        for s in [&mut all, by_kind.get_mut(&p.kind).expect("kind seen")] {
            s.scored += 1;
            s.first += usize::from(first);
            s.top5 += usize::from(top5);
        }
    }
    Ok(SuggestReport {
        misses,
        all,
        by_kind,
        per_word,
    })
}

/// Percentiles of a list of durations, in microseconds: mean, p50, p95, p99, max.
pub fn percentiles(mut times: Vec<Duration>) -> [f64; 5] {
    if times.is_empty() {
        return [0.0; 5];
    }
    times.sort();
    let us = |d: Duration| d.as_secs_f64() * 1e6;
    let at = |q: f64| us(times[((times.len() - 1) as f64 * q).round() as usize]);
    let mean = times.iter().map(|&d| us(d)).sum::<f64>() / times.len() as f64;
    [
        mean,
        at(0.5),
        at(0.95),
        at(0.99),
        us(*times.last().expect("not empty")),
    ]
}
