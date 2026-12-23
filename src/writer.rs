use std::io;
use std::sync::Arc;

use crate::record::b::FIRST_EXTENSION_BYTE;
use crate::record::extension::FIRST_EXTENSION_BYTE_AFTER_TIME;
use crate::{ExtensionRecord, Record};

/// Writes records as the lines of an IGC file.
///
/// Each call to [`write()`](Writer::write) writes one record as one line that
/// ends with CRLF. The writer checks each record before it writes it.
/// [`InvalidRecord`] lists the checks.
///
/// The writer tracks the [extension layout](ExtensionRecord) of the last `I`,
/// `X`, `J` and `M` record that it wrote. The [extensions](crate::Extensions)
/// of each later `B`, `K` and `N` record must use that layout. Before the first
/// of these records, the layout is empty.
///
/// A [`Record::X`] holds the extensions of the `I` record too. The writer
/// writes only the extensions that the last `I` record doesn't declare.
///
/// The writer doesn't check the order of the records. The caller is
/// responsible for an order that the specification allows, such as the `A`
/// record on the first line, the `X` record directly after the `I` record and
/// the `H` records before the first fix.
///
/// The writer has no buffer of its own and writes each record in several small
/// writes. For a file or a socket, wrap the output in a
/// [`BufWriter`](io::BufWriter). The writer never flushes the output. After the
/// last record, take the `BufWriter` back with
/// [`into_inner()`](Writer::into_inner) and flush it, because a dropped
/// `BufWriter` ignores write errors.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use std::sync::Arc;
///
/// use igcfile::{BRecord, ExtensionRecord, Extensions, Record, Time, Tlc, Writer};
///
/// // The I record declares a fix accuracy (FXA) of 3 bytes for later fixes.
/// let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)])?);
///
/// let mut writer = Writer::new(Vec::new());
/// writer.write(&Record::I(layout.clone()))?;
/// writer.write(&Record::B(BRecord {
///     time: Time::new(12, 0, 0)?,
///     latitude: 47.0 + 49.0 / 60.0,
///     longitude: 13.0 + 18.0 / 60.0,
///     valid: true,
///     pressure_altitude: 500.0,
///     gnss_altitude: 600.0,
///     extensions: Extensions::new(layout, &b"023"[..])?,
/// }))?;
///
/// let output = writer.into_inner();
/// assert_eq!(output, b"I013638FXA\r\nB1200004749000N01318000EA0050000600023\r\n");
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct Writer<W> {
    /// The output.
    inner: W,
    /// The extension layout of the last `I` record written, which `X` records
    /// must extend.
    i_record_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `I` or `X` record written, which `B`
    /// records must use.
    b_extension_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `J` record written, which `K` records
    /// must use.
    k_extension_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `M` record written, which `N` records
    /// must use.
    n_extension_layout: Arc<ExtensionRecord>,
}

/// The error for a record that [`Writer::write()`] didn't write completely.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// The record breaks a rule of the file format.
    ///
    /// The writer wrote nothing of it.
    #[error(transparent)]
    Invalid(#[from] InvalidRecord),
    /// The output failed.
    ///
    /// The output can hold part of the line.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// The reason that [`Writer::write()`] rejects a record.
///
/// Each variant is a value that the fields of the line can't hold, or a value
/// that a [`Reader`](crate::Reader) would read back as a different record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum InvalidRecord {
    /// The [source](crate::HRecord::source) of an `H` record is
    /// [`HSource::Nonstandard`](crate::HSource::Nonstandard) with a byte
    /// other than an uppercase letter, or with `F` or `O`.
    ///
    /// The reader reads `F` and `O` as standard sources and can't read a
    /// source that isn't an uppercase letter.
    #[error("the nonstandard H record source isn't an uppercase letter other than `F` and `O`")]
    HRecordSource,
    /// An `L` record has no [source](crate::LRecord::source), but its text
    /// starts with 3 bytes that the reader would read as the source.
    #[error("the L record has no source, but its text starts with a three-letter code")]
    LRecordSource,
    /// The [friendly name](crate::HRecord::friendly_name) of an `H` record
    /// holds a `:`.
    ///
    /// The reader ends the friendly name at the first `:`, so it would read
    /// another name and value.
    #[error("the friendly name of the H record holds a `:`")]
    FriendlyNameWithColon,
    /// The date of a task declaration is outside the years 1993 to 2092.
    ///
    /// The date field has a two-digit year, which the reader reads as a year
    /// in this range.
    #[error("the declaration date isn't between 1993 and 2092")]
    DeclarationDateYear,
    /// A flight date is outside the years 1993 to 2092.
    ///
    /// This applies to the `DTE` header and to the flight date of a task
    /// declaration. The date field has a two-digit year, which the reader
    /// reads as a year in this range.
    #[error("the flight date isn't between 1993 and 2092")]
    FlightDateYear,
    /// The flight number of a `DTE` header is above 99, which its 2 digits
    /// can't hold.
    #[error("the flight number is above 99")]
    FlightNumber,
    /// The task number of a task declaration is above 9999, which its 4
    /// digits can't hold.
    #[error("the task number is above 9999")]
    TaskNumber,
    /// The number of turnpoints of a task declaration is outside -9 to 99,
    /// which its 2 bytes can't hold.
    #[error("the number of turnpoints isn't between -9 and 99")]
    Turnpoints,
    /// The DGPS station ID of a `D` record is above 9999, which its 4 digits
    /// can't hold.
    #[error("the DGPS station ID is above 9999")]
    StationId,
    /// The time zone offset of a `TZN` header isn't a multiple of 15 minutes.
    ///
    /// The header holds the offset in hours with up to 2 decimals, and the
    /// reader accepts only multiples of 15 minutes.
    #[error("the time zone offset isn't a multiple of 15 minutes")]
    TimeZoneOffset,
    /// The time of a `B`, `C`, `E`, `F`, `K` or `N` record has a fraction of a
    /// second, which its `HHMMSS` field can't hold.
    ///
    /// A fix holds the fraction in its `TDS` extension instead.
    #[error("the time of the record has a fraction of a second")]
    FractionalSecond,
    /// A latitude isn't finite or is beyond 90 degrees north or south.
    #[error("the latitude isn't between -90 and 90 degrees")]
    Latitude,
    /// A longitude isn't finite or is beyond 180 degrees east or west.
    #[error("the longitude isn't between -180 and 180 degrees")]
    Longitude,
    /// The pressure altitude or GNSS altitude of a fix isn't finite or is
    /// outside -9999 to 99999 metres, which its 5 bytes can't hold.
    #[error("the altitude isn't between -9999 and 99999 metres")]
    Altitude,
    /// The satellites of an `F` record or the data of a `G` record hold a byte
    /// below 0x20.
    ///
    /// A CR or LF there would end the line early.
    #[error("the raw bytes of the record hold a byte below 0x20")]
    ControlBytes,
    /// An `I`, `J` or `M` record declares more than 99 extensions, which its
    /// 2-digit count can't hold.
    #[error("the record declares more than 99 extensions")]
    ExtensionCount,
    /// An `I`, `X`, `J` or `M` record has a byte position above 999.
    ///
    /// The specification gives a position 3 digits in an `X` record and 2
    /// digits in the other records. The writer uses 3 digits above 99 there
    /// too, like LXNAV flight recorders, and the reader reads at most 3.
    ///
    /// Byte positions count from the record letter. So the layout of an `I` or
    /// `X` record can span at most 964 bytes, and that of a `J` or `M` record
    /// at most 992 bytes.
    #[error("an extension byte position is above 999")]
    BytePosition,
    /// The layout of an `X` record doesn't start with the extensions of the
    /// last `I` record written.
    ///
    /// The line holds only the extensions that the `I` record doesn't declare,
    /// so the reader would read back another layout.
    #[error("the layout of the X record doesn't start with the extensions of the last I record")]
    XRecordLayout,
    /// The extensions of a `B`, `K` or `N` record use another extension layout
    /// than the last `I`, `X`, `J` or `M` record written.
    ///
    /// A `B` record must use the layout of the last `I` or `X` record, a `K`
    /// record that of the last `J` record, and an `N` record that of the last
    /// `M` record.
    /// Before the first of these records, the layout is empty.
    #[error("the extensions don't follow the layout of the last I, X, J or M record")]
    ExtensionLayoutMismatch,
}

