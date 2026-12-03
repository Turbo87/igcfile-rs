use std::borrow::Cow;
use std::fmt;
use std::str::Utf8Error;

use bytes::Bytes;

/// The text of an A, C, E, H or L record, as the file holds it.
///
/// It never holds a byte below 0x20. A file has no single encoding, so the
/// bytes stay as read and the caller chooses how to decode them.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Text(Bytes);

/// The error for text with a byte below 0x20.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the text holds a byte below 0x20")]
pub struct InvalidText;

impl Text {
    /// Text from a compile-time string.
    ///
    /// # Panics
    ///
    /// Panics on a byte below 0x20, which fails compilation in a const
    /// context. [`Text::from_bytes()`] checks runtime input.
    pub const fn from_static(text: &'static str) -> Text {
        if has_control_bytes(text.as_bytes()) {
            panic!("the text holds a byte below 0x20");
        }
        Text(Bytes::from_static(text.as_bytes()))
    }

    pub fn from_bytes(bytes: impl Into<Bytes>) -> Result<Text, InvalidText> {
        let bytes = bytes.into();
        if has_control_bytes(&bytes) {
            Err(InvalidText)
        } else {
            Ok(Text(bytes))
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The text as UTF-8, or an error when the bytes aren't valid UTF-8.
    pub fn to_str(&self) -> Result<&str, Utf8Error> {
        str::from_utf8(&self.0)
    }

    /// The text as UTF-8 when the bytes are valid UTF-8, and decoded as
    /// Windows-1252 otherwise.
    pub fn decode(&self) -> Cow<'_, str> {
        match self.to_str() {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => Cow::Owned(self.0.iter().copied().map(decode_windows_1252).collect()),
        }
    }
}

const fn has_control_bytes(mut bytes: &[u8]) -> bool {
    while let [byte, rest @ ..] = bytes {
        if *byte < 0x20 {
            return true;
        }
        bytes = rest;
    }
    false
}

/// The character for a Windows-1252 byte, with the five bytes the encoding
/// leaves undefined mapped to the C1 control characters of the same value, as
/// the WHATWG Encoding Standard does.
fn decode_windows_1252(byte: u8) -> char {
    const RANGE_80_TO_9F: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => RANGE_80_TO_9F[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Text(\"{}\")", self.0.escape_ascii())
    }
}
