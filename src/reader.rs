use std::ops::Range;
use std::sync::Arc;

use bytes::Bytes;

use crate::dating::Dating;
use crate::record::b::FIRST_EXTENSION_BYTE;
use crate::record::extension::FIRST_EXTENSION_BYTE_AFTER_TIME;
use crate::{
    ARecord, BRecord, CRecord, DRecord, ERecord, ExtensionRecord, FRecord, GRecord, HRecord,
    HValue, KRecord, LRecord, NRecord, Policy, Record, Timestamp,
};

/// Reads the lines of a whole IGC file.
///
/// It yields one item per line and continues after a line error. A policy that
/// allows blank lines skips them instead.
#[derive(Debug, Clone)]
pub struct Reader {
    input: Bytes,
    position: usize,
    line_number: usize,
    policy: Policy,
    /// The declaration of the last I record that wasn't a line error.
    fix_declaration: Arc<ExtensionRecord>,
    /// The declaration of the last J record that wasn't a line error.
    data_declaration: Arc<ExtensionRecord>,
    /// The declaration of the last M record that wasn't a line error.
    more_data_declaration: Arc<ExtensionRecord>,
    /// Whether a B record without a line error came before.
    after_first_fix: bool,
    dating: Dating,
}

/// A line that holds a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The number of the line in the file, from 1.
    pub number: usize,
    pub record: Record,
    /// The date and time of a B, E, F, K or N record. The time of a B record
    /// includes its TDS fraction.
    pub timestamp: Option<Timestamp>,
}

/// A line that is malformed or breaks the policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("line {line_number}: {kind}")]
pub struct LineError {
    /// The number of the line in the file, from 1.
    pub line_number: usize,
    /// The first byte of the line, or `None` for a blank line.
    pub record_type: Option<u8>,
    pub kind: LineErrorKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LineErrorKind {
    #[error("the line is malformed")]
    Malformed,
    #[error(transparent)]
    Policy(Violation),
}

/// The policy setting that a line breaks, or a dating rule that no setting
/// allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Violation {
    #[error("the line doesn't end with CRLF")]
    NonCrlfLineEnding,
    #[error("the line is blank")]
    BlankLine,
    #[error("the line holds bytes outside 0x20 to 0x7D")]
    BytesOutsideCharset,
    #[error("the A record isn't on the first line")]
    MisplacedARecord,
    #[error("the A record has a flight number")]
    ARecordFlightNumber,
    #[error("the A record serial isn't 3 or 6 letters and digits")]
    NonstandardARecordSerial,
    #[error("the A record extra data isn't letters and digits")]
    NonstandardARecordExtraData,
    #[error("the three-letter code isn't uppercase letters and digits")]
    NonstandardCode,
    #[error("the H record source isn't `F` or `O`")]
    NonstandardHRecordSource,
    #[error("the L record doesn't start with a three-letter code")]
    LRecordWithoutSource,
    #[error("the number of turnpoints of the C record is negative")]
    NegativeTurnpoints,
    #[error("the minutes of the coordinate are 60.000")]
    UncarriedMinutes,
    #[error("the DTE, TZN or FXA value doesn't parse")]
    UnparsableKnownHeader,
    #[error("the extensions aren't back to back from the first byte after the fixed fields")]
    ExtensionGaps,
    #[error("an extension code is declared twice")]
    DuplicateExtensionCodes,
    #[error("an extension byte position has 3 digits")]
    ThreeDigitBytePositions,
    #[error("the length of the extensions differs from the declaration")]
    ExtensionLengthMismatch,
    #[error("the header record comes after the first B record")]
    HeadersAfterFirstFix,
    #[error("the time steps back from the latest B record")]
    BackwardTimeStep,
    #[error("the timed record comes before the DTE line")]
    TimedRecordBeforeDate,
    #[error("the DTE date differs from an earlier one")]
    ConflictingDate,
}

impl Reader {
    pub fn new(input: impl Into<Bytes>, policy: Policy) -> Reader {
        Reader {
            input: input.into(),
            position: 0,
            line_number: 0,
            policy,
            fix_declaration: Arc::default(),
            data_declaration: Arc::default(),
            more_data_declaration: Arc::default(),
            after_first_fix: false,
            dating: Dating::default(),
        }
    }

    /// The range of the content of the next line in the input and whether it
    /// ends with CRLF.
    ///
    /// Any run of CRs, optionally followed by one LF, ends a line.
    fn next_line(&mut self) -> Option<(Range<usize>, bool)> {
        let rest = &self.input[self.position..];
        if rest.is_empty() {
            return None;
        }
        let end = memchr::memchr2(b'\r', b'\n', rest);
        let end = end.unwrap_or(rest.len());
        let ending = &rest[end..];
        let crs = ending.iter().take_while(|&&byte| byte == b'\r').count();
        let lf = usize::from(ending.get(crs) == Some(&b'\n'));
        let content = self.position..self.position + end;
        self.position += end + crs + lf;
        Some((content, crs == 1 && lf == 1))
    }

