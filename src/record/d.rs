use std::io;

use bytes::Bytes;

use super::number;
use crate::{InvalidRecord, LineErrorKind, WriteError};

/// The D record, which says whether the fixes use differential GPS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DRecord {
    /// Whether the fixes use differential GPS, written as `2`, rather than
    /// plain GPS, written as `1`.
    pub differential: bool,
    /// The ID of the DGPS station, from 0 to 9999.
    pub station_id: u16,
}

impl DRecord {
    /// The D record read from the bytes after the record letter.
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

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        if self.station_id > 9999 {
            return Err(InvalidRecord::StationId.into());
        }
        let qualifier = if self.differential { 2 } else { 1 };
        Ok(write!(out, "D{qualifier}{:04}", self.station_id)?)
    }
}
