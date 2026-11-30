use std::io;
use std::str::FromStr;

use bytes::Bytes;

use crate::{Date, InvalidRecord, LineErrorKind, Text, Tlc, Violation, WriteError};

/// The first year that a two-digit DTE year stands for, which reads `93` as
/// 1993 and `92` as 2092. The first IGC specification dates from 1993.
const FIRST_YEAR: u16 = 1993;

/// The H record, which holds one header value of the flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HRecord {
    pub source: HSource,
    /// The name before the `:` that some recorders write ahead of the value,
    /// such as `PILOTINCHARGE` in `HFPLTPILOTINCHARGE:John Doe`.
    pub friendly_name: Option<Text>,
    pub value: HValue,
}

impl HRecord {
    pub fn new(source: HSource, friendly_name: Option<Text>, value: HValue) -> HRecord {
        HRecord {
            source,
            friendly_name,
            value,
        }
    }

    /// The H record read from the bytes after the record letter.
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

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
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

/// The deviations from the specification that [`HRecord::parse()`] accepts.
#[derive(Debug, Clone, Copy)]
pub struct HRecordParsePolicy {
    pub allow_nonstandard_source: bool,
    pub allow_unparsable_known_headers: bool,
}

/// The data source of an H record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HSource {
    /// The flight recorder, written as `F`.
    FlightRecorder,
    /// A source after the flight, such as an official observer, written as `O`.
    Other,
    /// An uppercase letter other than `F` and `O`, such as the `P` in
    /// `HPCM2Crew2:`, which the specification doesn't define.
    Nonstandard(u8),
}

impl HSource {
    fn from_byte(byte: u8) -> Option<HSource> {
        match byte {
            b'F' => Some(HSource::FlightRecorder),
            b'O' => Some(HSource::Other),
            b'A'..=b'Z' => Some(HSource::Nonstandard(byte)),
            _ => None,
        }
    }

    fn as_byte(self) -> u8 {
        match self {
            HSource::FlightRecorder => b'F',
            HSource::Other => b'O',
            HSource::Nonstandard(byte) => byte,
        }
    }
}

/// The value of an H record, with one variant per code that the specification
/// defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HValue {
    /// DTE, the UTC date of the flight.
    FlightDate(FlightDate),
    /// TZN, the offset from UTC to local time in minutes.
    TimeZoneOffset(i16),
    /// FXA, the fix accuracy in metres.
    FixAccuracy(u16),
    /// ALG, the datum of the GNSS altitude.
    AltitudeDatum(AltitudeDatum),
    /// PLT, the pilot in charge.
    Pilot(Text),
    /// CM2, the second crew member.
    SecondCrewMember(Text),
    /// GTY, the glider type.
    GliderType(Text),
    /// GID, the glider registration.
    GliderId(Text),
    /// CID, the competition ID.
    CompetitionId(Text),
    /// CCL, the competition class.
    CompetitionClass(Text),
    /// FTY, the flight recorder type.
    RecorderType(Text),
    /// RFW, the firmware version.
    FirmwareVersion(Text),
    /// RHW, the hardware version.
    HardwareVersion(Text),
    /// GPS, the GNSS receiver.
    GnssReceiver(Text),
    /// PRS, the pressure altitude sensor.
    PressureSensor(Text),
    /// FRS, the flight recorder security, written when it is suspect.
    RecorderSecurity(Text),
    /// MOP, the means of propulsion sensor.
    PropulsionSensor(Text),
    /// DTM, the geodetic datum.
    GeodeticDatum(Text),
    /// ALP, the altitude datum of the pressure altitude.
    PressureAltitudeDatum(Text),
    /// A code that has no variant.
    Other { code: Tlc, text: Text },
}

impl HValue {
    pub fn other(code: Tlc, text: Text) -> HValue {
        HValue::Other { code, text }
    }

    /// The code of the H record that holds this value.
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

