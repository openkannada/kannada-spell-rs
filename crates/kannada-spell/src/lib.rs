// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A fast, morphology-aware Kannada spell checker and suggestion engine.
//!
//! A word is correct when it analyzes as a known stem plus a suffix its inflection class
//! allows. Suggestions are found by an akshara-level fuzzy search of finite-state maps,
//! keep the writer's suffix where they can, and are ranked by a confusion model of common
//! Kannada typing errors and by corpus frequency.
//!
//! ```
//! # #[cfg(feature = "build")] {
//! use kannada_spell::compile::{compile, DicSource, Options};
//!
//! let aff = "SET UTF-8\nFLAG long\nSFX Na Y 1\nSFX Na 0 ದಲ್ಲಿ . is:+loc\n";
//! let dic = "1\nಮರ/Na po:n\n";
//! let speller = compile(aff, &[DicSource { name: "test", text: dic }], None, Options::default()).unwrap();
//! assert!(speller.check("ಮರದಲ್ಲಿ"));
//! assert_eq!(speller.suggest("ಮರಧಲ್ಲಿ", 1), ["ಮರದಲ್ಲಿ"]);
//! # }
//! ```

pub mod alphabet;
#[cfg(feature = "build")]
pub mod compile;
pub mod cost;
pub mod distance;
#[cfg(feature = "build")]
pub mod export;
pub mod format;
pub mod speller;
pub mod suggest;
pub mod text;

pub use speller::{Analysis, Speller};
pub use suggest::{Suggestion, Tuning};

/// A misspelled word in a text, with its place in bytes and in UTF-16 code units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misspelling {
    pub word: String,
    pub start: usize,
    pub end: usize,
    pub start16: usize,
    pub end16: usize,
}

impl Speller {
    /// The misspelled Kannada words of `text`.
    pub fn check_text(&self, text: &str) -> Vec<Misspelling> {
        text::tokens(text)
            .into_iter()
            .filter(|t| !self.check(t.text))
            .map(|t| Misspelling {
                word: t.text.to_string(),
                start: t.start,
                end: t.end,
                start16: t.start16,
                end16: t.end16,
            })
            .collect()
    }
}
