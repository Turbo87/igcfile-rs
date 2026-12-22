use std::ops::Range;
use std::sync::Arc;

use bytes::{Buf, Bytes};

use crate::dating::Dating;
use crate::record::b::FIRST_EXTENSION_BYTE;
use crate::record::extension::FIRST_EXTENSION_BYTE_AFTER_TIME;
use crate::{
    ARecord, BRecord, CRecord, DRecord, ERecord, ExtensionRecord, FRecord, GRecord, HRecord,
    HValue, KRecord, LRecord, NRecord, Policy, Record, Timestamp,
};

/// The UTF-8 byte order mark.
const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// Reads an IGC file line by line.
///
/// The reader is an [`Iterator`] that yields one item per line, in file order.
/// Only a blank line that the policy [allows](Policy::allow_blank_lines) yields
/// no item. A line that the reader reads without a problem becomes a [`Line`].
/// Any other line becomes a [`LineError`]. The reader then continues with the
/// next line, so one bad line doesn't hide the rest of the file.
///
/// The [`Policy`] decides which deviations from the IGC specification the
/// reader accepts. Real files often have some.
///
/// Some records depend on the lines before them. The reader keeps this state:
///
/// - The [extension layout](ExtensionRecord) of the last `I`, `X`, `J` and `M`
///   record. The reader reads the [extensions](crate::Extensions) of `B`, `K`
///   and `N` records with it. Before the first of these records, the layout is
///   empty. An `X` record adds its extensions to the layout of the last `I`
///   record, and a new `I` record starts over without them.
/// - The date from the [`DTE` header](crate::FlightDate) and the latest fix
///   time. The reader [dates](Timestamp#dating) each timed record with them,
///   which gives [`Line::timestamp`].
///
/// Only a line without an error changes this state. For example, an `I` record
/// with an error leaves the previous extension layout active.
///
/// The records keep slices of the input and don't copy it. The input stays in
/// memory while a record of it exists.
///
/// The specification ends each line with CRLF. The reader also ends a line at
/// an LF alone, at a run of CRs, or at a run of CRs and one LF.
/// [`Violation::NonCrlfLineEnding`] reports these line endings unless the
/// policy allows them.
///
/// The specification forbids flight recorders to write a byte order mark, but
/// requires readers to ignore it. The reader ignores a UTF-8 byte order mark at
/// the start of the input with every policy. Anywhere else, it treats the mark
/// like any other [character above 0x7D](Policy::allow_bytes_outside_charset).
///
/// # Errors
///
/// Each line with a problem yields a [`LineError`]. [`LineErrorKind`] lists
/// the kinds of problems.
///
/// # Examples
///
/// ```
/// use igcfile::{LineErrorKind, Policy, Reader, Record};
///
/// let input: &'static [u8] = b"AXXXABC\r\n\
///     HFDTEDATE:240624,01\r\n\
///     B1200004749000N01318000EA0050000600\r\n\
///     B12000\r\n\
///     B1200014749010N01318010EA0050100601\r\n";
///
/// let mut fixes = Vec::new();
/// let mut errors = Vec::new();
/// for line in Reader::new(input, Policy::strict()) {
///     match line {
///         Ok(line) => {
///             if let Record::B(fix) = line.record {
///                 fixes.push((line.timestamp, fix));
///             }
///         }
///         Err(error) => errors.push(error),
///     }
/// }
///
/// // The reader continues after the malformed fix on line 4.
/// assert_eq!(fixes.len(), 2);
/// assert_eq!(errors.len(), 1);
/// assert_eq!(errors[0].line_number, 4);
/// assert_eq!(errors[0].kind, LineErrorKind::Malformed);
/// ```
#[derive(Debug, Clone)]
pub struct Reader {
    /// The whole file, without a byte order mark at its start.
    input: Bytes,
    /// The index in `input` of the first byte of the next line.
    position: usize,
    /// The number of the last line read, or 0 before the first line.
    ///
    /// Skipped blank lines count.
    line_number: usize,
    policy: Policy,
    /// The record letter of the last line without a line error.
    last_record_type: Option<u8>,
    /// The extension layout of the last `I` record without a line error, which
    /// `X` records extend.
    i_record_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `I` or `X` record without a line error,
    /// which `B` records use.
    b_extension_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `J` record without a line error, which
    /// `K` records use.
    k_extension_layout: Arc<ExtensionRecord>,
    /// The extension layout of the last `M` record without a line error, which
    /// `N` records use.
    n_extension_layout: Arc<ExtensionRecord>,
    /// Whether a `B` record without a line error came before.
    after_first_fix: bool,
    /// Whether a `G` record without a line error came before.
    after_g_record: bool,
    /// The flight date and the latest fix time that date timed records.
    dating: Dating,
}

