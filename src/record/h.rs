use std::io;

use bytes::Bytes;

use crate::{InvalidRecord, LineErrorKind, Text, Tlc, Violation, WriteError};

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
    pub(crate) fn parse(bytes: &Bytes, allow_nonstandard: bool) -> Result<Self, LineErrorKind> {
        let record = parse_fields(bytes).ok_or(LineErrorKind::Malformed)?;
        if matches!(record.source, HSource::Nonstandard(_)) && !allow_nonstandard {
            return Err(LineErrorKind::Policy(Violation::NonstandardHRecordSource));
        }
        Ok(record)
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
        out.write_all(&[b'H', source])?;
        out.write_all(self.value.code().as_bytes())?;
        if let Some(friendly_name) = friendly_name {
            out.write_all(friendly_name)?;
            out.write_all(b":")?;
        }
        if let Some(text) = self.value.text() {
            out.write_all(text.as_bytes())?;
        }
        Ok(())
    }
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
        }
    }

    /// The variant for `code` that holds `text`.
    fn from_text(code: Tlc, text: Text) -> HValue {
        match code {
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
}

fn parse_fields(bytes: &Bytes) -> Option<HRecord> {
    let source = HSource::from_byte(*bytes.first()?)?;
    let code = Tlc::try_from(bytes.get(1..4)?).ok()?;
    let rest = bytes.slice(4..);
    let (friendly_name, text) = match rest.iter().position(|&byte| byte == b':') {
        Some(colon) => (Some(rest.slice(..colon)), rest.slice(colon + 1..)),
        None => (None, rest),
    };
    let friendly_name = friendly_name.map(Text::from_bytes).transpose().ok()?;
    let value = HValue::from_text(code, Text::from_bytes(text).ok()?);
    Some(HRecord::new(source, friendly_name, value))
}
