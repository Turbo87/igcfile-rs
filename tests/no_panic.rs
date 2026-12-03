use std::time::Duration;

use igcfile::{
    EngineNoiseLevel, FixAccuracy, GroundSpeed, OutsideAirTemperature, Policy, Reader, Record,
    TotalEnergyVario, TrueAirspeed, TrueTrack, VerticalAcceleration, WindDirection, WindSpeed,
};
use proptest::prelude::*;

/// Codes with a meaning to the reader or a marker, and one without.
const CODES: [&[u8; 3]; 14] = [
    b"FXA", b"ENL", b"GSP", b"TRT", b"TAS", b"VAT", b"ACZ", b"OAT", b"WDI", b"WVE", b"LAD", b"LOD",
    b"TDS", b"SIU",
];

/// Bytes that favour the digits, letters and signs of IGC fields, and rarely
/// hold a control byte.
fn field_byte() -> impl Strategy<Value = u8> {
    prop_oneof![
        60 => prop::sample::select(b"0123456789".to_vec()),
        20 => prop::sample::select(b"ABEFNSVW-?:, ".to_vec()),
        10 => 0x20..0x80_u8,
        1 => any::<u8>(),
    ]
}

fn field_bytes(length: impl Into<prop::collection::SizeRange>) -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(field_byte(), length)
}

/// A time of 6 bytes, which is mostly valid.
fn time() -> impl Strategy<Value = Vec<u8>> {
    let valid = (0..24, 0..60, 0..60)
        .prop_map(|(hour, minute, second)| format!("{hour:02}{minute:02}{second:02}").into());
    prop_oneof![9 => valid, 1 => field_bytes(6)]
}

/// The bytes after the fixed fields, which mostly have the declared width.
fn extensions(width: usize) -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![3 => field_bytes(width), 1 => field_bytes(0..48)]
}

/// The entries of a declaration as codes and widths.
fn declaration() -> impl Strategy<Value = Vec<(&'static [u8; 3], usize)>> {
    prop::collection::vec((prop::sample::select(CODES.to_vec()), 1..6_usize), 0..5)
}

/// An I, J or M record of the entries back to back from `first_byte`.
fn declaration_line(letter: u8, first_byte: usize, entries: &[(&[u8; 3], usize)]) -> Vec<u8> {
    let mut line = format!("{}{:02}", letter as char, entries.len()).into_bytes();
    let mut start = first_byte;
    for (code, width) in entries {
        let end = start + width - 1;
        line.extend(
            format!("{start:02}{end:02}")
                .bytes()
                .chain(code.iter().copied()),
        );
        start = end + 1;
    }
    line
}

/// The content of a line after the declarations, which often is a known
/// record with extensions of `width` bytes.
fn line(width: usize) -> impl Strategy<Value = Vec<u8>> {
    let any_letter = (
        prop::sample::select(b"ABCDEFGHIJKLMNZ".to_vec()),
        field_bytes(0..48),
    )
        .prop_map(|(letter, tail)| [&[letter][..], &tail].concat());
    let fix = (time(), extensions(width)).prop_map(|(time, extensions)| {
        let fields = b"5206343N00006198WA0058700558";
        [&b"B"[..], &time, fields, &extensions].concat()
    });
    let data = (
        prop::sample::select(b"KN".to_vec()),
        time(),
        extensions(width),
    )
        .prop_map(|(letter, time, extensions)| [&[letter][..], &time, &extensions].concat());
    let timed = (
        prop::sample::select(b"EF".to_vec()),
        time(),
        field_bytes(0..12),
    )
        .prop_map(|(letter, time, tail)| [&[letter][..], &time, &tail].concat());
    let date = field_bytes(6).prop_map(|date| [&b"HFDTE"[..], &date].concat());
    prop_oneof![2 => any_letter, 4 => fix, 2 => data, 1 => timed, 1 => date]
}

fn ending() -> impl Strategy<Value = &'static [u8]> {
    let other = prop::sample::select(vec![&b"\n"[..], b"\r", b"\r\r\n", b""]);
    prop_oneof![8 => Just(&b"\r\n"[..]), 1 => other]
}

/// A DTE line and I, J and M records of one declaration, followed by lines
/// that often fit it.
fn file() -> impl Strategy<Value = Vec<u8>> {
    declaration().prop_flat_map(|entries| {
        let width = entries.iter().map(|(_, width)| width).sum();
        let mut header = b"HFDTE010524\r\n".to_vec();
        for (letter, first_byte) in [(b'I', 36), (b'J', 8), (b'M', 8)] {
            header.extend(declaration_line(letter, first_byte, &entries));
            header.extend(b"\r\n");
        }
        prop::collection::vec((line(width), ending()), 0..24).prop_map(move |lines| {
            let lines = lines.iter().map(|(line, ending)| [line, *ending].concat());
            [header.clone()]
                .into_iter()
                .chain(lines)
                .collect::<Vec<_>>()
                .concat()
        })
    })
}

fn policies() -> [Policy; 4] {
    [
        Policy::strict(),
        Policy::lenient(),
        Policy::lenient()
            .rollover_after(Duration::MAX)
            .max_backward_time_step(Duration::MAX),
        Policy::strict().rollover_after(Duration::ZERO),
    ]
}

/// Reads the bytes and uses every accessor that interprets a record.
fn read(bytes: Vec<u8>) {
    for policy in policies() {
        for line in Reader::new(bytes.clone(), policy).flatten() {
            let extensions = match &line.record {
                Record::B(fix) => {
                    let _ = (fix.lat(), fix.lon(), fix.time());
                    &fix.extensions
                }
                Record::K(data) => &data.extensions,
                Record::N(data) => &data.extensions,
                _ => continue,
            };
            let _ = (
                extensions.get::<FixAccuracy>(),
                extensions.get::<EngineNoiseLevel>(),
                extensions.get::<GroundSpeed>(),
                extensions.get::<TrueTrack>(),
                extensions.get::<TrueAirspeed>(),
                extensions.get::<TotalEnergyVario>(),
                extensions.get::<VerticalAcceleration>(),
                extensions.get::<OutsideAirTemperature>(),
                extensions.get::<WindDirection>(),
                extensions.get::<WindSpeed>(),
            );
        }
    }
}

proptest! {
    #[test]
    fn reading_never_panics(bytes in file()) {
        read(bytes);
    }

    #[test]
    fn reading_arbitrary_bytes_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        read(bytes);
    }
}