/// A line that the [`Reader`] read without a problem, and the record it
/// holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The line number in the file, counted from 1.
    ///
    /// Blank lines that the reader skips still count.
    pub number: usize,
    /// The record of the line.
    pub record: Record,
    /// The UTC date and time of a `B`, `E`, `F`, `K` or `N` record, or `None`
    /// for any other record.
    ///
    /// The records hold a time of day only. The reader adds the date from the
    /// [`DTE` header](crate::FlightDate) and moves to the next day when the
    /// times pass midnight. [`Timestamp`] explains the dating rules. The time
    /// of a [fix](BRecord) includes the decimal fraction of the second from
    /// its `TDS` extension.
    pub timestamp: Option<Timestamp>,
}

/// A line that the [`Reader`] can't read, or that has a deviation that the
/// [`Policy`] doesn't allow.
///
/// The reader reports one problem per line, the first one that it finds. It
/// then continues with the next line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("line {line_number}: {kind}")]
pub struct LineError {
    /// The line number in the file, counted from 1.
    ///
    /// Blank lines that the reader skips still count.
    pub line_number: usize,
    /// The first byte of the line, which is the record letter for a known
    /// record type, or `None` for a blank line.
    pub record_type: Option<u8>,
    /// The problem with the line.
    pub kind: LineErrorKind,
}

/// The kind of problem that a [`LineError`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LineErrorKind {
    /// The reader can't read the line.
    ///
    /// Examples:
    ///
    /// - An unknown record letter.
    /// - A byte below 0x20 inside the line, such as a tab.
    /// - A field that doesn't parse, such as a time with a letter in it.
    /// - A timestamp outside the range of [`Timestamp`], which only a crafted
    ///   file reaches.
    #[error("the line is malformed")]
    Malformed,
    /// The line has a deviation from the specification that the [`Policy`]
    /// doesn't allow.
    #[error(transparent)]
    Policy(Violation),
}

