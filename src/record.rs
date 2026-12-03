use std::io;
use std::sync::Arc;

use bytes::Bytes;

use crate::{Date, InvalidRecord, LineErrorKind, Time, WriteError};

pub mod a;
pub mod b;
pub mod c;
pub mod d;
pub mod e;
pub mod extension;
pub mod f;
pub mod g;
pub mod h;
pub mod k;
pub mod l;
pub mod n;

pub use a::ARecord;
pub use b::{BRecord, split_latitude, split_longitude};
pub use c::{CRecord, TaskDeclaration, TaskPoint};
pub use d::DRecord;
pub use e::ERecord;
pub use extension::{
    EngineNoiseLevel, ExtensionEntry, ExtensionRecord, ExtensionValue, Extensions,
    ExtensionsBuilder, FixAccuracy, GroundSpeed, InvalidExtensionField, InvalidExtensionRecord,
    InvalidExtensionValue, InvalidExtensions, MissingExtensionValue, OutsideAirTemperature,
    TotalEnergyVario, TrueAirspeed, TrueTrack, VerticalAcceleration, WindDirection, WindSpeed,
};
pub use f::FRecord;
pub use g::GRecord;
pub use h::{AltitudeDatum, FlightDate, HRecord, HSource, HValue};
pub use k::KRecord;
pub use l::LRecord;
pub use n::NRecord;

/// A record of an IGC file, named by the letter that starts its line.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    A(ARecord),
    B(BRecord),
    C(CRecord),
    D(DRecord),
    E(ERecord),
    F(FRecord),
    G(GRecord),
    H(HRecord),
    /// The declaration of the extensions of the B records that follow.
    I(Arc<ExtensionRecord>),
    /// The declaration of the extensions of the K records that follow.
    J(Arc<ExtensionRecord>),
    K(KRecord),
    L(LRecord),
    /// The declaration of the extensions of the N records that follow.
    M(Arc<ExtensionRecord>),
    N(NRecord),
}

/// The number that `digits` spell, or `None` unless they are all ASCII digits.
pub fn number<T: TryFrom<u64>>(digits: &[u8]) -> Option<T> {
    if digits.is_empty() {
        return None;
    }
    let mut value = 0u64;
    for &byte in digits {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(u64::from(digit))?;
    }
    T::try_from(value).ok()
}

/// The values of the bytes of a fixed-width field, unless a byte that
/// `is_digit` marks isn't an ASCII digit. The values of unmarked bytes are
/// meaningless.
#[inline(always)]
fn digits<const N: usize>(field: &[u8; N], is_digit: &[bool; N]) -> Option<[u8; N]> {
    // Without short-circuiting, and inlined into the caller, the check of a
    // whole field compiles to vector instructions, which is faster than
    // checking each number on its own. `<[u8; N]>::map()` prevents that.
    let mut values = [0; N];
    for (value, byte) in values.iter_mut().zip(field) {
        *value = byte.wrapping_sub(b'0');
    }
    let non_digits = values
        .iter()
        .zip(is_digit)
        .fold(false, |any, (&value, &is_digit)| {
            any | (is_digit & (value > 9))
        });
    (!non_digits).then_some(values)
}

/// The number of the digit values that [`digits()`] returns, which are too
/// few to overflow.
fn value(digits: &[u8]) -> u32 {
    let value = |value, &digit| value * 10 + u32::from(digit);
    digits.iter().fold(0, value)
}

/// The first year that a two-digit year stands for, which reads `93` as 1993
/// and `92` as 2092. The first IGC specification dates from 1993.
const FIRST_YEAR: u16 = 1993;

/// The date of a `DDMMYY` field.
fn parse_date(field: &[u8; 6]) -> Option<Date> {
    let [day, month, year] = [&field[..2], &field[2..4], &field[4..]].map(number::<u8>);
    let year = u16::from(year?);
    let century = if year >= FIRST_YEAR % 100 { 1900 } else { 2000 };
    Date::new(century + year, month?, day?).ok()
}

