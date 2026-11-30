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
}

impl Policy {
    /// Accepts only what the specification allows.
    pub const fn strict() -> Policy {
        Policy {
            allow_non_crlf_line_endings: false,
            allow_blank_lines: false,
            allow_bytes_outside_charset: false,
            allow_misplaced_a_record: false,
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
}
