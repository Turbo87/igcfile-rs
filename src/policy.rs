use crate::record::a::ARecordParsePolicy;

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
}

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

    pub(crate) const fn a_record(&self) -> ARecordParsePolicy {
        ARecordParsePolicy {
            allow_flight_number: self.allow_a_record_flight_number,
            allow_nonstandard_serial: self.allow_nonstandard_a_record_serial,
            allow_nonstandard_extra_data: self.allow_nonstandard_a_record_extra_data,
        }
    }
}
