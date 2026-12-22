use std::collections::HashSet;
use std::io;
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use bytes::Bytes;

use super::b::FIRST_EXTENSION_BYTE;
use super::number;
use crate::{InvalidRecord, LineErrorKind, Tlc, Violation, WriteError};

mod builder;
mod value;

pub use builder::{ExtensionsBuilder, InvalidExtensionField, MissingExtensionValue};
pub use value::{
    EngineNoiseLevel, ExtensionValue, FixAccuracy, GroundSpeed, InvalidExtensionValue,
    OutsideAirTemperature, PropulsionLevel, SatellitesInUse, TotalEnergyVario, TrueAirspeed,
    TrueTrack, VerticalAcceleration, WindDirection, WindSpeed, WindVelocity,
};

/// The most extensions of an `I`, `J` or `M` record, whose count field has 2
/// digits.
const MAX_ENTRIES: usize = 99;

/// The byte where the extensions of a `K` or `N` record start, after the
/// record letter and the 6 bytes of the time.
///
/// Bytes count from 1 at the record letter.
pub(crate) const FIRST_EXTENSION_BYTE_AFTER_TIME: u16 = 8;

/// The last byte position that the reader and the writer support in an `I`,
/// `X`, `J` or `M` record.
///
/// The specification gives a position 3 digits in an `X` record and 2 digits in
/// the other records, but LXNAV flight recorders write 3 digits above 99 there
/// too.
const MAX_BYTE_POSITION: usize = 999;

/// An extension layout: the [TLC](Tlc), offset and width of each
/// [extension](Extensions) of a record type.
///
/// Four records hold an extension layout. Each one applies to the records of
/// one type that follow it in the file:
///
/// | Record                                | Layout for                      |
/// | ------------------------------------- | ------------------------------- |
/// | [`I`](crate::Record::I)               | [`B` records](crate::BRecord)   |
/// | [`X`](crate::Record::X)               | [`B` records](crate::BRecord)   |
/// | [`J`](crate::Record::J)               | [`K` records](crate::KRecord)   |
/// | [`M`](crate::Record::M)               | [`N` records](crate::NRecord)   |
///
/// Until the first of these records that sets it, a layout is empty.
/// While it is empty, any bytes after the [basic data](crate::BRecord) of a
/// `B` record, or after the time of a `K` or `N` record, are an
/// [extension length mismatch](crate::Violation::ExtensionLengthMismatch). See
/// [`Policy::allow_extension_length_mismatch()`](crate::Policy::allow_extension_length_mismatch).
///
/// A file has one `I` record, after the `H` records and before the first `B`
/// record. One `X` record can follow it directly and adds more extensions to
/// the layout of the `B` records. The `J` and `M` records come after them.
/// IGC-approved flight recorders must declare the TLCs `FXA`, `SIU` and `ENL`
/// in the `I` record, and also `MOP` when their firmware supports a means of
/// propulsion sensor.
///
/// To write a file, create a layout with [`ExtensionRecord::contiguous()`]. Use
/// it for the `I`, `X`, `J` or `M` record and for the [`Extensions`] of the
/// records that follow. The [`Writer`](crate::Writer) docs have an example.
///
/// # Format in the file
///
/// An `I`, `J` or `M` record holds a 2-digit count of extensions. Then it holds
/// 7 bytes for each extension: the start byte (2 digits), the end byte (2
/// digits) and the [TLC](Tlc). The byte positions count from 1 at the record
/// letter, and the end byte is part of the extension. For example, this `I`
/// record declares `FXA` in bytes 36 to 38 and `ENL` in bytes 39 to 41 of each
/// `B` record:
///
/// ```text
/// I023638FXA3941ENL
/// ```
///
/// The extensions of a `B` record start at byte 36, after the basic data of
/// the fix. The extensions of a `K` or `N` record start at byte 8, after the
/// time.
///
/// An `X` record has the same format, but the count and the byte positions
/// always have 3 digits. It is for extensions that end after byte 99. For
/// example, this `X` record declares `MOT` in bytes 99 to 101 of each `B`
/// record:
///
/// ```text
/// X001099101MOT
/// ```
///
/// The line holds only the extensions that the `I` record doesn't declare. The
/// layout in [`Record::X`](crate::Record::X) holds the extensions of the `I`
/// record, followed by the extensions of the `X` record.
///
/// # Offsets in this type
///
/// This type does not store the byte positions of the file. Each
/// [`ExtensionEntry`] has an offset that counts from 0 at the first extension
/// byte, and a width. So the same layout fits all four records. In the example
/// of the `I` record above, `FXA` has offset 0 and width 3, and `ENL` has
/// offset 3 and width 3.
///
/// # Rules
///
/// The extensions of a layout follow each other with no gaps, from offset 0.
/// The layout declares each TLC once. [`ExtensionRecord::new()`] checks these
/// rules. Some real files break them. [`ExtensionRecord::new_lenient()`]
/// accepts a layout that breaks them, and so does a [`Reader`](crate::Reader)
/// whose [`Policy`](crate::Policy) allows it.
///
/// The extensions are always in ascending order of offset, with no overlap.
/// [`ExtensionRecord::new_lenient()`] returns an error for any other entries,
/// and the reader reports such a line as
/// [malformed](crate::LineErrorKind::Malformed), whatever the policy.
///
/// Some flight recorders write an `I`, `J` or `M` record with byte positions
/// above 99, which then have 3 digits. The [`Writer`](crate::Writer) writes
/// them like that, and the reader accepts them only when
/// [`Policy::allow_three_digit_byte_positions()`](crate::Policy::allow_three_digit_byte_positions)
/// allows it. The writer rejects a layout with a byte position above 999. It
/// also rejects an `I`, `J` or `M` record with more than 99 extensions, because
/// the count has 2 digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ExtensionRecord {
    /// The entries in ascending order of offset, with no overlap.
    entries: Vec<ExtensionEntry>,
    /// The offset after the last entry.
    ///
    /// Extensions that follow the layout have exactly this number of bytes.
    length: usize,
    /// The entries of the [`DIGIT_CODES`], whose values must be all digits or
    /// all `?`.
    digit_entries: Vec<ExtensionEntry>,
}

