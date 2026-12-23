use std::io;

use bytes::Bytes;

use super::{check_time, parse_time, write_time};
use crate::{LineErrorKind, Text, Time, Tlc, Violation, WriteError};

/// The event record: something that happened at one time during the flight.
///
/// A [TLC](Tlc) names the kind of event, such as `PEV` for a pilot event,
/// when the pilot presses a button on the flight recorder. The line is
/// `E HHMMSS CCC` and text, without spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ERecord {
    /// The UTC time of the event, without a fraction of a second.
    ///
    /// The [`Line::timestamp`](crate::Line::timestamp) gives its date.
    pub time: Time,
    /// The TLC that names the kind of event.
    ///
    /// A TLC with bytes other than uppercase letters and digits is a
    /// deviation, which
    /// [`Policy::allow_nonstandard_codes()`](crate::Policy::allow_nonstandard_codes)
    /// allows. The reader rejects a TLC with a space or a byte that is not
    /// printable ASCII under every policy.
    pub code: Tlc,
    /// The text after the TLC, with data about the event.
    pub text: Text,
}

impl ERecord {
    /// Reads an `E` record from the bytes after the record letter.
    ///
    /// The time is at indexes 0 to 5, from 0, and the TLC at 6 to 8. The text
    /// follows.
    ///
    /// Returns [`LineErrorKind::Malformed`] when:
    ///
    /// - There are fewer than 9 bytes.
    /// - The time is not valid.
    /// - The TLC holds a space or a byte that is not printable ASCII.
    /// - The text holds a byte below 0x20.
    ///
    /// Returns [`Violation::NonstandardCode`] for a TLC with bytes other than
    /// uppercase letters and digits, unless `allow_nonstandard` is true.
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

    /// Writes the `E` record without a line ending.
    ///
    /// Returns [`InvalidRecord::FractionalSecond`](crate::InvalidRecord::FractionalSecond)
    /// when the time has a fraction of a second.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        out.write_all(b"E")?;
        write_time(out, self.time)?;
        out.write_all(self.code.as_bytes())?;
        Ok(out.write_all(self.text.as_bytes())?)
    }
}
