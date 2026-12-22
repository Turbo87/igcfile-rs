use std::io;
use std::sync::Arc;

use bytes::Bytes;

use super::{parse_timed_extensions, write_timed_extensions};
use crate::{ExtensionRecord, Extensions, LineErrorKind, Time, WriteError};

/// Data that the security signature doesn't cover, at one UTC time.
///
/// The `N` record ("Unsigned data") holds a time and
/// [extensions](crate::Extensions). The security signature of the
/// [`G` record](crate::GRecord) doesn't cover `N` records. The last `M`
/// record ([`Record::M`](crate::Record::M)) declares the
/// [extension layout](crate::ExtensionRecord). An `N` record line looks like
/// this, with the extensions from byte 8, counted from 1 at the `N`:
///
/// ```text
/// N HHMMSS extensions
/// ```
///
/// The spaces only make the fields easier to see. The line has no spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NRecord {
    /// The UTC time of the data, in whole seconds.
    ///
    /// The [`Line::timestamp`](crate::Line::timestamp) of the record adds the
    /// date.
    pub time: Time,
    /// The extensions after the time, in the extension layout of the last
    /// `M` record.
    pub extensions: Extensions,
}

impl NRecord {
    /// Reads an `N` record from the bytes after the record letter, with the
    /// extensions that `layout` declares.
    ///
    /// Returns [`LineErrorKind::Malformed`] when the time does not parse, or
    /// when a `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all digits
    /// nor all `?`. Extensions that differ in length from `layout` are a
    /// violation, unless `allow_length_mismatch` allows them.
    pub(crate) fn parse(
        bytes: &Bytes,
        layout: &Arc<ExtensionRecord>,
        allow_length_mismatch: bool,
    ) -> Result<Self, LineErrorKind> {
        let (time, extensions) = parse_timed_extensions(bytes, layout, allow_length_mismatch)?;
        Ok(NRecord { time, extensions })
    }

    /// Writes the `N` record from its record letter to the end of its
    /// extensions.
    ///
    /// A time with a fraction of a second is
    /// [`InvalidRecord::FractionalSecond`](crate::InvalidRecord::FractionalSecond).
    pub(crate) fn write(&self, out: &mut impl io::Write) -> Result<(), WriteError> {
        write_timed_extensions(out, b'N', self.time, &self.extensions)
    }
}
