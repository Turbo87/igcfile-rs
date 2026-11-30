use std::io;

use crate::Record;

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
}

impl<W: io::Write> Writer<W> {
    pub fn new(inner: W) -> Writer<W> {
        Writer { inner }
    }

    /// Writes the record and its CRLF, or nothing when the record is invalid.
    pub fn write(&mut self, record: &Record) -> Result<(), WriteError> {
        match record {
            Record::A(record) => record.write(&mut self.inner)?,
            Record::H(record) => record.write(&mut self.inner)?,
            Record::L(record) => record.write(&mut self.inner)?,
        }
        Ok(self.inner.write_all(b"\r\n")?)
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}