    /// The record of the line at `range` in the input, which isn't blank.
    fn read_record(&self, range: Range<usize>, crlf: bool) -> Result<Record, LineErrorKind> {
        let policy = &self.policy;
        let content = &self.input[range.clone()];
        let (min, max) = content
            .iter()
            .fold((u8::MAX, u8::MIN), |(min, max), &byte| {
                (min.min(byte), max.max(byte))
            });
        if min < 0x20 {
            return Err(LineErrorKind::Malformed);
        }
        if !crlf && !policy.allow_non_crlf_line_endings {
            return Err(LineErrorKind::Policy(Violation::NonCrlfLineEnding));
        }
        if max > 0x7d && !policy.allow_bytes_outside_charset {
            return Err(LineErrorKind::Policy(Violation::BytesOutsideCharset));
        }
        let rest = self.input.slice(range.start + 1..range.end);
        match content[0] {
            b'A' => self.read_a_record(&rest).map(Record::A),
            b'B' => {
                let declaration = &self.fix_declaration;
                BRecord::parse(&rest, declaration, policy.b_record()).map(Record::B)
            }
            b'C' => CRecord::parse(&rest, policy.c_record()).map(Record::C),
            b'D' => DRecord::parse(&rest).map(Record::D),
            b'E' => ERecord::parse(&rest, policy.allow_nonstandard_codes).map(Record::E),
            b'F' => FRecord::parse(&rest).map(Record::F),
            b'G' => Ok(Record::G(GRecord { data: rest })),
            b'H' => HRecord::parse(&rest, policy.h_record()).map(Record::H),
            b'I' => self
                .read_extension_record(&rest, FIRST_EXTENSION_BYTE)
                .map(Record::I),
            b'J' => {
                let first_byte = FIRST_EXTENSION_BYTE_AFTER_TIME;
                self.read_extension_record(&rest, first_byte).map(Record::J)
            }
            b'K' => {
                let declaration = &self.data_declaration;
                let allow_mismatch = policy.allow_extension_length_mismatch;
                KRecord::parse(&rest, declaration, allow_mismatch).map(Record::K)
            }
            b'L' => LRecord::parse(&rest, policy.l_record()).map(Record::L),
            b'M' => {
                let first_byte = FIRST_EXTENSION_BYTE_AFTER_TIME;
                self.read_extension_record(&rest, first_byte).map(Record::M)
            }
            b'N' => {
                let declaration = &self.more_data_declaration;
                let allow_mismatch = policy.allow_extension_length_mismatch;
                NRecord::parse(&rest, declaration, allow_mismatch).map(Record::N)
            }
            _ => Err(LineErrorKind::Malformed),
        }
    }

    fn read_extension_record(
        &self,
        rest: &Bytes,
        first_byte: u16,
    ) -> Result<Arc<ExtensionRecord>, LineErrorKind> {
        let policy = self.policy.extension_record();
        ExtensionRecord::parse(rest, first_byte, policy).map(Arc::new)
    }

    /// Checks the record against the lines before it, updates the state that
    /// later lines depend on and returns the timestamp of a timed record.
    fn track_record(&mut self, record: &Record) -> Result<Option<Timestamp>, LineErrorKind> {
        let policy = &self.policy;
        let header = matches!(
            record,
            Record::A(_) | Record::H(_) | Record::I(_) | Record::J(_) | Record::M(_)
        );
        if header && self.after_first_fix && !policy.allow_headers_after_first_fix {
            return Err(LineErrorKind::Policy(Violation::HeadersAfterFirstFix));
        }
        match record {
            Record::B(record) => {
                let timestamp = self.dating.date_fix(record.time(), policy)?;
                self.after_first_fix = true;
                return Ok(Some(timestamp));
            }
            Record::E(ERecord { time, .. })
            | Record::F(FRecord { time, .. })
            | Record::K(KRecord { time, .. })
            | Record::N(NRecord { time, .. }) => {
                return self.dating.date(*time, policy).map(Some);
            }
            Record::H(HRecord {
                value: HValue::FlightDate(flight_date),
                ..
            }) => self.dating.set_date(flight_date.date)?,
            Record::I(declaration) => self.fix_declaration = declaration.clone(),
            Record::J(declaration) => self.data_declaration = declaration.clone(),
            Record::M(declaration) => self.more_data_declaration = declaration.clone(),
            Record::A(_)
            | Record::C(_)
            | Record::D(_)
            | Record::G(_)
            | Record::H(_)
            | Record::L(_) => {}
        }
        Ok(None)
    }

    fn read_a_record(&self, rest: &Bytes) -> Result<ARecord, LineErrorKind> {
        if self.line_number != 1 && !self.policy.allow_misplaced_a_record {
            return Err(LineErrorKind::Policy(Violation::MisplacedARecord));
        }
        ARecord::parse(rest, self.policy.a_record())
    }
}

impl Iterator for Reader {
    type Item = Result<Line, LineError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (content, crlf) = self.next_line()?;
            self.line_number += 1;
            let number = self.line_number;
            let error = |record_type, kind| LineError {
                line_number: number,
                record_type,
                kind,
            };
            let Some(&record_type) = self.input[content.clone()].first() else {
                if self.policy.allow_blank_lines {
                    continue;
                }
                let blank = LineErrorKind::Policy(Violation::BlankLine);
                return Some(Err(error(None, blank)));
            };
            let line = self.read_record(content, crlf).and_then(|record| {
                let timestamp = self.track_record(&record)?;
                Ok(Line {
                    number,
                    record,
                    timestamp,
                })
            });
            return Some(line.map_err(|kind| error(Some(record_type), kind)));
        }
    }
}