/// One extension of an [extension layout](ExtensionRecord): its TLC, its offset
/// and its width.
///
/// For example, in the `I` record `I023638FXA3941ENL`, `ENL` has offset 3 and
/// width 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtensionEntry {
    /// The TLC of the extension.
    pub code: Tlc,
    /// The first byte of the extension.
    ///
    /// It counts from 0 at the first extension byte, so the `I` record start
    /// byte 36 is offset 0.
    pub offset: u16,
    /// The number of bytes of the extension.
    pub width: u16,
}

/// The error for entries that do not form an
/// [extension layout](ExtensionRecord).
///
/// [`ExtensionRecord::new()`], [`ExtensionRecord::new_lenient()`] and
/// [`ExtensionRecord::contiguous()`] return it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensionRecord {
    /// An entry has a width of 0.
    #[error("the extension has a width of zero")]
    EmptyRange,
    /// An entry starts before the end of the entry before it.
    ///
    /// Entries must be in ascending order of offset.
    #[error("the extension starts at or before the end of the previous one")]
    Overlap,
    /// The entries do not follow each other with no gaps from offset 0.
    ///
    /// Only [`ExtensionRecord::new()`] returns it.
    #[error("the extensions aren't back to back from the first byte after the basic data")]
    Gap,
    /// Two entries have the same TLC.
    ///
    /// Only [`ExtensionRecord::new()`] and [`ExtensionRecord::contiguous()`]
    /// return it.
    #[error("the extension code is declared twice")]
    DuplicateCode,
    /// An entry of [`ExtensionRecord::contiguous()`] starts after offset 65535,
    /// which [`ExtensionEntry::offset`] cannot hold.
    #[error("the extension starts beyond offset 65535")]
    OffsetOverflow,
}

