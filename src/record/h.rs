use std::io;

use bytes::Bytes;

use super::{has_two_digit_year, number, parse_date, write_date};
use crate::{Date, InvalidRecord, LineErrorKind, Text, Tlc, Violation, WriteError};

/// A header value of the file, such as the pilot or the date of the flight.
///
/// The `H` record ("File header") holds one header value. The `H` records come
/// before the first [fix](crate::BRecord). A header line looks like this:
///
/// ```text
/// HFPLTPILOT:John Doe
/// ```
///
/// - `F` is the [source](HSource) of the value.
/// - `PLT` is the [TLC](crate::Tlc) of the header, which [`HValue::code()`]
///   returns.
/// - `PILOT` is the [friendly name](HRecord::friendly_name), which ends at the
///   first `:`.
/// - `John Doe` is the [value](HValue).
///
/// The [`Reader`](crate::Reader) parses the value of each known TLC into its
/// own [`HValue`] variant. The [`Policy`](crate::Policy) decides whether the
/// reader accepts a
/// [nonstandard source](crate::Violation::NonstandardHRecordSource) or a
/// [value that doesn't parse](crate::Violation::UnparsableKnownHeader), such as
/// a [flight date](FlightDate) that isn't a date.
///
/// The [`Writer`](crate::Writer) rejects some `H` records that wouldn't read
/// back as the same record, such as a friendly name with a `:`, with an
/// [`InvalidRecord`] error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HRecord {
    /// The source of the header value.
    pub source: HSource,
    /// The name between the TLC and the `:`, such as `PILOT` in
    /// `HFPLTPILOT:John Doe`.
    ///
    /// Without a friendly name, the reader reads the text before the first
    /// `:` of the value as the friendly name. So a value with a `:` needs a
    /// friendly name to read back the same. The friendly name itself can't
    /// hold a `:`, and the writer rejects it with
    /// [`InvalidRecord::FriendlyNameWithColon`].
    pub friendly_name: Option<Text>,
    /// The header value, which also gives the TLC of the header.
    pub value: HValue,
}

impl HRecord {
    /// Creates an `H` record from its parts.
    pub fn new(source: HSource, friendly_name: Option<Text>, value: HValue) -> HRecord {
        HRecord {
            source,
            friendly_name,
            value,
        }
    }

    /// Reads an `H` record from the bytes after the record letter.
    ///
    /// A line without a valid source letter and TLC is
    /// [`LineErrorKind::Malformed`]. A nonstandard source and a known value
    /// that doesn't parse are violations, unless `policy` allows them.
    pub(crate) fn parse(bytes: &Bytes, policy: HRecordParsePolicy) -> Result<Self, LineErrorKind> {
        let (source, friendly_name, code, text) =
            parse_fields(bytes).ok_or(LineErrorKind::Malformed)?;
        if matches!(source, HSource::Nonstandard(_)) && !policy.allow_nonstandard_source {
            return Err(LineErrorKind::Policy(Violation::NonstandardHRecordSource));
        }
        let value = match HValue::parse(code, text) {
            Ok(value) => value,
            Err(text) if policy.allow_unparsable_known_headers => HValue::other(code, text),
            Err(_) => return Err(LineErrorKind::Policy(Violation::UnparsableKnownHeader)),
        };
        Ok(HRecord::new(source, friendly_name, value))
    }

    /// Returns the value of a header that holds a name, from the bytes after
    /// the record letter, or `None` for any other line.
    pub(crate) fn name_field(bytes: &Bytes) -> Option<Text> {
        let (_, _, code, text) = parse_fields(bytes)?;
        match code.as_bytes() {
            b"PLT" | b"OOI" | b"GTY" | b"FTY" | b"CLB" | b"SIT" => Some(text),
            // Crew members count from 2, because the pilot is the first one.
            [b'C', b'M', b'2'..=b'9'] => Some(text),
            _ => None,
        }
    }

    /// Writes the `H` record from its record letter to the end of its value.
    ///
    /// It checks the source, the friendly name and the value before it writes
    /// the first byte.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        // A source that reads back as another variant, such as
        // `Nonstandard(b'F')`, or not at all, fails this check.
        let source = self.source.as_byte();
        if HSource::from_byte(source) != Some(self.source) {
            return Err(InvalidRecord::HRecordSource.into());
        }
        let friendly_name = self.friendly_name.as_ref().map(Text::as_bytes);
        if friendly_name.is_some_and(|name| name.contains(&b':')) {
            return Err(InvalidRecord::FriendlyNameWithColon.into());
        }
        self.value.check()?;
        out.write_all(&[b'H', source])?;
        out.write_all(self.value.code().as_bytes())?;
        if let Some(friendly_name) = friendly_name {
            out.write_all(friendly_name)?;
            out.write_all(b":")?;
        }
        Ok(self.value.write(out)?)
    }
}

