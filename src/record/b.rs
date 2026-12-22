use std::sync::Arc;
use std::{io, iter};

use bytes::Bytes;

use super::{check_time, digits, time_of_digits, value, write_time};
use crate::{
    ExtensionRecord, Extensions, InvalidRecord, LineErrorKind, Time, Tlc, Violation, WriteError,
};

/// The number of thousandths of a minute in one degree.
const THOUSANDTHS_PER_DEGREE: u32 = 60_000;

/// The number of `TDS` digits that a resolution of one nanosecond holds.
const NANOSECOND_DIGITS: usize = 9;

/// The length in bytes of the basic data of a `B` record, after the record
/// letter.
const BASIC_DATA_LENGTH: usize = 34;

/// The byte of a `B` record line where the extensions start, counted from 1 at
/// the record letter.
///
/// The byte positions of an `I` or `X` record use this count.
pub(crate) const FIRST_EXTENSION_BYTE: u16 = 36;

/// A fix: the position and the altitudes of the aircraft at one time.
///
/// The `B` record ("Fix") holds one fix. A flight recorder writes fixes at a
/// regular interval during the flight. The basic data of a `B` record has fixed
/// byte positions:
///
/// ```text
/// B HHMMSS DDMMmmmN DDDMMmmmE V PPPPP GGGGG
/// ```
///
/// The spaces only make the fields easier to see. The line has no spaces.
///
/// - `HHMMSS` is the [time](field@BRecord::time) in UTC.
/// - `DDMMmmmN` is the [latitude](BRecord::latitude) and `DDDMMmmmE` is the
///   [longitude](BRecord::longitude), both on WGS84. Each has degrees,
///   minutes and thousandths of a minute, and then a hemisphere letter: `N` or
///   `S`, `E` or `W`.
/// - `V` is the [fix validity](BRecord::valid).
/// - `PPPPP` is the [pressure altitude](field@BRecord::pressure_altitude) and
///   `GGGGG` is the [GNSS altitude](field@BRecord::gnss_altitude), both in
///   metres. A negative altitude starts with `-`.
///
/// The [extensions](BRecord::extensions) follow from byte 36 of the line,
/// counted from 1 at the `B`.
///
/// # Two altitudes
///
/// A fix has two altitudes. The pressure altitude comes from a barometric
/// sensor and uses the ICAO standard atmosphere. The GNSS altitude comes from
/// the GNSS receiver and counts from an [altitude datum](crate::AltitudeDatum).
/// The two values of one fix differ, because they come from different sensors
/// and use different datums.
///
/// # More precision
///
/// Some flight recorders write further digits in extensions: `LAD` and `LOD`
/// for the minutes of the latitude and the longitude, `TDS` for the fraction of
/// the second, and `DAP` and `DAG` for the decimals of the pressure altitude
/// and the GNSS altitude. The fields hold the values without these digits.
/// [`BRecord::lat()`], [`BRecord::lon()`], [`BRecord::time()`],
/// [`BRecord::pressure_altitude()`] and [`BRecord::gnss_altitude()`] add them.
///
/// # Examples
///
/// ```
/// use igcfile::{FixAccuracy, Policy, Reader, Record};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let input = b"AXXXABC\r\n\
///     HFDTEDATE:240624,01\r\n\
///     I023638FXA3940LAD\r\n\
///     B1101355206343N00006198WA005870055801245\r\n";
///
/// for line in Reader::new(input.to_vec(), Policy::strict()) {
///     if let Record::B(fix) = line?.record {
///         assert!(fix.valid);
///         assert_eq!((fix.pressure_altitude, fix.gnss_altitude), (587.0, 558.0));
///         assert_eq!(fix.extensions.get::<FixAccuracy>(), Some(12));
///
///         // 52° 6.343' N in the basic data, 52° 6.34345' N with the LAD digits.
///         assert!((fix.latitude - (52.0 + 6.343 / 60.0)).abs() < 1e-12);
///         assert!((fix.lat() - (52.0 + 6.34345 / 60.0)).abs() < 1e-12);
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct BRecord {
    /// The UTC time of the fix, in whole seconds.
    ///
    /// [`BRecord::time()`] adds the fraction of the second of a `TDS` extension.
    /// The [`Line::timestamp`](crate::Line::timestamp) of a fix adds the date.
    pub time: Time,
    /// The latitude in degrees on WGS84, positive to the north and negative to
    /// the south.
    ///
    /// The basic data holds it to a thousandth of a minute.
    /// [`BRecord::lat()`] adds the digits of a `LAD` extension. A latitude of
    /// zero with the letter `S` is `-0.0`, so that it keeps its letter when
    /// the [`Writer`](crate::Writer) writes it.
    ///
    /// The writer rounds to a thousandth of a minute and doesn't adjust the
    /// `LAD` digits, so a more precise value can read back as another
    /// position. [`split_latitude()`] splits such a value into this field and
    /// the `LAD` digits.
    pub latitude: f64,
    /// The longitude in degrees on WGS84, positive to the east and negative to
    /// the west.
    ///
    /// The basic data holds it to a thousandth of a minute.
    /// [`BRecord::lon()`] adds the digits of a `LOD` extension. A longitude of
    /// zero with the letter `W` is `-0.0`, so that it keeps its letter when
    /// the [`Writer`](crate::Writer) writes it.
    ///
    /// The writer rounds to a thousandth of a minute and doesn't adjust the
    /// `LOD` digits, so a more precise value can read back as another
    /// position. [`split_longitude()`] splits such a value into this field and
    /// the `LOD` digits.
    pub longitude: f64,
    /// The fix validity: `true` for a 3D fix (`A`), `false` for a 2D fix or no
    /// GNSS data (`V`).
    ///
    /// A 3D fix has a GNSS altitude. A 2D fix has a position from the GNSS
    /// receiver, but no GNSS altitude.
    ///
    /// Without GNSS data, the specification requires the last position that the
    /// receiver obtained, so a `V` fix can repeat an old position. It also
    /// requires that the flight recorder still records the pressure altitude and
    /// takes the time from its own clock.
    pub valid: bool,
    /// The pressure altitude in metres, against the ICAO standard atmosphere.
    ///
    /// A barometric sensor in the flight recorder measures the air pressure.
    /// The pressure altitude is the altitude that has this pressure in the
    /// standard atmosphere.
    ///
    /// The basic data holds it in whole metres, from -9999 to 99999.
    /// [`BRecord::pressure_altitude()`] adds the decimals of a `DAP` extension.
    /// An altitude of `-0000` is `-0.0`, so that it keeps its sign for the
    /// decimals and when the [`Writer`](crate::Writer) writes it. The writer
    /// rounds to whole metres and rejects a value outside this range with
    /// [`InvalidRecord::Altitude`]. [`split_altitude()`] splits a more precise
    /// altitude into this field and the `DAP` digits.
    pub pressure_altitude: f32,
    /// The GNSS altitude in metres, from the GNSS receiver.
    ///
    /// The specification measures it against the WGS84 ellipsoid. An `ALG`
    /// header can name another datum, see [`AltitudeDatum`](crate::AltitudeDatum).
    /// The value means something only for a 3D fix, see
    /// [fix validity](BRecord::valid). The specification requires an altitude
    /// of zero when the GNSS altitude is not available.
    ///
    /// [`BRecord::gnss_altitude()`] adds the decimals of a `DAG` extension. The
    /// range, the sign of `-0000` and the rounding are the same as for the
    /// [pressure altitude](field@BRecord::pressure_altitude).
    /// [`split_altitude()`] splits a more precise altitude into this field and
    /// the `DAG` digits.
    pub gnss_altitude: f32,
    /// The extensions after the basic data, in the extension layout of the
    /// last `I` record ([`Record::I`](crate::Record::I)) or `X` record
    /// ([`Record::X`](crate::Record::X)).
    pub extensions: Extensions,
}

