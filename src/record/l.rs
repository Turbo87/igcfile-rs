use std::io;

use bytes::Bytes;

use crate::{InvalidRecord, LineErrorKind, Text, Tlc, Violation, WriteError};

/// The logbook/comments record: a line of free text, such as a comment.
///
/// The line is `L`, a [TLC](Tlc) for the source and text, such as
/// `LXXXTASK SET BY THE ORGANISERS`. The source names who wrote the line: the
/// manufacturer, a program, the pilot (`PLT`) or an official observer (`OOI`).
/// Programs that process the file can add `L` records too, such as the `LCU::`
/// lines that SoaringSpot adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LRecord {
    /// The TLC that names who wrote the line, such as the manufacturer, a
    /// program or the pilot (`PLT`). It is `None` when the first 3 bytes after
    /// the `L` are not a TLC.
    ///
    /// A missing source is a deviation, which
    /// [`Policy::allow_l_record_without_source()`](crate::Policy::allow_l_record_without_source)
    /// allows. A source of printable ASCII bytes other than uppercase letters
    /// and digits, such as `CU:`, is a deviation, which
    /// [`Policy::allow_nonstandard_codes()`](crate::Policy::allow_nonstandard_codes)
    /// allows.
    pub source: Option<Tlc>,
    /// The text after the source, or every byte after the `L` when there is
    /// no source.
    pub text: Text,
}

impl LRecord {
    /// Reads an `L` record from the bytes after the record letter.
    ///
    /// Returns [`Violation::NonstandardCode`] or
    /// [`Violation::LRecordWithoutSource`] when `policy` does not allow the
    /// source. Returns [`LineErrorKind::Malformed`] when the text holds a byte
    /// below 0x20.
    pub(crate) fn parse(bytes: &Bytes, policy: LRecordParsePolicy) -> Result<Self, LineErrorKind> {
        let (source, text) = match leading_code(bytes) {
            Some(source) if !source.is_standard() && !policy.allow_nonstandard_source => {
                return Err(LineErrorKind::Policy(Violation::NonstandardCode));
            }
            Some(source) => (Some(source), bytes.slice(3..)),
            None if !policy.allow_missing_source => {
                return Err(LineErrorKind::Policy(Violation::LRecordWithoutSource));
            }
            None => (None, bytes.clone()),
        };
        let text = Text::from_bytes(text).map_err(|_| LineErrorKind::Malformed)?;
        Ok(LRecord { source, text })
    }

    /// Returns the text of a line whose source is `PLT`, `OOI` or `PFC`, from
    /// the bytes after the record letter, or `None` for any other line.
    pub(crate) fn name_field(bytes: &Bytes) -> Option<Text> {
        match leading_code(bytes)?.as_bytes() {
            b"PLT" | b"OOI" | b"PFC" => Text::from_bytes(bytes.slice(3..)).ok(),
            _ => None,
        }
    }

    /// Writes the `L` record without a line ending.
    ///
    /// Returns [`InvalidRecord::LRecordSource`] when there is no source but the
    /// text starts with 3 bytes that form a TLC. The reader would read those
    /// bytes back as the source.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        if self.source.is_none() && leading_code(self.text.as_bytes()).is_some() {
            return Err(InvalidRecord::LRecordSource.into());
        }
        out.write_all(b"L")?;
        if let Some(source) = self.source {
            out.write_all(source.as_bytes())?;
        }
        Ok(out.write_all(self.text.as_bytes())?)
    }
}

/// The settings of a [`Policy`](crate::Policy) that [`LRecord::parse()`] uses.
#[derive(Debug, Clone, Copy)]
pub struct LRecordParsePolicy {
    /// Accepts a source of printable ASCII bytes other than uppercase letters
    /// and digits. See
    /// [`Policy::allow_nonstandard_codes()`](crate::Policy::allow_nonstandard_codes).
    pub allow_nonstandard_source: bool,
    /// Accepts a line whose first 3 bytes after the `L` are not a TLC.
    ///
    /// See [`Policy::allow_l_record_without_source()`](crate::Policy::allow_l_record_without_source).
    pub allow_missing_source: bool,
}

/// Returns the TLC that the first 3 bytes form, or `None` when there are
/// fewer than 3 bytes or one of them is a space or not printable ASCII.
fn leading_code(bytes: &[u8]) -> Option<Tlc> {
    bytes.get(..3).and_then(|code| Tlc::new_lenient(code).ok())
}
