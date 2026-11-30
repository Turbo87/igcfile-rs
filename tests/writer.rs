use std::assert_matches;

use igcfile::{
    ARecord, AltitudeDatum, Date, FlightDate, HRecord, HSource, HValue, InvalidRecord, LRecord,
    Record, Text, Tlc, WriteError, Writer,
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

fn flight_date(year: u16, flight_number: Option<u8>) -> HValue {
    let date = Date::new(year, 5, 1).unwrap();
    HValue::FlightDate(FlightDate {
        date,
        flight_number,
    })
}

fn write_value(value: HValue) -> Vec<u8> {
    write(&h_record(HSource::FlightRecorder, None, value))
}

#[test]
fn writes_typed_h_values_canonically() {
    assert_eq!(write_value(flight_date(2024, None)), b"HFDTE010524\r\n");
    assert_eq!(
        write_value(flight_date(1999, Some(1))),
        b"HFDTE010599,01\r\n"
    );
    assert_eq!(write_value(HValue::TimeZoneOffset(120)), b"HFTZN2\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(-330)), b"HFTZN-5.5\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(345)), b"HFTZN5.75\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(0)), b"HFTZN0\r\n");
    assert_eq!(write_value(HValue::FixAccuracy(5)), b"HFFXA005\r\n");
    let datum = HValue::AltitudeDatum;
    assert_eq!(
        write_value(datum(AltitudeDatum::Ellipsoid)),
        b"HFALGELL\r\n"
    );
    assert_eq!(write_value(datum(AltitudeDatum::Geoid)), b"HFALGGEO\r\n");
    let msl = AltitudeDatum::Other(Text::from_static("MSL"));
    assert_eq!(write_value(datum(msl)), b"HFALGMSL\r\n");
}

#[test]
fn keeps_the_friendly_name_of_typed_h_values() {
    let record = h_record(
        HSource::FlightRecorder,
        Some("DATE"),
        flight_date(2024, Some(2)),
    );
    assert_eq!(write(&record), b"HFDTEDATE:010524,02\r\n");
}

#[test]
fn rejects_typed_h_values_that_the_reader_would_read_differently() {
    let record = |value| h_record(HSource::FlightRecorder, None, value);
    let year = InvalidRecord::FlightDateYear;
    let rejected = rejection(&record(flight_date(1992, None)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == year);
    let rejected = rejection(&record(flight_date(2093, None)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == year);
    let number = InvalidRecord::FlightNumber;
    let rejected = rejection(&record(flight_date(2024, Some(100))));
    assert_matches!(rejected, WriteError::Invalid(error) if error == number);
    let offset = InvalidRecord::TimeZoneOffset;
    let rejected = rejection(&record(HValue::TimeZoneOffset(3)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == offset);
}