impl BRecord {
    /// Returns the latitude with the digits of a `LAD` extension.
    ///
    /// The `LAD` digits continue the minutes after the thousandths. A latitude
    /// field of `5206343N` and the `LAD` digits `45` give 52° 6.34345' N. The
    /// digits move the value away from zero, so a southern latitude stays
    /// negative.
    ///
    /// Without a `LAD` value in the [extensions](BRecord::extensions), or when
    /// its bytes are `?`, this returns [`BRecord::latitude`].
    pub fn lat(&self) -> f64 {
        let digits = self.extensions.get_digits(Tlc::LAD);
        with_digits(self.latitude, digits, THOUSANDTHS_PER_DEGREE)
    }

    /// Returns the longitude with the digits of a `LOD` extension.
    ///
    /// The `LOD` digits continue the minutes after the thousandths. A longitude
    /// field of `00006198W` and the `LOD` digit `7` give 0° 6.1987' W. The
    /// digits move the value away from zero, so a western longitude stays
    /// negative.
    ///
    /// Without a `LOD` value in the [extensions](BRecord::extensions), or when
    /// its bytes are `?`, this returns [`BRecord::longitude`].
    pub fn lon(&self) -> f64 {
        let digits = self.extensions.get_digits(Tlc::LOD);
        with_digits(self.longitude, digits, THOUSANDTHS_PER_DEGREE)
    }

