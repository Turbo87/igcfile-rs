use std::time::Duration;

use crate::record::a::ARecordParsePolicy;
use crate::record::b::BRecordParsePolicy;
use crate::record::c::CRecordParsePolicy;
use crate::record::extension::ExtensionRecordParsePolicy;
use crate::record::h::HRecordParsePolicy;
use crate::record::l::LRecordParsePolicy;

/// The deviations from the IGC specification that a [`Reader`] accepts, and
/// the rules for dating timed records.
///
/// Many real files break some rules of the specification. Each `allow_*`
/// setting allows one deviation, and the matching [`Violation`] names it. When
/// a line has a deviation that the policy doesn't allow, the reader yields a
/// [`LineError`] and continues with the next line.
///
/// Most other problems make the line [malformed]. Two violations have no
/// setting, so every policy reports them:
/// [`TimedRecordBeforeDate`](crate::Violation::TimedRecordBeforeDate) and
/// [`ConflictingDate`](crate::Violation::ConflictingDate).
///
/// Two settings change the [dating rules](crate::Timestamp#dating) for timed
/// records: [`rollover_after()`](Policy::rollover_after) and
/// [`max_backward_time_step()`](Policy::max_backward_time_step).
///
/// Start from a preset and change single settings:
///
/// - [`Policy::strict()`] allows no deviation. It checks a file against the
///   specification.
/// - [`Policy::lenient()`] allows every deviation that a setting covers. It
///   reads as much as possible of real files.
///
/// # Examples
///
/// ```
/// use igcfile::{LineErrorKind, Policy, Reader, Violation};
///
/// let input: &'static [u8] = b"AXXXABC\r\n\r\nHFDTEDATE:240624,01\r\n";
///
/// let errors: Vec<_> = Reader::new(input, Policy::strict())
///     .filter_map(Result::err)
///     .collect();
/// assert_eq!(errors.len(), 1);
/// assert_eq!(errors[0].kind, LineErrorKind::Policy(Violation::BlankLine));
///
/// let policy = Policy::strict().allow_blank_lines(true);
/// assert!(Reader::new(input, policy).all(|line| line.is_ok()));
/// ```
///
/// [`Reader`]: crate::Reader
/// [`Violation`]: crate::Violation
/// [`LineError`]: crate::LineError
/// [malformed]: crate::LineErrorKind::Malformed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub(crate) allow_non_crlf_line_endings: bool,
    pub(crate) allow_blank_lines: bool,
    pub(crate) allow_bytes_outside_charset: bool,
    pub(crate) allow_misplaced_a_record: bool,
    pub(crate) allow_misplaced_x_record: bool,
    pub(crate) allow_a_record_flight_number: bool,
    pub(crate) allow_nonstandard_a_record_serial: bool,
    pub(crate) allow_nonstandard_a_record_extra_data: bool,
    pub(crate) allow_nonstandard_codes: bool,
    pub(crate) allow_nonstandard_h_record_source: bool,
    pub(crate) allow_l_record_without_source: bool,
    pub(crate) allow_negative_turnpoints: bool,
    pub(crate) allow_uncarried_minutes: bool,
    pub(crate) allow_unparsable_known_headers: bool,
    pub(crate) allow_extension_gaps: bool,
    pub(crate) allow_duplicate_extension_codes: bool,
    pub(crate) allow_three_digit_byte_positions: bool,
    pub(crate) allow_extension_length_mismatch: bool,
    pub(crate) allow_headers_after_first_fix: bool,
    pub(crate) allow_fixes_after_g_record: bool,
    pub(crate) max_backward_time_step: Duration,
    pub(crate) rollover_after: Duration,
}

/// Half a day, the setting of [`Policy::rollover_after()`] in both presets.
///
/// The reader then moves a time of day from the latest fix time in the nearer
/// direction.
const TWELVE_HOURS: Duration = Duration::from_secs(12 * 60 * 60);

