// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check and suggest times on the full Kannada speller. Needs `dist/kn_IN.kspell`
//! (`kannada-spell build`, see the README), or KANNADA_SPELL_DATA pointing at one.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use kannada_spell::Speller;

fn load() -> Option<Speller> {
    let path = std::env::var("KANNADA_SPELL_DATA").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/kn_IN.kspell").to_string()
    });
    match std::fs::read(&path) {
        Ok(bytes) => Some(Speller::from_bytes(&bytes).expect("a valid speller file")),
        Err(_) => {
            eprintln!("skipping: no speller at {path}");
            None
        }
    }
}

const CORRECT: &[&str] = &["ಮತ್ತು", "ಮರಗಳಲ್ಲಿ", "ಬಂದಿದ್ದಾರೆ", "ಮಾಡಲಾಗಿದೆ", "ವಿಶ್ವವಿದ್ಯಾಲಯದಲ್ಲಿ"];
const WRONG: &[&str] = &["ಮರಗಳಲ್ಲೀ", "ಸಂಭಂದ", "ವಿರುದ್ದ", "ಪ್ರಾರಂಬಿಸಿದರು", "ವಿಶ್ವವಿದ್ಯಾಲಯಧಲ್ಲಿ"];

fn bench(c: &mut Criterion) {
    let Some(speller) = load() else { return };
    c.bench_function("check correct words", |b| {
        b.iter(|| CORRECT.iter().all(|w| speller.check(black_box(w))))
    });
    c.bench_function("check misspelled words", |b| {
        b.iter(|| WRONG.iter().any(|w| speller.check(black_box(w))))
    });
    for w in WRONG {
        c.bench_function(&format!("suggest {w}"), |b| {
            b.iter(|| speller.suggest(black_box(w), 5))
        });
    }
    let bytes = std::fs::read(std::env::var("KANNADA_SPELL_DATA").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/kn_IN.kspell").into()
    }))
    .expect("read above");
    c.bench_function("load", |b| {
        b.iter(|| Speller::from_bytes(black_box(&bytes)).is_ok())
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(20);
    targets = bench
}
criterion_main!(benches);