/// The settings of [`Policy`](crate::Policy) that [`HRecord::parse()`] uses.
#[derive(Debug, Clone, Copy)]
pub struct HRecordParsePolicy {
    /// The setting `allow_nonstandard_h_record_source` of
    /// [`Policy`](crate::Policy).
    pub allow_nonstandard_source: bool,
    /// The setting of the same name in [`Policy`](crate::Policy).
    pub allow_unparsable_known_headers: bool,
}

/// The source of an `H` record value: the letter after the `H`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HSource {
    /// The flight recorder, written as `F`.
    FlightRecorder,
    /// A source other than the flight recorder, such as an official observer,
    /// written as `O`.
    Other,
    /// An uppercase letter other than `F` and `O`, such as the `P` in
    /// `HPCM2Crew2:`.
    ///
    /// The reader accepts it only when the policy allows it, see
    /// [`Policy::allow_nonstandard_h_record_source()`][allow]. The writer
    /// rejects a `Nonstandard` source that is `F`, `O` or not an uppercase
    /// letter, with [`InvalidRecord::HRecordSource`].
    ///
    /// [allow]: crate::Policy::allow_nonstandard_h_record_source
    Nonstandard(u8),
}

impl HSource {
    /// Reads the source from its letter, or returns `None` for a byte that
    /// isn't an uppercase letter.
    fn from_byte(byte: u8) -> Option<HSource> {
        match byte {
            b'F' => Some(HSource::FlightRecorder),
            b'O' => Some(HSource::Other),
            b'A'..=b'Z' => Some(HSource::Nonstandard(byte)),
            _ => None,
        }
    }

    /// Returns the letter of the source.
    fn as_byte(self) -> u8 {
        match self {
            HSource::FlightRecorder => b'F',
            HSource::Other => b'O',
            HSource::Nonstandard(byte) => byte,
        }
    }
}

/// The value of an `H` record, with a variant for each header [TLC](crate::Tlc)
/// that this crate knows.
///
/// Most variants hold the value as [`Text`]. The `DTE`, `TZN`, `FXA` and `ALG`
/// variants hold a typed value. A TLC without a variant of its own, such as
/// `FSP` or `CM3`, gives [`HValue::Other`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HValue {
    /// `DTE`, the date of the flight and the flight number.
    FlightDate(FlightDate),
    /// `TZN`, the offset from UTC to local time in minutes.
    ///
    /// The line holds the offset in hours with up to 2 decimals and an
    /// optional `-`, such as `-5.5` for -330 minutes. A `+` doesn't parse. The
    /// offset is a multiple of 15 minutes. Other offsets don't parse, and the
    /// writer rejects them with [`InvalidRecord::TimeZoneOffset`].
    TimeZoneOffset(i16),
    /// `FXA`, the fix accuracy in metres, written with at least 3 digits.
    FixAccuracy(u16),
    /// `ALG`, the datum of the GNSS altitude.
    AltitudeDatum(AltitudeDatum),
    /// `PLT`, the pilot in charge.
    Pilot(Text),
    /// `CM2`, the second crew member.
    SecondCrewMember(Text),
    /// `GTY`, the glider type.
    GliderType(Text),
    /// `GID`, the glider registration.
    GliderId(Text),
    /// `CID`, the competition ID.
    CompetitionId(Text),
    /// `CCL`, the competition class.
    CompetitionClass(Text),
    /// `FTY`, the type of the flight recorder.
    RecorderType(Text),
    /// `RFW`, the firmware version of the flight recorder.
    FirmwareVersion(Text),
    /// `RHW`, the hardware version of the flight recorder.
    HardwareVersion(Text),
    /// `GPS`, the GNSS receiver.
    GnssReceiver(Text),
    /// `PRS`, the sensor of the pressure altitude.
    PressureSensor(Text),
    /// `FRS`, the security of the flight recorder, which is OK or suspect.
    ///
    /// `HFFRSSECURITY OK` has no `:`, so this text holds `SECURITY OK`. In
    /// `HFFRSSECURITY SUSPECT:reason`, the
    /// [friendly name](HRecord::friendly_name) holds `SECURITY SUSPECT`, and
    /// this text holds the reason.
    RecorderSecurity(Text),
    /// `MOP`, the means of propulsion sensor.
    ///
    /// The specification numbers further sensors `MOP2`, `MOP3` and so on, and
    /// uses the TLCs `MP2`, `MP3` and so on for their extensions. The reader
    /// reads `HFMOP2SENSOR:` as this variant with the
    /// [friendly name](HRecord::friendly_name) `2SENSOR`.
    PropulsionSensor(Text),
    /// `DTM`, the geodetic datum of the latitude and longitude.
    GeodeticDatum(Text),
    /// `ALP`, the datum of the pressure altitude.
    PressureAltitudeDatum(Text),
    /// A TLC without a variant of its own.
    ///
    /// The reader also gives this variant for a `DTE`, `TZN` or `FXA` value that
    /// doesn't parse, when
    /// [`Policy::allow_unparsable_known_headers()`](crate::Policy::allow_unparsable_known_headers)
    /// allows it.
    Other {
        /// The TLC of the header.
        code: Tlc,
        /// The value after the TLC and the friendly name.
        text: Text,
    },
}