impl Policy {
    /// Returns a policy that allows no deviation from the specification.
    ///
    /// The reader reports a timed record up to 12 hours behind the latest fix time
    /// as a [`Violation::BackwardTimeStep`](crate::Violation::BackwardTimeStep). It
    /// dates a record that lies further behind on the next day. The [dating
    /// rules](crate::Timestamp#dating) explain when a record lies behind that time.
    pub const fn strict() -> Policy {
        Policy {
            allow_non_crlf_line_endings: false,
            allow_blank_lines: false,
            allow_bytes_outside_charset: false,
            allow_misplaced_a_record: false,
            allow_misplaced_x_record: false,
            allow_a_record_flight_number: false,
            allow_nonstandard_a_record_serial: false,
            allow_nonstandard_a_record_extra_data: false,
            allow_nonstandard_codes: false,
            allow_nonstandard_h_record_source: false,
            allow_l_record_without_source: false,
            allow_negative_turnpoints: false,
            allow_uncarried_minutes: false,
            allow_unparsable_known_headers: false,
            allow_extension_gaps: false,
            allow_duplicate_extension_codes: false,
            allow_three_digit_byte_positions: false,
            allow_extension_length_mismatch: false,
            allow_headers_after_first_fix: false,
            allow_fixes_after_g_record: false,
            max_backward_time_step: Duration::ZERO,
            rollover_after: TWELVE_HOURS,
        }
    }

    /// Returns a policy that allows every deviation that a setting covers.
    ///
    /// The reader dates a timed record up to 12 hours behind the latest fix time
    /// before that time. It dates a record that lies further behind on the next
    /// day.
    pub const fn lenient() -> Policy {
        Policy {
            allow_non_crlf_line_endings: true,
            allow_blank_lines: true,
            allow_bytes_outside_charset: true,
            allow_misplaced_a_record: true,
            allow_misplaced_x_record: true,
            allow_a_record_flight_number: true,
            allow_nonstandard_a_record_serial: true,
            allow_nonstandard_a_record_extra_data: true,
            allow_nonstandard_codes: true,
            allow_nonstandard_h_record_source: true,
            allow_l_record_without_source: true,
            allow_negative_turnpoints: true,
            allow_uncarried_minutes: true,
            allow_unparsable_known_headers: true,
            allow_extension_gaps: true,
            allow_duplicate_extension_codes: true,
            allow_three_digit_byte_positions: true,
            allow_extension_length_mismatch: true,
            allow_headers_after_first_fix: true,
            allow_fixes_after_g_record: true,
            max_backward_time_step: TWELVE_HOURS,
            rollover_after: TWELVE_HOURS,
        }
    }

    /// Sets whether lines can end with something other than CRLF.
    ///
    /// The specification ends each line with CRLF. Some real files end their
    /// lines with LF alone. The setting also allows a CR alone, several CRs
    /// with or without an LF, and a last line without a line ending.
    pub const fn allow_non_crlf_line_endings(mut self, allow: bool) -> Policy {
        self.allow_non_crlf_line_endings = allow;
        self
    }

    /// Sets whether the file can hold blank lines, which the reader then skips.
    ///
    /// A skipped line still counts for the line numbers of later lines.
    pub const fn allow_blank_lines(mut self, allow: bool) -> Policy {
        self.allow_blank_lines = allow;
        self
    }

    /// Sets whether lines can hold bytes above 0x7D that aren't UTF-8 text in a
    /// name field, and reserved characters outside name fields.
    ///
    /// The specification allows any UTF-8 text in name fields. In every other
    /// field, it allows only the bytes of its character set: 0x20 to 0x7D
    /// without the reserved characters `!`, `$`, `*`, `\` and `^`. The reader
    /// accepts UTF-8 in name fields with every policy, whatever edition of the
    /// specification the file follows. The name fields are:
    ///
    /// - The value of a `PLT`, `CM2` to `CM9`, `OOI`, `GTY`, `FTY`, `CLB` or
    ///   `SIT` [header](crate::HRecord).
    /// - The [name of a task point](crate::TaskPoint::name).
    /// - The text of an [`L` record](crate::LRecord) with the source `PLT`,
    ///   `OOI` or `PFC`. `PFC` lines hold the waypoints that a pilot claims
    ///   after the flight.
    ///
    /// Real files hold other bytes too, such as names in Windows-1252, or an `ö`
    /// or a `!` in the comments of a flight recorder. The reader keeps these
    /// bytes in the record. A byte below 0x20 inside a line, such as a tab,
    /// makes the line [malformed](crate::LineErrorKind::Malformed) under every
    /// policy.
    pub const fn allow_bytes_outside_charset(mut self, allow: bool) -> Policy {
        self.allow_bytes_outside_charset = allow;
        self
    }

