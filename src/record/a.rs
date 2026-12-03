use std::io;

use bytes::Bytes;

use crate::{LineErrorKind, Text, Tlc, Violation};

/// The FR identification: the flight recorder that wrote the file.
///
/// The `A` record is the first line of an IGC file. It holds the
/// [TLC](crate::Tlc) of the manufacturer, the serial of the flight recorder and
/// optional extra data after a hyphen, such as `AXXXABC-EXTRA`. Some flight
/// recorders also write a flight number after the serial, such as `FLIGHT:1`.
///
/// The [`Reader`](crate::Reader) returns a [`Violation::MisplacedARecord`] for
/// an `A` record on another line, unless the [`Policy`](crate::Policy) allows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ARecord {
    /// The TLC of the manufacturer of the flight recorder.
    ///
    /// The reader accepts only uppercase ASCII letters and digits here.
    pub manufacturer: Tlc,
    /// The serial of the flight recorder.
    ///
    /// The specification allows 3 or 6 ASCII letters and digits. Another
    /// serial, an empty one included, is a violation, which
    /// [`Policy::allow_nonstandard_a_record_serial()`][setting] accepts.
    ///
    /// [setting]: crate::Policy::allow_nonstandard_a_record_serial
    pub serial: Text,
    /// The number of the flight, from a `FLIGHT:n` or `FLIGHT-n` after the
    /// serial.
    ///
    /// The specification has no flight number in the `A` record, but LXNAV and
    /// Naviter flight recorders write one. It is a violation, which
    /// [`Policy::allow_a_record_flight_number()`][setting] accepts.
    ///
    /// The reader drops one underscore, comma or colon between the serial and
    /// `FLIGHT`. The writer puts `FLIGHT:n` directly after the serial.
    ///
    /// [setting]: crate::Policy::allow_a_record_flight_number
    pub flight_number: Option<u8>,
    /// The text after the hyphen that follows the serial and any flight
    /// number, or `None` when the line has no such hyphen.
    ///
    /// Extra data that is empty or holds bytes other than ASCII letters and
    /// digits is a violation, which
    /// [`Policy::allow_nonstandard_a_record_extra_data()`][setting] accepts.
    ///
    /// [setting]: crate::Policy::allow_nonstandard_a_record_extra_data
    pub extra_data: Option<Text>,
}

/// The settings of a [`Policy`](crate::Policy) that [`ARecord::parse()`] uses.
#[derive(Debug, Clone, Copy)]
pub struct ARecordParsePolicy {
    /// Accepts a flight number after the serial. See
    /// [`Policy::allow_a_record_flight_number()`][setting].
    ///
    /// [setting]: crate::Policy::allow_a_record_flight_number
    pub allow_flight_number: bool,
    /// Accepts a serial that is not 3 or 6 ASCII letters and digits. See
    /// [`Policy::allow_nonstandard_a_record_serial()`][setting].
    ///
    /// [setting]: crate::Policy::allow_nonstandard_a_record_serial
    pub allow_nonstandard_serial: bool,
    /// Accepts extra data that is empty or holds bytes other than ASCII
    /// letters and digits. See
    /// [`Policy::allow_nonstandard_a_record_extra_data()`][setting].
    ///
    /// [setting]: crate::Policy::allow_nonstandard_a_record_extra_data
    pub allow_nonstandard_extra_data: bool,
}

impl ARecord {
    /// Reads an `A` record from the bytes after the record letter.
    ///
    /// The serial, the flight number and the extra data have no fixed length,
    /// so this function finds them by their markers: `FLIGHT` for the flight
    /// number and a hyphen for the extra data. Then it checks the fields
    /// against `policy`.
    ///
    /// Returns [`LineErrorKind::Malformed`] when:
    ///
    /// - There are fewer than 3 bytes.
    /// - The manufacturer TLC is not uppercase ASCII letters and digits.
    /// - A flight number or extra data has no serial before it.
    /// - A field holds a byte below 0x20.
    ///
    /// Otherwise returns the first violation that `policy` does not allow, in
    /// this order:
    /// [`Violation::ARecordFlightNumber`],
    /// [`Violation::NonstandardARecordSerial`] and
    /// [`Violation::NonstandardARecordExtraData`].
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

    /// Writes the `A` record without a line ending.
    ///
    /// It writes the fields as they are and checks none of them.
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

/// Splits the bytes after the record letter into the fields of an `A` record,
/// without the checks of the policy.
///
/// Returns `None` for the malformed lines that [`ARecord::parse()`] lists.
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
    // An empty serial alone is only nonstandard. With a flight number or
    // extra data after it, the line is ambiguous. For `AXXXFLIGHT:1`, a serial
    // `FLIGHT:1` and a flight number without a serial are both possible.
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

/// Returns the index, from 0, of the hyphen that starts the extra data.
///
/// This is the first `-` in `bytes`, unless that `-` is the separator of a
/// `FLIGHT-n` flight number. That is the case when `FLIGHT` comes before the
/// `-` with at least one serial byte before it, and a digit follows the `-`.
/// Returns `None` when `bytes` holds no other `-`.
fn extra_data_hyphen(bytes: &[u8]) -> Option<usize> {
    (0..bytes.len()).find(|&i| {
        let after_flight = i > b"FLIGHT".len() && bytes[..i].ends_with(b"FLIGHT");
        let digit_follows = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        bytes[i] == b'-' && !(after_flight && digit_follows)
    })
}

/// Splits a flight number off the end of the serial.
///
/// `bytes` must end with `FLIGHT:` or `FLIGHT-` and ASCII digits whose number
/// fits in a `u8`. Returns the bytes before `FLIGHT`, without one underscore,
/// comma or colon at their end, and the flight number. Returns `None` when
/// `bytes` does not end this way.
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

/// Returns whether `bytes` is not empty and holds only ASCII letters, in
/// either case, and ASCII digits.
fn is_letters_and_digits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(u8::is_ascii_alphanumeric)
}