    /// Returns the time with the fraction of the second of a `TDS` extension.
    ///
    /// The `TDS` digits are the decimal fraction of the second, so `25` gives
    /// 0.25 seconds. Digits after the ninth are below one nanosecond, and this
    /// method ignores them. The [`Reader`](crate::Reader) dates a fix with
    /// this time.
    ///
    /// Without a `TDS` value in the [extensions](BRecord::extensions), or when
    /// its bytes are `?`, this returns [`BRecord::time`](field@BRecord::time).
    pub fn time(&self) -> Time {
        let Some(digits) = self.extensions.get_digits(Tlc::TDS) else {
            return self.time;
        };
        let digits = digits.iter().chain(iter::repeat(&b'0'));
        let digits = digits.take(NANOSECOND_DIGITS);
        let nanosecond = digits.fold(0, |value, &digit| value * 10 + u32::from(digit - b'0'));
        let time = self.time.with_nanosecond(nanosecond);
        time.expect("nine digits are below a full second")
    }

    /// Returns the pressure altitude in metres with the decimals of a `DAP`
    /// extension.
    ///
    /// An altitude field of `00587` and the `DAP` digits `25` give 587.25
    /// metres. The digits move the value away from zero, so `-0012` and the
    /// digit `5` give -12.5 metres.
    ///
    /// Without a `DAP` value in the [extensions](BRecord::extensions), or when
    /// its bytes are `?`, this returns the whole metres of the
    /// [field](field@BRecord::pressure_altitude).
    pub fn pressure_altitude(&self) -> f64 {
        let digits = self.extensions.get_digits(Tlc::DAP);
        with_digits(self.pressure_altitude.into(), digits, 1)
    }

    /// Returns the GNSS altitude in metres with the decimals of a `DAG`
    /// extension.
    ///
    /// It works like [`BRecord::pressure_altitude()`], with a `DAG` extension
    /// in place of a `DAP` extension. The value means something only for a 3D
    /// fix, see [fix validity](BRecord::valid).
    pub fn gnss_altitude(&self) -> f64 {
        let digits = self.extensions.get_digits(Tlc::DAG);
        with_digits(self.gnss_altitude.into(), digits, 1)
    }

    /// Reads a `B` record from the bytes after the record letter, with the
    /// extensions that `layout` declares.
    ///
    /// Returns [`LineErrorKind::Malformed`] when the basic data doesn't parse
    /// or a `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all digits nor
    /// all `?`. Minutes of 60.000 and extensions that differ in length from
    /// `layout` are violations, unless `policy` allows them.
    pub(crate) fn parse(
        bytes: &Bytes,
        layout: &Arc<ExtensionRecord>,
        policy: BRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        let fields = bytes.get(..BASIC_DATA_LENGTH);
        let record = fields.and_then(parse_fields);
        let record = record.ok_or(LineErrorKind::Malformed)?;
        // The basic data parsed, so `bytes` holds the whole position field.
        if has_uncarried_minutes(&bytes[6..23]) && !policy.allow_uncarried_minutes {
            return Err(LineErrorKind::Policy(Violation::UncarriedMinutes));
        }
        let extensions = bytes.slice(BASIC_DATA_LENGTH..);
        let allow_mismatch = policy.allow_extension_length_mismatch;
        let extensions = Extensions::parse(extensions, layout, allow_mismatch)?;
        Ok(record(extensions))
    }