    /// Sets whether an `A` record can be on a line other than the first.
    ///
    /// The specification puts the `A` record on the first line of the file.
    pub const fn allow_misplaced_a_record(mut self, allow: bool) -> Policy {
        self.allow_misplaced_a_record = allow;
        self
    }

    /// Sets whether an `X` record can be on a line that doesn't directly follow
    /// the `I` record.
    ///
    /// The specification allows one `X` record, directly after the `I` record.
    /// Lines with an error and skipped blank lines don't count as lines between
    /// them. The setting also allows these `X` records:
    ///
    /// - An `X` record without an `I` record before it. The
    ///   [extension layout](crate::ExtensionRecord) then holds only the
    ///   extensions of the `X` record. The bytes before them are usually a gap,
    ///   which needs [`allow_extension_gaps()`](Policy::allow_extension_gaps)
    ///   too.
    /// - A second `X` record. It replaces the extensions of the first one and
    ///   keeps those of the `I` record.
    pub const fn allow_misplaced_x_record(mut self, allow: bool) -> Policy {
        self.allow_misplaced_x_record = allow;
        self
    }

    /// Sets whether an `A` record can have a flight number after its serial.
    ///
    /// LXNAV and Naviter flight recorders write it, such as `FLIGHT:1` or
    /// `FLIGHT-1`. The reader keeps it in
    /// [`ARecord::flight_number`](crate::ARecord::flight_number).
    pub const fn allow_a_record_flight_number(mut self, allow: bool) -> Policy {
        self.allow_a_record_flight_number = allow;
        self
    }

    /// Sets whether an `A` record serial can be other than 3 or 6 letters and
    /// digits.
    ///
    /// Real files have serials of other lengths, text such as `RECOVERY`, and
    /// no serial at all, such as `AXSR`.
    pub const fn allow_nonstandard_a_record_serial(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_a_record_serial = allow;
        self
    }

    /// Sets whether the extra data of an `A` record can be empty.
    ///
    /// The extra data is the text after the hyphen that follows the serial and
    /// any flight number. [`ARecord::extra_data`](crate::ARecord::extra_data)
    /// holds it. The specification uses the hyphen only as a separator before
    /// extra data.
    pub const fn allow_nonstandard_a_record_extra_data(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_a_record_extra_data = allow;
        self
    }

    /// Sets whether the TLC of an `E` record and the
    /// [source of an `L` record](crate::LRecord::source) can hold bytes other
    /// than uppercase letters and digits.
    ///
    /// The reader still requires 3 printable ASCII bytes other than a space.
    /// SoaringSpot adds `LCU::` lines, whose source `CU:` holds a colon.
    pub const fn allow_nonstandard_codes(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_codes = allow;
        self
    }

    /// Sets whether the source of an `H` record can be an uppercase letter
    /// other than `F` and `O`.
    ///
    /// Real files have other sources, such as the `S` of `HSCCL` lines. The
    /// reader keeps them as
    /// [`HSource::Nonstandard`](crate::HSource::Nonstandard).
    pub const fn allow_nonstandard_h_record_source(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_h_record_source = allow;
        self
    }

    /// Sets whether an `L` record can start without a TLC after the `L`.
    ///
    /// Real files have lines such as `L   FlyChart`. The reader reads them with
    /// no [source](crate::LRecord::source) and keeps every byte after the `L`
    /// as text.
    pub const fn allow_l_record_without_source(mut self, allow: bool) -> Policy {
        self.allow_l_record_without_source = allow;
        self
    }