/// A deviation from the IGC specification that the [`Policy`] doesn't allow.
///
/// Most variants match one setting of the policy, which the variant names.
/// [`Policy::lenient()`] allows every variant that has a setting.
/// [`TimedRecordBeforeDate`](Violation::TimedRecordBeforeDate) and
/// [`ConflictingDate`](Violation::ConflictingDate) break a dating rule, and no
/// setting allows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Violation {
    /// The line ends with something other than CRLF.
    ///
    /// [`Policy::allow_non_crlf_line_endings()`] allows it.
    #[error("the line doesn't end with CRLF")]
    NonCrlfLineEnding,
    /// The line has no bytes before its line ending.
    ///
    /// [`Policy::allow_blank_lines()`] allows it.
    ///
    /// A line that holds only spaces isn't blank. It is
    /// [malformed](LineErrorKind::Malformed) under every policy.
    #[error("the line is blank")]
    BlankLine,
    /// The line holds a byte above 0x7D or one of the reserved characters `!`,
    /// `$`, `*`, `\` and `^` outside a name field, or a name field that isn't
    /// valid UTF-8.
    ///
    /// [`Policy::allow_bytes_outside_charset()`] allows it and lists the name
    /// fields.
    #[error("the line holds bytes outside the character set")]
    BytesOutsideCharset,
    /// An `A` record is on a line other than the first.
    ///
    /// [`Policy::allow_misplaced_a_record()`] allows it.
    #[error("the A record isn't on the first line")]
    MisplacedARecord,
    /// An `X` record doesn't directly follow the `I` record, such as an `X`
    /// record without an `I` record or a second `X` record.
    ///
    /// [`Policy::allow_misplaced_x_record()`] allows it.
    #[error("the X record doesn't directly follow the I record")]
    MisplacedXRecord,
    /// The `A` record has a [flight number](crate::ARecord::flight_number)
    /// after its serial.
    ///
    /// [`Policy::allow_a_record_flight_number()`] allows it.
    #[error("the A record has a flight number")]
    ARecordFlightNumber,
    /// The [serial](crate::ARecord::serial) of the `A` record isn't 3 or 6
    /// letters and digits.
    ///
    /// [`Policy::allow_nonstandard_a_record_serial()`] allows it.
    #[error("the A record serial isn't 3 or 6 letters and digits")]
    NonstandardARecordSerial,
    /// The [extra data](crate::ARecord::extra_data) of the `A` record is empty.
    ///
    /// [`Policy::allow_nonstandard_a_record_extra_data()`] allows it.
    #[error("the A record extra data is empty")]
    NonstandardARecordExtraData,
    /// The [TLC](crate::Tlc) of an `E` record, or the
    /// [source of an `L` record](crate::LRecord::source), holds bytes other than
    /// uppercase letters and digits.
    ///
    /// [`Policy::allow_nonstandard_codes()`] allows it.
    #[error("the three-letter code isn't uppercase letters and digits")]
    NonstandardCode,
    /// The source of an `H` record is an uppercase letter other than `F` and
    /// `O`.
    ///
    /// [`Policy::allow_nonstandard_h_record_source()`] allows it.
    #[error("the H record source isn't `F` or `O`")]
    NonstandardHRecordSource,
    /// The bytes after the `L` of an `L` record don't start with a TLC.
    ///
    /// [`Policy::allow_l_record_without_source()`] allows it.
    #[error("the L record doesn't start with a three-letter code")]
    LRecordWithoutSource,
    /// The [number of turnpoints](crate::TaskDeclaration::turnpoints) of a
    /// task declaration is negative.
    ///
    /// [`Policy::allow_negative_turnpoints()`] allows it.
    #[error("the number of turnpoints of the C record is negative")]
    NegativeTurnpoints,
    /// A latitude or longitude has minutes of exactly 60.000.
    ///
    /// [`Policy::allow_uncarried_minutes()`] allows it.
    #[error("the minutes of the coordinate are 60.000")]
    UncarriedMinutes,
    /// The value of a flight date (`DTE`), time zone offset (`TZN`) or fix
    /// accuracy (`FXA`) [header](crate::HValue) doesn't parse.
    ///
    /// [`Policy::allow_unparsable_known_headers()`] allows it.
    #[error("the DTE, TZN or FXA value doesn't parse")]
    UnparsableKnownHeader,
    /// An `I`, `X`, `J` or `M` record leaves a gap before or between its
    /// extensions.
    ///
    /// [`Policy::allow_extension_gaps()`] allows it.
    #[error("the extensions aren't back to back from the first byte after the basic data")]
    ExtensionGaps,
    /// An `I`, `X`, `J` or `M` record declares a TLC twice, or an `X` record
    /// declares a TLC of the `I` record.
    ///
    /// [`Policy::allow_duplicate_extension_codes()`] allows it.
    #[error("an extension code is declared twice")]
    DuplicateExtensionCodes,
    /// An `I`, `J` or `M` record has a byte position above 99, which takes 3
    /// digits.
    ///
    /// [`Policy::allow_three_digit_byte_positions()`] allows it.
    #[error("an extension byte position has 3 digits")]
    ThreeDigitBytePositions,
    /// The extensions of a `B`, `K` or `N` record differ in length from the
    /// extension layout.
    ///
    /// [`Policy::allow_extension_length_mismatch()`] allows it.
    #[error("the length of the extensions differs from the layout")]
    ExtensionLengthMismatch,
    /// An `A`, `H`, `I`, `X`, `J` or `M` record comes after the first fix.
    ///
    /// [`Policy::allow_headers_after_first_fix()`] allows it.
    #[error("the header record comes after the first B record")]
    HeadersAfterFirstFix,
    /// A `B` record comes after a `G` record.
    ///
    /// [`Policy::allow_fixes_after_g_record()`] allows it.
    #[error("the B record comes after a G record")]
    FixAfterGRecord,
    /// A timed record lies further behind the latest fix time than
    /// [`Policy::max_backward_time_step()`] allows.
    ///
    /// [`Timestamp`] explains the [dating rules](Timestamp#dating).
    #[error("the time steps back from the latest B record")]
    BackwardTimeStep,
    /// A `B`, `E`, `F`, `K` or `N` record comes before the
    /// [`DTE` header](crate::FlightDate).
    ///
    /// No setting allows it, because the reader has no date for the record.
    #[error("the timed record comes before the DTE header")]
    TimedRecordBeforeDate,
    /// A `DTE` header gives a different date from the last accepted `DTE`
    /// header, with no fix between them.
    ///
    /// No setting allows it, because the reader can't tell which date is
    /// right. See the [dating rules](Timestamp#dating).
    #[error("the DTE date differs from an earlier one")]
    ConflictingDate,
}

