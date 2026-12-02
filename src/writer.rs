use std::io;
use std::sync::Arc;

use crate::record::b::FIRST_EXTENSION_BYTE;
use crate::record::extension::FIRST_EXTENSION_BYTE_AFTER_TIME;
use crate::{ExtensionRecord, Record};

/// Writes records as the lines of an IGC file, each ending with CRLF.
#[derive(Debug)]
pub struct Writer<W> {
    inner: W,
    /// The declaration of the last I record written.
    fix_declaration: Arc<ExtensionRecord>,
    /// The declaration of the last J record written.
    data_declaration: Arc<ExtensionRecord>,
    /// The declaration of the last M record written.
    more_data_declaration: Arc<ExtensionRecord>,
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
    /// An L record without a source whose text starts with a code, which
    /// would read back as the source.
    #[error("the L record has no source, but its text starts with a three-letter code")]
    LRecordSource,
    /// A friendly name with a `:`, which would end it early on reading.
    #[error("the friendly name of the H record holds a `:`")]
    FriendlyNameWithColon,
    /// A declaration date outside 1993 to 2092, which a two-digit year can't
    /// hold.
    #[error("the declaration date isn't between 1993 and 2092")]
    DeclarationDateYear,
    /// A flight date outside 1993 to 2092, which a two-digit year can't hold.
    #[error("the flight date isn't between 1993 and 2092")]
    FlightDateYear,
    /// A flight number above 99, which two digits can't hold.
    #[error("the flight number is above 99")]
    FlightNumber,
    /// A task number above 9999, which 4 digits can't hold.
    #[error("the task number is above 9999")]
    TaskNumber,
    /// A number of turnpoints outside -9 to 99, which 2 bytes can't hold.
    #[error("the number of turnpoints isn't between -9 and 99")]
    Turnpoints,
    /// A DGPS station ID above 9999, which 4 digits can't hold.
    #[error("the DGPS station ID is above 9999")]
    StationId,
    /// A time zone offset that isn't a multiple of 15 minutes, which the
    /// reader rejects.
    #[error("the time zone offset isn't a multiple of 15 minutes")]
    TimeZoneOffset,
    /// A time with a fraction of a second, which the time field of a B, C, E
    /// or F record can't hold.
    #[error("the time of the record has a fraction of a second")]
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
    /// Raw bytes below 0x20, such as a CR or LF in the satellites of an F
    /// record or the data of a G record, which would break the line.
    #[error("the raw bytes of the record hold a byte below 0x20")]
    ControlBytes,
    /// Extensions whose declaration differs from that of the last I record
    /// written for a B record, the last J record for a K record or the last M
    /// record for an N record, or from the empty one before the first of them.
    #[error("the extensions don't follow the declaration of the last I, J or M record")]
    UndeclaredExtensions,
}

impl<W: io::Write> Writer<W> {
    pub fn new(inner: W) -> Writer<W> {
        Writer {
            inner,
            fix_declaration: Arc::default(),
            data_declaration: Arc::default(),
            more_data_declaration: Arc::default(),
        }
    }

    /// Writes the record and its CRLF, or nothing when the record is invalid.
    pub fn write(&mut self, record: &Record) -> Result<(), WriteError> {
        match record {
            Record::A(record) => record.write(&mut self.inner)?,
            Record::B(record) => {
                // `Arc` compares pointers before values, since the record is `Eq`.
                if *record.extensions.declaration() != self.fix_declaration {
                    return Err(InvalidRecord::UndeclaredExtensions.into());
                }
                record.write(&mut self.inner)?;
            }
            Record::C(record) => record.write(&mut self.inner)?,
            Record::D(record) => record.write(&mut self.inner)?,
            Record::E(record) => record.write(&mut self.inner)?,
            Record::F(record) => record.write(&mut self.inner)?,
            Record::G(record) => record.write(&mut self.inner)?,
            Record::H(record) => record.write(&mut self.inner)?,
            Record::I(record) => {
                self.inner.write_all(b"I")?;
                record.write(&mut self.inner, FIRST_EXTENSION_BYTE)?;
                self.fix_declaration = record.clone();
            }
            Record::J(record) => {
                self.inner.write_all(b"J")?;
                record.write(&mut self.inner, FIRST_EXTENSION_BYTE_AFTER_TIME)?;
                self.data_declaration = record.clone();
            }
            Record::K(record) => {
                if *record.extensions.declaration() != self.data_declaration {
                    return Err(InvalidRecord::UndeclaredExtensions.into());
                }
                record.write(&mut self.inner)?;
            }
            Record::L(record) => record.write(&mut self.inner)?,
            Record::M(record) => {
                self.inner.write_all(b"M")?;
                record.write(&mut self.inner, FIRST_EXTENSION_BYTE_AFTER_TIME)?;
                self.more_data_declaration = record.clone();
            }
            Record::N(record) => {
                if *record.extensions.declaration() != self.more_data_declaration {
                    return Err(InvalidRecord::UndeclaredExtensions.into());
                }
                record.write(&mut self.inner)?;
            }
        }
        Ok(self.inner.write_all(b"\r\n")?)
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}
