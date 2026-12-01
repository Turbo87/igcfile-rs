use std::sync::Arc;

use bytes::Bytes;

use crate::record::b::FIRST_EXTENSION_BYTE;
use crate::{ARecord, BRecord, ERecord, ExtensionRecord, HRecord, LRecord, Policy, Record};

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
}

/// A line that holds a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The number of the line in the file, from 1.
    pub number: usize,
    pub record: Record,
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

/// The policy setting that a line breaks.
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
}

impl Reader {
    pub fn new(input: impl Into<Bytes>, policy: Policy) -> Reader {
        Reader {
            input: input.into(),
            position: 0,
            line_number: 0,
            policy,
            fix_declaration: Arc::default(),
        }
    }

    /// The content of the next line and whether it ends with CRLF.
    ///
    /// Any run of CRs, optionally followed by one LF, ends a line.
    fn next_line(&mut self) -> Option<(Bytes, bool)> {
        let rest = &self.input[self.position..];
        if rest.is_empty() {
            return None;
        }
        let end = rest.iter().position(|&byte| byte == b'\r' || byte == b'\n');
        let end = end.unwrap_or(rest.len());
        let ending = &rest[end..];
        let crs = ending.iter().take_while(|&&byte| byte == b'\r').count();
        let lf = usize::from(ending.get(crs) == Some(&b'\n'));
        let content = self.input.slice(self.position..self.position + end);
        self.position += end + crs + lf;
        Some((content, crs == 1 && lf == 1))
    }

    fn read_record(&self, content: &Bytes, crlf: bool) -> Result<Record, LineErrorKind> {
        let policy = &self.policy;
        if content.iter().any(|&byte| byte < 0x20) {
            return Err(LineErrorKind::Malformed);
        }
        if !crlf && !policy.allow_non_crlf_line_endings {
            return Err(LineErrorKind::Policy(Violation::NonCrlfLineEnding));
        }
        if content.iter().any(|&byte| byte > 0x7d) && !policy.allow_bytes_outside_charset {
            return Err(LineErrorKind::Policy(Violation::BytesOutsideCharset));
        }
        let rest = content.slice(1..);
        match content[0] {
            b'A' => self.read_a_record(&rest).map(Record::A),
            b'B' => {
                let declaration = &self.fix_declaration;
                let allow_mismatch = policy.allow_extension_length_mismatch;
                BRecord::parse(&rest, declaration, allow_mismatch).map(Record::B)
            }
            b'E' => ERecord::parse(&rest, policy.allow_nonstandard_codes).map(Record::E),
            b'H' => HRecord::parse(&rest, policy.h_record()).map(Record::H),
            b'I' => {
                let policy = policy.extension_record();
                let record = ExtensionRecord::parse(&rest, FIRST_EXTENSION_BYTE, policy);
                record.map(|record| Record::I(Arc::new(record)))
            }
            b'L' => LRecord::parse(&rest, policy.allow_nonstandard_codes).map(Record::L),
            _ => Err(LineErrorKind::Malformed),
        }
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
            let Some(&record_type) = content.first() else {
                if self.policy.allow_blank_lines {
                    continue;
                }
                let blank = LineErrorKind::Policy(Violation::BlankLine);
                return Some(Err(error(None, blank)));
            };
            let line = self.read_record(&content, crlf);
            if let Ok(Record::I(declaration)) = &line {
                self.fix_declaration = declaration.clone();
            }
            let line = line.map(|record| Line { number, record });
            return Some(line.map_err(|kind| error(Some(record_type), kind)));
        }
    }
}