/// The extensions of one record: the data after the basic data of a `B` record,
/// or after the time of a `K` or `N` record.
///
/// The IGC specification calls this data "additions". A flight recorder can
/// add data to each [fix](crate::BRecord), such as the [`FixAccuracy`] or the
/// [`EngineNoiseLevel`]. `K` and `N` records hold only extensions after their
/// time. Each extension has a [TLC](Tlc) and a fixed number of bytes. The
/// [extension layout](ExtensionRecord) of the last `I`, `X`, `J` or `M` record
/// gives the TLC, the offset and the width of each extension.
///
/// Read a typed value with [`Extensions::get()`] and a
/// [marker type](ExtensionValue), such as [`FixAccuracy`]. The marker type
/// gives the unit. Read the bytes as they are with [`Extensions::get_bytes()`]
/// or [`Extensions::iter()`]. To build extensions for writing, use an
/// [`ExtensionsBuilder`].
///
/// # Examples
///
/// ```
/// # use std::sync::Arc;
/// # use igcfile::{EngineNoiseLevel, ExtensionRecord, Extensions, FixAccuracy, Tlc};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// // The layout of the I record I023638FXA3941ENL.
/// let layout = ExtensionRecord::contiguous([(Tlc::FXA, 3), (Tlc::ENL, 3)])?;
/// let extensions = Extensions::new(Arc::new(layout), &b"012???"[..])?;
///
/// assert_eq!(extensions.get::<FixAccuracy>(), Some(12));
/// // The ??? bytes mean that the data is not available.
/// assert_eq!(extensions.get::<EngineNoiseLevel>(), None);
/// assert_eq!(extensions.get_bytes(Tlc::ENL), Some(&b"???"[..]));
/// # Ok(()) }
/// ```
///
/// # Rules
///
/// No byte is below 0x20. The bytes can have another length than the layout
/// declares, through [`Extensions::new_lenient()`] or
/// [`Policy::allow_extension_length_mismatch()`](crate::Policy::allow_extension_length_mismatch).
/// Then the offsets of the layout are not reliable, so every lookup returns
/// `None` and [`Extensions::iter()`] yields nothing. When the length is
/// correct, every `LAD`, `LOD`, `TDS`, `DAG` and `DAP` value is all digits, or
/// all `?` when the digits are not available. The [`Reader`](crate::Reader)
/// reports a record with any other value of these TLCs as
/// [malformed](crate::LineErrorKind::Malformed), whatever the policy.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Extensions {
    layout: Arc<ExtensionRecord>,
    /// All bytes after the basic data of a `B` record, or after the time of a
    /// `K` or `N` record.
    bytes: Bytes,
}

/// The error for bytes that do not form [`Extensions`].
///
/// [`Extensions::new()`] and [`Extensions::new_lenient()`] return it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensions {
    /// The bytes hold a byte below 0x20, which no line can hold.
    #[error("the extensions hold a byte below 0x20")]
    ControlByte,
    /// The bytes do not have the length that the layout declares.
    ///
    /// Only [`Extensions::new()`] returns it.
    #[error("the length of the extensions differs from the layout")]
    LengthMismatch,
    /// A `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all digits nor
    /// all `?`.
    #[error("a LAD, LOD, TDS, DAG or DAP value is neither all digits nor all `?`")]
    InvalidDigits,
}

/// The TLCs whose values add decimal digits to a field of the fix: `LAD` and
/// `LOD` to the minutes of the latitude and longitude, `TDS` to the seconds,
/// and `DAG` and `DAP` to the metres of the GNSS and pressure altitude.
///
/// Their values are all digits, or all `?` when the digits are not available.
const DIGIT_CODES: [Tlc; 5] = [Tlc::LAD, Tlc::LOD, Tlc::TDS, Tlc::DAG, Tlc::DAP];

/// The settings of a [`Policy`](crate::Policy) that
/// [`ExtensionRecord::parse()`] and [`ExtensionRecord::parse_x_record()`] use.
#[derive(Debug, Clone, Copy)]
pub struct ExtensionRecordParsePolicy {
    /// The value of [`Policy::allow_extension_gaps()`][setting].
    ///
    /// [setting]: crate::Policy::allow_extension_gaps
    pub allow_gaps: bool,
    /// The value of [`Policy::allow_duplicate_extension_codes()`][setting].
    ///
    /// [setting]: crate::Policy::allow_duplicate_extension_codes
    pub allow_duplicate_codes: bool,
    /// The value of [`Policy::allow_three_digit_byte_positions()`][setting].
    ///
    /// [setting]: crate::Policy::allow_three_digit_byte_positions
    pub allow_three_digit_byte_positions: bool,
}

