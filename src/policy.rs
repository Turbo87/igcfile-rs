use std::time::Duration;

use crate::record::a::ARecordParsePolicy;
use crate::record::b::BRecordParsePolicy;
use crate::record::c::CRecordParsePolicy;
use crate::record::extension::ExtensionRecordParsePolicy;
use crate::record::h::HRecordParsePolicy;
use crate::record::l::LRecordParsePolicy;

/// The deviations from the IGC specification that a reader accepts.
///
/// Each setting is named after the deviation it allows. A line that breaks a
/// setting becomes a [`LineError`](crate::LineError).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub(crate) allow_non_crlf_line_endings: bool,
    pub(crate) allow_blank_lines: bool,
    pub(crate) allow_bytes_outside_charset: bool,
    pub(crate) allow_misplaced_a_record: bool,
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
    pub(crate) max_backward_time_step: Duration,
    pub(crate) rollover_after: Duration,
}

const TWELVE_HOURS: Duration = Duration::from_secs(12 * 60 * 60);

impl Policy {
    /// Accepts only what the specification allows.
    pub const fn strict() -> Policy {
        Policy {
            allow_non_crlf_line_endings: false,
            allow_blank_lines: false,
            allow_bytes_outside_charset: false,
            allow_misplaced_a_record: false,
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
            max_backward_time_step: Duration::ZERO,
            rollover_after: TWELVE_HOURS,
        }
    }

    /// Accepts every deviation that real files show and the reader can still
    /// make sense of.
    pub const fn lenient() -> Policy {
        Policy {
            allow_non_crlf_line_endings: true,
            allow_blank_lines: true,
            allow_bytes_outside_charset: true,
            allow_misplaced_a_record: true,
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
            max_backward_time_step: TWELVE_HOURS,
            rollover_after: TWELVE_HOURS,
        }
    }

    /// Lines that end with LF, CR or several CRs before an LF, and a last line
    /// without a line ending.
    pub const fn allow_non_crlf_line_endings(mut self, allow: bool) -> Policy {
        self.allow_non_crlf_line_endings = allow;
        self
    }

    /// Empty lines, which the reader then skips.
    pub const fn allow_blank_lines(mut self, allow: bool) -> Policy {
        self.allow_blank_lines = allow;
        self
    }

    /// Bytes above 0x7D, which section A6 excludes.
    pub const fn allow_bytes_outside_charset(mut self, allow: bool) -> Policy {
        self.allow_bytes_outside_charset = allow;
        self
    }

    /// An A record that isn't on the first line.
    pub const fn allow_misplaced_a_record(mut self, allow: bool) -> Policy {
        self.allow_misplaced_a_record = allow;
        self
    }

    /// A flight number after the serial of an A record, such as `FLIGHT:1`.
    pub const fn allow_a_record_flight_number(mut self, allow: bool) -> Policy {
        self.allow_a_record_flight_number = allow;
        self
    }

    /// An A record serial that isn't 3 or 6 letters and digits.
    pub const fn allow_nonstandard_a_record_serial(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_a_record_serial = allow;
        self
    }

    /// A record extra data that is empty or holds bytes other than letters and
    /// digits.
    pub const fn allow_nonstandard_a_record_extra_data(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_a_record_extra_data = allow;
        self
    }

    /// A three-letter code of printable ASCII bytes other than uppercase
    /// letters and digits, such as the `CU:` source of the `LCU::` lines that
    /// SoaringSpot adds.
    pub const fn allow_nonstandard_codes(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_codes = allow;
        self
    }

    /// An H record source other than `F` and `O`, such as the `P` in
    /// `HPCM2Crew2:`.
    pub const fn allow_nonstandard_h_record_source(mut self, allow: bool) -> Policy {
        self.allow_nonstandard_h_record_source = allow;
        self
    }

    /// An L record whose first three bytes aren't a code, such as
    /// `L   FlyChart`, which the reader reads with no source.
    pub const fn allow_l_record_without_source(mut self, allow: bool) -> Policy {
        self.allow_l_record_without_source = allow;
        self
    }

    /// A C record declaration with a negative number of turnpoints, such as
    /// the `-2` that Filser, LXNAV and XCSoar recorders write for a task of
    /// only the takeoff and landing.
    pub const fn allow_negative_turnpoints(mut self, allow: bool) -> Policy {
        self.allow_negative_turnpoints = allow;
        self
    }