impl HValue {
    /// Creates an [`HValue::Other`].
    ///
    /// It doesn't check `code`. When `code` has a variant of its own, the
    /// value reads back as that variant if `text` parses.
    pub fn other(code: Tlc, text: Text) -> HValue {
        HValue::Other { code, text }
    }

    /// Returns the TLC of the header that holds this value.
    pub fn code(&self) -> Tlc {
        match self {
            HValue::FlightDate(_) => Tlc::DTE,
            HValue::TimeZoneOffset(_) => Tlc::TZN,
            HValue::FixAccuracy(_) => Tlc::FXA,
            HValue::AltitudeDatum(_) => Tlc::ALG,
            HValue::Pilot(_) => Tlc::PLT,
            HValue::SecondCrewMember(_) => Tlc::CM2,
            HValue::GliderType(_) => Tlc::GTY,
            HValue::GliderId(_) => Tlc::GID,
            HValue::CompetitionId(_) => Tlc::CID,
            HValue::CompetitionClass(_) => Tlc::CCL,
            HValue::RecorderType(_) => Tlc::FTY,
            HValue::FirmwareVersion(_) => Tlc::RFW,
            HValue::HardwareVersion(_) => Tlc::RHW,
            HValue::GnssReceiver(_) => Tlc::GPS,
            HValue::PressureSensor(_) => Tlc::PRS,
            HValue::RecorderSecurity(_) => Tlc::FRS,
            HValue::PropulsionSensor(_) => Tlc::MOP,
            HValue::GeodeticDatum(_) => Tlc::DTM,
            HValue::PressureAltitudeDatum(_) => Tlc::ALP,
            HValue::Other { code, .. } => *code,
        }
    }

    /// Returns the text of a variant that holds [`Text`], [`HValue::Other`]
    /// included.
    ///
    /// It returns `None` for the `DTE`, `TZN`, `FXA` and `ALG` variants, even
    /// when the `ALG` value is an [`AltitudeDatum::Other`] that holds text.
    pub fn text(&self) -> Option<&Text> {
        match self {
            HValue::Pilot(text)
            | HValue::SecondCrewMember(text)
            | HValue::GliderType(text)
            | HValue::GliderId(text)
            | HValue::CompetitionId(text)
            | HValue::CompetitionClass(text)
            | HValue::RecorderType(text)
            | HValue::FirmwareVersion(text)
            | HValue::HardwareVersion(text)
            | HValue::GnssReceiver(text)
            | HValue::PressureSensor(text)
            | HValue::RecorderSecurity(text)
            | HValue::PropulsionSensor(text)
            | HValue::GeodeticDatum(text)
            | HValue::PressureAltitudeDatum(text)
            | HValue::Other { text, .. } => Some(text),
            HValue::FlightDate(_)
            | HValue::TimeZoneOffset(_)
            | HValue::FixAccuracy(_)
            | HValue::AltitudeDatum(_) => None,
        }
    }

    /// Reads the variant for `code` from `text`, or returns `text` when it
    /// doesn't parse.
    ///
    /// Trailing spaces don't count for `DTE`, `TZN` and `FXA`.
    fn parse(code: Tlc, text: Text) -> Result<HValue, Text> {
        let trimmed = text.as_bytes().trim_ascii_end();
        let value = match code {
            Tlc::DTE => FlightDate::parse(trimmed).map(HValue::FlightDate),
            Tlc::TZN => parse_time_zone_offset(trimmed).map(HValue::TimeZoneOffset),
            Tlc::FXA => number(trimmed).map(HValue::FixAccuracy),
            _ => return Ok(HValue::from_text(code, text)),
        };
        value.ok_or(text)
    }

