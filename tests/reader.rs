use std::sync::Arc;

use bytes::Bytes;
use igcfile::{
    ARecord, AltitudeDatum, BRecord, CRecord, DRecord, Date, ERecord, ExtensionEntry,
    ExtensionRecord, Extensions, FRecord, FlightDate, GRecord, HRecord, HSource, HValue, KRecord,
    LRecord, Line, LineError, LineErrorKind, NRecord, Policy, Reader, Record, TaskDeclaration,
    TaskPoint, Text, Time, Timestamp, Tlc, Violation,
};

type Item = Result<Line, LineError>;

fn read(input: &[u8], policy: Policy) -> Vec<Item> {
    Reader::new(Bytes::copy_from_slice(input), policy).collect()
}

fn a_line(number: usize, record: ARecord) -> Item {
    let record = Record::A(record);
    untimed_line(number, record)
}

fn l_line(number: usize, source: Option<&[u8]>, text: &'static str) -> Item {
    let source = source.map(|source| Tlc::new_lenient(source).unwrap());
    let text = Text::from_static(text);
    let record = Record::L(LRecord { source, text });
    untimed_line(number, record)
}

fn h_line(number: usize, source: HSource, name: Option<&'static str>, value: HValue) -> Item {
    let friendly_name = name.map(Text::from_static);
    let record = Record::H(HRecord::new(source, friendly_name, value));
    untimed_line(number, record)
}

fn untimed_line(number: usize, record: Record) -> Item {
    Ok(Line {
        number,
        record,
        timestamp: None,
    })
}

/// The `DTE` header that [`dated()`] puts first, which dates the timed
/// records after it on 2024-05-01.
const DTE: &str = "HFDTE010524\r\n";

fn dated(input: &str) -> String {
    format!("{DTE}{input}")
}

fn dte_line(number: usize) -> Item {
    h_line(
        number,
        HSource::FlightRecorder,
        None,
        flight_date(2024, 5, 1, None),
    )
}

/// The line of a timed record at `time` on the date of [`DTE`].
fn timed_line(number: usize, record: Record, time: Time) -> Item {
    let date = Date::new(2024, 5, 1).unwrap();
    let seconds = (i64::from(time.hour()) * 60 + i64::from(time.minute())) * 60;
    let seconds = seconds + i64::from(time.second());
    let nanoseconds = seconds * 1_000_000_000 + i64::from(time.nanosecond());
    let timestamp = Some(Timestamp { date, nanoseconds });
    Ok(Line {
        number,
        record,
        timestamp,
    })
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
        flight_number: None,
        extra_data: None,
    }
}

fn read_a(line: &str, policy: Policy) -> Vec<Item> {
    read(format!("{line}\r\n").as_bytes(), policy)
}

/// Asserts that `line` reads under `lenient()` as an `A` record with the given
/// fields.
#[track_caller]
fn assert_lenient(
    line: &str,
    manufacturer: &[u8; 3],
    serial: &'static str,
    flight_number: Option<u8>,
    extra_data: Option<&'static str>,
) {
    let record = ARecord {
        flight_number,
        extra_data: extra_data.map(Text::from_static),
        ..a_record(manufacturer, serial)
    };
    let lines = read_a(line, Policy::lenient());
    assert_eq!(lines, [a_line(1, record)], "{line}");
}

/// Asserts that `line` reads under `strict()` as an `H` record from the flight
/// recorder with the given friendly name and value.
#[track_caller]
fn assert_h_value(line: &str, name: Option<&'static str>, value: HValue) {
    let lines = read(format!("{line}\r\n").as_bytes(), Policy::strict());
    assert_eq!(
        lines,
        [h_line(1, HSource::FlightRecorder, name, value)],
        "{line}"
    );
}