impl ExtensionRecord {
    /// Creates an extension layout that has no gaps and declares each TLC once.
    ///
    /// The entries must follow each other with no gaps from offset 0, and each
    /// TLC must be different. [`ExtensionRecord::contiguous()`] computes the
    /// offsets from the widths.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensionRecord::Gap`] when an entry starts after the end of
    ///   the entry before it, or the first entry starts after offset 0.
    /// - [`InvalidExtensionRecord::DuplicateCode`] when two entries have the
    ///   same TLC.
    /// - The errors of [`ExtensionRecord::new_lenient()`].
    pub fn new(
        entries: impl IntoIterator<Item = ExtensionEntry>,
    ) -> Result<ExtensionRecord, InvalidExtensionRecord> {
        let record = ExtensionRecord::new_lenient(entries)?;
        if has_gaps(&record.entries) {
            return Err(InvalidExtensionRecord::Gap);
        }
        if has_duplicate_codes(&record.entries) {
            return Err(InvalidExtensionRecord::DuplicateCode);
        }
        Ok(record)
    }

    /// Creates an extension layout that can have gaps and declare a TLC twice.
    ///
    /// Some real files break these rules. The bytes in a gap belong to no
    /// extension.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensionRecord::EmptyRange`] when an entry has a width of 0.
    /// - [`InvalidExtensionRecord::Overlap`] when an entry starts before the
    ///   end of the entry before it.
    pub fn new_lenient(
        entries: impl IntoIterator<Item = ExtensionEntry>,
    ) -> Result<ExtensionRecord, InvalidExtensionRecord> {
        let entries: Vec<_> = entries.into_iter().collect();
        if entries.iter().any(|entry| entry.width == 0) {
            return Err(InvalidExtensionRecord::EmptyRange);
        }
        let overlap = entries
            .windows(2)
            .any(|pair| usize::from(pair[1].offset) < pair[0].end());
        if overlap {
            return Err(InvalidExtensionRecord::Overlap);
        }
        let length = entries.last().map_or(0, ExtensionEntry::end);
        let digit_entries = entries
            .iter()
            .filter(|entry| DIGIT_CODES.contains(&entry.code))
            .copied()
            .collect();
        Ok(ExtensionRecord {
            entries,
            length,
            digit_entries,
        })
    }

    /// Creates an extension layout from the TLC and width of each extension.
    ///
    /// The extensions follow each other with no gaps from offset 0.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensionRecord::OffsetOverflow`] when an extension would
    ///   start after offset 65535.
    /// - [`InvalidExtensionRecord::EmptyRange`] when an extension has a width
    ///   of 0.
    /// - [`InvalidExtensionRecord::DuplicateCode`] when two extensions have
    ///   the same TLC.
    pub fn contiguous(
        entries: impl IntoIterator<Item = (Tlc, u16)>,
    ) -> Result<ExtensionRecord, InvalidExtensionRecord> {
        let mut next_offset = 0usize;
        let entries = entries.into_iter().map(|(code, width)| {
            let offset = u16::try_from(next_offset);
            let offset = offset.map_err(|_| InvalidExtensionRecord::OffsetOverflow)?;
            next_offset += usize::from(width);
            Ok(ExtensionEntry {
                code,
                offset,
                width,
            })
        });
        ExtensionRecord::new(entries.collect::<Result<Vec<_>, _>>()?)
    }

    /// Returns the entries in ascending order of offset.
    pub fn entries(&self) -> &[ExtensionEntry] {
        &self.entries
    }

