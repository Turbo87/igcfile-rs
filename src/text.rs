use std::borrow::Cow;
use std::fmt;
use std::str::Utf8Error;

use bytes::Bytes;

/// Free text in an `A`, `C`, `E`, `H` or `L` record, as bytes from the file.
///
/// A text never holds a byte below 0x20. These bytes are control characters.
/// CR and LF among them would end the line when a [`Writer`] writes the text.
///
/// A text can hold bytes above 0x7D and the reserved characters `!`, `$`, `*`,
/// `\` and `^`. With every policy, a [`Reader`] accepts them as UTF-8 text in
/// name fields. It accepts any others only with
/// [`allow_bytes_outside_charset()`], which lists the name fields. A [`Writer`]
/// writes them as they are.
///
/// The specification requires UTF-8, but real files also hold other encodings.
/// So a text keeps the bytes as read, and the caller chooses how to decode them
/// with [`to_str()`](Text::to_str) or [`decode()`](Text::decode).
///
/// [`Reader`]: crate::Reader
/// [`Writer`]: crate::Writer
/// [`allow_bytes_outside_charset()`]: crate::Policy::allow_bytes_outside_charset()
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Text(Bytes);

/// The error for a text with a byte below 0x20.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the text holds a byte below 0x20")]
pub struct InvalidText;

impl Text {
    /// Creates a text from a string with a `'static` lifetime, without a
    /// copy.
    ///
    /// # Panics
    ///
    /// Panics when the string holds a byte below 0x20. In a const context,
    /// the panic is a compile error. For input at runtime, use
    /// [`Text::from_bytes()`], which returns an error instead.
    pub const fn from_static(text: &'static str) -> Text {
        if has_control_bytes(text.as_bytes()) {
            panic!("the text holds a byte below 0x20");
        }
        Text(Bytes::from_static(text.as_bytes()))
    }

    /// Creates a text from bytes.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidText`] when the bytes hold a byte below 0x20.
    pub fn from_bytes(bytes: impl Into<Bytes>) -> Result<Text, InvalidText> {
        let bytes = bytes.into();
        if has_control_bytes(&bytes) {
            Err(InvalidText)
        } else {
            Ok(Text(bytes))
        }
    }

    /// The bytes of the text, as the file holds them.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The text as a string, when its bytes are UTF-8.
    ///
    /// # Errors
    ///
    /// Returns a [`Utf8Error`] when the bytes aren't valid UTF-8.
    pub fn to_str(&self) -> Result<&str, Utf8Error> {
        str::from_utf8(&self.0)
    }

    /// The text as a string, decoded as UTF-8 when the bytes are valid UTF-8
    /// and as Windows-1252 otherwise.
    ///
    /// Windows-1252 gives a character for each byte, so this never fails.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// use igcfile::Text;
    ///
    /// let utf_8 = Text::from_bytes(&b"M\xc3\xbcller"[..])?;
    /// let windows_1252 = Text::from_bytes(&b"M\xfcller"[..])?;
    /// assert_eq!(utf_8.decode(), "Müller");
    /// assert_eq!(windows_1252.decode(), "Müller");
    /// # Ok(()) }
    /// ```
    pub fn decode(&self) -> Cow<'_, str> {
        match self.to_str() {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => Cow::Owned(self.0.iter().copied().map(decode_windows_1252).collect()),
        }
    }
}

/// Whether the bytes hold a byte below 0x20.
const fn has_control_bytes(mut bytes: &[u8]) -> bool {
    // A `const fn` can't use iterators, so the loop reads one byte at a time
    // with a slice pattern.
    while let [byte, rest @ ..] = bytes {
        if *byte < 0x20 {
            return true;
        }
        bytes = rest;
    }
    false
}

/// The character for a byte in Windows-1252.
///
/// Only the bytes 0x80 to 0x9F differ from the Unicode code point of the same
/// value. Windows-1252 leaves five of them undefined. Like the WHATWG Encoding
/// Standard, this maps them to the C1 control characters of the same value.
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
