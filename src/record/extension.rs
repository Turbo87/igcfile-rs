use std::collections::HashSet;
use std::io;
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use bytes::Bytes;

use super::number;
use crate::{LineErrorKind, Tlc, Violation};

mod builder;
mod value;

pub use builder::{ExtensionsBuilder, InvalidExtensionField, MissingExtensionValue};
pub use value::{
    EngineNoiseLevel, ExtensionValue, FixAccuracy, GroundSpeed, InvalidExtensionValue,
    OutsideAirTemperature, TotalEnergyVario, TrueAirspeed, TrueTrack, VerticalAcceleration,
    WindDirection, WindSpeed,
};

/// The most entries that the 2-digit count field of an I, J or M record holds.
const MAX_ENTRIES: usize = 99;

/// The 1-based byte of the first extension of a K or N record, after the
/// time.
pub(crate) const FIRST_EXTENSION_BYTE_AFTER_TIME: u16 = 8;

/// The declaration of the extensions that follow the fixed fields of B, K or N
/// records, which an I, J or M record holds.
///
/// Offsets count from 0 at the first byte after the fixed fields, so the same
/// entry describes an I record from byte 36 and a J or M record from byte 8.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ExtensionRecord {
    entries: Vec<ExtensionEntry>,
    /// The offset after the last entry, which is the length of matching
    /// extension bytes.
    length: usize,
    /// The LAD, LOD and TDS entries, whose values must be all digits.
    digit_entries: Vec<ExtensionEntry>,
}

/// One extension of an [`ExtensionRecord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtensionEntry {
    pub code: Tlc,
    /// The first byte of the extension, counted from 0 at the first byte after
    /// the fixed fields.
    pub offset: u8,
    /// The number of bytes of the extension.
    pub width: u8,
}

/// The reason entries don't form an [`ExtensionRecord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensionRecord {
    #[error("the extension has a width of zero")]
    EmptyRange,
    #[error("the extension starts at or before the end of the previous one")]
    Overlap,
    #[error("the extensions aren't back to back from the first byte after the fixed fields")]
    Gap,
    #[error("the extension code is declared twice")]
    DuplicateCode,
    #[error("the extensions are more than the 99 that the count field holds")]
    TooManyEntries,
    #[error("the extension starts beyond offset 255")]
    OffsetOverflow,
}

/// The extensions of a B, K or N record, which pair the bytes after the fixed
/// fields with the declaration of the I, J or M record before it.
///
/// The bytes never hold a byte below 0x20. When their length differs from the
/// declaration, the positions of the extensions are unreliable, so every
/// lookup returns `None` and [`Extensions::iter()`] yields nothing. Otherwise,
/// every LAD, LOD and TDS value is all digits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Extensions {
    declaration: Arc<ExtensionRecord>,
    bytes: Bytes,
}

/// The reason bytes don't form [`Extensions`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidExtensions {
    #[error("the extensions hold a byte below 0x20")]
    ControlByte,
    #[error("the length of the extensions differs from the declaration")]
    LengthMismatch,
    #[error("a LAD, LOD or TDS value isn't all digits")]
    NotDigits,
}

/// The codes of the extensions whose values hold further decimal digits of a
/// field of the fix.
const DIGIT_CODES: [Tlc; 3] = [Tlc::LAD, Tlc::LOD, Tlc::TDS];

/// The deviations from the specification that [`ExtensionRecord::parse()`]
/// accepts.
#[derive(Debug, Clone, Copy)]
pub struct ExtensionRecordParsePolicy {
    pub allow_gaps: bool,
    pub allow_duplicate_codes: bool,
    pub allow_three_digit_byte_positions: bool,
}

impl ExtensionRecord {
    /// Entries back to back from offset 0, each with a code of its own.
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