    /// Parses an `I`, `J` or `M` record from the bytes after the record letter.
    ///
    /// `first_byte` is the byte position of the first extension byte in the
    /// records that the layout applies to, counted from 1 at the record letter.
    ///
    /// Returns [`LineErrorKind::Malformed`] when [`parse_entries()`] returns
    /// `None`, and a violation for gaps, duplicate TLCs or 3-digit byte
    /// positions that `policy` does not allow.
    pub(crate) fn parse(
        bytes: &[u8],
        first_byte: u16,
        policy: ExtensionRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        // The length of the entries in the line tells how many byte positions
        // have 3 digits, so trailing spaces would make the record unreadable.
        let bytes = bytes.trim_ascii_end();
        let entries = parse_entries(bytes, first_byte).ok_or(LineErrorKind::Malformed)?;
        let record = ExtensionRecord::from_parsed(entries, policy)?;
        let three_digits = usize::from(first_byte) + record.length - 1 > 99;
        if three_digits && !policy.allow_three_digit_byte_positions {
            let violation = Violation::ThreeDigitBytePositions;
            return Err(LineErrorKind::Policy(violation));
        }
        Ok(record)
    }

    /// Parses an `X` record from the bytes after the record letter, and returns
    /// the layout of the last `I` record with the entries of the `X` record
    /// added.
    ///
    /// Returns [`LineErrorKind::Malformed`] when [`parse_x_entries()`] returns
    /// `None`, and a violation for gaps or duplicate TLCs that `policy` does
    /// not allow.
    pub(crate) fn parse_x_record(
        bytes: &[u8],
        i_layout: &ExtensionRecord,
        policy: ExtensionRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        let entries = parse_x_entries(bytes.trim_ascii_end(), i_layout.entries.clone());
        ExtensionRecord::from_parsed(entries.ok_or(LineErrorKind::Malformed)?, policy)
    }

    /// Creates the layout of a parsed record, with the gaps and duplicate TLCs
    /// that the policy allows.
    fn from_parsed(
        entries: Vec<ExtensionEntry>,
        policy: ExtensionRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        let violation = if has_gaps(&entries) && !policy.allow_gaps {
            Violation::ExtensionGaps
        } else if has_duplicate_codes(&entries) && !policy.allow_duplicate_codes {
            Violation::DuplicateExtensionCodes
        } else {
            return ExtensionRecord::new_lenient(entries).map_err(|_| LineErrorKind::Malformed);
        };
        Err(LineErrorKind::Policy(violation))
    }

    /// Writes an `I`, `J` or `M` record: the record `letter`, the count and the
    /// entries, without a line ending.
    ///
    /// `first_byte` is the byte position of the first extension byte in the
    /// records that the layout applies to, counted from 1 at the record letter.
    /// A byte position above 99 gets 3 digits.
    ///
    /// Returns [`InvalidRecord::ExtensionCount`] for more than 99 entries and
    /// [`InvalidRecord::BytePosition`] for a byte position above 999, before it
    /// writes anything.
    pub(crate) fn write(
        &self,
        out: &mut impl io::Write,
        letter: u8,
        first_byte: u16,
    ) -> Result<(), WriteError> {
        if self.entries.len() > MAX_ENTRIES {
            return Err(InvalidRecord::ExtensionCount.into());
        }
        write_entries(out, letter, &self.entries, first_byte, 2)
    }

    /// Writes an `X` record with the entries that follow the entries of
    /// `i_layout`, the layout of the last `I` record, without a line ending.
    ///
    /// Returns [`InvalidRecord::XRecordLayout`] when the layout does not start
    /// with the entries of `i_layout`, and [`InvalidRecord::BytePosition`] for
    /// a byte position above 999, before it writes anything.
    pub(crate) fn write_x_record(
        &self,
        out: &mut impl io::Write,
        i_layout: &ExtensionRecord,
    ) -> Result<(), WriteError> {
        let entries = self.entries.strip_prefix(&i_layout.entries[..]);
        let entries = entries.ok_or(InvalidRecord::XRecordLayout)?;
        write_entries(out, b'X', entries, FIRST_EXTENSION_BYTE, 3)
    }
}

impl ExtensionEntry {
    /// Returns the offset of the first byte after the extension.
    fn end(&self) -> usize {
        usize::from(self.offset) + usize::from(self.width)
    }