impl Reader {
    /// Creates a reader of the whole file in `input`, which accepts the
    /// deviations that `policy` allows.
    ///
    /// The input can be a `Vec<u8>`, a `&'static [u8]` or a [`Bytes`]. To read a
    /// file from disk, pass the bytes that [`std::fs::read()`] returns.
    pub fn new(input: impl Into<Bytes>, policy: Policy) -> Reader {
        let mut input = input.into();
        if input.starts_with(BYTE_ORDER_MARK) {
            input.advance(BYTE_ORDER_MARK.len());
        }
        Reader {
            input,
            position: 0,
            line_number: 0,
            policy,
            last_record_type: None,
            i_record_layout: Arc::default(),
            b_extension_layout: Arc::default(),
            k_extension_layout: Arc::default(),
            n_extension_layout: Arc::default(),
            after_first_fix: false,
            after_g_record: false,
            dating: Dating::default(),
        }
    }

    /// Moves past the next line and returns the range of its content in the
    /// input, whether it ends with exactly CRLF, and which kinds of bytes
    /// outside 0x20 to 0x7D its content holds.
    ///
    /// A line ends at an LF alone, or at a run of CRs and an optional LF. The
    /// last line can end without a line ending. Returns `None` at the end of
    /// the input.
    fn next_line(&mut self) -> Option<(Range<usize>, bool, OutsideCharset)> {
        let rest = &self.input[self.position..];
        if rest.is_empty() {
            return None;
        }
        let first_outside = find_outside_charset(rest).unwrap_or(rest.len());
        let (end, outside) = match rest.get(first_outside) {
            None | Some(b'\r' | b'\n') => (first_outside, OutsideCharset::default()),
            Some(_) => {
                let end = memchr::memchr2(b'\r', b'\n', &rest[first_outside..]);
                let end = end.map_or(rest.len(), |end| first_outside + end);
                (end, OutsideCharset::of(&rest[first_outside..end]))
            }
        };
        let ending = &rest[end..];
        let crs = ending.iter().take_while(|&&byte| byte == b'\r').count();
        let lf = usize::from(ending.get(crs) == Some(&b'\n'));
        let content = self.position..self.position + end;
        self.position += end + crs + lf;
        Some((content, crs == 1 && lf == 1, outside))
    }

    /// Reads the record of the line at `range` in the input, which isn't
    /// blank.
    ///
    /// It checks the line as a whole first, then the fields of its record
    /// type.
    fn read_record(
        &self,
        range: Range<usize>,
        crlf: bool,
        outside: OutsideCharset,
    ) -> Result<Record, LineErrorKind> {
        let policy = &self.policy;
        let content = &self.input[range.clone()];
        if outside.control_bytes {
            return Err(LineErrorKind::Malformed);
        }
        if !crlf && !policy.allow_non_crlf_line_endings {
            return Err(LineErrorKind::Policy(Violation::NonCrlfLineEnding));
        }
        let record_type = content[0];
        let rest = self.input.slice(range.start + 1..range.end);
        if !policy.allow_bytes_outside_charset
            && (outside.high_bytes || has_reserved_bytes(content))
            && !leaves_charset_only_in_name(record_type, &rest)
        {
            return Err(LineErrorKind::Policy(Violation::BytesOutsideCharset));
        }
        match record_type {
            b'A' => self.read_a_record(&rest).map(Record::A),
            b'B' => {
                let layout = &self.b_extension_layout;
                BRecord::parse(&rest, layout, policy.b_record()).map(Record::B)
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
                let layout = &self.k_extension_layout;
                let allow_mismatch = policy.allow_extension_length_mismatch;
                KRecord::parse(&rest, layout, allow_mismatch).map(Record::K)
            }
            b'L' => LRecord::parse(&rest, policy.l_record()).map(Record::L),
            b'M' => {
                let first_byte = FIRST_EXTENSION_BYTE_AFTER_TIME;
                self.read_extension_record(&rest, first_byte).map(Record::M)
            }
            b'N' => {
                let layout = &self.n_extension_layout;
                let allow_mismatch = policy.allow_extension_length_mismatch;
                NRecord::parse(&rest, layout, allow_mismatch).map(Record::N)
            }
            b'X' => self.read_x_record(&rest).map(Record::X),
            _ => Err(LineErrorKind::Malformed),
        }
    }

