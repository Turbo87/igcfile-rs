use std::fmt::Write;
use std::fs;

use bytes::Bytes;
use igcfile::{LineErrorKind, Policy, Reader};

/// The record letter of a line error as escaped text, or `blank` for a blank
/// line.
fn record_type(record_type: Option<u8>) -> String {
    record_type.map_or("blank".into(), |byte| [byte].escape_ascii().to_string())
}

/// The line errors of `strict()` grouped by record type and kind, with their
/// count and first line, and then every line error of `lenient()`.
fn report(bytes: &Bytes) -> String {
    let mut groups: Vec<(Option<u8>, LineErrorKind, usize, usize)> = Vec::new();
    for error in Reader::new(bytes.clone(), Policy::strict()).filter_map(Result::err) {
        let group = groups.iter_mut().find(|(record_type, kind, ..)| {
            (*record_type, *kind) == (error.record_type, error.kind)
        });
        match group {
            Some((.., count)) => *count += 1,
            None => groups.push((error.record_type, error.kind, error.line_number, 1)),
        }
    }
    let mut report = String::from("strict:\n");
    for (record_type_byte, kind, first_line, count) in groups {
        let record_type = record_type(record_type_byte);
        writeln!(
            report,
            "  {record_type} {kind:?}: {count} from line {first_line}"
        )
        .unwrap();
    }
    report.push_str("lenient:\n");
    for error in Reader::new(bytes.clone(), Policy::lenient()).filter_map(Result::err) {
        let record_type = record_type(error.record_type);
        let (line, kind) = (error.line_number, error.kind);
        writeln!(report, "  line {line} {record_type} {kind:?}").unwrap();
    }
    report
}

/// Pins the line errors in each test file of
/// [go-igc](https://github.com/twpayne/go-igc) in a snapshot.
#[test]
fn go_igc_files_read_with_the_expected_errors() {
    insta::glob!("go-igc/*.{igc,IGC}", |path| {
        let bytes = Bytes::from(fs::read(path).unwrap());
        insta::assert_snapshot!(report(&bytes));
    });
}
