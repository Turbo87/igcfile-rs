use std::io;

use bytes::Bytes;

use super::{check_time, parse_time, write_time};
use crate::{InvalidRecord, LineErrorKind, Time, WriteError};

/// The F record, which holds the satellites in use for the fixes that follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRecord {
    /// The UTC time of the change of satellites.
    pub time: Time,
    /// The two-character IDs of the satellites, back to back, as read.
    pub satellites: Bytes,
}

impl FRecord {
    /// The two-character satellite IDs, without an odd last byte.
    pub fn satellite_ids(&self) -> impl Iterator<Item = &[u8; 2]> {
        self.satellites.as_chunks().0.iter()
    }

    /// The F record read from the bytes after the record letter.
    pub(crate) fn parse(bytes: &Bytes) -> Result<Self, LineErrorKind> {
        let time = bytes.first_chunk().and_then(parse_time);
        let time = time.ok_or(LineErrorKind::Malformed)?;
        let satellites = bytes.slice(6..);
        Ok(FRecord { time, satellites })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        if self.satellites.iter().any(|&byte| byte < 0x20) {
            return Err(InvalidRecord::ControlBytes.into());
        }
        out.write_all(b"F")?;
        write_time(out, self.time)?;
        Ok(out.write_all(&self.satellites)?)
    }
}
