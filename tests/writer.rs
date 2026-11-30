use igcfile::{ARecord, LRecord, Record, Text, Tlc, Writer};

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

fn write(record: &Record) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer.write(record).unwrap();
    writer.into_inner()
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
