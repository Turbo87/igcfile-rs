use std::io;

use bytes::Bytes;

use super::b::{POSITION_LENGTH, Position, has_uncarried_minutes, parse_position};
use super::{
    check_time, has_two_digit_year, number, parse_date, parse_time, write_date, write_time,
};
use crate::{Date, InvalidRecord, LineErrorKind, Text, Time, Violation, WriteError};

/// The number of bytes from the declaration date to the number of turnpoints,
/// the fixed fields of the first line of a task declaration.
const DECLARATION_LENGTH: usize = 24;

/// One line of a task (pre-flight declaration).
///
/// Before a flight, the pilot can declare a task in the flight recorder: the
/// points to fly, in order. The specification calls this the pre-flight
/// declaration, and this crate calls it the task declaration. A file holds it
/// as a block of `C` records.
///
/// The first `C` record line is a [`TaskDeclaration`] with the date, the time
/// and the number of turnpoints. Each further line is a [`TaskPoint`]: the
/// takeoff, the start, each turnpoint, the finish and the landing, in this
/// order.
#[derive(Debug, Clone, PartialEq)]
pub enum CRecord {
    /// The first line of the task declaration.
    Declaration(TaskDeclaration),
    /// A line with one point of the task.
    Point(TaskPoint),
}

/// The settings of a [`Policy`](crate::Policy) that [`CRecord::parse()`] uses.
#[derive(Debug, Clone, Copy)]
pub struct CRecordParsePolicy {
    /// Accepts a negative number of turnpoints. See
    /// [`Policy::allow_negative_turnpoints()`](crate::Policy::allow_negative_turnpoints).
    pub allow_negative_turnpoints: bool,
    /// Accepts minutes of `60000` in the position of a task point. See
    /// [`Policy::allow_uncarried_minutes()`](crate::Policy::allow_uncarried_minutes).
    pub allow_uncarried_minutes: bool,
}

/// The first line of a [task declaration](CRecord).
///
/// The line is `C DDMMYY HHMMSS DDMMYY TTTT NN` and text, without spaces: the
/// date and time of the declaration, the flight date, the task number and the
/// number of turnpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDeclaration {
    /// The UTC date when the pilot declared the task.
    ///
    /// The field has a two-digit year, so the date is from 1993 to 2092.
    pub date: Date,
    /// The UTC time when the pilot declared the task, without a fraction of a
    /// second.
    pub time: Time,
    /// The date of the flight that the task is for, or `None` for `000000`.
    ///
    /// Most files hold `000000`. The date is from 1993 to 2092.
    pub flight_date: Option<Date>,
    /// The number of the task on the day, from 0 to 9999.
    pub task_number: u16,
    /// The number of turnpoints, from -9 to 99.
    ///
    /// The number does not count the takeoff, the start, the finish and the
    /// landing. Some flight recorders write the number of task points minus 4
    /// instead, such as `-2` for a task of only the takeoff and the landing.
    /// [`Policy::allow_negative_turnpoints()`](crate::Policy::allow_negative_turnpoints)
    /// allows a negative number.
    pub turnpoints: i8,
    /// The text after the fixed fields, such as a name for the task.
    pub text: Text,
}

/// One point of a [task declaration](CRecord), such as the takeoff, a
/// turnpoint or the landing.
///
/// The line is `C DDMMmmmN DDDMMmmmE` and the name, without spaces. The
/// position has the same format as the position of a [fix](crate::BRecord), but
/// no `LAD` or `LOD` digits.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskPoint {
    /// The WGS84 latitude in degrees, positive to the north.
    pub latitude: f64,
    /// The WGS84 longitude in degrees, positive to the east.
    pub longitude: f64,
    /// The text after the position, which names the point.
    ///
    /// The specification puts the type of the point before its name, such as
    /// `TURN Sarnesfield`. The types are `TAKEOFF`, `START`, `TURN`, `FINISH`
    /// and `LANDING`. The reader keeps the type in this field. Some files hold
    /// only the name.
    pub name: Text,
}

impl CRecord {
    /// Reads a `C` record from the bytes after the record letter.
    ///
    /// An `N` or `S` at index 7 (from 0) marks a task point, because it is the
    /// hemisphere letter of the latitude. In a [`TaskDeclaration`], that byte
    /// is a digit of the time.
    ///
    /// Returns [`LineErrorKind::Malformed`] when the fields of the line do not
    /// parse or the text holds a byte below 0x20. Returns
    /// [`Violation::UncarriedMinutes`] for a task point with minutes of
    /// `60000`, and [`Violation::NegativeTurnpoints`] for a negative number of
    /// turnpoints, unless `policy` allows them.
    pub(crate) fn parse(bytes: &Bytes, policy: CRecordParsePolicy) -> Result<Self, LineErrorKind> {
        if let Some(b'N' | b'S') = bytes.get(7) {
            let point = TaskPoint::parse(bytes).ok_or(LineErrorKind::Malformed)?;
            if has_uncarried_minutes(&bytes[..POSITION_LENGTH]) && !policy.allow_uncarried_minutes {
                return Err(LineErrorKind::Policy(Violation::UncarriedMinutes));
            }
            return Ok(CRecord::Point(point));
        }
        let declaration = TaskDeclaration::parse(bytes).ok_or(LineErrorKind::Malformed)?;
        if declaration.turnpoints < 0 && !policy.allow_negative_turnpoints {
            return Err(LineErrorKind::Policy(Violation::NegativeTurnpoints));
        }
        Ok(CRecord::Declaration(declaration))
    }

