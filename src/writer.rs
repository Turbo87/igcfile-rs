use std::io;

use crate::Record;
use crate::record::b::FIRST_EXTENSION_BYTE;

/// Writes records as the lines of an IGC file, each ending with CRLF.
#[derive(Debug)]
pub struct Writer<W> {
    inner: W,
}

/// The error for a record that the writer didn't write.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The record can't be written, and the writer wrote nothing of it.
    #[error(transparent)]
    Invalid(#[from] InvalidRecord),
    /// The output failed, and what it holds of the record is unspecified.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// The reason a record can't be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidRecord {
    /// A nonstandard H record source that isn't an uppercase letter other
    /// than `F` and `O`, which would read back differently or not at all.
    #[error("the nonstandard H record source isn't an uppercase letter other than `F` and `O`")]
    HRecordSource,
    /// A friendly name with a `:`, which would end it early on reading.
    #[error("the friendly name of the H record holds a `:`")]
    FriendlyNameWithColon,
    /// A flight date outside 1993 to 2092, which a two-digit year can't hold.
    #[error("the flight date isn't between 1993 and 2092")]
    FlightDateYear,
    /// A flight number above 99, which two digits can't hold.
    #[error("the flight number is above 99")]
    FlightNumber,
    /// A time zone offset that isn't a multiple of 15 minutes, which the
    /// reader rejects.
    #[error("the time zone offset isn't a multiple of 15 minutes")]
    TimeZoneOffset,
    /// A time with a fraction of a second, which the time field of a B record
    /// can't hold.
    #[error("the time of the B record has a fraction of a second")]
    FractionalSecond,
    /// A latitude that isn't finite or is beyond 90 degrees.
    #[error("the latitude isn't between -90 and 90 degrees")]
    Latitude,
    /// A longitude that isn't finite or is beyond 180 degrees.
    #[error("the longitude isn't between -180 and 180 degrees")]
    Longitude,
    /// An altitude below -9999, which 5 bytes can't hold.
    #[error("the altitude is below -9999")]
    Altitude,
}

impl<W: io::Write> Writer<W> {
    pub fn new(inner: W) -> Writer<W> {
        Writer { inner }
    }

    /// Writes the record and its CRLF, or nothing when the record is invalid.
    pub fn write(&mut self, record: &Record) -> Result<(), WriteError> {
        match record {
            Record::A(record) => record.write(&mut self.inner)?,
            Record::B(record) => record.write(&mut self.inner)?,
            Record::H(record) => record.write(&mut self.inner)?,
            Record::I(record) => {
                self.inner.write_all(b"I")?;
                record.write(&mut self.inner, FIRST_EXTENSION_BYTE)?;
            }
            Record::L(record) => record.write(&mut self.inner)?,
        }
        Ok(self.inner.write_all(b"\r\n")?)
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}
