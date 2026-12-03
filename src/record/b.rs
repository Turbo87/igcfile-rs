use std::sync::Arc;
use std::{io, iter};

use bytes::Bytes;

use super::{check_time, number, parse_time, write_time};
use crate::{
    ExtensionRecord, Extensions, InvalidRecord, LineErrorKind, Time, Tlc, Violation, WriteError,
};

/// The number of thousandths of a minute in a degree.
const THOUSANDTHS_PER_DEGREE: u32 = 60_000;

/// The number of digits of a fraction of a second that nanoseconds hold.
const NANOSECOND_DIGITS: usize = 9;

/// The number of bytes of the fixed fields after the record letter.
const FIXED_FIELDS_LENGTH: usize = 34;

/// The 1-based byte where the extensions of a B record start.
pub(crate) const FIRST_EXTENSION_BYTE: u16 = 36;

/// The lowest altitude that the 5 bytes of an altitude field hold.
const MIN_ALTITUDE: i16 = -9999;

/// The B record, which holds a fix.
#[derive(Debug, Clone, PartialEq)]
pub struct BRecord {
    /// The UTC time of the fix, without the fraction of a second of a TDS
    /// extension.
    pub time: Time,
    /// The latitude in degrees, positive to the north, without the digits of a
    /// LAD extension.
    pub latitude: f64,
    /// The longitude in degrees, positive to the east, without the digits of a
    /// LOD extension.
    pub longitude: f64,
    /// Whether the fix is a 3D fix, written as `A`, rather than a 2D fix or no
    /// GNSS data, written as `V`.
    pub valid: bool,
    /// The pressure altitude in metres against the ICAO standard atmosphere.
    pub pressure_altitude: i16,
    /// The GNSS altitude in metres against the datum of the ALG header.
    pub gnss_altitude: i16,
    /// The bytes after the fixed fields, which the last I record declares.
    pub extensions: Extensions,
}

impl BRecord {
    /// The latitude with the digits of the LAD extension after the thousandths
    /// of a minute.
    pub fn lat(&self) -> f64 {
        with_digits(self.latitude, self.extensions.get_bytes(Tlc::LAD))
    }

    /// The longitude with the digits of the LOD extension after the
    /// thousandths of a minute.
    pub fn lon(&self) -> f64 {
        with_digits(self.longitude, self.extensions.get_bytes(Tlc::LOD))
    }

    /// The time with the digits of the TDS extension as the fraction of the
    /// second. Digits beyond the ninth are below a nanosecond and don't count.
    pub fn time(&self) -> Time {
        let Some(digits) = self.extensions.get_bytes(Tlc::TDS) else {
            return self.time;
        };
        let digits = digits.iter().chain(iter::repeat(&b'0'));
        let digits = digits.take(NANOSECOND_DIGITS);
        let nanosecond = digits.fold(0, |value, &digit| value * 10 + u32::from(digit - b'0'));
        let time = self.time.with_nanosecond(nanosecond);
        time.expect("nine digits are below a full second")
    }

    /// The B record read from the bytes after the record letter, with the
    /// extensions that `declaration` declares.
    pub(crate) fn parse(
        bytes: &Bytes,
        declaration: &Arc<ExtensionRecord>,
        policy: BRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        let fields = bytes.get(..FIXED_FIELDS_LENGTH);
        let record = fields.and_then(parse_fields);
        let record = record.ok_or(LineErrorKind::Malformed)?;
        if has_uncarried_minutes(&bytes[6..23]) && !policy.allow_uncarried_minutes {
            return Err(LineErrorKind::Policy(Violation::UncarriedMinutes));
        }
        let extensions = bytes.slice(FIXED_FIELDS_LENGTH..);
        let allow_mismatch = policy.allow_extension_length_mismatch;
        let extensions = Extensions::parse(extensions, declaration, allow_mismatch)?;
        Ok(record(extensions))
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        let position = Position::check(self.latitude, self.longitude)?;
        if self.pressure_altitude < MIN_ALTITUDE || self.gnss_altitude < MIN_ALTITUDE {
            return Err(InvalidRecord::Altitude.into());
        }
        out.write_all(b"B")?;
        write_time(out, self.time)?;
        position.write(out)?;
        let validity = if self.valid { 'A' } else { 'V' };
        let (pressure, gnss) = (self.pressure_altitude, self.gnss_altitude);
        write!(out, "{validity}{pressure:05}{gnss:05}")?;
        Ok(out.write_all(self.extensions.as_bytes())?)
    }
}

