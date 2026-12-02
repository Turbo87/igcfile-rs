use std::io;
use std::sync::Arc;

use bytes::Bytes;

use super::{parse_timed_extensions, write_timed_extensions};
use crate::{ExtensionRecord, Extensions, LineErrorKind, Time, WriteError};

/// The N record, which holds further data at its own interval, as the last M
/// record declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NRecord {
    /// The UTC time of the data.
    pub time: Time,
    pub extensions: Extensions,
}

impl NRecord {
    /// The N record read from the bytes after the record letter, with the
    /// extensions that `declaration` declares.
    pub(crate) fn parse(
        bytes: &Bytes,
        declaration: &Arc<ExtensionRecord>,
        allow_length_mismatch: bool,
    ) -> Result<Self, LineErrorKind> {
        let (time, extensions) = parse_timed_extensions(bytes, declaration, allow_length_mismatch)?;
        Ok(NRecord { time, extensions })
    }

    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        write_timed_extensions(out, b'N', self.time, &self.extensions)
    }
}