    /// Writes the `B` record from its record letter to the end of its
    /// extensions.
    ///
    /// It checks the time, the position and the altitudes before it writes
    /// the first byte. A time with a fraction of a second and a latitude,
    /// longitude or altitude out of range are [`InvalidRecord`] errors.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        let position = Position::check(self.latitude, self.longitude)?;
        let pressure_altitude = altitude_field(self.pressure_altitude)?;
        let gnss_altitude = altitude_field(self.gnss_altitude)?;
        out.write_all(b"B")?;
        write_time(out, self.time)?;
        position.write(out)?;
        let validity = if self.valid { b'A' } else { b'V' };
        out.write_all(&[validity])?;
        out.write_all(&pressure_altitude)?;
        out.write_all(&gnss_altitude)?;
        Ok(out.write_all(self.extensions.as_bytes())?)
    }
}

/// The settings of [`Policy`](crate::Policy) that [`BRecord::parse()`] uses.
#[derive(Debug, Clone, Copy)]
pub struct BRecordParsePolicy {
    /// The setting of the same name in [`Policy`](crate::Policy).
    pub allow_extension_length_mismatch: bool,
    /// The setting of the same name in [`Policy`](crate::Policy).
    pub allow_uncarried_minutes: bool,
}

/// Splits a latitude into the latitude of a `B` record and the digits of a
/// `LAD` extension.
///
/// The basic data of a `B` record holds the minutes of a latitude to a
/// thousandth. A `LAD` extension holds `N` more digits of the minutes. This
/// function rounds `degrees` to `N` digits after the thousandths. It returns
/// the latitude to the thousandth and the `N` digits as ASCII bytes.
/// [`BRecord::lat()`] joins the two parts again.
///
/// The function rounds once over all digits, so a carry reaches the
/// thousandths, the minutes and the degrees. With 2 digits, `47.999_999_999`
/// gives `48.0` and `00`. The sign of `degrees` stays, `-0.0` included.
///
/// A value too large to split, NaN and infinity included, comes back
/// unchanged with `N` zero digits. The function doesn't check the range of
/// -90 to 90 degrees. The [`Writer`](crate::Writer) does.
///
/// `N` is at most 8. A larger `N` doesn't compile, because an `f64` holds no
/// meaningful digits beyond the eighth.
///
/// # Examples
///
/// Build a fix with a `LAD` extension of 2 digits:
///
/// ```
/// use std::sync::Arc;
///
/// use igcfile::{BRecord, ExtensionRecord, Extensions, Time, Tlc, split_latitude};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let degrees = 52.0 + 6.34345 / 60.0;
/// let (latitude, digits) = split_latitude::<2>(degrees);
/// assert_eq!(digits, *b"45");
///
/// let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::LAD, 2)])?);
/// let mut extensions = Extensions::builder(layout);
/// extensions.set_bytes(Tlc::LAD, &digits)?;
/// let fix = BRecord {
///     time: Time::new(11, 1, 35)?,
///     latitude,
///     longitude: -0.1033,
///     valid: true,
///     pressure_altitude: 587.0,
///     gnss_altitude: 558.0,
///     extensions: extensions.build()?,
/// };
/// assert!((fix.lat() - degrees).abs() < 1e-12);
/// # Ok(())
/// # }
/// ```
pub fn split_latitude<const N: usize>(degrees: f64) -> (f64, [u8; N]) {
    split_digits(degrees, THOUSANDTHS_PER_DEGREE)
}

