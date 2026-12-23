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
pub use b::{BRecord, split_altitude, split_latitude, split_longitude};
pub use c::{CRecord, TaskDeclaration, TaskPoint};
pub use d::DRecord;
pub use e::ERecord;
pub use extension::{
    EngineNoiseLevel, ExtensionEntry, ExtensionRecord, ExtensionValue, Extensions,
    ExtensionsBuilder, FixAccuracy, GroundSpeed, InvalidExtensionField, InvalidExtensionRecord,
    InvalidExtensionValue, InvalidExtensions, MissingExtensionValue, OutsideAirTemperature,
    PropulsionLevel, SatellitesInUse, TotalEnergyVario, TrueAirspeed, TrueTrack,
    VerticalAcceleration, WindDirection, WindSpeed, WindVelocity,
};
pub use f::FRecord;
pub use g::GRecord;
pub use h::{AltitudeDatum, FlightDate, HRecord, HSource, HValue};
pub use k::KRecord;
pub use l::LRecord;
pub use n::NRecord;

/// One record of an IGC file.
///
/// An IGC file is the flight log that a flight recorder (FR) writes. Appendix A
/// of the FAI *Technical Specification for IGC-approved GNSS Flight Recorders*
/// defines the format. This crate follows the 3rd edition (V3.0) of December
/// 2026, with some [limitations](crate#limitations).
///
/// The file is text with one record on each line. The first byte of a line is
/// the record letter, which gives the record type. The bytes after the record
/// letter hold the fields of the record. Each variant of this enum is one
/// record type, and its documentation starts with the official title of that
/// type.
///
/// The [`A` record](ARecord) is on the first line. [`H` records](HRecord) and
/// the [extension layouts](ExtensionRecord) of the `I`, `X`, `J` and `M`
/// records come next. After them, the flight is a sequence of [fixes](BRecord),
/// with other records between them. The [`Reader`](crate::Reader) accepts an
/// `A`, `H`, `I`, `X`, `J` or `M` record after the first fix only when the
/// [`Policy`](crate::Policy) allows it. See
/// [`Violation::HeadersAfterFirstFix`](crate::Violation::HeadersAfterFirstFix).
///
/// Read records with [`Reader`](crate::Reader) and write them with
/// [`Writer`](crate::Writer).
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// FR identification: the flight recorder that wrote the file.
    A(ARecord),
    /// Fix: the position and altitudes of the aircraft at one time.
    B(BRecord),
    /// Task (pre-flight declaration): one line of the task that the pilot
    /// declared before the flight.
    C(CRecord),
    /// Differential GNSS: whether the fixes use corrections from a
    /// differential GNSS (DGPS) station.
    D(DRecord),
    /// Event: something that happened at one time, such as a pilot event.
    E(ERecord),
    /// Satellite constellation: the satellites that the GNSS receiver uses.
    F(FRecord),
    /// Security: one line of the security signature of the file.
    G(GRecord),
    /// File header: one value about the flight, the crew, the glider or the
    /// flight recorder.
    H(HRecord),
    /// Additions to the `B` record: the extension layout of the `B` records
    /// that follow.
    ///
    /// The [`Extensions`] of each `B` record that follows hold a clone of this
    /// [`Arc`], so all of them share one layout. An [`X` record](Record::X)
    /// adds more extensions, and the `B` records after the `X` record hold the
    /// [`Arc`] of that record instead.
    I(Arc<ExtensionRecord>),
    /// Additions to the `K` record: the extension layout of the `K` records
    /// that follow.
    J(Arc<ExtensionRecord>),
    /// Additional data: the time and the extensions that the last `J` record
    /// declares.
    K(KRecord),
    /// Logbook/comments: a comment or other data as free text, such as the
    /// waypoints that a pilot claims after the flight.
    L(LRecord),
    /// Additions to the `N` record: the extension layout of the `N` records
    /// that follow.
    M(Arc<ExtensionRecord>),
    /// Unsigned data: the time and the extensions that the last `M` record
    /// declares, which the security signature doesn't cover.
    N(NRecord),
    /// Additions to the `B` record (extended): the extension layout of the `B`
    /// records that follow, when the 2-digit byte positions of an `I` record
    /// aren't enough.
    ///
    /// The 3rd edition of the specification (V3.0) added this record. Its line
    /// declares only the extensions that the `I` record before it doesn't
    /// declare. This variant holds the extensions of both records, so it is the
    /// complete layout. As for [`Record::I`], the [`Extensions`] of each `B`
    /// record that follows hold a clone of this [`Arc`].
    ///
    /// The [`Writer`](crate::Writer) writes only the extensions that the last
    /// `I` record doesn't declare.
    X(Arc<ExtensionRecord>),
}

/// Returns the decimal number that the ASCII digits in `digits` spell.
///
/// It accepts any number of leading zeros. It returns `None` when:
///
/// - `digits` is empty.
/// - A byte is not an ASCII digit, such as a sign or a space.
/// - The number does not fit in a `u64` or in `T`.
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