    /// The text of a variant that holds text, [`HValue::Other`] included.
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

    /// The variant for `code` read from `text`, or `text` back when it doesn't
    /// parse. Trailing spaces don't count for DTE, TZN and FXA.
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

    /// The variant for a `code` whose value is any text.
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

    /// Checks that the reader reads the written value back as this value.
    fn check(&self) -> Result<(), InvalidRecord> {
        match self {
            HValue::FlightDate(flight_date) => flight_date.check(),
            HValue::TimeZoneOffset(minutes) if minutes % 15 != 0 => {
                Err(InvalidRecord::TimeZoneOffset)
            }
            _ => Ok(()),
        }
    }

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

/// The UTC date of a flight and the number of the flight on that day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlightDate {
    pub date: Date,
    pub flight_number: Option<u8>,
}

impl FlightDate {
    /// The flight date of `DDMMYY` or `DDMMYY,NN`.
    fn parse(text: &[u8]) -> Option<FlightDate> {
        let (date, flight_number) = match text.split_at_checked(6)? {
            (date, []) => (date, None),
            (date, [b',', digits @ ..]) if digits.len() <= 2 => (date, Some(number(digits)?)),
            _ => return None,
        };
        let [day, month, year] = [&date[..2], &date[2..4], &date[4..]].map(number::<u8>);
        let year = u16::from(year?);
        let century = if year >= FIRST_YEAR % 100 { 1900 } else { 2000 };
        let date = Date::new(century + year, month?, day?).ok()?;
        Some(FlightDate {
            date,
            flight_number,
        })
    }

    fn check(&self) -> Result<(), InvalidRecord> {
        if !(FIRST_YEAR..FIRST_YEAR + 100).contains(&self.date.year()) {
            return Err(InvalidRecord::FlightDateYear);
        }
        if self.flight_number.is_some_and(|number| number > 99) {
            return Err(InvalidRecord::FlightNumber);
        }
        Ok(())
    }

    fn write(&self, out: &mut impl io::Write) -> io::Result<()> {
        let date = self.date;
        let year = date.year() % 100;
        write!(out, "{:02}{:02}{year:02}", date.day(), date.month())?;
        match self.flight_number {
            Some(number) => write!(out, ",{number:02}"),
            None => Ok(()),
        }
    }
}

/// The datum of the GNSS altitude.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AltitudeDatum {
    /// The WGS84 ellipsoid, read from `ELL` or `WGS84 ELLIPSOID` and written as
    /// `ELL`.
    Ellipsoid,
    /// The WGS84 geoid, approximately sea level, written as `GEO`.
    Geoid,
    Other(Text),
}

impl AltitudeDatum {
    fn from_text(text: Text) -> AltitudeDatum {
        match text.as_bytes().trim_ascii_end() {
            b"ELL" | b"WGS84 ELLIPSOID" => AltitudeDatum::Ellipsoid,
            b"GEO" => AltitudeDatum::Geoid,
            _ => AltitudeDatum::Other(text),
        }
    }

    fn as_bytes(&self) -> &[u8] {
        match self {
            AltitudeDatum::Ellipsoid => b"ELL",
            AltitudeDatum::Geoid => b"GEO",
            AltitudeDatum::Other(text) => text.as_bytes(),
        }
    }
}

/// The source, friendly name, code and value text of an H record.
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

/// The minutes of an optionally negative number of hours with up to 2
/// decimals, unless they aren't a multiple of 15.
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
    let centihours = number::<i32>(hours)?.checked_mul(100)? + hundredths;
    if centihours % 25 != 0 {
        return None;
    }
    i16::try_from(sign * centihours * 60 / 100).ok()
}

/// Writes the offset as hours with as few decimals as it needs, up to 2.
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

/// The number that `digits` spell, or `None` unless they are all ASCII digits.
fn number<T: FromStr>(digits: &[u8]) -> Option<T> {
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    str::from_utf8(digits).ok()?.parse().ok()
}