fn flight_date(year: u16, month: u8, day: u8, flight_number: Option<u8>) -> HValue {
    let date = Date::new(year, month, day).unwrap();
    HValue::FlightDate(FlightDate {
        date,
        flight_number,
    })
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
    let input = b"AXCSAAA\r\nZYX\r\n";
    let expected = [a_line(1, a_record(b"XCS", "AAA")), malformed(2, b'Z')];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn a_byte_order_mark_at_the_start_is_ignored() {
    let input = b"\xef\xbb\xbfAXCSAAA\r\n";
    let expected = [a_line(1, a_record(b"XCS", "AAA"))];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn an_input_of_only_a_byte_order_mark_yields_no_lines() {
    let input = b"\xef\xbb\xbf";
    assert_eq!(read(input, Policy::strict()), []);
    assert_eq!(read(input, Policy::lenient()), []);
}

#[test]
fn later_byte_order_marks_before_a_record_are_errors() {
    let second_mark = b"\xef\xbb\xbf\xef\xbb\xbfAXCSAAA\r\n";
    let outside = |number| violation(number, Some(0xef), Violation::BytesOutsideCharset);
    assert_eq!(read(second_mark, Policy::strict()), [outside(1)]);
    assert_eq!(read(second_mark, Policy::lenient()), [malformed(1, 0xef)]);

    let later_line = b"AXCSAAA\r\n\xef\xbb\xbfAXCSAAA\r\n";
    let first_line = || a_line(1, a_record(b"XCS", "AAA"));
    let expected = [first_line(), outside(2)];
    assert_eq!(read(later_line, Policy::strict()), expected);
    let expected = [first_line(), malformed(2, 0xef)];
    assert_eq!(read(later_line, Policy::lenient()), expected);
}

#[test]
fn bytes_outside_the_charset_violate_strict() {
    // The allowed bytes end at `}` (0x7D), so `~` is outside them too.
    let lines = read(b"AXCSAAA-\xc4\r\nAXCSAAA-~\r\n", Policy::strict());
    let outside = |number| violation(number, Some(b'A'), Violation::BytesOutsideCharset);
    assert_eq!(lines, [outside(1), outside(2)]);
}

/// Asserts that the strict policy rejects `line` for bytes outside the
/// character set.
fn assert_outside_charset(line: &[u8]) {
    let input = [line, b"\r\n"].concat();
    let outside = violation(1, Some(line[0]), Violation::BytesOutsideCharset);
    let shown = line.escape_ascii();
    assert_eq!(read(&input, Policy::strict()), [outside], "{shown}");
}

/// The start of a line for each kind of name field. Text after it belongs to
/// the name field.
const NAME_FIELD_PREFIXES: [&str; 14] = [
    "HFPLTPILOT:",
    "HFPLT",
    "HOPLTPILOT:",
    "HFCM2CREW2:",
    "HFCM9CREW9:",
    "HOOOIOOID:",
    "HFGTYGLIDERTYPE:",
    "HFFTYFRTYPE:",
    "HFCLBCLUB:",
    "HFSITSITE:",
    "C5111359N00101899WTAKEOFF ",
    "LPLT",
    "LOOI",
    "LPFC5111359N00101899WTAKEOFF ",
];

#[test]
fn strict_reads_utf8_in_name_fields() {
    for prefix in NAME_FIELD_PREFIXES {
        for name in ["Luka Žnidaršič", "滑翔机 🛩", "~", r"!$*\^", "\u{feff}Luka"] {
            let line = format!("{prefix}{name}\r\n");
            let lines = read(line.as_bytes(), Policy::strict());
            assert!(lines[0].is_ok(), "{line}");
            assert_eq!(lines, read(line.as_bytes(), Policy::lenient()));
        }
    }
}

#[test]
fn invalid_utf8_in_name_fields_violates_strict() {
    for prefix in NAME_FIELD_PREFIXES {
        // An `ü` in Windows-1252, a cut-off `ü` in UTF-8, and a mix of both
        // encodings.
        for name in [&b"M\xfcller"[..], b"M\xc3", b"\xc3\xbc \xfc"] {
            assert_outside_charset(&[prefix.as_bytes(), name].concat());
        }
    }
}

#[test]
fn utf8_outside_name_fields_violates_strict() {
    let lines = [
        "HFPLTPILÖT:Luka Žnidaršič",
        "HFCM1CREW1:Žnidaršič",
        "HFCCLCOMPETITIONCLASS:Clase estándar",
        "HFGIDGLIDERID:Ž",
        "C2108150938410000000000025Žnidaršič",
        "C5111359N0010189éWTAKEOFF Lasham",
        "E104533PEVŽ",
        "LXXXŽnidaršič",
        "LŽPLT",
    ];
    for line in lines {
        assert_outside_charset(line.as_bytes());
    }
}

#[test]
fn reserved_characters_outside_name_fields_violate_strict() {
    for reserved in ['!', '$', '*', '\\', '^'] {
        let lines = [
            format!("AFLA{reserved}Y7"),
            format!("HFPLTPIL{reserved}T:Luka Žnidaršič"),
            format!("HFGIDGLIDERID:D{reserved}1994"),
            format!("LLXVSTART:Gsp:128kmh, Alt:9639ft{reserved}"),
            format!("GREJNGJERJKNJK{reserved}"),
        ];
        for line in lines {
            assert_outside_charset(line.as_bytes());
            let lines = read(format!("{line}\r\n").as_bytes(), Policy::lenient());
            assert!(lines[0].is_ok(), "{line}");
        }
    }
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

    for extra_data in ["FLIGHT2", "FLIGHT_2", "FLIGHT:1", "C D-X1", "-"] {
        let mut record = a_record(b"NAV", "200851");
        record.extra_data = Some(Text::from_static(extra_data));
        let line = format!("ANAV200851-{extra_data}");
        assert_eq!(read_a(&line, Policy::strict()), [a_line(1, record)]);
    }

    let lines = read(b"AXXXFLIGHT-1\r\n", Policy::strict());
    let mut record = a_record(b"XXX", "FLIGHT");
    record.extra_data = Some(Text::from_static("1"));
    assert_eq!(lines, [a_line(1, record)]);
}

#[test]
fn a_record_flight_numbers_violate_strict() {
    let flight = || violation(1, Some(b'A'), Violation::ARecordFlightNumber);
    assert_eq!(read_a("ALXVFBTFLIGHT:1", Policy::strict()), [flight()]);
    assert_eq!(read_a("ANAV8KB:FLIGHT-1", Policy::strict()), [flight()]);
    assert_eq!(read_a("ALXN14343FLIGHT:1", Policy::strict()), [flight()]);
}

#[test]
fn nonstandard_a_record_serials_violate_strict() {
    let serial = || violation(1, Some(b'A'), Violation::NonstandardARecordSerial);
    assert_eq!(read_a("ALXNRECOVERY", Policy::strict()), [serial()]);
    assert_eq!(read_a("AXBA2199023255552", Policy::strict()), [serial()]);
    assert_eq!(read_a("ALXVEOX_FLIGHT:D", Policy::strict()), [serial()]);
    assert_eq!(read_a("AXSR", Policy::strict()), [serial()]);
}

#[test]
fn empty_a_record_extra_data_violates_strict() {
    let extra_data = violation(1, Some(b'A'), Violation::NonstandardARecordExtraData);
    assert_eq!(read_a("AXCSAAA-", Policy::strict()), [extra_data]);
}

#[test]
fn each_a_record_setting_allows_only_its_deviation() {
    let policy = Policy::strict().allow_a_record_flight_number(true);
    let mut record = a_record(b"LXV", "FBT");
    record.flight_number = Some(1);
    assert_eq!(read_a("ALXVFBTFLIGHT:1", policy), [a_line(1, record)]);
    let serial = violation(1, Some(b'A'), Violation::NonstandardARecordSerial);
    assert_eq!(read_a("ALXN14343FLIGHT:1", policy), [serial]);

    let policy = Policy::strict().allow_nonstandard_a_record_serial(true);
    let lines = read_a("ALXNRECOVERY", policy);
    assert_eq!(lines, [a_line(1, a_record(b"LXN", "RECOVERY"))]);

    let policy = Policy::strict().allow_nonstandard_a_record_extra_data(true);
    let mut record = a_record(b"XCS", "AAA");
    record.extra_data = Some(Text::from_static(""));
    assert_eq!(read_a("AXCSAAA-", policy), [a_line(1, record)]);
}

#[test]
fn lenient_reads_nonstandard_a_records_on_a_best_effort_basis() {
    const HEX: &str = "0D0D0F2C468143F938DADB179D197DEE";
    assert_lenient("ALXVFBTFLIGHT:1", b"LXV", "FBT", Some(1), None);
    assert_lenient("ALXVAU1_FLIGHT:1", b"LXV", "AU1", Some(1), None);
    assert_lenient("ALXV5L4,FLIGHT:1", b"LXV", "5L4", Some(1), None);
    assert_lenient("ANAV8KB:FLIGHT-1", b"NAV", "8KB", Some(1), None);
    assert_lenient("ALXN14343FLIGHT:1", b"LXN", "14343", Some(1), None);
    assert_lenient("ALXXXZAPFLIGHT:21", b"LXX", "XZAP", Some(21), None);
    assert_lenient("ATRIX4VTRFR", b"TRI", "X4VTRFR", None, None);
    assert_lenient(&format!("AXNA{HEX}"), b"XNA", HEX, None, None);
    assert_lenient("ALXNRECOVERY", b"LXN", "RECOVERY", None, None);
    assert_lenient("ALXVEOX_FLIGHT:D", b"LXV", "EOX_FLIGHT:D", None, None);
    assert_lenient("AXBA2199023255552", b"XBA", "2199023255552", None, None);
    assert_lenient("ACAM000TA", b"CAM", "000TA", None, None);
    assert_lenient("AXSR", b"XSR", "", None, None);
    assert_lenient("AXCSAAA-", b"XCS", "AAA", None, Some(""));
    assert_lenient("AXCSAAA-FLIGHT_2", b"XCS", "AAA", None, Some("FLIGHT_2"));
    assert_lenient("AXCSAB-C D-X1", b"XCS", "AB", None, Some("C D-X1"));
    assert_lenient("AXCSAAAAFLIGHT:3-X1", b"XCS", "AAAA", Some(3), Some("X1"));
    assert_lenient("ANAV8KB:FLIGHT-1-X1", b"NAV", "8KB", Some(1), Some("X1"));
    assert_lenient("AXCSAA-X1FLIGHT:3", b"XCS", "AA", None, Some("X1FLIGHT:3"));
    assert_lenient("AXCSAAAFLIGHT:256", b"XCS", "AAAFLIGHT:256", None, None);
}

#[test]
fn lenient_keeps_bytes_outside_the_charset() {
    let lines = read(b"AXCSAAA_\xc4\r\n", Policy::lenient());
    let mut record = a_record(b"XCS", "AAA");
    record.serial = Text::from_bytes(b"AAA_\xc4".as_slice()).unwrap();
    assert_eq!(lines, [a_line(1, record)]);
}

#[test]
fn malformed_a_records_are_malformed_in_both_presets() {
    for input in ["A", "AXC", "AXCS-X", "Axcs123", "AXCSFLIGHT:1"] {
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(format!("{input}\r\n").as_bytes(), policy);
            assert_eq!(lines, [malformed(1, b'A')], "{input}");
        }
    }
}

#[test]
fn reading_continues_after_an_error() {
    let lines = read(b"AXCSAAA\r\nZ\r\nAXCSAAB\r\n", Policy::strict());
    let misplaced = violation(3, Some(b'A'), Violation::MisplacedARecord);
    assert_eq!(lines[1..], [malformed(2, b'Z'), misplaced]);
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

fn e_line(
    number: usize,
    (hour, minute, second): (u8, u8, u8),
    code: &[u8],
    text: &'static str,
) -> Item {
    let time = Time::new(hour, minute, second).unwrap();
    let record = Record::E(ERecord {
        time,
        code: Tlc::new_lenient(code).unwrap(),
        text: Text::from_static(text),
    });
    timed_line(number, record, time)
}

#[test]
fn reads_e_records() {
    let input = dated("E104533PEV\r\nE235959ATS102312 extra\r\n");
    let expected = [
        dte_line(1),
        e_line(2, (10, 45, 33), b"PEV", ""),
        e_line(3, (23, 59, 59), b"ATS", "102312 extra"),
    ];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
    assert_eq!(read(input.as_bytes(), Policy::lenient()), expected);
}

#[test]
fn nonstandard_e_record_codes_violate_strict() {
    let input = dated("E104533pev\r\n");
    let nonstandard = violation(2, Some(b'E'), Violation::NonstandardCode);
    assert_eq!(read(input.as_bytes(), Policy::strict())[1..], [nonstandard]);
    let lines = read(input.as_bytes(), Policy::lenient());
    assert_eq!(lines[1..], [e_line(2, (10, 45, 33), b"pev", "")]);
}

#[test]
fn e_records_without_a_time_or_code_are_malformed() {
    let input = b"E\r\nE104533PE\r\nE244533PEV\r\nE10 533PEV\r\nE104533P V\r\n";
    let expected = [1, 2, 3, 4, 5].map(|number| malformed(number, b'E'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

fn f_line(number: usize, (hour, minute, second): (u8, u8, u8), satellites: &'static [u8]) -> Item {
    let time = Time::new(hour, minute, second).unwrap();
    let satellites = Bytes::from_static(satellites);
    timed_line(number, Record::F(FRecord { time, satellites }), time)
}

#[test]
fn reads_f_records() {
    let input = dated("F1045330102030405\r\nF104534\r\nF10453512 4\r\n");
    let expected = [
        dte_line(1),
        f_line(2, (10, 45, 33), b"0102030405"),
        f_line(3, (10, 45, 34), b""),
        f_line(4, (10, 45, 35), b"12 4"),
    ];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
    assert_eq!(read(input.as_bytes(), Policy::lenient()), expected);
}

#[test]
fn f_records_without_a_time_are_malformed() {
    let input = b"F\r\nF10453\r\nF2445330102\r\nF10 5330102\r\n";
    let expected = [1, 2, 3, 4].map(|number| malformed(number, b'F'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

fn c_line(number: usize, record: CRecord) -> Item {
    untimed_line(number, Record::C(record))
}

fn declaration_record(flight_date: Option<Date>, text: &'static str) -> CRecord {
    CRecord::Declaration(TaskDeclaration {
        date: Date::new(2026, 1, 10).unwrap(),
        time: Time::new(1, 41, 9).unwrap(),
        flight_date,
        task_number: 7,
        turnpoints: 1,
        text: Text::from_static(text),
    })
}

fn task_point(latitude: f64, longitude: f64, name: &'static str) -> CRecord {
    let name = Text::from_static(name);
    CRecord::Point(TaskPoint {
        latitude,
        longitude,
        name,
    })
}

#[test]
fn reads_c_records() {
    let input = concat!(
        "C100126014109100126000701Task 1\r\n",
        "C100126014109000000000701\r\n",
        "C5206343N00006198WTakeoff \r\n",
        "C3330000S18000000E\r\n",
    );
    let flight_date = Date::new(2026, 1, 10).ok();
    let expected = [
        c_line(1, declaration_record(flight_date, "Task 1")),
        c_line(2, declaration_record(None, "")),
        c_line(3, task_point(52.105_716_666_666_666, -0.1033, "Takeoff ")),
        c_line(4, task_point(-33.5, 180.0, "")),
    ];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
    assert_eq!(read(input.as_bytes(), Policy::lenient()), expected);
}

#[test]
fn negative_turnpoint_counts_violate_strict() {
    let input = b"C1605051540091605050001-2\r\n";
    let negative = violation(1, Some(b'C'), Violation::NegativeTurnpoints);
    assert_eq!(read(input, Policy::strict()), [negative]);
    let CRecord::Declaration(declaration) = declaration_record(None, "") else {
        unreachable!()
    };
    let declaration = TaskDeclaration {
        date: Date::new(2005, 5, 16).unwrap(),
        time: Time::new(15, 40, 9).unwrap(),
        flight_date: Date::new(2005, 5, 16).ok(),
        task_number: 1,
        turnpoints: -2,
        ..declaration
    };
    let expected = c_line(1, CRecord::Declaration(declaration));
    assert_eq!(read(input, Policy::lenient()), [expected]);
}

#[test]
fn c_records_with_uncarried_minutes_violate_strict() {
    // A minutes value of 60.000 belongs in the degrees.
    let input = b"C5260000N00659999ETP1\r\nC5159999N00060000WTP2\r\n";
    let uncarried = |number| violation(number, Some(b'C'), Violation::UncarriedMinutes);
    assert_eq!(read(input, Policy::strict()), [uncarried(1), uncarried(2)]);
    let longitude = (6.0 * 60_000.0 + 59_999.0) / 60_000.0;
    let latitude = (51.0 * 60_000.0 + 59_999.0) / 60_000.0;
    let expected = [
        c_line(1, task_point(53.0, longitude, "TP1")),
        c_line(2, task_point(latitude, -1.0, "TP2")),
    ];
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn malformed_c_records_are_malformed_in_both_presets() {
    let lines = [
        "C",
        "C10012601410910012600070",
        "C1001260141091001260007-0",
        "C1001260141091001260007--",
        "C320126014109100126000701",
        "C100126244109100126000701",
        "C100126014109320126000701",
        "C10012601410910012600 701",
        "C5206343N00006198",
        "C5206343N00006198X",
        "C9100000N00006198W",
        "C5206343N18000001W",
        "C5260001N00006198W",
        "C9060000N00006198W",
    ];
    for line in lines {
        let input = format!("{line}\r\n");
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(input.as_bytes(), policy);
            assert_eq!(lines, [malformed(1, b'C')], "{line}");
        }
    }
}

#[test]
fn reads_d_records() {
    let input = b"D20331\r\nD10000\r\n";
    let d_line = |number, differential, station_id| {
        let record = Record::D(DRecord {
            differential,
            station_id,
        });
        untimed_line(number, record)
    };
    let expected = [d_line(1, true, 331), d_line(2, false, 0)];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn d_records_other_than_a_qualifier_and_a_station_id_are_malformed() {
    let input = b"D\r\nD2\r\nD30331\r\nD2033\r\nD203311\r\nD2 331\r\n";
    let expected = [1, 2, 3, 4, 5, 6].map(|number| malformed(number, b'D'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn reads_g_records_as_raw_bytes() {
    let input = b"GREJNGJJJGJJ1J\r\nG\r\n";
    let g_line = |number, data| {
        let data = Bytes::from_static(data);
        untimed_line(number, Record::G(GRecord { data }))
    };
    let expected = [g_line(1, b"REJNGJJJGJJ1J"), g_line(2, b"")];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn reads_l_records() {
    let policy = Policy::strict();
    assert_eq!(
        read(b"LXCSa b\r\n", policy),
        [l_line(1, Some(b"XCS"), "a b")]
    );
    assert_eq!(read(b"LXCM:\r\n", policy), [l_line(1, Some(b"XCM"), ":")]);
    assert_eq!(read(b"LXCS\r\n", policy), [l_line(1, Some(b"XCS"), "")]);
}

#[test]
fn nonstandard_l_record_sources_violate_strict() {
    // SoaringSpot adds `LCU::` lines, whose source `CU:` is not a standard TLC.
    let input = b"LCU::HPPLTPILOT:Max\r\n";
    let nonstandard = violation(1, Some(b'L'), Violation::NonstandardCode);
    assert_eq!(read(input, Policy::strict()), [nonstandard]);
    let lines = read(input, Policy::lenient());
    assert_eq!(lines, [l_line(1, Some(b"CU:"), ":HPPLTPILOT:Max")]);
}

#[test]
fn l_records_without_a_source_violate_strict() {
    let input = b"L\r\nLCU\r\nL   FlyChart\r\n";
    let expected =
        [1, 2, 3].map(|number| violation(number, Some(b'L'), Violation::LRecordWithoutSource));
    assert_eq!(read(input, Policy::strict()), expected);
    let lines = read(input, Policy::lenient());
    let expected = [
        l_line(1, None, ""),
        l_line(2, None, "CU"),
        l_line(3, None, "   FlyChart"),
    ];
    assert_eq!(lines, expected);
}

#[test]
fn reads_h_records() {
    let policy = Policy::strict();
    let text = Text::from_static;

    let lines = read(b"HFPLTPILOTINCHARGE:John Doe\r\n", policy);
    let pilot = HValue::Pilot(text("John Doe"));
    let name = Some("PILOTINCHARGE");
    assert_eq!(lines, [h_line(1, HSource::FlightRecorder, name, pilot)]);

    let lines = read(b"HFFRSSECURITYOK\r\n", policy);
    let security = HValue::RecorderSecurity(text("SECURITYOK"));
    assert_eq!(lines, [h_line(1, HSource::FlightRecorder, None, security)]);

    let lines = read(b"HOMOPSENSOR:LXV,SN:1\r\n", policy);
    let sensor = HValue::PropulsionSensor(text("LXV,SN:1"));
    let name = Some("SENSOR");
    assert_eq!(lines, [h_line(1, HSource::Other, name, sensor)]);
}

#[test]
fn reads_h_records_without_a_variant_as_other() {
    let policy = Policy::strict();
    let other = |code, text| HValue::other(Tlc::new(code), Text::from_static(text));

    let lines = read(b"HFSITSITE:Lake Keepit\r\n", policy);
    let site = other(*b"SIT", "Lake Keepit");
    let name = Some("SITE");
    assert_eq!(lines, [h_line(1, HSource::FlightRecorder, name, site)]);
}

#[test]
fn nonstandard_h_record_sources_violate_strict() {
    let input = b"HPCM2Crew2:\r\n";
    let nonstandard = violation(1, Some(b'H'), Violation::NonstandardHRecordSource);
    assert_eq!(read(input, Policy::strict()), [nonstandard]);
    let lines = read(input, Policy::lenient());
    let crew = HValue::SecondCrewMember(Text::from_static(""));
    let source = HSource::Nonstandard(b'P');
    assert_eq!(lines, [h_line(1, source, Some("Crew2"), crew)]);
}

#[test]
fn h_records_without_a_letter_source_and_a_standard_code_are_malformed() {
    let input = b"H\r\nHF\r\nHFPL\r\nH1PLT:Max\r\nHfPLT:Max\r\nHFplt:Max\r\nHFCU::Max\r\n";
    let expected = [1, 2, 3, 4, 5, 6, 7].map(|number| malformed(number, b'H'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn reads_flight_dates() {
    // Two-digit years cover 1993 to 2092.
    let name = Some("DATE");
    assert_h_value("HFDTE010524", None, flight_date(2024, 5, 1, None));
    assert_h_value(
        "HFDTEDATE:010524,01",
        name,
        flight_date(2024, 5, 1, Some(1)),
    );
    assert_h_value(
        "HFDTEDATE:311299,2",
        name,
        flight_date(1999, 12, 31, Some(2)),
    );
    assert_h_value("HFDTE010193", None, flight_date(1993, 1, 1, None));
    assert_h_value("HFDTE311292", None, flight_date(2092, 12, 31, None));
}

#[test]
fn reads_time_zone_offsets_in_minutes() {
    let name = Some("TIMEZONE");
    assert_h_value("HFTZNTIMEZONE:2.0", name, HValue::TimeZoneOffset(120));
    assert_h_value("HFTZNTIMEZONE:2", name, HValue::TimeZoneOffset(120));
    assert_h_value("HFTZNTIMEZONE:-5.5", name, HValue::TimeZoneOffset(-330));
    assert_h_value("HFTZNTIMEZONE:10.50", name, HValue::TimeZoneOffset(630));
    assert_h_value("HFTZNTIMEZONE:5.75", name, HValue::TimeZoneOffset(345));
    assert_h_value("HFTZNTIMEZONE:-0.0", name, HValue::TimeZoneOffset(0));
    assert_h_value("HFTZNTIMEZONE:546", name, HValue::TimeZoneOffset(32760));
}

#[test]
fn reads_fix_accuracies_in_metres() {
    assert_h_value("HFFXA035", None, HValue::FixAccuracy(35));
    assert_h_value("HFFXA1000", None, HValue::FixAccuracy(1000));
    assert_h_value("HFFXA035  ", None, HValue::FixAccuracy(35));
}

#[test]
fn reads_altitude_datums() {
    let name = Some("ALTGPS");
    let datum = HValue::AltitudeDatum;
    let ellipsoid = datum(AltitudeDatum::Ellipsoid);
    assert_h_value("HFALGALTGPS:WGS84 ELLIPSOID", name, ellipsoid.clone());
    assert_h_value("HFALGALTGPS:ELL", name, ellipsoid);
    assert_h_value("HFALGALTGPS:GEO", name, datum(AltitudeDatum::Geoid));
    let msl = AltitudeDatum::Other(Text::from_static("MSL"));
    assert_h_value("HFALGALTGPS:MSL", name, datum(msl));
}

#[test]
fn unparsable_known_headers_violate_strict() {
    let input = b"HFDTE320524\r\nHFDTE0105\r\nHFDTE010524,\r\nHFDTE010524,123\r\n\
        HFTZN1.234\r\nHFTZN0.01\r\nHFTZN0.1\r\nHFTZN2.\r\nHFTZN+2\r\n\
        HFTZN547\r\nHFTZN715828\r\nHFTZN21474836.75\r\n\
        HFFXA03X\r\nHFFXA\r\nHFFXA70000\r\n";
    let unparsable = |number| violation(number, Some(b'H'), Violation::UnparsableKnownHeader);
    let unparsable: Vec<_> = (1..=15).map(unparsable).collect();
    assert_eq!(read(input, Policy::strict()), unparsable);
}

#[test]
fn lenient_reads_unparsable_known_headers_as_other() {
    let lines = read(b"HFDTEDATE:010524,\r\nHFFXA03X\r\n", Policy::lenient());
    let date = HValue::other(Tlc::DTE, Text::from_static("010524,"));
    let accuracy = HValue::other(Tlc::FXA, Text::from_static("03X"));
    let source = HSource::FlightRecorder;
    let date = h_line(1, source, Some("DATE"), date);
    assert_eq!(lines, [date, h_line(2, source, None, accuracy)]);
}

fn b_line(number: usize, record: BRecord) -> Item {
    let time = record.time();
    timed_line(number, Record::B(record), time)
}

#[test]
fn reads_b_records() {
    let input =
        dated("B1101355206343N00006198WA0058700558\r\nB2259593330000S18000000EV-0012-9999\r\n");
    let north_west = BRecord {
        time: Time::new(11, 1, 35).unwrap(),
        latitude: (52.0 * 60_000.0 + 6_343.0) / 60_000.0,
        longitude: -6_198.0 / 60_000.0,
        valid: true,
        pressure_altitude: 587.0,
        gnss_altitude: 558.0,
        extensions: Extensions::default(),
    };
    let south_east = BRecord {
        time: Time::new(22, 59, 59).unwrap(),
        latitude: -33.5,
        longitude: 180.0,
        valid: false,
        pressure_altitude: -12.0,
        gnss_altitude: -9999.0,
        extensions: Extensions::default(),
    };
    let expected = [dte_line(1), b_line(2, north_west), b_line(3, south_east)];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
    assert_eq!(read(input.as_bytes(), Policy::lenient()), expected);
}

#[test]
fn b_records_with_invalid_values_are_malformed() {
    let lines = [
        "B2400005206343N00006198WA0058700558",
        "B1160005206343N00006198WA0058700558",
        "B1101605206343N00006198WA0058700558",
        "B1101359000001N00006198WA0058700558",
        "B1101355260001N00006198WA0058700558",
        "B1101359060000N00006198WA0058700558",
        "B1101355206343N18000001WA0058700558",
        "B1101355206343N00060001WA0058700558",
        "B1101355206343N18060000WA0058700558",
        "B1101355206343X00006198WA0058700558",
        "B1101355206343N00006198XA0058700558",
        "B1101355206343N00006198WX0058700558",
    ];
    for line in lines {
        let lines = read(format!("{line}\r\n").as_bytes(), Policy::lenient());
        assert_eq!(lines, [malformed(1, b'B')], "{line}");
    }
}

#[test]
fn b_records_with_uncarried_minutes_violate_strict() {
    let input = dated(concat!(
        "B1101355260000N00659999EA0058700558\r\n",
        "B1101365159999N00060000WA0058700558\r\n",
        "B1101378960000S17960000EA0058700558\r\n",
    ));
    let uncarried = |number| violation(number, Some(b'B'), Violation::UncarriedMinutes);
    let expected = [dte_line(1), uncarried(2), uncarried(3), uncarried(4)];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
    let fix = |second, latitude, longitude| BRecord {
        time: Time::new(11, 1, second).unwrap(),
        latitude,
        longitude,
        valid: true,
        pressure_altitude: 587.0,
        gnss_altitude: 558.0,
        extensions: Extensions::default(),
    };
    let expected = [
        dte_line(1),
        b_line(2, fix(35, 53.0, (6.0 * 60_000.0 + 59_999.0) / 60_000.0)),
        b_line(3, fix(36, (51.0 * 60_000.0 + 59_999.0) / 60_000.0, -1.0)),
        b_line(4, fix(37, -90.0, 180.0)),
    ];
    assert_eq!(read(input.as_bytes(), Policy::lenient()), expected);
}

#[test]
fn b_records_with_misformatted_numbers_are_malformed() {
    let lines = [
        "B 101355206343N00006198WA0058700558",
        "B1101355206343N00006198WA  58700558",
        "B1101355206343N00006198WA+058700558",
        "B1101355206343N00006198WA0-58700558",
        "B1101355206343N00006198WA005870055",
    ];
    for line in lines {
        let lines = read(format!("{line}\r\n").as_bytes(), Policy::lenient());
        assert_eq!(lines, [malformed(1, b'B')], "{line}");
    }
}

#[test]
fn reads_altitudes_up_to_99999_metres() {
    let input = dated("B1101355206343N00006198WA9999999999\r\n");
    let fix = BRecord {
        time: Time::new(11, 1, 35).unwrap(),
        latitude: (52.0 * 60_000.0 + 6_343.0) / 60_000.0,
        longitude: -6_198.0 / 60_000.0,
        valid: true,
        pressure_altitude: 99_999.0,
        gnss_altitude: 99_999.0,
        extensions: Extensions::default(),
    };
    let expected = [dte_line(1), b_line(2, fix)];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
}

#[test]
fn b_records_with_a_non_digit_in_a_number_are_malformed() {
    // Positions count from 0 in `FIX`. Positions 14 and 23 hold the
    // hemispheres and 24 the fix validity. A `-` is a valid first byte of
    // the pressure altitude at 25 and the GNSS altitude at 30.
    let letters = [14, 23, 24];
    let altitude_starts = [25, 30];
    for position in (1..FIX.len()).filter(|position| !letters.contains(position)) {
        let mut bytes = vec![b' ', b'/', b':', b'A', b'\x7d'];
        if !altitude_starts.contains(&position) {
            bytes.push(b'-');
        }
        for byte in bytes {
            let mut line = FIX.as_bytes().to_vec();
            line[position] = byte;
            line.extend(b"\r\n");
            let lines = read(&line, Policy::lenient());
            assert_eq!(lines, [malformed(1, b'B')], "{}", line.escape_ascii());
        }
    }
}

fn i_line(number: usize, entries: &[(Tlc, u16, u16)]) -> Item {
    let entries = entries.iter().map(|&(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    let record = ExtensionRecord::new_lenient(entries).unwrap();
    untimed_line(number, Record::I(Arc::new(record)))
}

fn j_line(number: usize, entries: &[(Tlc, u16, u16)]) -> Item {
    let entries = entries.iter().map(|&(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    let record = ExtensionRecord::new_lenient(entries).unwrap();
    untimed_line(number, Record::J(Arc::new(record)))
}

#[test]
fn reads_j_records_with_byte_positions_from_byte_8() {
    // `K` record extensions follow the record letter and the time `HHMMSS`.
    let input = b"J020810WDI1115WVE\r\nJ00\r\n";
    let expected = [
        j_line(1, &[(Tlc::WDI, 0, 3), (Tlc::WVE, 3, 5)]),
        j_line(2, &[]),
    ];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn reads_wide_j_record_ranges_from_byte_8_by_the_count() {
    // Byte positions above 99 have 3 digits. The length of the entries,
    // compared with the count, tells how many do.
    let input = b"J0108100ABC\r\nJ01101101ABC\r\nJ0208100ABC101103DEF\r\n";
    let (abc, def) = (Tlc::new(*b"ABC"), Tlc::new(*b"DEF"));
    let expected = [
        j_line(1, &[(abc, 0, 93)]),
        j_line(2, &[(abc, 93, 1)]),
        j_line(3, &[(abc, 0, 93), (def, 93, 3)]),
    ];
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn reads_m_records_with_byte_positions_from_byte_8() {
    let input = b"M020810ABC11105DEF\r\nM00\r\n";
    let entries = [(Tlc::new(*b"ABC"), 0, 3), (Tlc::new(*b"DEF"), 3, 95)];
    let m_line = |number, entries: &[(Tlc, u16, u16)]| {
        let Ok(Line {
            record: Record::J(layout),
            ..
        }) = j_line(number, entries)
        else {
            unreachable!()
        };
        untimed_line(number, Record::M(layout))
    };
    let expected = [m_line(1, &entries), m_line(2, &[])];
    assert_eq!(read(input, Policy::lenient()), expected);
    // The end byte 105 of `DEF` has 3 digits.
    let three_digits = violation(1, Some(b'M'), Violation::ThreeDigitBytePositions);
    assert_eq!(read(input, Policy::strict())[0], three_digits);
}

#[test]
fn j_records_break_the_same_settings_as_i_records() {
    // The lines have a gap, a duplicate TLC and 3-digit byte positions.
    let input = b"J010911WDI\r\nJ020810WDI1113WDI\r\nJ020857ABC58117DEF\r\n";
    let violations = [
        Violation::ExtensionGaps,
        Violation::DuplicateExtensionCodes,
        Violation::ThreeDigitBytePositions,
    ];
    let lines = read(input, Policy::strict());
    let expected = violations
        .into_iter()
        .zip(1..)
        .map(|(kind, number)| violation(number, Some(b'J'), kind));
    assert_eq!(lines, expected.collect::<Vec<_>>());
    let lines = read(input, Policy::lenient());
    let expected = [
        j_line(1, &[(Tlc::WDI, 1, 3)]),
        j_line(2, &[(Tlc::WDI, 0, 3), (Tlc::WDI, 3, 3)]),
        j_line(
            3,
            &[(Tlc::new(*b"ABC"), 0, 50), (Tlc::new(*b"DEF"), 50, 60)],
        ),
    ];
    assert_eq!(lines, expected);
}

#[test]
fn reads_i_records() {
    // A TLC can start with a digit, and trailing spaces don't count.
    let input = b"I033638FXA3941ENL4246TAS\r\nI00\r\nI0136381AB  \r\n";
    let entries = [(Tlc::FXA, 0, 3), (Tlc::ENL, 3, 3), (Tlc::TAS, 6, 5)];
    let digit_code = [(Tlc::new(*b"1AB"), 0, 3)];
    let expected = [i_line(1, &entries), i_line(2, &[]), i_line(3, &digit_code)];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn malformed_i_records_are_malformed_in_both_presets() {
    let lines = [
        "I",
        "I1",
        "IA13638FXA",
        "I013638FX",
        "I013638fxa",
        "I0136 38FXA",
        "I013836FXA",
        "I013537FXA",
        "I023638FXA3840ENL",
        "I023941FXA3638ENL",
        "I01036038FXA",
    ];
    for line in lines {
        let input = format!("{line}\r\n");
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(input.as_bytes(), policy);
            assert_eq!(lines, [malformed(1, b'I')], "{line}");
        }
    }
}

#[test]
fn i_records_with_gaps_violate_strict() {
    // A first extension that starts after byte 36 also leaves a gap.
    let input = b"I023638FXA4042ENL\r\nI013739FXA\r\n";
    let gaps = violation(1, Some(b'I'), Violation::ExtensionGaps);
    let first_gap = violation(2, Some(b'I'), Violation::ExtensionGaps);
    assert_eq!(read(input, Policy::strict()), [gaps, first_gap]);
    let lines = read(input, Policy::lenient());
    let gap = i_line(1, &[(Tlc::FXA, 0, 3), (Tlc::ENL, 4, 3)]);
    assert_eq!(lines, [gap, i_line(2, &[(Tlc::FXA, 1, 3)])]);
}

#[test]
fn i_records_whose_count_doesnt_fit_are_malformed_in_both_presets() {
    let input = b"I033638FXA\r\nI003638FXA\r\nI023638FXA\r\n";
    let expected = [1, 2, 3].map(|number| malformed(number, b'I'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn the_count_tells_which_byte_positions_have_3_digits() {
    // An entry takes 7 bytes with 2-digit positions. Each extra byte gives
    // one more 3-digit position, counted from the end.
    let input = b"I023697ABC98100DEF\r\nI0136100ABC\r\n";
    let (abc, def) = (Tlc::new(*b"ABC"), Tlc::new(*b"DEF"));
    let expected = [
        i_line(1, &[(abc, 0, 62), (def, 62, 3)]),
        i_line(2, &[(abc, 0, 65)]),
    ];
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn i_records_can_have_byte_positions_up_to_999() {
    let input = b"I0136999ABC\r\nI0236998ABC999999DEF\r\nI01361000ABC\r\n";
    let (abc, def) = (Tlc::new(*b"ABC"), Tlc::new(*b"DEF"));
    let expected = [
        i_line(1, &[(abc, 0, 964)]),
        i_line(2, &[(abc, 0, 963), (def, 963, 1)]),
        malformed(3, b'I'),
    ];
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn duplicate_i_record_codes_violate_strict() {
    let input = b"I023638FXA3941FXA\r\n";
    let duplicate = violation(1, Some(b'I'), Violation::DuplicateExtensionCodes);
    assert_eq!(read(input, Policy::strict()), [duplicate]);
    let lines = read(input, Policy::lenient());
    assert_eq!(lines, [i_line(1, &[(Tlc::FXA, 0, 3), (Tlc::FXA, 3, 3)])]);
}

#[test]
fn three_digit_byte_positions_violate_strict() {
    let input = b"I033697ABC98100DEF101103GHI\r\n";
    let three_digits = violation(1, Some(b'I'), Violation::ThreeDigitBytePositions);
    assert_eq!(read(input, Policy::strict()), [three_digits]);
    let entries = [
        (Tlc::new(*b"ABC"), 0, 62),
        (Tlc::new(*b"DEF"), 62, 3),
        (Tlc::new(*b"GHI"), 65, 3),
    ];
    assert_eq!(read(input, Policy::lenient()), [i_line(1, &entries)]);
    // Byte 99 is the last position with 2 digits.
    let last = i_line(1, &[(Tlc::new(*b"ABC"), 0, 64)]);
    assert_eq!(read(b"I013699ABC\r\n", Policy::strict()), [last]);
}

#[test]
fn each_i_record_setting_allows_only_its_deviation() {
    let input = b"I023638FXA4042ENL\r\nI023638FXA3941FXA\r\nI0136100FXA\r\n";
    let settings = [
        Policy::strict().allow_extension_gaps(true),
        Policy::strict().allow_duplicate_extension_codes(true),
        Policy::strict().allow_three_digit_byte_positions(true),
    ];
    // Each line breaks only the setting at the same index.
    for (allowed, policy) in settings.into_iter().enumerate() {
        let lines = read(input, policy);
        for (index, line) in lines.iter().enumerate() {
            assert_eq!(
                line.is_ok(),
                index == allowed,
                "setting {allowed}, line {index}"
            );
        }
    }
}

/// A `B` record line of 35 bytes, the record letter and the basic data
/// without extensions, so extensions start at byte 36.
const FIX: &str = "B1101355206343N00006198WA0058700558";

/// The extension layout of the TLCs with the given widths, back to back.
fn layout(entries: &[(Tlc, u16)]) -> Arc<ExtensionRecord> {
    Arc::new(ExtensionRecord::contiguous(entries.iter().copied()).unwrap())
}

/// The line of the fix in [`FIX`] with the given extensions.
fn extended_b_line(number: usize, extensions: Extensions) -> Item {
    let record = BRecord {
        time: Time::new(11, 1, 35).unwrap(),
        latitude: (52.0 * 60_000.0 + 6_343.0) / 60_000.0,
        longitude: -6_198.0 / 60_000.0,
        valid: true,
        pressure_altitude: 587.0,
        gnss_altitude: 558.0,
        extensions,
    };
    b_line(number, record)
}

#[test]
fn reads_b_record_extensions_as_the_last_i_record_declares_them() {
    let input = dated(&format!(
        "I023638FXA3941ENL\r\n{FIX}012345\r\nI013638FXA\r\n{FIX}678\r\n"
    ));
    let first = layout(&[(Tlc::FXA, 3), (Tlc::ENL, 3)]);
    let second = layout(&[(Tlc::FXA, 3)]);
    let extensions = Extensions::new(first.clone(), &b"012345"[..]).unwrap();
    let replaced = Extensions::new(second.clone(), &b"678"[..]).unwrap();
    let expected = [
        dte_line(1),
        untimed_line(2, Record::I(first)),
        extended_b_line(3, extensions),
        untimed_line(4, Record::I(second)),
        extended_b_line(5, replaced),
    ];
    let policy = Policy::strict().allow_headers_after_first_fix(true);
    assert_eq!(read(input.as_bytes(), policy), expected);
}

#[test]
fn i_records_with_errors_leave_the_previous_layout_active() {
    let input = format!("I0136\r\n{FIX}\r\nI013638FXA\r\nI023638FXA4042ENL\r\n{FIX}012\r\n");
    let policy = Policy::strict().allow_headers_after_first_fix(true);
    let lines = read(dated(&input).as_bytes(), policy);
    assert_eq!(lines[1], malformed(2, b'I'));
    assert_eq!(lines[2], extended_b_line(3, Extensions::default()));
    let gaps = violation(5, Some(b'I'), Violation::ExtensionGaps);
    let layout = layout(&[(Tlc::FXA, 3)]);
    let extensions = Extensions::new(layout, &b"012"[..]).unwrap();
    assert_eq!(lines[4..], [gaps, extended_b_line(6, extensions)]);
}

#[test]
fn extension_length_mismatches_violate_strict() {
    // Before the `I` record, the layout is empty, so any extension byte is a
    // mismatch.
    let input = dated(&format!("{FIX}X\r\nI013638FXA\r\n{FIX}01\r\n{FIX}0123\r\n"));
    let mismatch = |number| violation(number, Some(b'B'), Violation::ExtensionLengthMismatch);
    let lines = read(input.as_bytes(), Policy::strict());
    assert_eq!(lines[1], mismatch(2));
    assert_eq!(lines[3..], [mismatch(4), mismatch(5)]);

    let lines = read(input.as_bytes(), Policy::lenient());
    let empty = Arc::new(ExtensionRecord::new([]).unwrap());
    let extensions = Extensions::new_lenient(empty, &b"X"[..]).unwrap();
    assert_eq!(lines[1], extended_b_line(2, extensions));
    let layout = layout(&[(Tlc::FXA, 3)]);
    for (index, bytes) in [(3, &b"01"[..]), (4, b"0123")] {
        let extensions = Extensions::new_lenient(layout.clone(), bytes).unwrap();
        assert_eq!(lines[index], extended_b_line(index + 1, extensions));
        let Ok(Line {
            record: Record::B(record),
            ..
        }) = &lines[index]
        else {
            panic!("{:?}", lines[index]);
        };
        assert_eq!(record.extensions.get_bytes(Tlc::FXA), None);
    }
}

/// The `I` record of the example file in section A.6 of the specification,
/// which declares 17 extensions in bytes 36 to 98.
const EXAMPLE_I_RECORD: &str = "I173638FXA3940SIU4143ENL4448TAS4953GSP5456TRT5761VAT\
    6265OAT6670NET7173MOP7477ACZ7881AOR8284AOP8588AOA8991CUR9294VO19598RPM";

/// The `X` record of the same example file, which declares 3 more extensions
/// in bytes 99 to 107.
const EXAMPLE_X_RECORD: &str = "X003099101MOT102104COT105107LE1";

/// A fix of the same example file, up to byte 98.
const EXAMPLE_FIX: &str = "B1109184427040N00543597EA0060000754\
    018090000000000015281000000295000000000090-01002700000010010001";

#[test]
fn reads_the_x_record_of_the_specification_example() {
    let input = format!("{EXAMPLE_I_RECORD}\r\n{EXAMPLE_X_RECORD}\r\n{EXAMPLE_FIX}001002003\r\n");
    let input = dated(&input);
    for policy in [Policy::strict(), Policy::lenient()] {
        let records = Reader::new(input.clone(), policy).map(|line| line.unwrap().record);
        let records: Vec<_> = records.collect();
        let [_, Record::I(i_layout), Record::X(layout), Record::B(fix)] = &records[..] else {
            panic!("{records:?}");
        };
        let (i_entries, x_entries) = layout.entries().split_at(17);
        assert_eq!(i_entries, i_layout.entries());
        let codes = [b"MOT", b"COT", b"LE1"].map(|code| Tlc::new(*code));
        assert!(x_entries.iter().map(|entry| entry.code).eq(codes));

        assert!(Arc::ptr_eq(fix.extensions.layout(), layout));
        let values = codes.map(|code| fix.extensions.get_bytes(code).unwrap());
        assert_eq!(values, [b"001", b"002", b"003"]);
        assert_eq!(fix.extensions.get_bytes(Tlc::FXA), Some(&b"018"[..]));
    }
}

#[test]
fn reads_a_file_of_the_3rd_edition_with_an_x_record() {
    // The `I` record declares `XYZ` in bytes 36 to 98.
    let xyz = "0".repeat(63);
    let input = format!(
        "\u{feff}ALXV050003\r\nHFFSPSPECIFICATIONVERSION:3.0\r\nHFDTEDATE:070926,02\r\n\
         HFPLTPILOT:Luka Žnidaršič\r\nI013698XYZ\r\n{EXAMPLE_X_RECORD}\r\n\
         B1109184427040N00543597EA0060000754{xyz}001002003\r\n"
    );
    let lines = read(input.as_bytes(), Policy::strict());
    let Ok(Line {
        record: Record::B(fix),
        ..
    }) = &lines[6]
    else {
        panic!("{lines:?}");
    };
    let values: Vec<_> = fix.extensions.iter().map(|(_, value)| value).collect();
    assert_eq!(values, [xyz.as_bytes(), b"001", b"002", b"003"]);
}

fn x_line(number: usize, entries: &[(Tlc, u16, u16)]) -> Item {
    let Ok(Line {
        record: Record::I(layout),
        ..
    }) = i_line(number, entries)
    else {
        unreachable!()
    };
    untimed_line(number, Record::X(layout))
}

#[test]
fn reads_x_records_as_additions_to_the_i_record() {
    // Byte positions below 100 have leading zeros, and trailing spaces don't
    // count.
    let input = b"I013638FXA\r\nX002039041ENL042046TAS  \r\nI013638FXA\r\nX000\r\n";
    let entries = [(Tlc::FXA, 0, 3), (Tlc::ENL, 3, 3), (Tlc::TAS, 6, 5)];
    let expected = [
        i_line(1, &entries[..1]),
        x_line(2, &entries),
        i_line(3, &entries[..1]),
        x_line(4, &entries[..1]),
    ];
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn x_records_can_have_byte_positions_up_to_999() {
    let input = b"I013638FXA\r\nX002039998ABC999999DEF\r\nI013638FXA\r\nX0010391000ABC\r\n";
    let (abc, def) = (Tlc::new(*b"ABC"), Tlc::new(*b"DEF"));
    let entries = [(Tlc::FXA, 0, 3), (abc, 3, 960), (def, 963, 1)];
    let lines = read(input, Policy::strict());
    assert_eq!(lines[1], x_line(2, &entries));
    assert_eq!(lines[3], malformed(4, b'X'));
}

#[test]
fn x_records_can_follow_i_records_with_3_digit_byte_positions() {
    let input = b"I0136100ABC\r\nX001101103DEF\r\n";
    let entries = [(Tlc::new(*b"ABC"), 0, 65), (Tlc::new(*b"DEF"), 65, 3)];
    let expected = [i_line(1, &entries[..1]), x_line(2, &entries)];
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn malformed_x_records_are_malformed_in_both_presets() {
    let lines = [
        "X",
        "X00",
        "X01",
        "X0A1039041ENL",
        "X001039041EN",
        "X001039041enl",
        "X001039 41ENL",
        // The count doesn't fit the entries.
        "X000039041ENL",
        "X002039041ENL",
        "X002039041ENL042044TASX",
        // Positions of 2 digits.
        "X0013941ENL",
        "X013941ENL",
        // Byte positions that don't ascend, and entries that overlap.
        "X001041039ENL",
        "X002042044TAS039041ENL",
        "X002039041ENL041043TAS",
        // Overlaps with the basic data and with the `I` record.
        "X001035041ENL",
        "X001036038ENL",
        "X001038040ENL",
    ];
    for line in lines {
        let input = format!("I013638FXA\r\n{line}\r\n");
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(input.as_bytes(), policy);
            assert_eq!(lines[1], malformed(2, b'X'), "{line}");
        }
    }
}

#[test]
fn x_records_break_the_same_settings_as_i_records() {
    // The `X` records have a gap after the `I` record, a gap between their own
    // extensions, a TLC of the `I` record, and a TLC twice.
    let x_records = [
        "X001040042ENL",
        "X002039041ENL043045TAS",
        "X001039041FXA",
        "X002039041ENL042044ENL",
    ];
    let gaps = Violation::ExtensionGaps;
    let duplicates = Violation::DuplicateExtensionCodes;
    let violations = [gaps, gaps, duplicates, duplicates];
    let fxa = (Tlc::FXA, 0, 3);
    let entries = [
        &[fxa, (Tlc::ENL, 4, 3)][..],
        &[fxa, (Tlc::ENL, 3, 3), (Tlc::TAS, 7, 3)],
        &[fxa, (Tlc::FXA, 3, 3)],
        &[fxa, (Tlc::ENL, 3, 3), (Tlc::ENL, 6, 3)],
    ];
    for ((x_record, kind), entries) in x_records.into_iter().zip(violations).zip(entries) {
        let input = format!("I013638FXA\r\n{x_record}\r\n");
        let lines = read(input.as_bytes(), Policy::strict());
        assert_eq!(lines[1], violation(2, Some(b'X'), kind), "{x_record}");
        let setting = if kind == gaps {
            Policy::strict().allow_extension_gaps(true)
        } else {
            Policy::strict().allow_duplicate_extension_codes(true)
        };
        for policy in [setting, Policy::lenient()] {
            let lines = read(input.as_bytes(), policy);
            assert_eq!(lines[1], x_line(2, entries), "{x_record}");
        }
    }
}

#[test]
fn misplaced_x_records_violate_strict() {
    let inputs = [
        // No `I` record.
        (1, "X001036038ENL\r\n"),
        // Another record between the `I` and the `X` record.
        (3, "I013638FXA\r\nJ00\r\nX001039041ENL\r\n"),
        // A second `X` record.
        (3, "I013638FXA\r\nX001039041ENL\r\nX001039041TAS\r\n"),
    ];
    for (number, input) in inputs {
        let lines = read(input.as_bytes(), Policy::strict());
        let misplaced = violation(number, Some(b'X'), Violation::MisplacedXRecord);
        assert_eq!(lines.last(), Some(&misplaced), "{input}");
        let policy = Policy::strict().allow_misplaced_x_record(true);
        let lines = read(input.as_bytes(), policy);
        assert!(lines.iter().all(Result::is_ok), "{input}");
    }
}

#[test]
fn x_records_without_an_i_record_hold_only_their_own_extensions() {
    // The bytes before the first extension are a gap.
    let input = dated(&format!("X001039041ENL\r\n{FIX}012345\r\n"));
    let lines = read(input.as_bytes(), Policy::lenient());
    assert_eq!(lines[1], x_line(2, &[(Tlc::ENL, 3, 3)]));
    let Ok(Line {
        record: Record::B(fix),
        ..
    }) = &lines[2]
    else {
        panic!("{lines:?}");
    };
    assert_eq!(fix.extensions.get_bytes(Tlc::ENL), Some(&b"345"[..]));
    let policy = Policy::strict().allow_misplaced_x_record(true);
    let gap = violation(2, Some(b'X'), Violation::ExtensionGaps);
    assert_eq!(read(input.as_bytes(), policy)[1], gap);
}

#[test]
fn a_second_x_record_replaces_the_first() {
    let input =
        format!("I013638FXA\r\nX001039041ENL\r\n{FIX}012345\r\nX001039040SIU\r\n{FIX}01234\r\n");
    let lines = read(dated(&input).as_bytes(), Policy::lenient());
    let first = layout(&[(Tlc::FXA, 3), (Tlc::ENL, 3)]);
    let second = layout(&[(Tlc::FXA, 3), (Tlc::SIU, 2)]);
    let extensions = Extensions::new(first, &b"012345"[..]).unwrap();
    assert_eq!(lines[3], extended_b_line(4, extensions));
    let extensions = Extensions::new(second, &b"01234"[..]).unwrap();
    assert_eq!(lines[5], extended_b_line(6, extensions));
}

#[test]
fn a_new_i_record_drops_the_extensions_of_the_x_record() {
    let input = format!(
        "I013638FXA\r\nX001039041ENL\r\n{FIX}012345\r\n\
         I013637SIU\r\n{FIX}01\r\nI013637SIU\r\nX001038040ENL\r\n{FIX}01234\r\n"
    );
    let policy = Policy::strict().allow_headers_after_first_fix(true);
    let lines = read(dated(&input).as_bytes(), policy);
    let without_x = Extensions::new(layout(&[(Tlc::SIU, 2)]), &b"01"[..]).unwrap();
    assert_eq!(lines[5], extended_b_line(6, without_x));
    let with_x = layout(&[(Tlc::SIU, 2), (Tlc::ENL, 3)]);
    let with_x = Extensions::new(with_x, &b"01234"[..]).unwrap();
    assert_eq!(lines[8], extended_b_line(9, with_x));
}

#[test]
fn x_records_with_errors_leave_the_previous_layout_active() {
    let input = format!("I013638FXA\r\nX001040042ENL\r\n{FIX}012\r\n");
    let lines = read(dated(&input).as_bytes(), Policy::strict());
    let extensions = Extensions::new(layout(&[(Tlc::FXA, 3)]), &b"012"[..]).unwrap();
    assert_eq!(lines[3], extended_b_line(4, extensions));
}

#[test]
fn lines_with_errors_and_blank_lines_dont_separate_an_x_record_from_the_i_record() {
    let policy = Policy::strict().allow_blank_lines(true);
    // The reader rejects the `E` record because no `DTE` header comes before it.
    let input = b"I013638FXA\r\nZ\r\nE110135PEV\r\nX001040042ENL\r\n\r\nX001039041ENL\r\n";
    let expected = x_line(6, &[(Tlc::FXA, 0, 3), (Tlc::ENL, 3, 3)]);
    assert_eq!(read(input, policy).last(), Some(&expected));
    // An `I` record with an error doesn't count as an `I` record.
    let input = b"I01\r\nX001036038ENL\r\n";
    let misplaced = violation(2, Some(b'X'), Violation::MisplacedXRecord);
    assert_eq!(read(input, policy)[1], misplaced);
}

fn k_line(number: usize, extensions: Extensions) -> Item {
    let time = Time::new(11, 1, 35).unwrap();
    timed_line(number, Record::K(KRecord { time, extensions }), time)
}

#[test]
fn reads_k_record_extensions_as_the_last_j_record_declares_them() {
    // The `I` record does not change the layout of `K` records.
    let input = dated("K110135\r\nI013638FXA\r\nJ010810WDI\r\nK110135270\r\n");
    let wind = layout(&[(Tlc::WDI, 3)]);
    let extensions = Extensions::new(wind.clone(), &b"270"[..]).unwrap();
    let fixes = layout(&[(Tlc::FXA, 3)]);
    let expected = [
        dte_line(1),
        k_line(2, Extensions::default()),
        untimed_line(3, Record::I(fixes)),
        untimed_line(4, Record::J(wind)),
        k_line(5, extensions),
    ];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
}

#[test]
fn k_record_extension_length_mismatches_violate_strict() {
    let input = dated("J010810WDI\r\nK11013527\r\n");
    let mismatch = violation(3, Some(b'K'), Violation::ExtensionLengthMismatch);
    assert_eq!(read(input.as_bytes(), Policy::strict())[2], mismatch);
    let wind = layout(&[(Tlc::WDI, 3)]);
    let extensions = Extensions::new_lenient(wind, &b"27"[..]).unwrap();
    assert_eq!(
        read(input.as_bytes(), Policy::lenient())[2],
        k_line(3, extensions)
    );
}

fn n_line(number: usize, extensions: Extensions) -> Item {
    let time = Time::new(11, 1, 35).unwrap();
    timed_line(number, Record::N(NRecord { time, extensions }), time)
}

#[test]
fn reads_n_record_extensions_as_the_last_m_record_declares_them() {
    // The `J` record does not change the layout of `N` records.
    let input = dated("N110135\r\nJ010810WDI\r\nM010810RPM\r\nN110135270\r\n");
    let wind = layout(&[(Tlc::WDI, 3)]);
    let engine = layout(&[(Tlc::new(*b"RPM"), 3)]);
    let extensions = Extensions::new(engine.clone(), &b"270"[..]).unwrap();
    let expected = [
        dte_line(1),
        n_line(2, Extensions::default()),
        untimed_line(3, Record::J(wind)),
        untimed_line(4, Record::M(engine)),
        n_line(5, extensions),
    ];
    assert_eq!(read(input.as_bytes(), Policy::strict()), expected);
}

#[test]
fn n_record_extension_length_mismatches_violate_strict() {
    let input = dated("M010810RPM\r\nN11013527\r\n");
    let mismatch = violation(3, Some(b'N'), Violation::ExtensionLengthMismatch);
    assert_eq!(read(input.as_bytes(), Policy::strict())[2], mismatch);
    let engine = layout(&[(Tlc::new(*b"RPM"), 3)]);
    let extensions = Extensions::new_lenient(engine, &b"27"[..]).unwrap();
    assert_eq!(
        read(input.as_bytes(), Policy::lenient())[2],
        n_line(3, extensions)
    );
}

#[test]
fn n_records_without_a_time_are_malformed() {
    let input = b"N\r\nN11013\r\nN246000\r\nN1101 5\r\n";
    let expected = [1, 2, 3, 4].map(|number| malformed(number, b'N'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn k_records_without_a_time_are_malformed() {
    let input = b"K\r\nK11013\r\nK246000\r\nK1101 5\r\n";
    let expected = [1, 2, 3, 4].map(|number| malformed(number, b'K'));
    assert_eq!(read(input, Policy::strict()), expected);
    assert_eq!(read(input, Policy::lenient()), expected);
}

#[test]
fn lad_lod_and_tds_values_are_all_digits_or_all_unavailable() {
    let i_line = "I033637LAD3839LOD4040TDS";
    for extensions in ["4?451", "45?51", "45-51", "4545 "] {
        let input = format!("{i_line}\r\n{FIX}{extensions}\r\n");
        for policy in [Policy::strict(), Policy::lenient()] {
            let lines = read(input.as_bytes(), policy);
            assert_eq!(lines[1], malformed(2, b'B'), "{extensions}");
        }
    }
    let layout = layout(&[(Tlc::LAD, 2), (Tlc::LOD, 2), (Tlc::TDS, 1)]);
    for bytes in ["45451", "??451", "?????"] {
        let input = dated(&format!("{i_line}\r\n{FIX}{bytes}\r\n"));
        let extensions = Extensions::new(layout.clone(), bytes).unwrap();
        let lines = read(input.as_bytes(), Policy::strict());
        assert_eq!(lines[2], extended_b_line(3, extensions));
    }
}
