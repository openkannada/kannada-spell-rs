// SPDX-FileCopyrightText: 2026 The Open Kannada Authors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small binary encoding: variable-length integers, strings and byte blobs.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad speller data: {}", self.0)
    }
}

impl std::error::Error for FormatError {}

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn uint(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.0.push(byte);
                return;
            }
            self.0.push(byte | 0x80);
        }
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.uint(b.len() as u64);
        self.0.extend_from_slice(b);
    }

    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    pub fn strs(&mut self, list: &[String]) {
        self.uint(list.len() as u64);
        for s in list {
            self.str(s);
        }
    }

    pub fn uints(&mut self, list: impl ExactSizeIterator<Item = u64>) {
        self.uint(list.len() as u64);
        for v in list {
            self.uint(v);
        }
    }
}

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn uint(&mut self) -> Result<u64, FormatError> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let &byte = self
                .data
                .get(self.pos)
                .ok_or_else(|| FormatError("ends early".into()))?;
            self.pos += 1;
            v |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(FormatError("integer too long".into()))
    }

    /// Reads a length, which cannot be longer than the data.
    pub fn length(&mut self) -> Result<usize, FormatError> {
        let n = self.uint()?;
        usize::try_from(n)
            .ok()
            .filter(|&n| n <= self.data.len())
            .ok_or_else(|| FormatError("length out of range".into()))
    }

    pub fn bytes(&mut self) -> Result<&'a [u8], FormatError> {
        let n = self.length()?;
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or_else(|| FormatError("ends early".into()))?;
        let b = &self.data[self.pos..end];
        self.pos = end;
        Ok(b)
    }

    pub fn str(&mut self) -> Result<&'a str, FormatError> {
        std::str::from_utf8(self.bytes()?).map_err(|_| FormatError("invalid UTF-8".into()))
    }

    pub fn strs(&mut self) -> Result<Vec<String>, FormatError> {
        let n = self.length()?;
        (0..n).map(|_| self.str().map(str::to_string)).collect()
    }

    pub fn uints<T: TryFrom<u64>>(&mut self) -> Result<Vec<T>, FormatError> {
        let n = self.length()?;
        (0..n)
            .map(|_| {
                T::try_from(self.uint()?).map_err(|_| FormatError("value out of range".into()))
            })
            .collect()
    }

    pub fn byte(&mut self) -> Result<u8, FormatError> {
        let &b = self
            .data
            .get(self.pos)
            .ok_or_else(|| FormatError("ends early".into()))?;
        self.pos += 1;
        Ok(b)
    }

    pub fn tag(&mut self, expected: &[u8]) -> Result<(), FormatError> {
        let end = self.pos + expected.len();
        if self.data.get(self.pos..end) != Some(expected) {
            return Err(FormatError(format!(
                "expected {}",
                String::from_utf8_lossy(expected)
            )));
        }
        self.pos = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut w = Writer::default();
        w.uint(0);
        w.uint(300);
        w.uint(u64::MAX);
        w.str("ಮರ");
        w.uints([1u64, 2, 70000].into_iter());
        let mut r = Reader::new(&w.0);
        assert_eq!(r.uint().unwrap(), 0);
        assert_eq!(r.uint().unwrap(), 300);
        assert_eq!(r.uint().unwrap(), u64::MAX);
        assert_eq!(r.str().unwrap(), "ಮರ");
        assert_eq!(r.uints::<u32>().unwrap(), vec![1, 2, 70000]);
        assert!(r.uint().is_err());
    }

    #[test]
    fn rejects_truncated_and_oversized_data() {
        let mut w = Writer::default();
        w.str("ಮರ");
        assert!(Reader::new(&w.0[..3]).str().is_err());
        assert!(Reader::new(&[0xff; 20]).uint().is_err());
        let mut w = Writer::default();
        w.uint(1 << 40);
        assert!(Reader::new(&w.0).bytes().is_err());
    }
}
