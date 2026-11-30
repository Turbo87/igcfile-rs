use bytes::Bytes;
use igcfile::{
    ARecord, Line, LineError, LineErrorKind, Policy, Reader, Record, Text, Tlc, Violation,
};

type Item = Result<Line, LineError>;

fn read(input: &[u8], policy: Policy) -> Vec<Item> {
    Reader::new(Bytes::copy_from_slice(input), policy).collect()
}

fn a_line(number: usize, record: ARecord) -> Item {
    let record = Record::A(record);
    Ok(Line { number, record })
}

fn error(line_number: usize, record_type: Option<u8>, kind: LineErrorKind) -> Item {
    Err(LineError {
        line_number,
        record_type,
        kind,
    })
}

fn malformed(line_number: usize, record_type: u8) -> Item {
    error(line_number, Some(record_type), LineErrorKind::Malformed)
}

fn violation(line_number: usize, record_type: Option<u8>, violation: Violation) -> Item {
    error(line_number, record_type, LineErrorKind::Policy(violation))
}

fn a_record(manufacturer: &[u8; 3], serial: &'static str) -> ARecord {
    ARecord {
        manufacturer: Tlc::new(*manufacturer),
        serial: Text::from_static(serial),
        extra_data: None,
    }
}

#[test]
fn empty_input_yields_no_lines() {
    assert_eq!(read(b"", Policy::strict()), []);
    assert_eq!(read(b"", Policy::lenient()), []);
}

#[test]
fn reads_an_a_record_ending_with_crlf() {
    let lines = read(b"AXCSAAA\r\n", Policy::strict());
    assert_eq!(lines, [a_line(1, a_record(b"XCS", "AAA"))]);
}

#[test]
fn line_endings_other_than_crlf_violate_strict() {
    let lines = read(b"AXCSAAA\nAXCSAAA\rAXCSAAA\r\r\nAXCSAAA", Policy::strict());
    let ending = |number| violation(number, Some(b'A'), Violation::NonCrlfLineEnding);
    assert_eq!(lines, [ending(1), ending(2), ending(3), ending(4)]);
}

#[test]
fn lenient_splits_lines_at_any_run_of_crs_with_an_optional_lf() {
    let lines = read(b"AXCSAAA\nAXCSAAA\rAXCSAAA\r\r\nAXCSAAA", Policy::lenient());
    let line = |number| a_line(number, a_record(b"XCS", "AAA"));
    assert_eq!(lines, [line(1), line(2), line(3), line(4)]);
}

#[test]
fn blank_lines_violate_strict_without_a_record_type() {
    let lines = read(b"AXCSAAA\r\n\r\n", Policy::strict());
    let blank = violation(2, None, Violation::BlankLine);
    assert_eq!(lines, [a_line(1, a_record(b"XCS", "AAA")), blank]);
}

#[test]
fn lenient_skips_blank_lines_and_still_counts_them() {
    let lines = read(b"\r\n\nAXCSAAA\r\n", Policy::lenient());
    assert_eq!(lines, [a_line(3, a_record(b"XCS", "AAA"))]);
}

#[test]
fn control_bytes_inside_a_line_are_malformed() {
    let input = b"AXCS\tAAA\r\n";
    assert_eq!(read(input, Policy::strict()), [malformed(1, b'A')]);
    assert_eq!(read(input, Policy::lenient()), [malformed(1, b'A')]);
}

#[test]
fn unknown_record_letters_are_malformed() {
    let input = b"AXCSAAA\r\nXYZ\r\n";
    let expected = [a_line(1, a_record(b"XCS", "AAA")), malformed(2, b'X')];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn byte_order_marks_are_errors() {
    let input = b"\xef\xbb\xbfAXCSAAA\r\n";
    let outside = violation(1, Some(0xef), Violation::BytesOutsideCharset);
    assert_eq!(read(input, Policy::strict()), [outside]);
    assert_eq!(read(input, Policy::lenient()), [malformed(1, 0xef)]);
}

#[test]
fn bytes_outside_the_charset_violate_strict() {
    let policy = Policy::strict().allow_misplaced_a_record(true);
    let lines = read(b"AXCSAAA-\xc4\r\nAXCSAAA-~\r\n", policy);
    let outside = |number| violation(number, Some(b'A'), Violation::BytesOutsideCharset);
    assert_eq!(lines, [outside(1), outside(2)]);
}

#[test]
fn a_records_after_the_first_line_violate_strict() {
    let lines = read(b"AXCSAAA\r\nAXCSAAB\r\n", Policy::strict());
    let misplaced = violation(2, Some(b'A'), Violation::MisplacedARecord);
    assert_eq!(lines, [a_line(1, a_record(b"XCS", "AAA")), misplaced]);
}

#[test]
fn lenient_reads_a_records_after_the_first_line() {
    let lines = read(b"\r\nAXCSAAA\r\nAXCSAAB\r\n", Policy::lenient());
    let line = |number, serial| a_line(number, a_record(b"XCS", serial));
    assert_eq!(lines, [line(2, "AAA"), line(3, "AAB")]);
}

#[test]
fn strict_reads_a_records_as_section_a3_1_defines_them() {
    let lines = read(b"AXCSAAA\r\n", Policy::strict());
    assert_eq!(lines, [a_line(1, a_record(b"XCS", "AAA"))]);

    let lines = read(b"ANAV200851\r\n", Policy::strict());
    assert_eq!(lines, [a_line(1, a_record(b"NAV", "200851"))]);

    let lines = read(b"ANAV200851-FLIGHT2\r\n", Policy::strict());
    let mut record = a_record(b"NAV", "200851");
    record.extra_data = Some(Text::from_static("FLIGHT2"));
    assert_eq!(lines, [a_line(1, record)]);
}

#[test]
fn a_records_outside_section_a3_1_are_malformed() {
    let inputs = [
        "ALXVFBTFLIGHT:1",
        "ALXN14343FLIGHT:1",
        "ANAV8KB:FLIGHT-1",
        "ALXNRECOVERY",
        "AXCSAAA-",
        "AXCSAAA-FLIGHT_2",
    ];
    for input in inputs {
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(format!("{input}\r\n").as_bytes(), policy);
            assert_eq!(lines, [malformed(1, b'A')], "{input}");
        }
    }
}

#[test]
fn a_records_without_a_manufacturer_code_and_serial_are_malformed() {
    for input in ["A", "AXC", "AXCS", "AXCS-X", "Axcs123"] {
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(format!("{input}\r\n").as_bytes(), policy);
            assert_eq!(lines, [malformed(1, b'A')], "{input}");
        }
    }
}

#[test]
fn reading_continues_after_an_error() {
    let lines = read(b"AXCSAAA\r\nX\r\nAXCSAAB\r\n", Policy::strict());
    let misplaced = violation(3, Some(b'A'), Violation::MisplacedARecord);
    assert_eq!(lines[1..], [malformed(2, b'X'), misplaced]);
}

#[test]
fn line_error_names_its_line_and_problem() {
    let error = |item: Item| item.unwrap_err().to_string();
    assert_eq!(error(malformed(7, b'A')), "line 7: the line is malformed");
    let blank = violation(3, None, Violation::BlankLine);
    assert_eq!(error(blank), "line 3: the line is blank");
}

#[test]
fn lines_can_be_kept_across_threads() {
    fn assert_owned<T: Send + Sync + 'static>() {}
    assert_owned::<Line>();
    assert_owned::<LineError>();
}
