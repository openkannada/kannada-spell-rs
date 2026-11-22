// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! WebAssembly bindings: a `Speller` class for the browser.
//!
//! ```js
//! import init, { Speller } from "./kannada_spell_wasm.js";
//! await init();
//! const data = new Uint8Array(await (await fetch("kn_IN.kspell")).arrayBuffer());
//! const speller = Speller.load(data);
//! speller.check("ಮರಗಳಲ್ಲಿ");          // true
//! speller.suggest("ಮರಗಳಲ್ಲೀ", 5);      // ["ಮರಗಳಲ್ಲಿ", ...]
//! speller.checkText("ಇದು ತಪ್ಪಾದ ಪದಾ");  // [{ start, end, word }], offsets in UTF-16 units
//! ```
//!
//! The module touches no DOM, so it runs in a module Web Worker as it does on a page.

use js_sys::{Array, Object, Reflect};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Speller {
    inner: kannada_spell::Speller,
}

fn set(obj: &Object, key: &str, value: JsValue) {
    // Reflect::set fails only on frozen objects, and these are fresh.
    let _ = Reflect::set(obj, &JsValue::from_str(key), &value);
}

#[wasm_bindgen]
impl Speller {
    /// Loads a speller file made by `kannada-spell build`.
    pub fn load(data: &[u8]) -> Result<Speller, JsError> {
        Ok(Speller {
            inner: kannada_spell::Speller::from_bytes(data)?,
        })
    }

    /// True when the word is spelled correctly.
    pub fn check(&self, word: &str) -> bool {
        self.inner.check(word)
    }

    /// Up to `limit` corrections, best first; an empty list for a correct word.
    pub fn suggest(&self, word: &str, limit: Option<usize>) -> Vec<String> {
        self.inner.suggest(word, limit.unwrap_or(5))
    }

    /// Every reading of the word, as `{ lemma, pos, tags }` objects.
    pub fn analyze(&self, word: &str) -> Array {
        self.inner
            .analyze(word)
            .into_iter()
            .map(|a| {
                let o = Object::new();
                set(&o, "lemma", a.lemma.into());
                set(&o, "pos", a.pos.into());
                set(&o, "tags", a.tags.into());
                JsValue::from(o)
            })
            .collect()
    }

    /// The misspelled words of `text`, as `{ start, end, word }` with offsets in UTF-16
    /// code units, ready for `String.prototype.slice`.
    #[wasm_bindgen(js_name = checkText)]
    pub fn check_text(&self, text: &str) -> Array {
        self.inner
            .check_text(text)
            .into_iter()
            .map(|m| {
                let o = Object::new();
                set(&o, "start", (m.start16 as u32).into());
                set(&o, "end", (m.end16 as u32).into());
                set(&o, "word", m.word.into());
                JsValue::from(o)
            })
            .collect()
    }

    /// Accepts each word from now on, for a user's saved list.
    #[wasm_bindgen(js_name = addWords)]
    pub fn add_words(&mut self, words: Vec<String>) {
        self.inner.add_words(words.iter().map(String::as_str));
    }

    /// The speller file format this build reads. Name or check data files by it, so a
    /// page never pairs this module with a file of another version.
    #[wasm_bindgen(js_name = formatVersion)]
    pub fn format_version() -> u8 {
        kannada_spell::FORMAT_VERSION
    }

    /// Accepts the word from now on, until the speller is dropped.
    #[wasm_bindgen(js_name = addWord)]
    pub fn add_word(&mut self, word: &str) {
        self.inner.add_word(word);
    }
}
