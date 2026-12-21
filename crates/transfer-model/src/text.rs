//! Decoding text, and counting what could not be read.

use std::cell::Cell;

pub struct Decoder {
    pub enc: &'static encoding_rs::Encoding,
    bad: Cell<usize>,
}

impl Decoder {
    pub fn new(enc: &'static encoding_rs::Encoding) -> Self {
        Decoder { enc, bad: Cell::new(0) }
    }
    pub fn get(&self, b: &[u8]) -> String {
        if b.is_ascii() && self.enc.is_ascii_compatible() {
            // Safe and fast: ASCII is UTF-8.
            return String::from_utf8_lossy(b).into_owned();
        }
        let (s, bad) = self.enc.decode_without_bom_handling(b);
        if bad {
            self.bad.set(self.bad.get() + s.matches('\u{FFFD}').count());
        }
        s.into_owned()
    }
    /// Text padded with spaces or nulls at the end.
    pub fn padded(&self, b: &[u8]) -> String {
        let end = b.iter().rposition(|c| *c != b' ' && *c != 0).map_or(0, |i| i + 1);
        self.get(&b[..end])
    }
    /// Text up to the first null.
    pub fn cstr(&self, b: &[u8]) -> String {
        self.get(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
    }
    pub fn bad(&self) -> usize {
        self.bad.get()
    }
    /// The finding for characters that could not be read.
    pub fn finding(&self) -> Option<crate::Finding> {
        (self.bad() > 0).then(|| unreadable(self.bad(), self.enc.name()))
    }
}

pub fn unreadable(n: usize, enc: &str) -> crate::Finding {
    crate::Finding::lost_all(crate::Topic::Text, format!("Characters that could not be read as {enc} text. Each shows as \u{FFFD}. Choosing another encoding may read them"), n)
}

/// The longest start of `s` within `max` bytes, not cutting a character.
pub fn cut_bytes(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

pub fn cut_chars(s: &str, max: usize) -> &str {
    s.char_indices().nth(max).map_or(s, |(i, _)| &s[..i])
}
