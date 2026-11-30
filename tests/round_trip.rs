use igcfile::{ARecord, Policy, Reader, Record, Text, Tlc, Writer};
use proptest::prelude::*;

fn tlc() -> impl Strategy<Value = Tlc> {
    "[A-Z0-9]{3}".prop_map(|code| Tlc::try_from(code.as_bytes()).unwrap())
}

fn text(pattern: &str) -> impl Strategy<Value = Text> {
    let strategy = proptest::string::string_regex(pattern).unwrap();
    strategy.prop_map(|text| Text::from_bytes(text).unwrap())
}

fn a_record() -> impl Strategy<Value = Record> {
    let serial = text("[A-Za-z0-9]{3}|[A-Za-z0-9]{6}");
    let extra_data = proptest::option::of(text("[A-Za-z0-9]{1,20}"));
    (tlc(), serial, extra_data).prop_map(|(manufacturer, serial, extra_data)| {
        Record::A(ARecord {
            manufacturer,
            serial,
            extra_data,
        })
    })
}

proptest! {
    #[test]
    fn reading_what_the_writer_wrote_gives_back_the_records(record in a_record()) {
        let mut writer = Writer::new(Vec::new());
        writer.write(&record).unwrap();
        let reader = Reader::new(writer.into_inner(), Policy::strict());
        let records: Vec<_> = reader.map(|line| line.unwrap().record).collect();
        prop_assert_eq!(records, [record]);
    }
}
