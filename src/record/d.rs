use std::io;

use bytes::Bytes;

use super::number;
use crate::{InvalidRecord, LineErrorKind, WriteError};

/// The differential GNSS record: whether the fixes use corrections from a
/// DGPS station.
///
/// A DGPS station is a ground station at a known position. It sends
/// corrections that make the GNSS position more accurate. The line is
/// `D Q SSSS` without spaces: a qualifier and a station ID of 4 digits, such as
/// `D20042`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DRecord {
    /// Whether the fixes use DGPS corrections: `true` for the qualifier `2`,
    /// `false` for the qualifier `1`, which means GNSS without corrections.
    pub differential: bool,
    /// The ID of the DGPS station, from 0 to 9999.
    pub station_id: u16,
}

impl DRecord {
    /// Reads a `D` record from the bytes after the record letter.
    ///
    /// Returns [`LineErrorKind::Malformed`] unless there are exactly 5 bytes:
    /// `1` or `2`, then 4 ASCII digits.
    pub(crate) fn parse(bytes: &Bytes) -> Result<Self, LineErrorKind> {
        let fields: &[u8; 5] = bytes
            .as_ref()
            .try_into()
            .map_err(|_| LineErrorKind::Malformed)?;
        let differential = match fields[0] {
            b'1' => false,
            b'2' => true,
            _ => return Err(LineErrorKind::Malformed),
        };
        let station_id = number(&fields[1..]).ok_or(LineErrorKind::Malformed)?;
        Ok(DRecord {
            differential,
            station_id,
        })
    }

    /// Writes the `D` record without a line ending.
    ///
    /// Returns [`InvalidRecord::StationId`] for a station ID above 9999, which
    /// 4 digits cannot hold.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        if self.station_id > 9999 {
            return Err(InvalidRecord::StationId.into());
        }
        let qualifier = if self.differential { 2 } else { 1 };
        Ok(write!(out, "D{qualifier}{:04}", self.station_id)?)
    }
}
