use std::io;

use bytes::Bytes;

use super::check_raw_bytes;
use crate::WriteError;

/// The security record: one line of the security signature of the file.
///
/// The flight recorder signs the file so that a program can detect a change to
/// it. The signature can take several `G` record lines. This crate does not verify
/// the signature.
///
/// The specification forbids fixes after a `G` record. The reader reports them as
/// [`Violation::FixAfterGRecord`](crate::Violation::FixAfterGRecord) unless the
/// policy allows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GRecord {
    /// The bytes after the record letter, as the file holds them.
    pub data: Bytes,
}

impl GRecord {
    /// Writes the `G` record without a line ending.
    ///
    /// Returns [`InvalidRecord::ControlBytes`](crate::InvalidRecord::ControlBytes)
    /// when the data holds a byte below 0x20.
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_raw_bytes(&self.data)?;
        out.write_all(b"G")?;
        Ok(out.write_all(&self.data)?)
    }
}