    /// A latitude or longitude of a B record or C record point with minutes
    /// of `60.000`, such as `00660000E`, which recorders from several
    /// manufacturers write when rounding doesn't carry into the degrees. The
    /// reader reads it as the next whole degree.
    pub const fn allow_uncarried_minutes(mut self, allow: bool) -> Policy {
        self.allow_uncarried_minutes = allow;
        self
    }

    /// A DTE, TZN or FXA value that doesn't parse, which the reader then reads
    /// as [`HValue::Other`](crate::HValue::Other).
    pub const fn allow_unparsable_known_headers(mut self, allow: bool) -> Policy {
        self.allow_unparsable_known_headers = allow;
        self
    }

    /// Gaps between the extensions of an I, J or M record, including a first
    /// extension that doesn't start right after the fixed fields.
    pub const fn allow_extension_gaps(mut self, allow: bool) -> Policy {
        self.allow_extension_gaps = allow;
        self
    }

    /// An I, J or M record that declares a code twice.
    pub const fn allow_duplicate_extension_codes(mut self, allow: bool) -> Policy {
        self.allow_duplicate_extension_codes = allow;
        self
    }

    /// Byte positions above 99 in an I, J or M record, which LXNAV recorders
    /// write with 3 digits.
    pub const fn allow_three_digit_byte_positions(mut self, allow: bool) -> Policy {
        self.allow_three_digit_byte_positions = allow;
        self
    }

    /// A B or K record whose extensions differ in length from the declaration
    /// of the I or J record, which then returns `None` for every extension
    /// lookup. 115 LXNAV files hold K records one byte too long.
    pub const fn allow_extension_length_mismatch(mut self, allow: bool) -> Policy {
        self.allow_extension_length_mismatch = allow;
        self
    }

    /// A, H and I records after the first B record, such as the header block
    /// of a second flight appended to the file. A new I record then takes
    /// over, and a DTE line resets the date and the clock.
    pub const fn allow_headers_after_first_fix(mut self, allow: bool) -> Policy {
        self.allow_headers_after_first_fix = allow;
        self
    }

    /// The largest step back from the latest B record time that dates a timed
    /// record on the current day. A larger step back, up to `rollover_after`,
    /// is a line error. A value above `rollover_after` acts as
    /// `rollover_after`.
    pub const fn max_backward_time_step(mut self, step: Duration) -> Policy {
        self.max_backward_time_step = step;
        self
    }

    /// The step back from the latest B record time beyond which a timed record
    /// starts a new day, such as from `235959` to `000001`. A time of day up
    /// to this value behind the clock steps back, across midnight if needed,
    /// and any other time steps forward. A value of 24 hours or more leaves
    /// no time that steps forward.
    pub const fn rollover_after(mut self, step: Duration) -> Policy {
        self.rollover_after = step;
        self
    }

    pub(crate) const fn a_record(&self) -> ARecordParsePolicy {
        ARecordParsePolicy {
            allow_flight_number: self.allow_a_record_flight_number,
            allow_nonstandard_serial: self.allow_nonstandard_a_record_serial,
            allow_nonstandard_extra_data: self.allow_nonstandard_a_record_extra_data,
        }
    }
    pub(crate) const fn b_record(&self) -> BRecordParsePolicy {
        BRecordParsePolicy {
            allow_extension_length_mismatch: self.allow_extension_length_mismatch,
            allow_uncarried_minutes: self.allow_uncarried_minutes,
        }
    }
    pub(crate) const fn c_record(&self) -> CRecordParsePolicy {
        CRecordParsePolicy {
            allow_negative_turnpoints: self.allow_negative_turnpoints,
            allow_uncarried_minutes: self.allow_uncarried_minutes,
        }
    }
    pub(crate) const fn h_record(&self) -> HRecordParsePolicy {
        HRecordParsePolicy {
            allow_nonstandard_source: self.allow_nonstandard_h_record_source,
            allow_unparsable_known_headers: self.allow_unparsable_known_headers,
        }
    }
    pub(crate) const fn l_record(&self) -> LRecordParsePolicy {
        LRecordParsePolicy {
            allow_nonstandard_source: self.allow_nonstandard_codes,
            allow_missing_source: self.allow_l_record_without_source,
        }
    }
    pub(crate) const fn extension_record(&self) -> ExtensionRecordParsePolicy {
        ExtensionRecordParsePolicy {
            allow_gaps: self.allow_extension_gaps,
            allow_duplicate_codes: self.allow_duplicate_extension_codes,
            allow_three_digit_byte_positions: self.allow_three_digit_byte_positions,
        }
    }
}