/// Returns the digit value, from 0 to 9, of each byte of a fixed-width field.
///
/// `is_digit[i]` is true when the byte at index `i`, from 0, must be an ASCII
/// digit. Returns `None` when such a byte is not an ASCII digit. The values at
/// the other indexes have no meaning, so the caller reads those bytes from
/// `field` instead.
#[inline(always)]
fn digits<const N: usize>(field: &[u8; N], is_digit: &[bool; N]) -> Option<[u8; N]> {
    // The `B` record parser checks all digits of its basic data with one call.
    // With no early return, and inlined into the caller, the loops compile to
    // vector instructions. This is faster than a check of each number on its
    // own. `<[u8; N]>::map()` would prevent the vector instructions.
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

/// Returns the decimal number of digit values from [`digits()`], most
/// significant first.
///
/// Each value must be from 0 to 9. The callers pass at most 5 values, so the
/// number fits in a `u32`. More than 9 values can overflow.
fn value(digits: &[u8]) -> u32 {
    let value = |value, &digit| value * 10 + u32::from(digit);
    digits.iter().fold(0, value)
}

/// The first year of the 100 years that a two-digit year stands for.
///
/// A two-digit year from `93` to `99` is in 1993 to 1999, and one from `00` to
/// `92` is in 2000 to 2092. The IGC approved the file format in March 1995, so
/// no file needs an earlier year.
const FIRST_YEAR: u16 = 1993;

/// Returns the date of a `DDMMYY` field: day, month and two-digit year.
///
/// [`FIRST_YEAR`] gives the century of the year. Returns `None` when a byte is
/// not an ASCII digit or the date does not exist, such as for `000000` or
/// `310224`.
fn parse_date(field: &[u8; 6]) -> Option<Date> {
    let [day, month, year] = [&field[..2], &field[2..4], &field[4..]].map(number::<u8>);
    let year = u16::from(year?);
    let century = if year >= FIRST_YEAR % 100 { 1900 } else { 2000 };
    Date::new(century + year, month?, day?).ok()
}

/// Returns whether a `DDMMYY` field can hold the year of `date`, which is true
/// for the years 1993 to 2092.
///
/// The writers check this before [`write_date()`], because a year outside this
/// range would read back as a different year.
fn has_two_digit_year(date: Date) -> bool {
    (FIRST_YEAR..FIRST_YEAR + 100).contains(&date.year())
}

/// Writes `date` as a `DDMMYY` field.
///
/// It writes only the last two digits of the year. The caller checks
/// [`has_two_digit_year()`] first.
fn write_date(out: &mut impl io::Write, date: Date) -> io::Result<()> {
    let year = date.year() % 100;
    write!(out, "{:02}{:02}{year:02}", date.day(), date.month())
}

/// Returns the time of an `HHMMSS` field, without a fraction of a second.
///
/// Returns `None` when a byte is not an ASCII digit, or when the hour is above
/// 23, the minute above 59 or the second above 59.
fn parse_time(field: &[u8; 6]) -> Option<Time> {
    time_of_digits(&digits(field, &[true; 6])?)
}

/// Returns the time of the six digit values of an `HHMMSS` field, from
/// [`digits()`].
///
/// Returns `None` for the same out-of-range values as [`parse_time()`].
fn time_of_digits(digits: &[u8; 6]) -> Option<Time> {
    let [hour_tens, hour, minute_tens, minute, second_tens, second] = *digits;
    let (hour, minute) = (hour_tens * 10 + hour, minute_tens * 10 + minute);
    Time::new(hour, minute, second_tens * 10 + second).ok()
}

/// Checks that `time` can be written as an `HHMMSS` field.
///
/// Returns [`InvalidRecord::FractionalSecond`] when `time` has a fraction of a
/// second, which the field cannot hold.
fn check_time(time: Time) -> Result<(), InvalidRecord> {
    if time.nanosecond() != 0 {
        return Err(InvalidRecord::FractionalSecond);
    }
    Ok(())
}

/// Checks that raw bytes, which no [`Text`](crate::Text) guards, can be
/// written in a line.
///
/// Returns [`InvalidRecord::ControlBytes`] for a byte below 0x20. Such a byte,
/// for example a CR or an LF, would break the line.
fn check_raw_bytes(bytes: &[u8]) -> Result<(), InvalidRecord> {
    if bytes.iter().any(|&byte| byte < 0x20) {
        return Err(InvalidRecord::ControlBytes);
    }
    Ok(())
}

/// Reads the time and the extensions of a `K` or `N` record.
///
/// `bytes` are the bytes after the record letter. The first 6 bytes are the
/// `HHMMSS` time, and the extensions that `layout` declares follow them.
///
/// Returns [`LineErrorKind::Malformed`] when there are fewer than 6 bytes, the
/// time is not valid or a `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither
/// all digits nor all `?`.
///
/// Extensions that differ in length from `layout` are a
/// [`Violation::ExtensionLengthMismatch`](crate::Violation::ExtensionLengthMismatch),
/// unless `allow_length_mismatch` is true.
fn parse_timed_extensions(
    bytes: &Bytes,
    layout: &Arc<ExtensionRecord>,
    allow_length_mismatch: bool,
) -> Result<(Time, Extensions), LineErrorKind> {
    let time = bytes.first_chunk().and_then(parse_time);
    let time = time.ok_or(LineErrorKind::Malformed)?;
    let extensions = bytes.slice(6..);
    let extensions = Extensions::parse(extensions, layout, allow_length_mismatch)?;
    Ok((time, extensions))
}

/// Writes a `K` or `N` record: the record `letter`, the `HHMMSS` time and the
/// bytes of the extensions, without a line ending.
///
/// Returns [`InvalidRecord::FractionalSecond`] before it writes anything when
/// `time` has a fraction of a second. It does not compare the extensions with
/// the last `J` or `M` record. The [`Writer`](crate::Writer) does that.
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

/// Writes `time` as an `HHMMSS` field.
///
/// It drops a fraction of a second without an error. The caller checks
/// [`check_time()`] first.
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
        // More digits than a `u64` holds still parse when the extra ones are
        // leading zeros.
        assert_eq!(number::<u32>(b"00000000000000000000012"), Some(12));
    }
}