    /// Returns the name of a task point from the bytes after the record
    /// letter, or `None` for any other line.
    pub(crate) fn name_field(bytes: &Bytes) -> Option<Text> {
        TaskPoint::parse(bytes).map(|point| point.name)
    }

    /// Writes the `C` record without a line ending.
    ///
    /// Returns the errors of [`TaskDeclaration::write()`] and
    /// [`TaskPoint::write()`].
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        match self {
            CRecord::Declaration(declaration) => declaration.write(out),
            CRecord::Point(point) => point.write(out),
        }
    }
}

impl TaskDeclaration {
    /// Reads the first line of a task declaration from the bytes after the
    /// record letter.
    ///
    /// The fixed fields are at these indexes, from 0:
    ///
    /// - 0 to 5: the declaration date.
    /// - 6 to 11: the declaration time.
    /// - 12 to 17: the flight date.
    /// - 18 to 21: the task number.
    /// - 22 and 23: the number of turnpoints.
    ///
    /// The text follows. Returns `None` when there are fewer than 24 bytes, a
    /// field does not parse or the text holds a byte below 0x20.
    fn parse(bytes: &Bytes) -> Option<Self> {
        let fields: &[u8; DECLARATION_LENGTH] = bytes.first_chunk()?;
        let flight_date = match &fields[12..18] {
            b"000000" => None,
            field => Some(parse_date(field.try_into().ok()?)?),
        };
        Some(TaskDeclaration {
            date: parse_date(fields[..6].try_into().ok()?)?,
            time: parse_time(fields[6..12].try_into().ok()?)?,
            flight_date,
            task_number: number(&fields[18..22])?,
            turnpoints: turnpoints(&fields[22..])?,
            text: Text::from_bytes(bytes.slice(DECLARATION_LENGTH..)).ok()?,
        })
    }

    /// Writes the first line of a task declaration without a line ending.
    ///
    /// Returns [`InvalidRecord::DeclarationDateYear`],
    /// [`InvalidRecord::FractionalSecond`], [`InvalidRecord::FlightDateYear`],
    /// [`InvalidRecord::TaskNumber`] or [`InvalidRecord::Turnpoints`] for a
    /// field that its fixed width cannot hold.
    fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        // Check every field before the first write, so that an invalid record
        // writes nothing.
        if !has_two_digit_year(self.date) {
            return Err(InvalidRecord::DeclarationDateYear.into());
        }
        check_time(self.time)?;
        if self
            .flight_date
            .is_some_and(|date| !has_two_digit_year(date))
        {
            return Err(InvalidRecord::FlightDateYear.into());
        }
        if self.task_number > 9999 {
            return Err(InvalidRecord::TaskNumber.into());
        }
        if !(-9..=99).contains(&self.turnpoints) {
            return Err(InvalidRecord::Turnpoints.into());
        }
        out.write_all(b"C")?;
        write_date(out, self.date)?;
        write_time(out, self.time)?;
        match self.flight_date {
            Some(date) => write_date(out, date)?,
            None => out.write_all(b"000000")?,
        }
        // `{:02}` writes a negative number of turnpoints as `-` and one digit.
        write!(out, "{:04}{:02}", self.task_number, self.turnpoints)?;
        Ok(out.write_all(self.text.as_bytes())?)
    }
}

impl TaskPoint {
    /// Reads a task point from the bytes after the record letter.
    ///
    /// The first 17 bytes are the position, and the name follows. Minutes of
    /// `60000` count as the next whole degree. Returns `None` when there are
    /// fewer than 17 bytes, the position does not parse or the name holds a
    /// byte below 0x20.
    fn parse(bytes: &Bytes) -> Option<Self> {
        let (latitude, longitude) = parse_position(bytes.first_chunk()?)?;
        let name = Text::from_bytes(bytes.slice(POSITION_LENGTH..)).ok()?;
        Some(TaskPoint {
            latitude,
            longitude,
            name,
        })
    }

    /// Writes a task point without a line ending.
    ///
    /// Returns [`InvalidRecord::Latitude`] or [`InvalidRecord::Longitude`] for
    /// a coordinate that is not finite or is beyond 90 or 180 degrees.
    fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        let position = Position::check(self.latitude, self.longitude)?;
        out.write_all(b"C")?;
        position.write(out)?;
        Ok(out.write_all(self.name.as_bytes())?)
    }
}

/// Returns the number of turnpoints of a 2-byte field.
///
/// The field is 2 ASCII digits, or a `-` and an ASCII digit from 1 to 9.
/// Returns `None` for any other bytes, `-0` included.
fn turnpoints(field: &[u8]) -> Option<i8> {
    match field {
        [b'-', digit] => number::<i8>(&[*digit])
            .filter(|&count| count > 0)
            .map(|count| -count),
        digits => number(digits),
    }
}
