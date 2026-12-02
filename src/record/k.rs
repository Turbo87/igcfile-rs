use std::io;
use std::sync::Arc;

use bytes::Bytes;

use super::{check_time, parse_time, write_time};
use crate::{ExtensionRecord, Extensions, LineErrorKind, Time, WriteError};

/// The K record, which holds data that a recorder logs less often than fixes,
/// as the last J record declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KRecord {
    /// The UTC time of the data.
    pub time: Time,
    pub extensions: Extensions,
}

impl KRecord {
    /// The K record read from the bytes after the record letter, with the
    /// extensions that `declaration` declares.
    pub(crate) fn parse(
        bytes: &Bytes,
        declaration: &Arc<ExtensionRecord>,
        allow_length_mismatch: bool,
    ) -> Result<Self, LineErrorKind> {
        let time = bytes.first_chunk().and_then(parse_time);
        let time = time.ok_or(LineErrorKind::Malformed)?;
        let extensions = bytes.slice(6..);
        let extensions = Extensions::parse(extensions, declaration, allow_length_mismatch)?;
        Ok(KRecord { time, extensions })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        check_time(self.time)?;
        out.write_all(b"K")?;
        write_time(out, self.time)?;
        Ok(out.write_all(self.extensions.as_bytes())?)
    }
}
