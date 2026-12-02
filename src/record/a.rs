use std::io;

use bytes::Bytes;

use crate::{LineErrorKind, Text, Tlc, Violation};

/// The A record, which identifies the flight recorder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ARecord {
    pub manufacturer: Tlc,
    /// The serial of the recorder, which section A3.1 limits to 3 or 6
    /// letters and digits.
    pub serial: Text,
    /// The number of the flight, which LXNAV recorders write as `FLIGHT:1`
    /// after the serial.
    pub flight_number: Option<u8>,
    /// The text after the hyphen that ends the serial and flight number.
    pub extra_data: Option<Text>,
}

/// The deviations from section A3.1 that [`ARecord::parse()`] accepts.
#[derive(Debug, Clone, Copy)]
pub struct ARecordParsePolicy {
    pub allow_flight_number: bool,
    pub allow_nonstandard_serial: bool,
    pub allow_nonstandard_extra_data: bool,
}

impl ARecord {
    /// The A record read on a best-effort basis from the bytes after the
    /// record letter.
    pub(crate) fn parse(bytes: &Bytes, policy: ARecordParsePolicy) -> Result<Self, LineErrorKind> {
        let record = parse_fields(bytes).ok_or(LineErrorKind::Malformed)?;
        let serial = record.serial.as_bytes();
        let standard_serial = matches!(serial.len(), 3 | 6) && is_letters_and_digits(serial);
        let extra_data = record.extra_data.as_ref().map(Text::as_bytes);
        let standard_extra_data = extra_data.is_none_or(is_letters_and_digits);
        let violation = if record.flight_number.is_some() && !policy.allow_flight_number {
            Violation::ARecordFlightNumber
        } else if !standard_serial && !policy.allow_nonstandard_serial {
            Violation::NonstandardARecordSerial
        } else if !standard_extra_data && !policy.allow_nonstandard_extra_data {
            Violation::NonstandardARecordExtraData
        } else {
            return Ok(record);
        };
        Err(LineErrorKind::Policy(violation))
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        out.write_all(b"A")?;
        out.write_all(self.manufacturer.as_bytes())?;
        out.write_all(self.serial.as_bytes())?;
        if let Some(flight_number) = self.flight_number {
            write!(out, "FLIGHT:{flight_number}")?;
        }
        if let Some(extra_data) = &self.extra_data {
            out.write_all(b"-")?;
            out.write_all(extra_data.as_bytes())?;
        }
        Ok(())
    }
}

fn parse_fields(bytes: &Bytes) -> Option<ARecord> {
    let manufacturer = Tlc::try_from(bytes.get(..3)?).ok()?;
    let rest = bytes.slice(3..);
    let (rest, extra_data) = match extra_data_hyphen(&rest) {
        Some(hyphen) => (rest.slice(..hyphen), Some(rest.slice(hyphen + 1..))),
        None => (rest, None),
    };
    let (serial, flight_number) = match split_flight_number(&rest) {
        Some((serial, number)) => (serial, Some(number)),
        None => (rest, None),
    };
    // An empty serial is nonstandard, but a flight number or extra data
    // without one is too ambiguous to read.
    if serial.is_empty() && (flight_number.is_some() || extra_data.is_some()) {
        return None;
    }
    Some(ARecord {
        manufacturer,
        serial: Text::from_bytes(serial).ok()?,
        flight_number,
        extra_data: extra_data.map(Text::from_bytes).transpose().ok()?,
    })
}

/// The position of the first hyphen that isn't the one in a `FLIGHT-n` after
/// at least one serial byte.
fn extra_data_hyphen(bytes: &[u8]) -> Option<usize> {
    (0..bytes.len()).find(|&i| {
        let after_flight = i > b"FLIGHT".len() && bytes[..i].ends_with(b"FLIGHT");
        let digit_follows = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        bytes[i] == b'-' && !(after_flight && digit_follows)
    })
}

/// The bytes before a trailing `FLIGHT:n` or `FLIGHT-n` and its separator,
/// and the flight number `n`.
fn split_flight_number(bytes: &Bytes) -> Option<(Bytes, u8)> {
    let digits = bytes.iter().rev().take_while(|byte| byte.is_ascii_digit());
    let (head, digits) = bytes.split_at(bytes.len() - digits.count());
    let number = str::from_utf8(digits).ok()?.parse().ok()?;
    let head = head
        .strip_suffix(b"FLIGHT:")
        .or_else(|| head.strip_suffix(b"FLIGHT-"))?;
    let head = match head {
        [head @ .., b'_' | b',' | b':'] => head,
        _ => head,
    };
    Some((bytes.slice(..head.len()), number))
}

fn is_letters_and_digits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_alphanumeric)
}