    /// Reads an `I`, `J` or `M` record from the bytes after the record letter.
    ///
    /// Its byte positions count from 1, and its first extension starts at
    /// `first_byte`.
    fn read_extension_record(
        &self,
        rest: &Bytes,
        first_byte: u16,
    ) -> Result<Arc<ExtensionRecord>, LineErrorKind> {
        let policy = self.policy.extension_record();
        ExtensionRecord::parse(rest, first_byte, policy).map(Arc::new)
    }

    /// Checks the record against the lines before it, updates the state that
    /// later lines depend on, and returns the timestamp of a timed record.
    ///
    /// It changes no state when it returns an error.
    fn track_record(&mut self, record: &Record) -> Result<Option<Timestamp>, LineErrorKind> {
        let policy = &self.policy;
        let header = matches!(
            record,
            Record::A(_) | Record::H(_) | Record::I(_) | Record::J(_) | Record::M(_) | Record::X(_)
        );
        if header && self.after_first_fix && !policy.allow_headers_after_first_fix {
            return Err(LineErrorKind::Policy(Violation::HeadersAfterFirstFix));
        }
        match record {
            Record::B(record) => {
                if self.after_g_record && !policy.allow_fixes_after_g_record {
                    return Err(LineErrorKind::Policy(Violation::FixAfterGRecord));
                }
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
            Record::G(_) => self.after_g_record = true,
            Record::H(HRecord {
                value: HValue::FlightDate(flight_date),
                ..
            }) => self.dating.set_date(flight_date.date)?,
            Record::I(layout) => {
                self.i_record_layout = layout.clone();
                self.b_extension_layout = layout.clone();
            }
            Record::J(layout) => self.k_extension_layout = layout.clone(),
            Record::M(layout) => self.n_extension_layout = layout.clone(),
            Record::X(layout) => self.b_extension_layout = layout.clone(),
            Record::A(_) | Record::C(_) | Record::D(_) | Record::H(_) | Record::L(_) => {}
        }
        Ok(None)
    }

    /// Reads an `A` record from the bytes after the record letter and checks
    /// that it is on the first line.
    fn read_a_record(&self, rest: &Bytes) -> Result<ARecord, LineErrorKind> {
        if self.line_number != 1 && !self.policy.allow_misplaced_a_record {
            return Err(LineErrorKind::Policy(Violation::MisplacedARecord));
        }
        ARecord::parse(rest, self.policy.a_record())
    }

    /// Reads an `X` record from the bytes after the record letter and checks
    /// that it directly follows an `I` record.
    fn read_x_record(&self, rest: &Bytes) -> Result<Arc<ExtensionRecord>, LineErrorKind> {
        if self.last_record_type != Some(b'I') && !self.policy.allow_misplaced_x_record {
            return Err(LineErrorKind::Policy(Violation::MisplacedXRecord));
        }
        let policy = self.policy.extension_record();
        ExtensionRecord::parse_x_record(rest, &self.i_record_layout, policy).map(Arc::new)
    }
}

impl Iterator for Reader {
    type Item = Result<Line, LineError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (content, crlf, outside) = self.next_line()?;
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
            let line = self.read_record(content, crlf, outside).and_then(|record| {
                let timestamp = self.track_record(&record)?;
                self.last_record_type = Some(record_type);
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

/// The kinds of bytes outside 0x20 to 0x7D that a line holds.
#[derive(Debug, Clone, Copy, Default)]
struct OutsideCharset {
    /// Whether it holds a byte below 0x20.
    control_bytes: bool,
    /// Whether it holds a byte above 0x7D.
    high_bytes: bool,
}

impl OutsideCharset {
    /// The kinds of bytes outside 0x20 to 0x7D that `bytes` holds.
    fn of(bytes: &[u8]) -> OutsideCharset {
        OutsideCharset {
            control_bytes: bytes.iter().any(|&byte| byte < 0x20),
            high_bytes: bytes.iter().any(|&byte| byte > 0x7d),
        }
    }
}

/// Whether a line holds bytes above 0x7D and reserved characters only in its
/// [name field](Policy::allow_bytes_outside_charset), and that field is valid
/// UTF-8.
///
/// `rest` holds the bytes after the record letter.
fn leaves_charset_only_in_name(record_type: u8, rest: &Bytes) -> bool {
    let name = match record_type {
        b'C' => CRecord::name_field(rest),
        b'H' => HRecord::name_field(rest),
        b'L' => LRecord::name_field(rest),
        _ => None,
    };
    name.is_some_and(|name| {
        // A name field reaches to the end of the line.
        let before_name = &rest[..rest.len() - name.as_bytes().len()];
        let before_name_in_charset =
            before_name.iter().all(|&byte| byte <= 0x7d) && !has_reserved_bytes(before_name);
        before_name_in_charset && name.to_str().is_ok()
    })
}

/// Whether `bytes` holds one of the characters `!`, `$`, `*`, `\` and `^`,
/// which the specification reserves.
///
/// The strict policy runs this over every line, so it uses `memchr`.
fn has_reserved_bytes(bytes: &[u8]) -> bool {
    memchr::memchr3(b'!', b'$', b'*', bytes).is_some()
        || memchr::memchr2(b'\\', b'^', bytes).is_some()
}

/// The index of the first byte outside 0x20 to 0x7D, or `None` if there is
/// none.
///
/// CR and LF are outside this range, so the search also finds the end of the
/// line. It checks 8 bytes at a time, because it runs over every byte of the
/// input.
fn find_outside_charset(bytes: &[u8]) -> Option<usize> {
    const LANES: usize = 8;
    const ONES: u64 = u64::from_ne_bytes([0x01; LANES]);
    const HIGH_BITS: u64 = ONES * 0x80;
    let (chunks, remainder) = bytes.as_chunks::<LANES>();
    for (index, &chunk) in chunks.iter().enumerate() {
        let word = u64::from_le_bytes(chunk);
        // Each byte below 0x20 or above 0x7D gets its high bit flagged. A
        // borrow or carry can also flag bytes after it, but never bytes
        // before it, so the lowest flagged byte is the first one outside.
        let below = word.wrapping_sub(ONES * 0x20) & !word;
        let above = word.wrapping_add(ONES * (0x80 - 0x7e)) | word;
        let flags = (below | above) & HIGH_BITS;
        if flags != 0 {
            return Some(index * LANES + flags.trailing_zeros() as usize / 8);
        }
    }
    let is_outside = |byte: &u8| byte.wrapping_sub(0x20) > 0x7d - 0x20;
    let position = remainder.iter().position(is_outside);
    position.map(|position| bytes.len() - remainder.len() + position)
}

#[cfg(test)]
mod tests {
    use super::find_outside_charset;

    #[test]
    fn find_outside_charset_finds_the_first_byte_outside_0x20_to_0x7d() {
        let inside = b'A';
        for byte in u8::MIN..=u8::MAX {
            let outside = !(0x20..=0x7d).contains(&byte);
            for position in 0..20 {
                // A byte outside 0x20 to 0x7D passes borrows and carries to the
                // bytes after it, which must not change the result.
                for after in [0x00, 0x1f, 0x7e, 0xff, inside] {
                    let mut bytes = vec![inside; position];
                    bytes.push(byte);
                    bytes.extend([after; 20]);
                    let expected = if outside {
                        Some(position)
                    } else if after == inside {
                        None
                    } else {
                        Some(position + 1)
                    };
                    let found = find_outside_charset(&bytes);
                    assert_eq!(found, expected, "{byte:#x} at {position}, then {after:#x}");
                }
            }
        }
    }
}
