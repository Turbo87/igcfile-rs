use std::io;

use bytes::Bytes;

use crate::{InvalidRecord, LineErrorKind, Text, Tlc, Violation, WriteError};

/// The L record, which holds a comment or data that the specification doesn't
/// define.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LRecord {
    /// The manufacturer or program that wrote the record, or `None` for a
    /// line whose first three bytes after the `L` aren't a code. The text
    /// then holds every byte after the `L`.
    pub source: Option<Tlc>,
    pub text: Text,
}

impl LRecord {
    /// The L record read from the bytes after the record letter.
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

/// The deviations from the specification that [`LRecord::parse()`] accepts.
#[derive(Debug, Clone, Copy)]
pub struct LRecordParsePolicy {
    pub allow_nonstandard_source: bool,
    pub allow_missing_source: bool,
}

/// The code that the first three bytes form.
fn leading_code(bytes: &[u8]) -> Option<Tlc> {
    bytes.get(..3).and_then(|code| Tlc::new_lenient(code).ok())
}
