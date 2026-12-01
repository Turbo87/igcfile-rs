use std::io;

use super::number;
use crate::{InvalidRecord, LineErrorKind, Time, WriteError};

/// The number of thousandths of a minute in a degree.
const THOUSANDTHS_PER_DEGREE: u32 = 60_000;

/// The 1-based byte where the extensions of a B record start.
pub(crate) const FIRST_EXTENSION_BYTE: u16 = 36;

/// The lowest altitude that the 5 bytes of an altitude field hold.
const MIN_ALTITUDE: i16 = -9999;

/// The B record, which holds a fix.
#[derive(Debug, Clone, PartialEq)]
pub struct BRecord {
    /// The UTC time of the fix, without the fraction of a second.
    pub time: Time,
    /// The latitude in degrees, positive to the north.
    pub latitude: f64,
    /// The longitude in degrees, positive to the east.
    pub longitude: f64,
    /// Whether the fix is a 3D fix, written as `A`, rather than a 2D fix or no
    /// GNSS data, written as `V`.
    pub valid: bool,
    /// The pressure altitude in metres against the ICAO standard atmosphere.
    pub pressure_altitude: i16,
    /// The GNSS altitude in metres against the datum of the ALG header.
    pub gnss_altitude: i16,
}

impl BRecord {
    /// The B record read from the bytes after the record letter.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, LineErrorKind> {
        parse_fields(bytes).ok_or(LineErrorKind::Malformed)
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        if self.time.nanosecond() != 0 {
            return Err(InvalidRecord::FractionalSecond.into());
        }
        let latitude = thousandths_of_minute(self.latitude, 90);
        let latitude = latitude.ok_or(InvalidRecord::Latitude)?;
        let longitude = thousandths_of_minute(self.longitude, 180);
        let longitude = longitude.ok_or(InvalidRecord::Longitude)?;
        if self.pressure_altitude < MIN_ALTITUDE || self.gnss_altitude < MIN_ALTITUDE {
            return Err(InvalidRecord::Altitude.into());
        }
        let time = self.time;
        let (hour, minute, second) = (time.hour(), time.minute(), time.second());
        write!(out, "B{hour:02}{minute:02}{second:02}")?;
        write_coordinate(out, latitude, 2, hemisphere(self.latitude, b"NS"))?;
        write_coordinate(out, longitude, 3, hemisphere(self.longitude, b"EW"))?;
        let validity = if self.valid { 'A' } else { 'V' };
        let (pressure, gnss) = (self.pressure_altitude, self.gnss_altitude);
        Ok(write!(out, "{validity}{pressure:05}{gnss:05}")?)
    }
}

fn parse_fields(bytes: &[u8]) -> Option<BRecord> {
    let fields: &[u8; 34] = bytes.try_into().ok()?;
    let [hour, minute, second] = [&fields[..2], &fields[2..4], &fields[4..6]].map(number);
    let time = Time::new(hour?, minute?, second?).ok()?;
    let valid = match fields[23] {
        b'A' => true,
        b'V' => false,
        _ => return None,
    };
    Some(BRecord {
        time,
        latitude: coordinate(&fields[6..14], b"NS", 90)?,
        longitude: coordinate(&fields[14..23], b"EW", 180)?,
        valid,
        pressure_altitude: altitude(&fields[24..29])?,
        gnss_altitude: altitude(&fields[29..])?,
    })
}

/// The degrees of a `DDMMmmm` or `DDDMMmmm` field and its hemisphere letter,
/// negative for the second of `hemispheres`, unless they exceed `max_degrees`.
fn coordinate(field: &[u8], hemispheres: &[u8; 2], max_degrees: u32) -> Option<f64> {
    let (hemisphere, digits) = field.split_last()?;
    let (degrees, minutes) = digits.split_at(digits.len() - 5);
    let minutes: u32 = number(minutes)?;
    if minutes >= THOUSANDTHS_PER_DEGREE {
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
    thousandths: u32,
    degree_digits: usize,
    hemisphere: u8,
) -> io::Result<()> {
    let degrees = thousandths / THOUSANDTHS_PER_DEGREE;
    let minutes = thousandths % THOUSANDTHS_PER_DEGREE;
    write!(out, "{degrees:0degree_digits$}{minutes:05}")?;
    out.write_all(&[hemisphere])
}