/// The deviations from the specification that [`BRecord::parse()`] accepts.
#[derive(Debug, Clone, Copy)]
pub struct BRecordParsePolicy {
    pub allow_extension_length_mismatch: bool,
    pub allow_uncarried_minutes: bool,
}

/// The latitude without the digits after the thousandths of a minute and those
/// `N` digits, for building a fix with a LAD extension.
///
/// It rounds once over all digits, so a carry reaches the degrees. A value too
/// large to split, NaN included, comes back unchanged with zero digits.
pub fn split_latitude<const N: usize>(degrees: f64) -> (f64, [u8; N]) {
    split_coordinate(degrees)
}

/// The longitude without the digits after the thousandths of a minute and those
/// `N` digits, for building a fix with a LOD extension.
///
/// It rounds once over all digits, so a carry reaches the degrees. A value too
/// large to split, NaN included, comes back unchanged with zero digits.
pub fn split_longitude<const N: usize>(degrees: f64) -> (f64, [u8; N]) {
    split_coordinate(degrees)
}

fn split_coordinate<const N: usize>(degrees: f64) -> (f64, [u8; N]) {
    const { assert!(N <= 8, "an `f64` carries no meaningful digits beyond 8") };
    let scale = 10u64.pow(N as u32);
    let units_per_degree = f64::from(THOUSANDTHS_PER_DEGREE) * scale as f64;
    let units = (degrees.abs() * units_per_degree).round();
    // Integers up to 2^53 are exact. The comparison is false for NaN.
    let exact = units <= 2f64.powi(53);
    if !exact {
        return (degrees, [b'0'; N]);
    }
    let units = units as u64;
    let mut rest = units % scale;
    let mut digits = [b'0'; N];
    for digit in digits.iter_mut().rev() {
        *digit = b'0' + (rest % 10) as u8;
        rest /= 10;
    }
    let thousandths = (units / scale) as f64;
    let degrees_without_digits = thousandths / f64::from(THOUSANDTHS_PER_DEGREE);
    (degrees_without_digits.copysign(degrees), digits)
}

/// The degrees with `digits` after their thousandths of a minute, away from
/// zero.
fn with_digits(degrees: f64, digits: Option<&[u8]>) -> f64 {
    let Some(digits) = digits else {
        return degrees;
    };
    let fraction = digits.iter().rev();
    let fraction = fraction.fold(0.0, |fraction, &digit| {
        (fraction + f64::from(digit - b'0')) / 10.0
    });
    let offset = fraction / f64::from(THOUSANDTHS_PER_DEGREE);
    (degrees.abs() + offset).copysign(degrees)
}

/// The B record of the fixed fields once it gets its extensions.
fn parse_fields(bytes: &[u8]) -> Option<impl FnOnce(Extensions) -> BRecord> {
    let fields: &[u8; FIXED_FIELDS_LENGTH] = bytes.try_into().ok()?;
    let time = parse_time(fields.first_chunk()?)?;
    let (latitude, longitude) = parse_position(fields[6..23].try_into().ok()?)?;
    let valid = match fields[23] {
        b'A' => true,
        b'V' => false,
        _ => return None,
    };
    let pressure_altitude = altitude(&fields[24..29])?;
    let gnss_altitude = altitude(&fields[29..])?;
    Some(move |extensions| BRecord {
        time,
        latitude,
        longitude,
        valid,
        pressure_altitude,
        gnss_altitude,
        extensions,
    })
}

/// The length of a `DDMMmmmNDDDMMmmmE` field.
pub(super) const POSITION_LENGTH: usize = 17;

/// The latitude and longitude of a `DDMMmmmNDDDMMmmmE` field, where minutes of
/// `60000` count as the next whole degree.
pub(super) fn parse_position(field: &[u8; POSITION_LENGTH]) -> Option<(f64, f64)> {
    let latitude = coordinate(&field[..8], b"NS", 90)?;
    Some((latitude, coordinate(&field[8..], b"EW", 180)?))
}

