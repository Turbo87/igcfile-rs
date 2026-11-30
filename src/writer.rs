use std::io;

use crate::Record;

/// Writes records as the lines of an IGC file, each ending with CRLF.
#[derive(Debug)]
pub struct Writer<W> {
    inner: W,
}

impl<W: io::Write> Writer<W> {
    pub fn new(inner: W) -> Writer<W> {
        Writer { inner }
    }

    pub fn write(&mut self, record: &Record) -> io::Result<()> {
        match record {
            Record::A(record) => record.write(&mut self.inner)?,
            Record::L(record) => record.write(&mut self.inner)?,
        }
        self.inner.write_all(b"\r\n")
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}
