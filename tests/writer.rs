use igcfile::{ARecord, Record, Text, Tlc, Writer};

fn a_record(serial: &'static str, extra_data: Option<&'static str>) -> Record {
    Record::A(ARecord {
        manufacturer: Tlc::new(*b"LXV"),
        serial: Text::from_static(serial),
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
    assert_eq!(write(&a_record("AAA", None)), b"ALXVAAA\r\n");
    assert_eq!(write(&a_record("200851", Some("X1"))), b"ALXV200851-X1\r\n");
}
