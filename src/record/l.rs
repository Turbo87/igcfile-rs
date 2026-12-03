use std::io;

use bytes::Bytes;

use crate::{LineErrorKind, Text, Tlc, Violation};

/// The L record, which holds a comment or data that the specification doesn't
/// define.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LRecord {
    /// The manufacturer or program that wrote the record.
    pub source: Tlc,
    pub text: Text,
}

impl LRecord {
    /// The L record read from the bytes after the record letter.
    pub(crate) fn parse(bytes: &Bytes, allow_nonstandard: bool) -> Result<Self, LineErrorKind> {
        let source = bytes.get(..3).and_then(|code| Tlc::new_lenient(code).ok());
        let source = source.ok_or(LineErrorKind::Malformed)?;
        if !source.is_standard() && !allow_nonstandard {
            return Err(LineErrorKind::Policy(Violation::NonstandardCode));
        }
        let text = Text::from_bytes(bytes.slice(3..)).map_err(|_| LineErrorKind::Malformed)?;
        Ok(LRecord { source, text })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        out.write_all(b"L")?;
        out.write_all(self.source.as_bytes())?;
        out.write_all(self.text.as_bytes())
    }
}
