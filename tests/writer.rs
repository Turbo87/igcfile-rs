use std::assert_matches;

use igcfile::{
    ARecord, HRecord, HSource, HValue, InvalidRecord, LRecord, Record, Text, Tlc, WriteError,
    Writer,
};

fn a_record(
    serial: &'static str,
    flight_number: Option<u8>,
    extra_data: Option<&'static str>,
) -> Record {
    Record::A(ARecord {
        manufacturer: Tlc::new(*b"LXV"),
        serial: Text::from_static(serial),
        flight_number,
        extra_data: extra_data.map(Text::from_static),
    })
}

fn h_record(source: HSource, friendly_name: Option<&'static str>, value: HValue) -> Record {
    let friendly_name = friendly_name.map(Text::from_static);
    Record::H(HRecord::new(source, friendly_name, value))
}

fn write(record: &Record) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer.write(record).unwrap();
    writer.into_inner()
}

/// The error for a record that the writer rejects, after checking that it
/// wrote nothing of it.
#[track_caller]
fn rejection(record: &Record) -> WriteError {
    let mut writer = Writer::new(Vec::new());
    let error = writer.write(record).unwrap_err();
    assert_eq!(writer.into_inner(), b"");
    error
}

#[test]
fn writes_a_records_with_crlf() {
    assert_eq!(write(&a_record("AAA", None, None)), b"ALXVAAA\r\n");
    let record = a_record("200851", None, Some("X1"));
    assert_eq!(write(&record), b"ALXV200851-X1\r\n");
    let record = a_record("FBT", Some(1), None);
    assert_eq!(write(&record), b"ALXVFBTFLIGHT:1\r\n");
    let record = a_record("AB", Some(21), Some("C D"));
    assert_eq!(write(&record), b"ALXVABFLIGHT:21-C D\r\n");
}

#[test]
fn writes_l_records_with_crlf() {
    let source = Tlc::new_lenient(b"CU:").unwrap();
    let text = Text::from_static(":HPPLTPILOT:Max");
    let record = Record::L(LRecord { source, text });
    assert_eq!(write(&record), b"LCU::HPPLTPILOT:Max\r\n");
}

#[test]
fn writes_h_records_with_crlf() {
    let recorder = HSource::FlightRecorder;
    let pilot = HValue::Pilot(Text::from_static("John Doe"));
    let record = h_record(recorder, Some("PILOTINCHARGE"), pilot.clone());
    assert_eq!(write(&record), b"HFPLTPILOTINCHARGE:John Doe\r\n");
    let record = h_record(HSource::Other, None, pilot);
    assert_eq!(write(&record), b"HOPLTJohn Doe\r\n");

    let code = Tlc::new(*b"SIT");
    let text = Text::from_static("Lake Keepit");
    let source = HSource::Nonstandard(b'P');
    let record = h_record(source, Some("SITE"), HValue::other(code, text));
    assert_eq!(write(&record), b"HPSITSITE:Lake Keepit\r\n");
}

#[test]
fn rejects_friendly_names_with_a_colon() {
    let pilot = HValue::Pilot(Text::from_static("Max"));
    let record = h_record(HSource::FlightRecorder, Some("PILOT:"), pilot);
    let colon = InvalidRecord::FriendlyNameWithColon;
    assert_matches!(rejection(&record), WriteError::Invalid(error) if error == colon);
}

#[test]
fn rejects_nonstandard_sources_that_read_back_differently() {
    let pilot = HValue::Pilot(Text::from_static("Max"));
    let record = |byte| h_record(HSource::Nonstandard(byte), None, pilot.clone());
    let source = InvalidRecord::HRecordSource;
    assert_matches!(rejection(&record(b'F')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'O')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'p')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'1')), WriteError::Invalid(error) if error == source);
}
