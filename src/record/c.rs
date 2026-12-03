use std::io;

use bytes::Bytes;

use super::b::{POSITION_LENGTH, Position, has_uncarried_minutes, parse_position};
use super::{
    check_time, has_two_digit_year, number, parse_date, parse_time, write_date, write_time,
};
use crate::{Date, InvalidRecord, LineErrorKind, Text, Time, Violation, WriteError};

/// The length of the fixed fields of a declaration, from its date to its
/// number of turnpoints.
const DECLARATION_LENGTH: usize = 24;

/// The C record, which declares a task. Its first line is the declaration,
/// and each further line is a point of the task.
#[derive(Debug, Clone, PartialEq)]
pub enum CRecord {
    Declaration(TaskDeclaration),
    Point(TaskPoint),
}

/// The deviations from the specification that [`CRecord::parse()`] accepts.
#[derive(Debug, Clone, Copy)]
pub struct CRecordParsePolicy {
    pub allow_negative_turnpoints: bool,
    pub allow_uncarried_minutes: bool,
}

/// The first line of a C record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskDeclaration {
    /// The UTC date of the declaration.
    pub date: Date,
    /// The UTC time of the declaration.
    pub time: Time,
    /// The intended date of the flight, or `None` for the `000000` that most
    /// recorders write.
    pub flight_date: Option<Date>,
    /// The number of the task on the day, from 0 to 9999.
    pub task_number: u16,
    /// The number of turnpoints, from -9 to 99, without the takeoff, start,
    /// finish and landing. Some recorders write the number of points minus 4,
    /// such as `-2` for a declaration of only the takeoff and landing.
    pub turnpoints: i8,
    pub text: Text,
}

/// A point of a task, such as the takeoff, a turnpoint or the landing.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskPoint {
    pub latitude: f64,
    pub longitude: f64,
    pub name: Text,
}

impl CRecord {
    /// The C record read from the bytes after the record letter. A latitude
    /// hemisphere letter at its position marks a task point.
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

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        match self {
            CRecord::Declaration(declaration) => declaration.write(out),
            CRecord::Point(point) => point.write(out),
        }
    }
}

impl TaskDeclaration {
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

    fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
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
        write!(out, "{:04}{:02}", self.task_number, self.turnpoints)?;
        Ok(out.write_all(self.text.as_bytes())?)
    }
}

impl TaskPoint {
    fn parse(bytes: &Bytes) -> Option<Self> {
        let (latitude, longitude) = parse_position(bytes.first_chunk()?)?;
        let name = Text::from_bytes(bytes.slice(POSITION_LENGTH..)).ok()?;
        Some(TaskPoint {
            latitude,
            longitude,
            name,
        })
    }

    fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        let position = Position::check(self.latitude, self.longitude)?;
        out.write_all(b"C")?;
        position.write(out)?;
        Ok(out.write_all(self.name.as_bytes())?)
    }
}

/// The number of turnpoints of 2 digits, or of a `-` and a digit from 1 to 9.
fn turnpoints(field: &[u8]) -> Option<i8> {
    match field {
        [b'-', digit] => number::<i8>(&[*digit])
            .filter(|&count| count > 0)
            .map(|count| -count),
        digits => number(digits),
    }
}
