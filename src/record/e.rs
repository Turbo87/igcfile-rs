use std::io;

use bytes::Bytes;

use super::{parse_time, write_time};
use crate::{InvalidRecord, LineErrorKind, Text, Time, Tlc, Violation, WriteError};

/// The E record, which holds an event such as a pilot event or a change of
/// the recorder state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ERecord {
    /// The UTC time of the event.
    pub time: Time,
    pub code: Tlc,
    pub text: Text,
}

impl ERecord {
    /// The E record read from the bytes after the record letter.
    pub(crate) fn parse(bytes: &Bytes, allow_nonstandard: bool) -> Result<Self, LineErrorKind> {
        let time = bytes.first_chunk().and_then(parse_time);
        let code = bytes.get(6..9).and_then(|code| Tlc::new_lenient(code).ok());
        let (Some(time), Some(code)) = (time, code) else {
            return Err(LineErrorKind::Malformed);
        };
        if !code.is_standard() && !allow_nonstandard {
            return Err(LineErrorKind::Policy(Violation::NonstandardCode));
        }
        let text = Text::from_bytes(bytes.slice(9..)).map_err(|_| LineErrorKind::Malformed)?;
        Ok(ERecord { time, code, text })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        if self.time.nanosecond() != 0 {
            return Err(InvalidRecord::FractionalSecond.into());
        }
        out.write_all(b"E")?;
        write_time(out, self.time)?;
        out.write_all(self.code.as_bytes())?;
        Ok(out.write_all(self.text.as_bytes())?)
    }
}