    /// Returns the variant for a `code` whose value can be any text.
    fn from_text(code: Tlc, text: Text) -> HValue {
        match code {
            Tlc::ALG => HValue::AltitudeDatum(AltitudeDatum::from_text(text)),
            Tlc::PLT => HValue::Pilot(text),
            Tlc::CM2 => HValue::SecondCrewMember(text),
            Tlc::GTY => HValue::GliderType(text),
            Tlc::GID => HValue::GliderId(text),
            Tlc::CID => HValue::CompetitionId(text),
            Tlc::CCL => HValue::CompetitionClass(text),
            Tlc::FTY => HValue::RecorderType(text),
            Tlc::RFW => HValue::FirmwareVersion(text),
            Tlc::RHW => HValue::HardwareVersion(text),
            Tlc::GPS => HValue::GnssReceiver(text),
            Tlc::PRS => HValue::PressureSensor(text),
            Tlc::FRS => HValue::RecorderSecurity(text),
            Tlc::MOP => HValue::PropulsionSensor(text),
            Tlc::DTM => HValue::GeodeticDatum(text),
            Tlc::ALP => HValue::PressureAltitudeDatum(text),
            code => HValue::other(code, text),
        }
    }

    /// Checks that the line can hold the flight date or the time zone offset.
    ///
    /// Every other value passes. The errors are [`InvalidRecord::FlightDateYear`],
    /// [`InvalidRecord::FlightNumber`] and [`InvalidRecord::TimeZoneOffset`].
    fn check(&self) -> Result<(), InvalidRecord> {
        match self {
            HValue::FlightDate(flight_date) => flight_date.check(),
            HValue::TimeZoneOffset(minutes) if minutes % 15 != 0 => {
                Err(InvalidRecord::TimeZoneOffset)
            }
            _ => Ok(()),
        }
    }

    /// Writes the value, which [`HValue::check()`] accepted.
    fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        match self {
            HValue::FlightDate(flight_date) => flight_date.write(out),
            HValue::TimeZoneOffset(minutes) => write_time_zone_offset(*minutes, out),
            HValue::FixAccuracy(metres) => write!(out, "{metres:03}"),
            HValue::AltitudeDatum(datum) => out.write_all(datum.as_bytes()),
            _ => {
                let text = self.text().expect("every other variant holds text");
                out.write_all(text.as_bytes())
            }
        }
    }
}

/// The date of a flight and the number of the flight on that day, from the
/// `DTE` [header](HRecord).
///
/// The `DTE` header is the `H` record with the [TLC](crate::Tlc) `DTE`.
/// The line holds `DDMMYY` or `DDMMYY,NN`, such as `HFDTEDATE:240624,01`. A
/// two-digit year stands for a year from 1993 to 2092.
///
/// The [`Reader`](crate::Reader) dates the timed records of the file from this
/// date, see [`Timestamp`](crate::Timestamp).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlightDate {
    /// The UTC date of the flight.
    ///
    /// The writer rejects a year outside 1993 to 2092 with
    /// [`InvalidRecord::FlightDateYear`].
    pub date: Date,
    /// The number of the flight on that day, when the line holds one.
    ///
    /// The line holds 1 or 2 digits. The writer writes 2 digits and rejects a
    /// number above 99 with [`InvalidRecord::FlightNumber`].
    pub flight_number: Option<u8>,
}

impl FlightDate {
    /// Reads a flight date from `DDMMYY` or `DDMMYY,NN`.
    fn parse(text: &[u8]) -> Option<FlightDate> {
        let (date, flight_number) = match text.split_at_checked(6)? {
            (date, []) => (date, None),
            (date, [b',', digits @ ..]) if digits.len() <= 2 => (date, Some(number(digits)?)),
            _ => return None,
        };
        let date = parse_date(date.try_into().ok()?)?;
        Some(FlightDate {
            date,
            flight_number,
        })
    }

    /// Checks that the date and the flight number fit their fields.
    fn check(&self) -> Result<(), InvalidRecord> {
        if !has_two_digit_year(self.date) {
            return Err(InvalidRecord::FlightDateYear);
        }
        if self.flight_number.is_some_and(|number| number > 99) {
            return Err(InvalidRecord::FlightNumber);
        }
        Ok(())
    }

    /// Writes the flight date, which [`FlightDate::check()`] accepted.
    fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        write_date(out, self.date)?;
        match self.flight_number {
            Some(number) => write!(out, ",{number:02}"),
            None => Ok(()),
        }
    }
}