    /// Sets whether a task declaration can have a negative
    /// [number of turnpoints](crate::TaskDeclaration::turnpoints).
    ///
    /// Filser, LXNAV and XCSoar flight recorders write `-2` for a task of only
    /// the takeoff and the landing, and `-1` for one point more.
    pub const fn allow_negative_turnpoints(mut self, allow: bool) -> Policy {
        self.allow_negative_turnpoints = allow;
        self
    }

    /// Sets whether a latitude or longitude can have minutes of exactly
    /// 60.000.
    ///
    /// This applies to fixes and `C` record task points. Some flight recorders
    /// round a value such as 6°59.9996' to `00660000E`, without a carry into
    /// the degrees. The reader reads it as the next whole degree, 7° in this
    /// example.
    pub const fn allow_uncarried_minutes(mut self, allow: bool) -> Policy {
        self.allow_uncarried_minutes = allow;
        self
    }

    /// Sets whether the value of a flight date (`DTE`), time zone offset
    /// (`TZN`) or fix accuracy (`FXA`) [header](crate::HValue) can fail to
    /// parse.
    ///
    /// The reader then keeps the header as
    /// [`HValue::Other`](crate::HValue::Other) with its text.
    pub const fn allow_unparsable_known_headers(mut self, allow: bool) -> Policy {
        self.allow_unparsable_known_headers = allow;
        self
    }

    /// Sets whether an `I`, `X`, `J` or `M` record can leave gaps in its
    /// [extension layout](crate::ExtensionRecord).
    ///
    /// A gap is a byte between two extensions, or before the first extension,
    /// that no extension covers. The extensions of an `X` record follow those
    /// of the `I` record.
    pub const fn allow_extension_gaps(mut self, allow: bool) -> Policy {
        self.allow_extension_gaps = allow;
        self
    }

    /// Sets whether an `I`, `X`, `J` or `M` record can declare the same TLC
    /// twice.
    ///
    /// An `X` record also declares a TLC twice when the `I` record declares it.
    /// [`Extensions`](crate::Extensions) then finds the first extension with
    /// that TLC.
    pub const fn allow_duplicate_extension_codes(mut self, allow: bool) -> Policy {
        self.allow_duplicate_extension_codes = allow;
        self
    }

    /// Sets whether an `I`, `J` or `M` record can have byte positions above 99.
    ///
    /// The specification gives each byte position in these records 2 digits.
    /// LXNAV flight recorders write positions above 99 with 3 digits. The byte
    /// positions of an `X` record always have 3 digits, so they don't need this
    /// setting.
    pub const fn allow_three_digit_byte_positions(mut self, allow: bool) -> Policy {
        self.allow_three_digit_byte_positions = allow;
        self
    }

    /// Sets whether the extensions of a `B`, `K` or `N` record can differ in
    /// length from their [extension layout](crate::ExtensionRecord).
    ///
    /// The reader then can't tell where each extension is, so
    /// [`Extensions`](crate::Extensions) finds none of them. Some LXNAV flight
    /// recorders write `K` records one byte longer than the `J` record
    /// declares.
    pub const fn allow_extension_length_mismatch(mut self, allow: bool) -> Policy {
        self.allow_extension_length_mismatch = allow;
        self
    }

    /// Sets whether `A`, `H`, `I`, `X`, `J` and `M` records can come after the
    /// first fix.
    ///
    /// The specification puts these records before the first `B` record. Some
    /// files hold a second flight after the first, with its own `A`, `H`, `I`,
    /// `X`, `J` and `M` records. A later `I`, `X`, `J` or `M` record then
    /// replaces the extension layout for the records after it. A later `I`
    /// record also drops the extensions of an earlier `X` record. A later `DTE`
    /// header sets a new date, and the reader dates the records after it from
    /// that date.
    ///
    /// An `A` record after the first fix isn't on the first line, so it needs
    /// [`allow_misplaced_a_record()`](Policy::allow_misplaced_a_record) too.
    pub const fn allow_headers_after_first_fix(mut self, allow: bool) -> Policy {
        self.allow_headers_after_first_fix = allow;
        self
    }

