// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The kannada-spell command.

mod eval;
mod typos;

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use kannada_spell::compile::{DicSource, Options, compile};
use kannada_spell::{Speller, Tuning};

use crate::eval::{Checker, Counts, Engine, Hunspell, Score};

#[derive(Parser)]
#[command(
    name = "kannada-spell",
    version,
    about = "A fast, morphology-aware Kannada spell checker"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Args, Clone)]
struct Data {
    /// The compiled speller, made by `kannada-spell build`.
    #[arg(long, env = "KANNADA_SPELL_DATA", default_value = "dist/kn_IN.kspell")]
    data: PathBuf,
}

impl Data {
    fn load(&self) -> Result<Speller> {
        let bytes = std::fs::read(&self.data).with_context(|| {
            format!(
                "reading {}; build it with `kannada-spell build`",
                self.data.display()
            )
        })?;
        Ok(Speller::from_bytes(&bytes)?)
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Compiles a Hunspell affix file, word lists and corpus counts into a speller file.
    Build {
        #[arg(long)]
        aff: PathBuf,
        /// A word list, as NAME=PATH; repeat for more.
        #[arg(long = "dic", required = true)]
        dics: Vec<String>,
        /// Corpus word counts, `word<TAB>count`, for ranking suggestions.
        #[arg(long)]
        counts: Option<PathBuf>,
        /// Store correct words seen at least this often, with their counts.
        #[arg(long, default_value_t = 3)]
        min_count: u64,
        #[arg(long, default_value = "dist/kn_IN.kspell")]
        out: PathBuf,
    },
    /// Checks words, or with no words, the text on standard input.
    Check {
        #[command(flatten)]
        data: Data,
        words: Vec<String>,
    },
    /// Suggests corrections for misspelled words.
    Suggest {
        #[command(flatten)]
        data: Data,
        #[arg(long, default_value_t = 5)]
        limit: usize,
        words: Vec<String>,
    },
    /// Shows every reading of each word.
    Analyze {
        #[command(flatten)]
        data: Data,
        words: Vec<String>,
    },
    /// Writes the speller as a Hunspell dictionary: PREFIX.aff and 1 .dic per source.
    Export {
        #[command(flatten)]
        data: Data,
        /// Path prefix, such as dist/kn_IN.
        #[arg(long)]
        out: PathBuf,
        /// Put every source in 1 word list, as Firefox needs.
        #[arg(long)]
        merge: bool,
    },
    /// Counts the Kannada words of the text on standard input.
    Counts,
    /// Writes each line of standard input in the form words are looked up in.
    Normalize,
    /// Makes realistic misspellings of correct words, labeled by kind.
    Typos {
        #[command(flatten)]
        data: Data,
        /// Counts to draw words from, in proportion to their frequency.
        #[arg(long)]
        from: PathBuf,
        /// Counts of every corpus word: a misspelling that occurs in them is a real word, and is skipped.
        #[arg(long)]
        exclude: Vec<PathBuf>,
        #[arg(long, default_value_t = 3000)]
        n: usize,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    /// Coverage of a text's words, for this speller and Hunspell dictionaries.
    Coverage {
        #[command(flatten)]
        data: Data,
        #[arg(long)]
        counts: PathBuf,
        /// A Hunspell dictionary to compare, as LABEL=PATH (without .aff); repeat for more.
        #[arg(long)]
        hunspell: Vec<String>,
        #[arg(long, default_value_t = 0)]
        show: usize,
    },
    /// Acceptance of misspellings, and suggestion accuracy on those rejected.
    Accuracy {
        #[command(flatten)]
        data: Data,
        #[arg(long)]
        pairs: PathBuf,
        #[arg(long)]
        hunspell: Vec<String>,
        /// Score suggestions on at most this many rejected misspellings.
        #[arg(long, default_value_t = 2000)]
        limit: usize,
        /// Also show each kind of error.
        #[arg(long)]
        by_kind: bool,
        /// Turn off a source of candidates or the frequency ranking, to measure its part.
        #[arg(long, value_delimiter = ',')]
        without: Vec<String>,
        /// Show this many misspellings whose intended word was not suggested first.
        #[arg(long, default_value_t = 0)]
        misses: usize,
    },
    /// Time per word for checking and suggesting.
    Speed {
        #[command(flatten)]
        data: Data,
        #[arg(long)]
        counts: PathBuf,
        #[arg(long)]
        pairs: PathBuf,
        #[arg(long, default_value_t = 2000)]
        limit: usize,
    },
    /// Tries ranking settings on a development set of misspellings.
    Tune {
        #[command(flatten)]
        data: Data,
        #[arg(long)]
        pairs: PathBuf,
        #[arg(long, default_value_t = 1000)]
        limit: usize,
    },
}

fn hunspells(list: &[String]) -> Result<Vec<Hunspell>> {
    list.iter()
        .map(|s| {
            let (label, path) = s.split_once('=').context("--hunspell takes LABEL=PATH")?;
            Ok(Hunspell {
                label: label.into(),
                dictionary: path.into(),
            })
        })
        .collect()
}

fn tuning_without(without: &[String]) -> Result<Tuning> {
    let mut t = Tuning::default();
    for w in without {
        match w.as_str() {
            "stems" => t.stems = false,
            "suffixes" => t.suffixes = false,
            "forms" => t.forms = false,
            "frequency" => t.frequency_weight = 0.0,
            "confusion" => bail!(
                "the confusion model is part of the distance; compare against a build without it"
            ),
            other => bail!("unknown part {other}; use stems, suffixes, forms or frequency"),
        }
    }
    Ok(t)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    match cli.command {
        Cmd::Build {
            aff,
            dics,
            counts,
            min_count,
            out: path,
        } => {
            let aff_text = std::fs::read_to_string(&aff)
                .with_context(|| format!("reading {}", aff.display()))?;
            let mut texts = Vec::new();
            for d in &dics {
                let (name, p) = d.split_once('=').context("--dic takes NAME=PATH")?;
                texts.push((
                    name.to_string(),
                    std::fs::read_to_string(p).with_context(|| format!("reading {p}"))?,
                ));
            }
            let sources: Vec<DicSource> = texts
                .iter()
                .map(|(n, t)| DicSource { name: n, text: t })
                .collect();
            let counts_text = counts.as_ref().map(std::fs::read_to_string).transpose()?;
            let start = Instant::now();
            let speller = compile(
                &aff_text,
                &sources,
                counts_text.as_deref(),
                Options {
                    min_form_count: min_count,
                },
            )?;
            let bytes = speller.to_bytes();
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, &bytes)?;
            let p = speller.parts();
            writeln!(
                out,
                "{}: {} bytes, {} entries, {} rules, {} bases, {} aksharas, {} counted words ({} bytes), in {:.1} s",
                path.display(),
                bytes.len(),
                p.entries.len(),
                p.rules.len(),
                p.post_start.len() - 1,
                p.alphabet.len(),
                fst::Map::new(p.forms.clone())?.len(),
                p.forms.len(),
                start.elapsed().as_secs_f64()
            )?;
        }
        Cmd::Check { data, words } => {
            let speller = data.load()?;
            if words.is_empty() {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                for m in speller.check_text(&text) {
                    writeln!(out, "{}\t{}\t{}", m.start, m.end, m.word)?;
                }
            } else {
                for w in words {
                    writeln!(
                        out,
                        "{w}\t{}",
                        if speller.check(&w) { "ok" } else { "wrong" }
                    )?;
                }
            }
        }
        Cmd::Suggest { data, limit, words } => {
            let speller = data.load()?;
            for w in words {
                if speller.check(&w) {
                    writeln!(out, "{w}\tok")?;
                } else {
                    writeln!(out, "{w}\t{}", speller.suggest(&w, limit).join(", "))?;
                }
            }
        }
        Cmd::Analyze { data, words } => {
            let speller = data.load()?;
            for w in words {
                let readings: Vec<String> = speller
                    .analyze(&w)
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                writeln!(
                    out,
                    "{w}\t{}",
                    if readings.is_empty() {
                        "?".into()
                    } else {
                        readings.join("|")
                    }
                )?;
            }
        }
        Cmd::Export {
            data,
            out: prefix,
            merge,
        } => {
            let speller = data.load()?;
            let h = kannada_spell::export::hunspell(&speller, merge);
            if let Some(dir) = prefix.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let base = prefix.to_string_lossy().to_string();
            std::fs::write(format!("{base}.aff"), &h.aff)?;
            for (i, (name, dic)) in h.dics.iter().enumerate() {
                let path = if i == 0 {
                    format!("{base}.dic")
                } else {
                    format!("{base}-{name}.dic")
                };
                std::fs::write(&path, dic)?;
                writeln!(
                    out,
                    "{path}: {} entries from {name}",
                    dic.lines().count() - 1
                )?;
            }
        }
        Cmd::Counts => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            let mut counts: BTreeMap<String, u64> = BTreeMap::new();
            for t in kannada_spell::text::tokens(&text) {
                *counts.entry(kannada_spell::text::key(t.text)).or_default() += 1;
            }
            let mut list: Vec<_> = counts.into_iter().filter(|(w, _)| !w.is_empty()).collect();
            list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            for (w, n) in list {
                writeln!(out, "{w}\t{n}")?;
            }
        }
        Cmd::Normalize => {
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            for line in text.lines() {
                writeln!(out, "{}", kannada_spell::text::key(line))?;
            }
        }
        Cmd::Typos {
            data,
            from,
            exclude,
            n,
            seed,
        } => {
            let speller = data.load()?;
            let source = Counts::read(&from)?;
            let mut known: HashSet<String> =
                source.words().into_iter().map(str::to_string).collect();
            for p in &exclude {
                known.extend(Counts::read(p)?.0.into_iter().map(|(w, _)| w));
            }
            let pool: Vec<&(String, u64)> = source
                .0
                .iter()
                .filter(|(w, c)| *c >= 2 && speller.check(w))
                .collect();
            let cumulative: Vec<u64> = pool
                .iter()
                .scan(0, |s, (_, c)| {
                    *s += c;
                    Some(*s)
                })
                .collect();
            let total = *cumulative.last().context("no correct words to misspell")?;
            let mut rng = typos::Rng::new(seed);
            let mut seen = HashSet::new();
            let mut made = 0;
            writeln!(out, "# correct\tmisspelled\tkind")?;
            let mut attempts = 0;
            while made < n && attempts < n * 200 {
                attempts += 1;
                let kind = typos::KINDS[made % typos::KINDS.len()];
                let r = (rng.below(usize::MAX) as u64) % total;
                let i = cumulative.partition_point(|&c| c <= r);
                let word = &pool[i].0;
                let Some(bad) = typos::misspell(word, kind, &mut rng) else {
                    continue;
                };
                if known.contains(&bad)
                    || kannada_spell::text::key(&bad) == *word
                    || !seen.insert(bad.clone())
                {
                    continue;
                }
                writeln!(out, "{word}\t{bad}\t{kind}")?;
                made += 1;
            }
        }
        Cmd::Coverage {
            data,
            counts,
            hunspell,
            show,
        } => {
            let speller = data.load()?;
            let counts = Counts::read(&counts)?;
            let engine = Engine {
                speller: &speller,
                tuning: Tuning::default(),
                label: "kannada-spell-rs".into(),
            };
            let hs = hunspells(&hunspell)?;
            let mut checkers: Vec<&dyn Checker> = vec![&engine];
            checkers.extend(hs.iter().map(|h| h as &dyn Checker));
            writeln!(
                out,
                "| Checker | Tokens accepted | Types accepted | Types seen 5+ times accepted |"
            )?;
            writeln!(out, "| --- | --- | --- | --- |")?;
            for c in checkers {
                let r = eval::coverage(c, &counts, show)?;
                writeln!(
                    out,
                    "| {} | {:.1}% | {:.1}% | {:.1}% |",
                    c.name(),
                    100.0 * r.accepted_tokens as f64 / r.tokens.max(1) as f64,
                    100.0 * r.accepted_types as f64 / r.types.max(1) as f64,
                    100.0 * r.accepted_frequent as f64 / r.frequent.max(1) as f64
                )?;
                for (w, n) in r.top_rejected {
                    writeln!(out, "  {w}\t{n}")?;
                }
            }
            writeln!(
                out,
                "\n{} tokens, {} types",
                counts.0.iter().map(|(_, n)| n).sum::<u64>(),
                counts.0.len()
            )?;
        }
        Cmd::Accuracy {
            data,
            pairs,
            hunspell,
            limit,
            by_kind,
            without,
            misses,
        } => {
            let speller = data.load()?;
            let pairs = eval::read_pairs(&pairs)?;
            let engine = Engine {
                speller: &speller,
                tuning: tuning_without(&without)?,
                label: "kannada-spell-rs".into(),
            };
            let hs = hunspells(&hunspell)?;
            let mut checkers: Vec<&dyn Checker> = vec![&engine];
            checkers.extend(hs.iter().map(|h| h as &dyn Checker));
            writeln!(
                out,
                "| Checker | Misspellings accepted | Scored | First | Top 5 | Time per suggestion |"
            )?;
            writeln!(out, "| --- | --- | --- | --- | --- | --- |")?;
            let mut kinds = Vec::new();
            for c in checkers {
                let r = eval::suggestions(c, &pairs, limit)?;
                let a = &r.all;
                writeln!(
                    out,
                    "| {} | {} of {} ({}) | {} | {} | {} | {:.2} ms |",
                    c.name(),
                    a.accepted,
                    a.tried,
                    Score::pct(a.accepted, a.tried),
                    a.scored,
                    Score::pct(a.first, a.scored),
                    Score::pct(a.top5, a.scored),
                    r.per_word.as_secs_f64() * 1e3
                )?;
                for (good, bad, kind, offered) in r.misses.iter().take(misses) {
                    writeln!(out, "  {kind}\t{bad}\t{good}\t{}", offered.join(", "))?;
                }
                kinds.push((c.name(), r.by_kind));
            }
            if by_kind {
                writeln!(
                    out,
                    "\n| Kind | Checker | Accepted | Scored | First | Top 5 |\n| --- | --- | --- | --- | --- | --- |"
                )?;
                let names: Vec<String> = kinds[0].1.keys().cloned().collect();
                for k in names {
                    for (name, map) in &kinds {
                        let s = map.get(&k).cloned().unwrap_or_default();
                        writeln!(
                            out,
                            "| {k} | {name} | {} | {} | {} | {} |",
                            Score::pct(s.accepted, s.tried),
                            s.scored,
                            Score::pct(s.first, s.scored),
                            Score::pct(s.top5, s.scored)
                        )?;
                    }
                }
            }
        }
        Cmd::Speed {
            data,
            counts,
            pairs,
            limit,
        } => {
            let start = Instant::now();
            let speller = data.load()?;
            let load = start.elapsed();
            let counts = Counts::read(&counts)?;
            let mut times = Vec::with_capacity(counts.0.len());
            for (w, _) in &counts.0 {
                let t = Instant::now();
                std::hint::black_box(speller.check(w));
                times.push(t.elapsed());
            }
            let check = eval::percentiles(times);
            let pairs = eval::read_pairs(&pairs)?;
            let mut times = Vec::new();
            for p in pairs.iter().filter(|p| !speller.check(&p.bad)).take(limit) {
                let t = Instant::now();
                std::hint::black_box(speller.suggest(&p.bad, 5));
                times.push(t.elapsed());
            }
            let n_suggest = times.len();
            let suggest = eval::percentiles(times);
            writeln!(out, "Load: {:.1} ms", load.as_secs_f64() * 1e3)?;
            writeln!(
                out,
                "| Operation | Words | Mean | p50 | p95 | p99 | Max |\n| --- | --- | --- | --- | --- | --- | --- |"
            )?;
            for (name, n, p) in [
                ("check", counts.0.len(), check),
                ("suggest", n_suggest, suggest),
            ] {
                writeln!(
                    out,
                    "| {name} | {n} | {:.1} µs | {:.1} µs | {:.1} µs | {:.1} µs | {:.1} µs |",
                    p[0], p[1], p[2], p[3], p[4]
                )?;
            }
        }
        Cmd::Tune { data, pairs, limit } => {
            let speller = data.load()?;
            let pairs = eval::read_pairs(&pairs)?;
            writeln!(
                out,
                "| Budget | Short budget | Frequency weight | First | Top 5 | ms per word |\n| --- | --- | --- | --- | --- | --- |"
            )?;
            for budget in [1.5f32, 2.0] {
                for short in [1.0f32] {
                    for weight in [0.0f32, 0.02, 0.04, 0.06, 0.08, 0.1, 0.15, 0.2] {
                        let tuning = Tuning {
                            budget,
                            short_budget: short,
                            frequency_weight: weight,
                            ..Tuning::default()
                        };
                        let engine = Engine {
                            speller: &speller,
                            tuning,
                            label: String::new(),
                        };
                        let r = eval::suggestions(&engine, &pairs, limit)?;
                        writeln!(
                            out,
                            "| {budget} | {short} | {weight} | {} | {} | {:.2} |",
                            Score::pct(r.all.first, r.all.scored),
                            Score::pct(r.all.top5, r.all.scored),
                            r.per_word.as_secs_f64() * 1e3
                        )?;
                    }
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
