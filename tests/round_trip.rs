use igcfile::{ARecord, LRecord, Policy, Reader, Record, Text, Tlc, Writer};
use proptest::prelude::*;

fn tlc() -> impl Strategy<Value = Tlc> {
    "[A-Z0-9]{3}".prop_map(|code| Tlc::try_from(code.as_bytes()).unwrap())
}

fn text(pattern: &str) -> impl Strategy<Value = Text> {
    let strategy = proptest::string::string_regex(pattern).unwrap();
    strategy.prop_map(|text| Text::from_bytes(text).unwrap())
}

fn a_record() -> impl Strategy<Value = Record> {
    // The best-effort rules read a serial ending with `FLIGHT` and extra data
    // starting with a digit as a flight number.
    let serial = text("[A-Za-z0-9]{1,40}");
    let serial = serial.prop_filter("no FLIGHT suffix", |serial| {
        !serial.as_bytes().ends_with(b"FLIGHT")
    });
    let extra_data = proptest::option::of(text("[A-Za-z0-9]{1,20}"));
    let fields = (tlc(), serial, any::<Option<u8>>(), extra_data);
    fields.prop_map(|(manufacturer, serial, flight_number, extra_data)| {
        Record::A(ARecord {
            manufacturer,
            serial,
            flight_number,
            extra_data,
        })
    })
}

fn l_record() -> impl Strategy<Value = Record> {
    let source = "[!-~]{3}".prop_map(|code| Tlc::new_lenient(code.as_bytes()).unwrap());
    let fields = (source, text("[ -}]{0,40}"));
    fields.prop_map(|(source, text)| Record::L(LRecord { source, text }))
}

fn record() -> impl Strategy<Value = Record> {
    prop_oneof![a_record(), l_record()]
}

proptest! {
    #[test]
    fn reading_what_the_writer_wrote_gives_back_the_records(record in record()) {
        let mut writer = Writer::new(Vec::new());
        writer.write(&record).unwrap();
        let reader = Reader::new(writer.into_inner(), Policy::lenient());
        let records: Vec<_> = reader.map(|line| line.unwrap().record).collect();
        prop_assert_eq!(records, [record]);
    }
}