    /// Returns the offsets of the bytes of the extension.
    fn range(&self) -> Range<usize> {
        usize::from(self.offset)..self.end()
    }
}

impl Extensions {
    /// Parses the extensions of a `B` record from the bytes after its basic
    /// data, or of a `K` or `N` record from the bytes after its time.
    ///
    /// It doesn't check for bytes below 0x20, because the reader checks the
    /// whole line for them first.
    ///
    /// Returns [`Violation::ExtensionLengthMismatch`] when the length differs
    /// from `layout`, unless `allow_length_mismatch` is true. Returns
    /// [`LineErrorKind::Malformed`] when the length matches `layout` and a
    /// `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all digits nor all
    /// `?`.
    pub(crate) fn parse(
        bytes: Bytes,
        layout: &Arc<ExtensionRecord>,
        allow_length_mismatch: bool,
    ) -> Result<Extensions, LineErrorKind> {
        let extensions = Extensions::new_without_control_bytes(layout.clone(), bytes);
        let extensions = extensions.map_err(|_| LineErrorKind::Malformed)?;
        if !extensions.has_declared_length() && !allow_length_mismatch {
            return Err(LineErrorKind::Policy(Violation::ExtensionLengthMismatch));
        }
        Ok(extensions)
    }

    /// Creates extensions from bytes with the length that the layout declares.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensions::ControlByte`] when a byte is below 0x20.
    /// - [`InvalidExtensions::LengthMismatch`] when the bytes do not have the
    ///   length that the layout declares.
    /// - [`InvalidExtensions::InvalidDigits`] when a `LAD`, `LOD`, `TDS`,
    ///   `DAG` or `DAP` value is neither all digits nor all `?`.
    pub fn new(
        layout: Arc<ExtensionRecord>,
        bytes: impl Into<Bytes>,
    ) -> Result<Extensions, InvalidExtensions> {
        let extensions = Extensions::new_lenient(layout, bytes)?;
        if !extensions.has_declared_length() {
            return Err(InvalidExtensions::LengthMismatch);
        }
        Ok(extensions)
    }

    /// Creates extensions from bytes of any length.
    ///
    /// When the length differs from the layout, the lookups return `None`.
    /// [`Extensions::as_bytes()`] still returns the bytes.
    ///
    /// # Errors
    ///
    /// - [`InvalidExtensions::ControlByte`] when a byte is below 0x20.
    /// - [`InvalidExtensions::InvalidDigits`] when the length matches the
    ///   layout and a `LAD`, `LOD`, `TDS`, `DAG` or `DAP` value is neither all
    ///   digits nor all `?`.
    pub fn new_lenient(
        layout: Arc<ExtensionRecord>,
        bytes: impl Into<Bytes>,
    ) -> Result<Extensions, InvalidExtensions> {
        let bytes = bytes.into();
        if bytes.iter().any(|&byte| byte < 0x20) {
            return Err(InvalidExtensions::ControlByte);
        }
        Extensions::new_without_control_bytes(layout, bytes)
    }

    /// Creates extensions like [`Extensions::new_lenient()`], for bytes that
    /// the caller knows to hold no byte below 0x20.
    fn new_without_control_bytes(
        layout: Arc<ExtensionRecord>,
        bytes: Bytes,
    ) -> Result<Extensions, InvalidExtensions> {
        let extensions = Extensions { layout, bytes };
        let valid = extensions
            .digit_values()
            .all(|(_, value)| is_digits_or_unavailable(value));
        if !valid {
            return Err(InvalidExtensions::InvalidDigits);
        }
        Ok(extensions)
    }

    /// Returns the extension layout of the record.
    pub fn layout(&self) -> &Arc<ExtensionRecord> {
        &self.layout
    }