impl<W: io::Write> Writer<W> {
    /// Creates a writer that writes to `inner`.
    pub fn new(inner: W) -> Writer<W> {
        Writer {
            inner,
            i_record_layout: Arc::default(),
            b_extension_layout: Arc::default(),
            k_extension_layout: Arc::default(),
            n_extension_layout: Arc::default(),
        }
    }

    /// Writes the record as one line that ends with CRLF.
    ///
    /// An `I`, `X`, `J` or `M` record sets the extension layout that later `B`,
    /// `K` or `N` records must use.
    ///
    /// # Errors
    ///
    /// - [`WriteError::Invalid`] when the record breaks a rule of the file
    ///   format. [`InvalidRecord`] names the rule. The writer then writes
    ///   nothing.
    /// - [`WriteError::Io`] when the output fails. The output can then hold
    ///   part of the line.
    pub fn write(&mut self, record: &Record) -> Result<(), WriteError> {
        match record {
            Record::A(record) => record.write(&mut self.inner)?,
            Record::B(record) => {
                // `Arc` of an `Eq` type compares pointers first, so a record
                // that shares the `Arc` of the last `I` or `X` record matches
                // without a comparison of the entries.
                if *record.extensions.layout() != self.b_extension_layout {
                    return Err(InvalidRecord::ExtensionLayoutMismatch.into());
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
                record.write(&mut self.inner, b'I', FIRST_EXTENSION_BYTE)?;
                self.i_record_layout = record.clone();
                self.b_extension_layout = record.clone();
            }
            Record::J(record) => {
                record.write(&mut self.inner, b'J', FIRST_EXTENSION_BYTE_AFTER_TIME)?;
                self.k_extension_layout = record.clone();
            }
            Record::K(record) => {
                if *record.extensions.layout() != self.k_extension_layout {
                    return Err(InvalidRecord::ExtensionLayoutMismatch.into());
                }
                record.write(&mut self.inner)?;
            }
            Record::L(record) => record.write(&mut self.inner)?,
            Record::M(record) => {
                record.write(&mut self.inner, b'M', FIRST_EXTENSION_BYTE_AFTER_TIME)?;
                self.n_extension_layout = record.clone();
            }
            Record::N(record) => {
                if *record.extensions.layout() != self.n_extension_layout {
                    return Err(InvalidRecord::ExtensionLayoutMismatch.into());
                }
                record.write(&mut self.inner)?;
            }
            Record::X(record) => {
                record.write_x_record(&mut self.inner, &self.i_record_layout)?;
                self.b_extension_layout = record.clone();
            }
        }
        Ok(self.inner.write_all(b"\r\n")?)
    }

    /// Returns the output.
    ///
    /// The writer has no buffer of its own, so the output holds every line
    /// that [`write()`](Writer::write) wrote.
    pub fn into_inner(self) -> W {
        self.inner
    }
}