    /// Entries in ascending order that don't overlap, which may leave gaps and
    /// declare a code twice.
    pub fn new_lenient(
        entries: impl IntoIterator<Item = ExtensionEntry>,
    ) -> Result<ExtensionRecord, InvalidExtensionRecord> {
        let entries: Vec<_> = entries.into_iter().collect();
        if entries.len() > MAX_ENTRIES {
            return Err(InvalidExtensionRecord::TooManyEntries);
        }
        if entries.iter().any(|entry| entry.width == 0) {
            return Err(InvalidExtensionRecord::EmptyRange);
        }
        let overlap = entries
            .windows(2)
            .any(|pair| u16::from(pair[1].offset) < pair[0].end());
        if overlap {
            return Err(InvalidExtensionRecord::Overlap);
        }
        let length = entries.last().map_or(0, |entry| entry.range().end);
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

    /// Entries of the given codes and widths back to back from offset 0, which
    /// [`ExtensionRecord::new()`] then checks.
    pub fn contiguous(
        entries: impl IntoIterator<Item = (Tlc, u8)>,
    ) -> Result<ExtensionRecord, InvalidExtensionRecord> {
        let mut next_offset = 0;
        let entries = entries.into_iter().map(|(code, width)| {
            let offset = u8::try_from(next_offset);
            let offset = offset.map_err(|_| InvalidExtensionRecord::OffsetOverflow)?;
            next_offset += u16::from(width);
            Ok(ExtensionEntry {
                code,
                offset,
                width,
            })
        });
        ExtensionRecord::new(entries.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn entries(&self) -> &[ExtensionEntry] {
        &self.entries
    }

    /// The I, J or M record read from the bytes after the record letter, whose
    /// extensions start at the 1-based byte `first_byte`.
    pub(crate) fn parse(
        bytes: &[u8],
        first_byte: u16,
        policy: ExtensionRecordParsePolicy,
    ) -> Result<Self, LineErrorKind> {
        let bytes = bytes.trim_ascii_end();
        let (count, rest) = bytes.split_at_checked(2).ok_or(LineErrorKind::Malformed)?;
        let count: usize = number(count).ok_or(LineErrorKind::Malformed)?;
        let entries = parse_entries(rest, count, first_byte).ok_or(LineErrorKind::Malformed)?;
        let last_position = entries.last().map(|entry| first_byte + entry.end() - 1);
        let three_digits = last_position.is_some_and(|position| position > 99);
        let violation = if has_gaps(&entries) && !policy.allow_gaps {
            Violation::ExtensionGaps
        } else if has_duplicate_codes(&entries) && !policy.allow_duplicate_codes {
            Violation::DuplicateExtensionCodes
        } else if three_digits && !policy.allow_three_digit_byte_positions {
            Violation::ThreeDigitBytePositions
        } else {
            return ExtensionRecord::new_lenient(entries).map_err(|_| LineErrorKind::Malformed);
        };
        Err(LineErrorKind::Policy(violation))
    }

    /// Writes the record after its record letter, with the extensions starting
    /// at the 1-based byte `first_byte`.
    pub(crate) fn write(&self, out: &mut impl io::Write, first_byte: u16) -> io::Result<()> {
        write!(out, "{:02}", self.entries.len())?;
        for entry in &self.entries {
            let start = first_byte + u16::from(entry.offset);
            let end = start + u16::from(entry.width) - 1;
            write!(out, "{start:02}{end:02}")?;
            out.write_all(entry.code.as_bytes())?;
        }
        Ok(())
    }
}

impl ExtensionEntry {
    /// The offset of the first byte after the extension.
    fn end(&self) -> u16 {
        u16::from(self.offset) + u16::from(self.width)
    }

    fn range(&self) -> Range<usize> {
        usize::from(self.offset)..usize::from(self.end())
    }
}

impl Extensions {
    /// The extensions of a B, K or N record read from `bytes`, which
    /// `declaration` declares.
    pub(crate) fn parse(
        bytes: Bytes,
        declaration: &Arc<ExtensionRecord>,
        allow_length_mismatch: bool,
    ) -> Result<Extensions, LineErrorKind> {
        let extensions = Extensions::new_without_control_bytes(declaration.clone(), bytes);
        let extensions = extensions.map_err(|_| LineErrorKind::Malformed)?;
        if !extensions.has_declared_length() && !allow_length_mismatch {
            return Err(LineErrorKind::Policy(Violation::ExtensionLengthMismatch));
        }
        Ok(extensions)
    }

    /// Bytes as long as the declaration declares, with LAD, LOD and TDS values
    /// of digits.
    pub fn new(
        declaration: Arc<ExtensionRecord>,
        bytes: impl Into<Bytes>,
    ) -> Result<Extensions, InvalidExtensions> {
        let extensions = Extensions::new_lenient(declaration, bytes)?;
        if !extensions.has_declared_length() {
            return Err(InvalidExtensions::LengthMismatch);
        }
        Ok(extensions)
    }

    /// Bytes of any length, whose extensions are then unavailable unless the
    /// length matches the declaration. LAD, LOD and TDS values of other bytes
    /// than digits are rejected only when it does.
    pub fn new_lenient(
        declaration: Arc<ExtensionRecord>,
        bytes: impl Into<Bytes>,
    ) -> Result<Extensions, InvalidExtensions> {
        let bytes = bytes.into();
        if bytes.iter().any(|&byte| byte < 0x20) {
            return Err(InvalidExtensions::ControlByte);
        }
        Extensions::new_without_control_bytes(declaration, bytes)
    }

    /// Like [`Extensions::new_lenient()`] for bytes that hold no control
    /// bytes, which the reader has already checked for the whole line.
    fn new_without_control_bytes(
        declaration: Arc<ExtensionRecord>,
        bytes: Bytes,
    ) -> Result<Extensions, InvalidExtensions> {
        let extensions = Extensions { declaration, bytes };
        let digits = extensions
            .digit_values()
            .all(|(_, value)| value.iter().all(u8::is_ascii_digit));
        if !digits {
            return Err(InvalidExtensions::NotDigits);
        }
        Ok(extensions)
    }

    pub fn declaration(&self) -> &Arc<ExtensionRecord> {
        &self.declaration
    }

    /// The bytes after the fixed fields, as the record holds them.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes of the first extension with the code.
    pub fn get_bytes(&self, code: Tlc) -> Option<&[u8]> {
        let find = |(entry_code, _): &(Tlc, &[u8])| *entry_code == code;
        let value = if DIGIT_CODES.contains(&code) {
            self.digit_values().find(find)
        } else {
            self.iter().find(find)
        };
        value.map(|(_, bytes)| bytes)
    }

    /// The value of the first extension with the code of `T`.
    pub fn get<T: ExtensionValue>(&self) -> Option<T::Value> {
        T::decode(self.get_bytes(T::CODE)?)
    }

    /// The codes and bytes of the extensions in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = (Tlc, &[u8])> {
        self.values(&self.declaration.entries)
    }

    /// The codes and bytes of the LAD, LOD and TDS extensions in declaration
    /// order.
    fn digit_values(&self) -> impl Iterator<Item = (Tlc, &[u8])> {
        self.values(&self.declaration.digit_entries)
    }

    /// The codes and bytes of the entries, which are entries of the
    /// declaration.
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

    pub(crate) fn has_declared_length(&self) -> bool {
        self.bytes.len() == self.declaration.length
    }
}

/// Whether the value is all digits, if its code requires that.
fn has_required_digits(code: Tlc, value: &[u8]) -> bool {
    !DIGIT_CODES.contains(&code) || value.iter().all(u8::is_ascii_digit)
}

fn has_gaps(entries: &[ExtensionEntry]) -> bool {
    let mut next_offset = 0;
    entries.iter().any(|entry| {
        let gap = u16::from(entry.offset) != next_offset;
        next_offset = entry.end();
        gap
    })
}

fn has_duplicate_codes(entries: &[ExtensionEntry]) -> bool {
    let mut codes = HashSet::new();
    !entries.iter().all(|entry| codes.insert(entry.code))
}

/// The entries of the `count` ranges that `bytes` declare from the 1-based
/// byte `first_byte`, unless the count doesn't fit the length of `bytes`.
///
/// A byte position has 2 digits, or 3 digits above 99, and a code can start
/// with digits. A range takes 7 bytes with 2-digit positions and one more for
/// each 3-digit position, so the length of `bytes` says how many positions
/// have 3 digits. Since the positions ascend, these are the last ones.
fn parse_entries(mut bytes: &[u8], count: usize, first_byte: u16) -> Option<Vec<ExtensionEntry>> {
    let three_digits = bytes.len().checked_sub(7 * count)?;
    let two_digits = (2 * count).checked_sub(three_digits)?;
    let mut digit_counts = iter::repeat_n(2, two_digits).chain(iter::repeat_n(3, three_digits));
    let mut entries = Vec::with_capacity(count);
    let mut previous_end = first_byte - 1;
    while let (Some(start_digits), Some(end_digits)) = (digit_counts.next(), digit_counts.next()) {
        let (start, end, code, rest) = split_range(bytes, start_digits, end_digits)?;
        if start <= previous_end || end < start {
            return None;
        }
        entries.push(ExtensionEntry {
            code,
            offset: u8::try_from(start - first_byte).ok()?,
            width: u8::try_from(end - start + 1).ok()?,
        });
        (previous_end, bytes) = (end, rest);
    }
    Some(entries)
}

/// The 1-based start and end positions and the code of the range at the start
/// of `bytes`, whose positions have the given numbers of digits, and the bytes
/// after it.
fn split_range(
    bytes: &[u8],
    start_digits: usize,
    end_digits: usize,
) -> Option<(u16, u16, Tlc, &[u8])> {
    let (start, rest) = position(bytes, start_digits)?;
    let (end, rest) = position(rest, end_digits)?;
    let (code, rest) = rest.split_at_checked(3)?;
    Some((start, end, Tlc::try_from(code).ok()?, rest))
}

/// The byte position of `digits` digits at the start of `bytes`, which has 3
/// digits exactly when it's above 99, and the bytes after it.
fn position(bytes: &[u8], digits: usize) -> Option<(u16, &[u8])> {
    let (field, rest) = bytes.split_at_checked(digits)?;
    let position: u16 = number(field)?;
    ((position > 99) == (digits == 3)).then_some((position, rest))
}
