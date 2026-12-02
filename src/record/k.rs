use std::io;
use std::sync::Arc;

use bytes::Bytes;

use super::{parse_timed_extensions, write_timed_extensions};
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
        let (time, extensions) = parse_timed_extensions(bytes, declaration, allow_length_mismatch)?;
        Ok(KRecord { time, extensions })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        write_timed_extensions(out, b'K', self.time, &self.extensions)
    }
}
