use bytes::Bytes;
use igcfile::{FRecord, Time};

fn f_record(satellites: &'static [u8]) -> FRecord {
    let time = Time::new(10, 45, 33).unwrap();
    let satellites = Bytes::from_static(satellites);
    FRecord { time, satellites }
}

#[test]
fn satellite_ids_split_the_bytes_into_pairs() {
    let record = f_record(b"010203");
    let ids: Vec<_> = record.satellite_ids().collect();
    assert_eq!(ids, [b"01", b"02", b"03"]);
}

#[test]
fn satellite_ids_skip_an_odd_last_byte() {
    let record = f_record(b"01020");
    let ids: Vec<_> = record.satellite_ids().collect();
    assert_eq!(ids, [b"01", b"02"]);
    assert_eq!(f_record(b"").satellite_ids().count(), 0);
}