/// The datum of the GNSS altitude, from the `ALG` [header](HRecord).
///
/// The `ALG` header is the `H` record with the [TLC](crate::Tlc) `ALG`. A
/// datum is the reference surface that an altitude counts from. The flight
/// recorder measures the [GNSS altitude](field@crate::BRecord::gnss_altitude) of
/// each fix against this datum. The specification uses the WGS84 ellipsoid as
/// the datum, and the `ALG` header can name another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AltitudeDatum {
    /// The WGS84 ellipsoid.
    ///
    /// The reader reads it from `ELL` or `WGS84 ELLIPSOID`, and the writer
    /// writes `ELL`.
    Ellipsoid,
    /// The geoid, which is approximately mean sea level, written as `GEO`.
    Geoid,
    /// Any other datum as text, such as `MSL`.
    ///
    /// The specification defines `NKN` for a datum that isn't known and `NIL`
    /// for a GNSS altitude that isn't recorded. With `NIL`, it requires that
    /// every fix is [not valid](crate::BRecord::valid) and has a GNSS altitude
    /// of zero.
    ///
    /// Text that is `ELL`, `WGS84 ELLIPSOID` or `GEO` before trailing spaces
    /// reads back as [`AltitudeDatum::Ellipsoid`] or [`AltitudeDatum::Geoid`].
    Other(Text),
}

impl AltitudeDatum {
    /// Reads a datum from the value of an `ALG` header.
    ///
    /// Trailing spaces don't count.
    fn from_text(text: Text) -> AltitudeDatum {
        match text.as_bytes().trim_ascii_end() {
            b"ELL" | b"WGS84 ELLIPSOID" => AltitudeDatum::Ellipsoid,
            b"GEO" => AltitudeDatum::Geoid,
            _ => AltitudeDatum::Other(text),
        }
    }

    /// Returns the text that the writer writes for the datum.
    fn as_bytes(&self) -> &[u8] {
        match self {
            AltitudeDatum::Ellipsoid => b"ELL",
            AltitudeDatum::Geoid => b"GEO",
            AltitudeDatum::Other(text) => text.as_bytes(),
        }
    }
}

/// Splits the bytes after the record letter into the source, the friendly
/// name, the TLC and the value text.
///
/// The friendly name ends at the first `:`. Without a `:`, all bytes after
/// the TLC are the value text.
fn parse_fields(bytes: &Bytes) -> Option<(HSource, Option<Text>, Tlc, Text)> {
    let source = HSource::from_byte(*bytes.first()?)?;
    let code = Tlc::try_from(bytes.get(1..4)?).ok()?;
    let rest = bytes.slice(4..);
    let (friendly_name, text) = match rest.iter().position(|&byte| byte == b':') {
        Some(colon) => (Some(rest.slice(..colon)), rest.slice(colon + 1..)),
        None => (None, rest),
    };
    let friendly_name = friendly_name.map(Text::from_bytes).transpose().ok()?;
    Some((source, friendly_name, code, Text::from_bytes(text).ok()?))
}

/// Converts a `TZN` value in hours, with an optional `-` and up to 2 decimals,
/// to minutes.
///
/// It returns `None` for an offset that isn't a multiple of 15 minutes.
fn parse_time_zone_offset(text: &[u8]) -> Option<i16> {
    let (sign, text) = match text {
        [b'-', rest @ ..] => (-1, rest),
        _ => (1, text),
    };
    let (hours, decimals) = match text.iter().position(|&byte| byte == b'.') {
        Some(dot) => (&text[..dot], &text[dot + 1..]),
        None => (text, &b"0"[..]),
    };
    let hundredths: i32 = match decimals.len() {
        1 => number::<i32>(decimals)? * 10,
        2 => number(decimals)?,
        _ => return None,
    };
    // An `i16` holds the minutes of at most 546 hours, so `u16` hours lose no
    // valid offset, and the products below fit in an `i32`.
    let centihours = i32::from(number::<u16>(hours)?) * 100 + hundredths;
    // 15 minutes are 25 hundredths of an hour.
    if centihours % 25 != 0 {
        return None;
    }
    i16::try_from(sign * centihours * 60 / 100).ok()
}

/// Writes an offset in minutes as hours, with as few decimals as it needs.
///
/// A multiple of 15 minutes needs at most 2 decimals.
fn write_time_zone_offset(minutes: i16, out: &mut impl io::Write) -> io::Result<()> {
    let sign = if minutes < 0 { "-" } else { "" };
    let centihours = i32::from(minutes).abs() * 100 / 60;
    let (hours, hundredths) = (centihours / 100, centihours % 100);
    match hundredths {
        0 => write!(out, "{sign}{hours}"),
        _ if hundredths % 10 == 0 => write!(out, "{sign}{hours}.{}", hundredths / 10),
        _ => write!(out, "{sign}{hours}.{hundredths:02}"),
    }
}