/// Splits a longitude into the longitude of a `B` record and the digits of a
/// `LOD` extension.
///
/// It works like [`split_latitude()`], with a `LOD` extension in place of a
/// `LAD` extension. [`BRecord::lon()`] joins the two parts again. The function
/// doesn't check the range of -180 to 180 degrees. The
/// [`Writer`](crate::Writer) does.
///
/// A value too large to split, NaN and infinity included, comes back
/// unchanged with `N` zero digits.
///
/// `N` is at most 8. A larger `N` doesn't compile.
pub fn split_longitude<const N: usize>(degrees: f64) -> (f64, [u8; N]) {
    split_digits(degrees, THOUSANDTHS_PER_DEGREE)
}

/// Splits an altitude in metres into the altitude of a `B` record and the
/// digits of a `DAP` or `DAG` extension.
///
/// The basic data of a `B` record holds an altitude in whole metres. A `DAP`
/// extension holds `N` decimals of the pressure altitude, and a `DAG` extension
/// holds `N` decimals of the GNSS altitude. This function rounds `metres` to
/// `N` decimals. It returns the whole metres and the `N` digits as ASCII bytes.
/// [`BRecord::pressure_altitude()`] and [`BRecord::gnss_altitude()`] join the
/// two parts again.
///
/// The function rounds once over all digits, so a carry reaches the metres.
/// With 1 digit, `599.96` gives `600.0` and `0`. The sign of `metres` stays, so
/// `-0.5` gives `-0.0` and `5`.
///
/// A value too large to split, NaN and infinity included, comes back with `N`
/// zero digits. The function doesn't check the range of -9999 to 99999 metres.
/// The [`Writer`](crate::Writer) does.
///
/// `N` is at most 8. A larger `N` doesn't compile.
///
/// # Examples
///
/// ```
/// use igcfile::split_altitude;
///
/// let (gnss_altitude, digits) = split_altitude::<2>(558.25);
/// assert_eq!((gnss_altitude, digits), (558.0, *b"25"));
/// ```
///
/// [`split_latitude()`] has an example that builds a fix from both parts.
pub fn split_altitude<const N: usize>(metres: f64) -> (f32, [u8; N]) {
    let (metres, digits) = split_digits(metres, 1);
    (metres as f32, digits)
}

/// Splits a value into the part that a field of the basic data holds and the
/// next `N` digits.
///
/// The field holds multiples of `1 / field_units`, such as thousandths of a
/// minute for a value in degrees. The function rounds `value` once to `N`
/// digits after them.
fn split_digits<const N: usize>(value: f64, field_units: u32) -> (f64, [u8; N]) {
    const { assert!(N <= 8, "an `f64` carries no meaningful digits beyond 8") };
    let scale = 10u64.pow(N as u32);
    let units_per_whole = f64::from(field_units) * scale as f64;
    let units = (value.abs() * units_per_whole).round();
    // An `f64` holds every integer up to 2^53, so the digits of `units` are
    // exact. The comparison is false for NaN.
    let exact = units <= 2f64.powi(53);
    if !exact {
        return (value, [b'0'; N]);
    }
    let units = units as u64;
    let digits = ascii_digits(units);
    let value_without_digits = (units / scale) as f64 / f64::from(field_units);
    (value_without_digits.copysign(value), digits)
}

/// Returns the last `N` decimal digits of `number` as ASCII bytes, with leading
/// zeros.
fn ascii_digits<const N: usize>(mut number: u64) -> [u8; N] {
    let mut digits = [b'0'; N];
    for digit in digits.iter_mut().rev() {
        *digit = b'0' + (number % 10) as u8;
        number /= 10;
    }
    digits
}

/// Adds the digits that [`split_digits()`] splits off to `value`, away from
/// zero.
///
/// The `digits` are ASCII digits, as [`Extensions::get_digits()`] returns them.
fn with_digits(value: f64, digits: Option<&[u8]>, field_units: u32) -> f64 {
    let Some(digits) = digits else {
        return value;
    };
    let fraction = digits.iter().rev();
    let fraction = fraction.fold(0.0, |fraction, &digit| {
        (fraction + f64::from(digit - b'0')) / 10.0
    });
    (value.abs() + fraction / f64::from(field_units)).copysign(value)
}