/// Whether a `DDMMYY` field can hold the year of the date.
fn has_two_digit_year(date: Date) -> bool {
    (FIRST_YEAR..FIRST_YEAR + 100).contains(&date.year())
}

/// Writes the `DDMMYY` field of a date for which [`has_two_digit_year()`]
/// holds.
fn write_date(out: &mut impl io::Write, date: Date) -> io::Result<()> {
    let year = date.year() % 100;
    write!(out, "{:02}{:02}{year:02}", date.day(), date.month())
}

/// The time of an `HHMMSS` field.
fn parse_time(field: &[u8; 6]) -> Option<Time> {
    time_of_digits(&digits(field, &[true; 6])?)
}

/// The time of the digit values of an `HHMMSS` field.
fn time_of_digits(digits: &[u8; 6]) -> Option<Time> {
    let [hour_tens, hour, minute_tens, minute, second_tens, second] = *digits;
    let (hour, minute) = (hour_tens * 10 + hour, minute_tens * 10 + minute);
    Time::new(hour, minute, second_tens * 10 + second).ok()
}

/// Fails for a time with a fraction of a second, which an `HHMMSS` field can't
/// hold.
fn check_time(time: Time) -> Result<(), InvalidRecord> {
    if time.nanosecond() != 0 {
        return Err(InvalidRecord::FractionalSecond);
    }
    Ok(())
}

/// Fails for raw bytes below 0x20, such as a CR or LF that would break the
/// line.
fn check_raw_bytes(bytes: &[u8]) -> Result<(), InvalidRecord> {
    if bytes.iter().any(|&byte| byte < 0x20) {
        return Err(InvalidRecord::ControlBytes);
    }
    Ok(())
}

/// The time and extensions of a K or N record, read from the bytes after the
/// record letter with the extensions that `declaration` declares.
fn parse_timed_extensions(
    bytes: &Bytes,
    declaration: &Arc<ExtensionRecord>,
    allow_length_mismatch: bool,
) -> Result<(Time, Extensions), LineErrorKind> {
    let time = bytes.first_chunk().and_then(parse_time);
    let time = time.ok_or(LineErrorKind::Malformed)?;
    let extensions = bytes.slice(6..);
    let extensions = Extensions::parse(extensions, declaration, allow_length_mismatch)?;
    Ok((time, extensions))
}

/// Writes a K or N record with its record letter.
fn write_timed_extensions(
    out: &mut impl io::Write,
    letter: u8,
    time: Time,
    extensions: &Extensions,
) -> Result<(), WriteError> {
    check_time(time)?;
    out.write_all(&[letter])?;
    write_time(out, time)?;
    Ok(out.write_all(extensions.as_bytes())?)
}

/// Writes the `HHMMSS` field of the time, without its fraction of a second.
fn write_time(out: &mut impl io::Write, time: Time) -> io::Result<()> {
    let (hour, minute, second) = (time.hour(), time.minute(), time.second());
    write!(out, "{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn number_reads_digits_with_leading_zeros() {
        assert_eq!(number::<u8>(b"0"), Some(0));
        assert_eq!(number::<u32>(b"00467"), Some(467));
        assert_eq!(number::<i16>(b"32767"), Some(32767));
        assert_eq!(number::<usize>(b"12"), Some(12));
    }

    #[test]
    fn number_rejects_bytes_other_than_digits() {
        for digits in [&b""[..], b"+1", b"-1", b" 1", b"1 ", b"1a", b"\xff"] {
            assert_eq!(number::<i32>(digits), None, "{digits:?}");
        }
    }

    #[test]
    fn number_rejects_values_beyond_the_type() {
        assert_eq!(number::<u8>(b"255"), Some(255));
        assert_eq!(number::<u8>(b"256"), None);
        assert_eq!(number::<i8>(b"128"), None);
        assert_eq!(number::<i16>(b"32768"), None);
        assert_eq!(number::<u32>(b"99999999999999999999"), None);
        assert_eq!(number::<u32>(b"00000000000000000000012"), Some(12));
    }
}
