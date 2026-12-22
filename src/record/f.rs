use std::io;

use bytes::Bytes;

use super::{check_raw_bytes, check_time, parse_time, write_time};
use crate::{LineErrorKind, Time, WriteError};

/// The satellite constellation record: the satellites that the GNSS receiver
/// uses for the fixes that follow.
///
/// The line is `F HHMMSS` and the satellite IDs, without spaces. Each ID has 2
/// bytes, such as `F1200000408121520` for the satellites 04, 08, 12, 15 and
/// 20.
///
/// A flight recorder writes an `F` record when the fixes start, and then at
/// least every 5 minutes. It can also write one when the set of satellites
/// changes. Before the 3rd edition of the specification (V3.0), such a change
/// was the only reason for a further `F` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRecord {
    /// The UTC time when the receiver uses these satellites, without a fraction
    /// of a second.
    ///
    /// The [`Line::timestamp`](crate::Line::timestamp) gives its date.
    pub time: Time,
    /// The bytes after the time, as the file holds them.
    ///
    /// These are the 2-byte satellite IDs, back to back. The reader does not
    /// check them. [`FRecord::satellite_ids()`] splits them.
    pub satellites: Bytes,
}

impl FRecord {
    /// Returns the 2-byte satellite IDs in [`FRecord::satellites`].
    ///
    /// When the number of bytes is odd, it skips the last byte.
    pub fn satellite_ids(&self) -> impl Iterator<Item = &[u8; 2]> {
        self.satellites.as_chunks().0.iter()
    }

    /// Reads an `F` record from the bytes after the record letter.
    ///
    /// Returns [`LineErrorKind::Malformed`] when there are fewer than 6 bytes
    /// or the time is not valid.
    pub(crate) fn parse(bytes: &Bytes) -> Result<Self, LineErrorKind> {
        let time = bytes.first_chunk().and_then(parse_time);
        let time = time.ok_or(LineErrorKind::Malformed)?;
        let satellites = bytes.slice(6..);
        Ok(FRecord { time, satellites })
    }

    /// Writes the `F` record without a line ending.
    ///
    /// Returns [`InvalidRecord::FractionalSecond`](crate::InvalidRecord::FractionalSecond)
    /// when the time has a fraction of a second, and
    /// [`InvalidRecord::ControlBytes`](crate::InvalidRecord::ControlBytes) when
    /// the satellites hold a byte below 0x20.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        check_raw_bytes(&self.satellites)?;
        out.write_all(b"F")?;
        write_time(out, self.time)?;
        Ok(out.write_all(&self.satellites)?)
    }
}
