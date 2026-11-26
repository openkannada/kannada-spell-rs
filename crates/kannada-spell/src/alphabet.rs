// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Aksharas as numbers. Every akshara in the lexicon gets a 16-bit id, and a word is
//! stored in the finite-state maps as its ids, 2 bytes each, so that a search steps
//! through whole aksharas rather than code points.

use std::collections::HashMap;

/// The aksharas (written syllables) of `word`, as kannadi segments them: ಕ, ನ್ನ, ಡ.
pub fn aksharas(word: &str) -> Vec<&str> {
    kannadi::akshara::split(word)
}

#[derive(Clone, Debug, Default)]
pub struct Alphabet {
    texts: Vec<String>,
    ids: HashMap<String, u16>,
    /// When the texts are sorted: for each first character, the ids that start with it.
    by_first: HashMap<char, (u16, u16)>,
}

impl Alphabet {
    pub fn from_texts(texts: Vec<String>) -> Self {
        let ids = texts
            .iter()
            .enumerate()
            .map(|(i, t)| (t.clone(), i as u16))
            .collect();
        let mut by_first: HashMap<char, (u16, u16)> = HashMap::new();
        if texts.windows(2).all(|w| w[0] < w[1]) {
            for (i, t) in texts.iter().enumerate() {
                if let Some(c) = t.chars().next() {
                    let r = by_first.entry(c).or_insert((i as u16, i as u16));
                    r.1 = i as u16;
                }
            }
        }
        Self {
            texts,
            ids,
            by_first,
        }
    }

    /// Adds every akshara of `word`. Fails when the alphabet is full.
    pub fn add_word(&mut self, word: &str) -> Result<(), String> {
        for a in aksharas(word) {
            if !self.ids.contains_key(a) {
                let id = u16::try_from(self.texts.len())
                    .map_err(|_| "more than 65,536 distinct aksharas".to_string())?;
                self.ids.insert(a.to_string(), id);
                self.texts.push(a.to_string());
                self.by_first.clear();
            }
        }
        Ok(())
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    pub fn len(&self) -> usize {
        self.texts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }

    pub fn id(&self, akshara: &str) -> Option<u16> {
        self.ids.get(akshara).copied()
    }

    /// The first and last id of the aksharas that start with `c`, when the alphabet is
    /// sorted and has one; `None` means "unknown", not "none".
    pub fn first_range(&self, c: char) -> Option<(u16, u16)> {
        self.by_first.get(&c).copied()
    }

    /// True when [`Alphabet::first_range`] answers for every character.
    pub fn is_sorted(&self) -> bool {
        !self.by_first.is_empty() || self.texts.is_empty()
    }

    pub fn text(&self, id: u16) -> &str {
        &self.texts[id as usize]
    }

    /// The key of `word` in a map, or `None` when it has an akshara no word in the map has.
    pub fn encode(&self, word: &str) -> Option<Vec<u8>> {
        let mut key = Vec::with_capacity(word.len());
        for a in aksharas(word) {
            key.extend_from_slice(&self.id(a)?.to_be_bytes());
        }
        Some(key)
    }

    pub fn decode(&self, key: &[u8]) -> String {
        key.as_chunks::<2>()
            .0
            .iter()
            .map(|&p| self.text(u16::from_be_bytes(p)))
            .collect()
    }

    pub fn decode_ids(&self, ids: &[u16]) -> String {
        ids.iter().map(|&i| self.text(i)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorted_alphabets_know_the_ids_for_a_first_letter() {
        let a = Alphabet::from_texts(["ಕ", "ಕಾ", "ಕ್ಷ", "ನ", "ನ್ನ"].map(String::from).to_vec());
        assert!(a.is_sorted());
        assert_eq!(a.first_range('ಕ'), Some((0, 2)));
        assert_eq!(a.first_range('ನ'), Some((3, 4)));
        assert_eq!(a.first_range('ಮ'), None);
        let b = Alphabet::from_texts(["ನ", "ಕ"].map(String::from).to_vec());
        assert!(!b.is_sorted());
    }

    #[test]
    fn round_trips_words() {
        let mut a = Alphabet::default();
        a.add_word("ಕನ್ನಡ").unwrap();
        a.add_word("ಸ್ತ್ರೀ").unwrap();
        assert_eq!(a.len(), 4);
        let key = a.encode("ಕನ್ನಡ").unwrap();
        assert_eq!(key.len(), 6);
        assert_eq!(a.decode(&key), "ಕನ್ನಡ");
        assert_eq!(a.encode("ಮರ"), None);
    }
}