    /// Returns all bytes after the basic data of a `B` record, or after the
    /// time of a `K` or `N` record, as the file holds them.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Returns the bytes of the first extension with the TLC.
    ///
    /// Returns `None` when the layout does not declare the TLC, or when the
    /// length of the bytes differs from the layout.
    pub fn get_bytes(&self, code: Tlc) -> Option<&[u8]> {
        let find = |(entry_code, _): &(Tlc, &[u8])| *entry_code == code;
        // `BRecord` looks up the digit codes for every fix, so these lookups
        // search only the short list of digit entries.
        let value = if DIGIT_CODES.contains(&code) {
            self.digit_values().find(find)
        } else {
            self.iter().find(find)
        };
        value.map(|(_, bytes)| bytes)
    }

    /// Returns the digits of the first extension with the TLC, which must be
    /// one of the [`DIGIT_CODES`].
    ///
    /// Returns `None` when [`Extensions::get_bytes()`] does, and for `?` bytes.
    pub(crate) fn get_digits(&self, code: Tlc) -> Option<&[u8]> {
        // The value is all digits or all `?`, so the first byte is enough.
        let value = self.get_bytes(code)?;
        (value[0] != b'?').then_some(value)
    }

    /// Returns the typed value of the first extension with the TLC of `T`.
    ///
    /// Returns `None` when [`Extensions::get_bytes()`] does, and when
    /// [`ExtensionValue::decode()`] does, such as for `?` bytes.
    pub fn get<T: ExtensionValue>(&self) -> Option<T::Value> {
        T::decode(self.get_bytes(T::CODE)?)
    }

    /// Returns the TLC and the bytes of each extension in layout order.
    ///
    /// Yields nothing when the length of the bytes differs from the layout.
    pub fn iter(&self) -> impl Iterator<Item = (Tlc, &[u8])> {
        self.values(&self.layout.entries)
    }

    /// Returns the TLC and the bytes of each extension of the [`DIGIT_CODES`]
    /// in layout order.
    fn digit_values(&self) -> impl Iterator<Item = (Tlc, &[u8])> {
        self.values(&self.layout.digit_entries)
    }

    /// Returns the TLC and the bytes of each entry, or nothing when the length
    /// of the bytes differs from the layout.
    ///
    /// The entries must be entries of the layout.
    fn values<'a>(
        &'a self,
        entries: &'a [ExtensionEntry],
    ) -> impl Iterator<Item = (Tlc, &'a [u8])> {
        let entries = if self.has_declared_length() {
            entries
        } else {
            &[]
        };
        entries
            .iter()
            .map(|entry| (entry.code, &self.bytes[entry.range()]))
    }

    /// Returns whether the bytes have the length that the layout declares.
    pub(crate) fn has_declared_length(&self) -> bool {
        self.bytes.len() == self.layout.length
    }
}

/// Returns whether the value is all digits, or all `?` for digits that are not
/// available.
fn is_digits_or_unavailable(value: &[u8]) -> bool {
    value.iter().all(u8::is_ascii_digit) || value.iter().all(|&byte| byte == b'?')
}

/// Returns whether the entries leave a gap, before the first entry or between
/// two entries.
fn has_gaps(entries: &[ExtensionEntry]) -> bool {
    let mut next_offset = 0;
    entries.iter().any(|entry| {
        let gap = usize::from(entry.offset) != next_offset;
        next_offset = entry.end();
        gap
    })
}

fn has_duplicate_codes(entries: &[ExtensionEntry]) -> bool {
    let mut codes = HashSet::new();
    !entries.iter().all(|entry| codes.insert(entry.code))
}

/// Parses the count and the entries of an `I`, `J` or `M` record.
///
/// `first_byte` is the byte position of offset 0, counted from 1 at the record
/// letter. Returns `None` when the count, a byte position or a TLC does not
/// parse, or when the entries do not fit the length of `bytes`, do not ascend,
/// overlap or start before `first_byte`.
///
/// A byte position has 2 digits, or 3 digits above 99. A TLC can start with
/// digits, so the digits alone do not show where a byte position ends. Instead,
/// an entry takes 7 bytes with 2-digit byte positions and one more byte for
/// each 3-digit byte position. So the length of `bytes` tells how many byte
/// positions have 3 digits. The byte positions ascend, so these are the last
/// ones.
fn parse_entries(bytes: &[u8], first_byte: u16) -> Option<Vec<ExtensionEntry>> {
    let (count, ranges) = split_number(bytes, 2)?;
    let count = usize::from(count);
    let three_digits = ranges.len().checked_sub(7 * count)?;
    let two_digits = (2 * count).checked_sub(three_digits)?;
    let digit_counts = iter::repeat_n(2, two_digits).chain(iter::repeat_n(3, three_digits));
    let entries = parse_ranges(ranges, digit_counts, first_byte, Vec::with_capacity(count))?;
    let positions = entries.iter().flat_map(|entry| {
        let start = first_byte + entry.offset;
        [start, start + entry.width - 1]
    });
    let above_99 = positions.filter(|&position| position > 99).count();
    (above_99 == three_digits).then_some(entries)
}

