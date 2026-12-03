use std::io;

use bytes::Bytes;

use super::check_raw_bytes;
use crate::WriteError;

/// The G record, which holds a line of the security code. The crate doesn't
/// verify it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GRecord {
    /// The bytes after the record letter, as read.
    pub data: Bytes,
}

impl GRecord {
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_raw_bytes(&self.data)?;
        out.write_all(b"G")?;
        Ok(out.write_all(&self.data)?)
    }
}