/// Marks the bytes of the basic data that must be digits.
///
/// The hemisphere letters and the fix validity aren't digits. An altitude can
/// start with `-`, which [`parse_fields()`] replaces with `0` before the check.
const BASIC_DATA_DIGITS: [bool; BASIC_DATA_LENGTH] = {
    let mut digits = [true; BASIC_DATA_LENGTH];
    let mut index = 0;
    while index < POSITION_LENGTH {
        digits[6 + index] = POSITION_DIGITS[index];
        index += 1;
    }
    digits[23] = false;
    digits
};

/// Reads the basic data of a `B` record.
///
/// It returns a function that builds the `B` record from its extensions, or
/// `None` when the basic data doesn't parse. This avoids a placeholder for the
/// extensions, which would allocate an empty extension layout for every fix.
fn parse_fields(bytes: &[u8]) -> Option<impl FnOnce(Extensions) -> BRecord> {
    let mut fields: [u8; BASIC_DATA_LENGTH] = bytes.try_into().ok()?;
    let negative_pressure = replace_minus(&mut fields[24]);
    let negative_gnss = replace_minus(&mut fields[29]);
    let digits = digits(&fields, &BASIC_DATA_DIGITS)?;
    let time = time_of_digits(digits.first_chunk()?)?;
    let (latitude, longitude) = position_of_digits(
        fields[6..23].try_into().ok()?,
        digits[6..23].try_into().ok()?,
    )?;
    let valid = match fields[23] {
        b'A' => true,
        b'V' => false,
        _ => return None,
    };
    let pressure_altitude = altitude(&digits[24..29], negative_pressure);
    let gnss_altitude = altitude(&digits[29..], negative_gnss);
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

/// Replaces a `-` with a `0`, so that the digit check accepts it, and returns
/// whether it did.
fn replace_minus(byte: &mut u8) -> bool {
    let minus = *byte == b'-';
    if minus {
        *byte = b'0';
    }
    minus
}

/// The length of a `DDMMmmmNDDDMMmmmE` position field, which `B` and `C`
/// records share.
pub(super) const POSITION_LENGTH: usize = 17;

/// Marks the bytes of a `DDMMmmmNDDDMMmmmE` position field that must be
/// digits.
const POSITION_DIGITS: [bool; POSITION_LENGTH] = {
    let mut digits = [true; POSITION_LENGTH];
    digits[7] = false;
    digits[16] = false;
    digits
};

/// Reads the latitude and longitude of a `DDMMmmmNDDDMMmmmE` position field.
///
/// Minutes of 60.000 count as the next whole degree.
pub(super) fn parse_position(field: &[u8; POSITION_LENGTH]) -> Option<(f64, f64)> {
    position_of_digits(field, &digits(field, &POSITION_DIGITS)?)
}

/// Reads the latitude and longitude of a `DDMMmmmNDDDMMmmmE` position field
/// from its bytes and the digit values of these bytes.
fn position_of_digits(
    field: &[u8; POSITION_LENGTH],
    digits: &[u8; POSITION_LENGTH],
) -> Option<(f64, f64)> {
    let (degrees, minutes) = (value(&digits[..2]), value(&digits[2..7]));
    let latitude = coordinate(degrees, minutes, field[7], b"NS", 90)?;
    let (degrees, minutes) = (value(&digits[8..11]), value(&digits[11..16]));
    let longitude = coordinate(degrees, minutes, field[16], b"EW", 180)?;
    Some((latitude, longitude))
}

/// Whether the latitude or the longitude of a `DDMMmmmNDDDMMmmmE` position
/// field has minutes of 60.000.
///
/// Some flight recorders write these minutes when their rounding doesn't
/// carry into the degrees. See
/// [`Policy::allow_uncarried_minutes()`](crate::Policy::allow_uncarried_minutes).
pub(super) fn has_uncarried_minutes(field: &[u8]) -> bool {
    field[2..7] == *b"60000" || field[11..16] == *b"60000"
}

/// A latitude and longitude that fit a `DDMMmmmNDDDMMmmmE` position field,
/// in thousandths of a minute with their hemisphere letters.
pub(super) struct Position {
    latitude: (u32, u8),
    longitude: (u32, u8),
}

impl Position {
    /// Rounds a latitude and longitude in degrees to thousandths of a minute.
    ///
    /// A value that isn't finite, or that is beyond 90 or 180 degrees after
    /// rounding, is [`InvalidRecord::Latitude`] or
    /// [`InvalidRecord::Longitude`].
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

    /// Writes the position field.
    pub(super) fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        write_coordinate(out, self.latitude, 2)?;
        write_coordinate(out, self.longitude, 3)
    }
}