/// Parses the count and the entries of an `X` record, and adds them to the
/// `entries` of the last `I` record.
///
/// Returns `None` when the count does not parse, and in the same cases as
/// [`parse_ranges()`]. The count and the byte positions always have 3 digits.
fn parse_x_entries(bytes: &[u8], entries: Vec<ExtensionEntry>) -> Option<Vec<ExtensionEntry>> {
    let (count, ranges) = split_number(bytes, 3)?;
    let digit_counts = iter::repeat_n(3, 2 * usize::from(count));
    parse_ranges(ranges, digit_counts, FIRST_EXTENSION_BYTE, entries)
}

/// Parses the entries in `bytes` and adds them to `entries`.
///
/// `digit_counts` gives the number of digits of each byte position, and
/// `first_byte` is the byte position of offset 0, counted from 1 at the record
/// letter. Returns `None` when a byte position or a TLC does not parse, or when
/// the parsed entries do not fill `bytes`, do not ascend, overlap, or start
/// before `first_byte` or the end of the last entry.
fn parse_ranges(
    mut bytes: &[u8],
    mut digit_counts: impl Iterator<Item = usize>,
    first_byte: u16,
    mut entries: Vec<ExtensionEntry>,
) -> Option<Vec<ExtensionEntry>> {
    while let (Some(start_digits), Some(end_digits)) = (digit_counts.next(), digit_counts.next()) {
        let (start, rest) = split_number(bytes, start_digits)?;
        let (end, rest) = split_number(rest, end_digits)?;
        let (code, rest) = rest.split_at_checked(3)?;
        let offset = start.checked_sub(first_byte)?;
        let next_offset = entries.last().map_or(0, ExtensionEntry::end);
        if end < start || usize::from(offset) < next_offset {
            return None;
        }
        entries.push(ExtensionEntry {
            code: Tlc::try_from(code).ok()?,
            offset,
            width: end - start + 1,
        });
        bytes = rest;
    }
    bytes.is_empty().then_some(entries)
}

/// Splits a number of `digits` digits from the start of `bytes`, and returns
/// the bytes after it.
fn split_number(bytes: &[u8], digits: usize) -> Option<(u16, &[u8])> {
    let (field, rest) = bytes.split_at_checked(digits)?;
    Some((number(field)?, rest))
}

/// Writes the record `letter`, the count and the entries, without a line
/// ending.
///
/// `first_byte` is the byte position of offset 0, counted from 1 at the record
/// letter. The count and the byte positions have at least `digits` digits.
///
/// Returns [`InvalidRecord::BytePosition`] before it writes anything when a
/// byte position is above 999.
fn write_entries(
    out: &mut impl io::Write,
    letter: u8,
    entries: &[ExtensionEntry],
    first_byte: u16,
    digits: usize,
) -> Result<(), WriteError> {
    let length = entries.last().map_or(0, ExtensionEntry::end);
    if usize::from(first_byte) + length - 1 > MAX_BYTE_POSITION {
        return Err(InvalidRecord::BytePosition.into());
    }
    out.write_all(&[letter])?;
    write!(out, "{:0digits$}", entries.len())?;
    for entry in entries {
        let start = first_byte + entry.offset;
        let end = start + entry.width - 1;
        write!(out, "{start:0digits$}{end:0digits$}")?;
        out.write_all(entry.code.as_bytes())?;
    }
    Ok(())
}