/// Whether the latitude or longitude of a `DDMMmmmNDDDMMmmmE` field has minutes
/// of `60000`, which some recorders write when rounding doesn't carry into the
/// degrees.
pub(super) fn has_uncarried_minutes(field: &[u8]) -> bool {
    field[2..7] == *b"60000" || field[11..16] == *b"60000"
}

/// A latitude and longitude checked for writing as a `DDMMmmmNDDDMMmmmE`
/// field, in thousandths of a minute with their hemisphere letters.
pub(super) struct Position {
    latitude: (u32, u8),
    longitude: (u32, u8),
}

impl Position {
    pub(super) fn check(latitude: f64, longitude: f64) -> Result<Position, InvalidRecord> {
        let thousandths = thousandths_of_minute(latitude, 90).ok_or(InvalidRecord::Latitude)?;
        let latitude = (thousandths, hemisphere(latitude, b"NS"));
        let thousandths = thousandths_of_minute(longitude, 180).ok_or(InvalidRecord::Longitude)?;
        let longitude = (thousandths, hemisphere(longitude, b"EW"));
        Ok(Position {
            latitude,
            longitude,
        })
    }

    pub(super) fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        write_coordinate(out, self.latitude, 2)?;
        write_coordinate(out, self.longitude, 3)
    }
}

/// The degrees of a `DDMMmmm` or `DDDMMmmm` field and its hemisphere letter,
/// negative for the second of `hemispheres`, unless they exceed `max_degrees`.
/// Minutes of `60000` count as the next whole degree.
fn coordinate(field: &[u8], hemispheres: &[u8; 2], max_degrees: u32) -> Option<f64> {
    let (hemisphere, digits) = field.split_last()?;
    let (degrees, minutes) = digits.split_at(digits.len() - 5);
    let minutes: u32 = number(minutes)?;
    if minutes > THOUSANDTHS_PER_DEGREE {
        return None;
    }
    let thousandths = number::<u32>(degrees)? * THOUSANDTHS_PER_DEGREE + minutes;
    if thousandths > max_degrees * THOUSANDTHS_PER_DEGREE {
        return None;
    }
    let degrees = f64::from(thousandths) / f64::from(THOUSANDTHS_PER_DEGREE);
    let [positive, negative] = *hemispheres;
    match *hemisphere {
        letter if letter == positive => Some(degrees),
        letter if letter == negative => Some(-degrees),
        _ => None,
    }
}

/// The altitude of 5 digits, or of a `-` and 4 digits.
fn altitude(field: &[u8]) -> Option<i16> {
    match field {
        [b'-', digits @ ..] => number::<i16>(digits).map(|metres| -metres),
        digits => number(digits),
    }
}

/// The absolute value of `degrees` rounded once to thousandths of a minute,
/// unless it isn't finite or exceeds `max_degrees`.
fn thousandths_of_minute(degrees: f64, max_degrees: u32) -> Option<u32> {
    let thousandths = (degrees.abs() * f64::from(THOUSANDTHS_PER_DEGREE)).round();
    let max = max_degrees * THOUSANDTHS_PER_DEGREE;
    // The comparison is false for NaN.
    (thousandths <= f64::from(max)).then_some(thousandths as u32)
}

/// The letter of `hemispheres` for `degrees`, the second for a negative value.
/// A negative zero, which the reader reads from an `S` or `W`, keeps its letter.
fn hemisphere(degrees: f64, hemispheres: &[u8; 2]) -> u8 {
    let [positive, negative] = *hemispheres;
    if degrees.is_sign_negative() {
        negative
    } else {
        positive
    }
}

fn write_coordinate(
    out: &mut impl io::Write,
    (thousandths, hemisphere): (u32, u8),
    degree_digits: usize,
) -> io::Result<()> {
    let degrees = thousandths / THOUSANDTHS_PER_DEGREE;
    let minutes = thousandths % THOUSANDTHS_PER_DEGREE;
    write!(out, "{degrees:0degree_digits$}{minutes:05}")?;
    out.write_all(&[hemisphere])
}