    /// Sets whether `B` records can come after a `G` record.
    ///
    /// The specification forbids these fixes, because they could be false data
    /// that someone added after the flight. Some files hold a second flight after
    /// the `G` records of the first. Reading its headers needs
    /// [`allow_headers_after_first_fix()`](Policy::allow_headers_after_first_fix)
    /// too.
    ///
    /// The setting applies only to `B` records. The specification allows `L`
    /// records after the `G` records, such as for statistics of the flight.
    pub const fn allow_fixes_after_g_record(mut self, allow: bool) -> Policy {
        self.allow_fixes_after_g_record = allow;
        self
    }

    /// Sets how far a timed record can lie behind the latest fix time without a
    /// violation.
    ///
    /// Some real files hold fixes whose time steps back by a few seconds. The
    /// reader dates a step back up to this value before the latest fix time,
    /// across midnight if needed. A larger step back, up to
    /// [`rollover_after()`](Policy::rollover_after), is a
    /// [`Violation::BackwardTimeStep`](crate::Violation::BackwardTimeStep). A
    /// value above `rollover_after` acts like `rollover_after`. The [dating
    /// rules](crate::Timestamp#dating) explain when a record lies behind that time.
    ///
    /// [`Policy::strict()`] sets zero, and [`Policy::lenient()`] sets 12 hours.
    pub const fn max_backward_time_step(mut self, step: Duration) -> Policy {
        self.max_backward_time_step = step;
        self
    }

    /// Sets how far behind the latest fix time a time of day can lie before the
    /// reader dates it on the next day.
    ///
    /// [`Timestamp`](crate::Timestamp#dating) explains how the reader uses this
    /// value. A value of 24 hours or more leaves no time that steps forward. Both
    /// presets set 12 hours.
    pub const fn rollover_after(mut self, step: Duration) -> Policy {
        self.rollover_after = step;
        self
    }

    /// The settings for reading `A` records.
    pub(crate) const fn a_record(&self) -> ARecordParsePolicy {
        ARecordParsePolicy {
            allow_flight_number: self.allow_a_record_flight_number,
            allow_nonstandard_serial: self.allow_nonstandard_a_record_serial,
            allow_nonstandard_extra_data: self.allow_nonstandard_a_record_extra_data,
        }
    }
    /// The settings for reading `B` records.
    pub(crate) const fn b_record(&self) -> BRecordParsePolicy {
        BRecordParsePolicy {
            allow_extension_length_mismatch: self.allow_extension_length_mismatch,
            allow_uncarried_minutes: self.allow_uncarried_minutes,
        }
    }
    /// The settings for reading `C` records.
    pub(crate) const fn c_record(&self) -> CRecordParsePolicy {
        CRecordParsePolicy {
            allow_negative_turnpoints: self.allow_negative_turnpoints,
            allow_uncarried_minutes: self.allow_uncarried_minutes,
        }
    }
    /// The settings for reading `H` records.
    pub(crate) const fn h_record(&self) -> HRecordParsePolicy {
        HRecordParsePolicy {
            allow_nonstandard_source: self.allow_nonstandard_h_record_source,
            allow_unparsable_known_headers: self.allow_unparsable_known_headers,
        }
    }
    /// The settings for reading `L` records.
    pub(crate) const fn l_record(&self) -> LRecordParsePolicy {
        LRecordParsePolicy {
            allow_nonstandard_source: self.allow_nonstandard_codes,
            allow_missing_source: self.allow_l_record_without_source,
        }
    }
    /// The settings for reading `I`, `X`, `J` and `M` records.
    pub(crate) const fn extension_record(&self) -> ExtensionRecordParsePolicy {
        ExtensionRecordParsePolicy {
            allow_gaps: self.allow_extension_gaps,
            allow_duplicate_codes: self.allow_duplicate_extension_codes,
            allow_three_digit_byte_positions: self.allow_three_digit_byte_positions,
        }
    }
}