/// Converts the degrees, the minutes in thousandths and the hemisphere letter
/// of a coordinate to degrees, negative for the second letter of
/// `hemispheres`.
///
/// Minutes of 60.000 count as the next whole degree. It returns `None` for
/// more minutes, for a value beyond `max_degrees` and for any other letter.
fn coordinate(
    degrees: u32,
    minutes: u32,
    hemisphere: u8,
    hemispheres: &[u8; 2],
    max_degrees: u32,
) -> Option<f64> {
    if minutes > THOUSANDTHS_PER_DEGREE {
        return None;
    }
    let thousandths = degrees * THOUSANDTHS_PER_DEGREE + minutes;
    if thousandths > max_degrees * THOUSANDTHS_PER_DEGREE {
        return None;
    }
    let degrees = f64::from(thousandths) / f64::from(THOUSANDTHS_PER_DEGREE);
    let [positive, negative] = *hemispheres;
    match hemisphere {
        letter if letter == positive => Some(degrees),
        letter if letter == negative => Some(-degrees),
        _ => None,
    }
}

/// Converts the digit values of a 5-byte altitude field to metres, negative
/// after a `-`.
///
/// An `f32` holds every number of 5 digits exactly, and `-0.0` for `-0000`.
fn altitude(digits: &[u8], negative: bool) -> f32 {
    let metres = value(digits) as f32;
    if negative { -metres } else { metres }
}

/// Rounds an altitude to whole metres and returns its 5-byte field.
///
/// The sign bit decides about the `-`, so `-0.0` gives `-0000`. The reader
/// reads this field as `-0.0`, and this keeps the sign on writing.
///
/// A value that isn't finite, or that is outside -9999 to 99999 metres after
/// rounding, is [`InvalidRecord::Altitude`].
fn altitude_field(altitude: f32) -> Result<[u8; 5], InvalidRecord> {
    let negative = altitude.is_sign_negative();
    let max = if negative { 9_999.0 } else { 99_999.0 };
    let metres = altitude.abs().round();
    // The comparison is false for NaN.
    let in_range = metres <= max;
    if !in_range {
        return Err(InvalidRecord::Altitude);
    }
    let mut field = ascii_digits(metres as u64);
    if negative {
        field[0] = b'-';
    }
    Ok(field)
}

/// Rounds the absolute value of `degrees` once to thousandths of a minute.
///
/// It returns `None` for a value that isn't finite or that is beyond
/// `max_degrees` after rounding.
fn thousandths_of_minute(degrees: f64, max_degrees: u32) -> Option<u32> {
    let thousandths = (degrees.abs() * f64::from(THOUSANDTHS_PER_DEGREE)).round();
    let max = max_degrees * THOUSANDTHS_PER_DEGREE;
    // The comparison is false for NaN.
    (thousandths <= f64::from(max)).then_some(thousandths as u32)
}

/// Selects the hemisphere letter for `degrees`: the second letter of
/// `hemispheres` for a negative value, the first for any other value.
///
/// The sign bit decides, so `-0.0` gets the second letter. The reader reads a
/// zero with `S` or `W` as `-0.0`, and this keeps the letter on writing.
fn hemisphere(degrees: f64, hemispheres: &[u8; 2]) -> u8 {
    let [positive, negative] = *hemispheres;
    if degrees.is_sign_negative() {
        negative
    } else {
        positive
    }
}

/// Writes a coordinate as degrees with `degree_digits` digits, minutes in
/// thousandths with 5 digits and the hemisphere letter.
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
