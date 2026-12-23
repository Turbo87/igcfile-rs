use std::time::Duration;

use igcfile::{
    EngineNoiseLevel, FixAccuracy, GroundSpeed, OutsideAirTemperature, Policy, PropulsionLevel,
    Reader, Record, SatellitesInUse, TotalEnergyVario, TrueAirspeed, TrueTrack,
    VerticalAcceleration, WindDirection, WindSpeed, WindVelocity,
};
use proptest::prelude::*;

/// TLCs that a marker type reads or that add digits to a fix (`LAD`, `LOD`,
/// `TDS`, `DAG` and `DAP`).
const CODES: [&[u8; 3]; 18] = [
    b"FXA", b"ENL", b"MOP", b"GSP", b"TRT", b"TAS", b"VAT", b"ACZ", b"OAT", b"WDI", b"WVE", b"WSP",
    b"LAD", b"LOD", b"TDS", b"DAG", b"DAP", b"SIU",
];

/// A byte that is mostly a digit, letter or sign of an IGC field, and rarely
/// a byte below 0x20 or above 0x7F.
fn field_byte() -> impl Strategy<Value = u8> {
    prop_oneof![
        60 => prop::sample::select(b"0123456789".to_vec()),
        20 => prop::sample::select(b"ABEFNSVW-?:, ".to_vec()),
        10 => 0x20..0x80_u8,
        1 => any::<u8>(),
    ]
}

/// Bytes of [`field_byte()`] with a length in `length`.
fn field_bytes(length: impl Into<prop::collection::SizeRange>) -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(field_byte(), length)
}

/// An `HHMMSS` time of 6 bytes, which is mostly valid.
fn time() -> impl Strategy<Value = Vec<u8>> {
    let valid = (0..24, 0..60, 0..60)
        .prop_map(|(hour, minute, second)| format!("{hour:02}{minute:02}{second:02}").into());
    prop_oneof![9 => valid, 1 => field_bytes(6)]
}

/// The extensions of a `B`, `K` or `N` record, which mostly have the length
/// that the extension layout declares.
fn extensions(width: usize) -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![3 => field_bytes(width), 1 => field_bytes(0..48)]
}

/// The entries of an extension layout as TLCs and widths in bytes.
fn layout() -> impl Strategy<Value = Vec<(&'static [u8; 3], usize)>> {
    prop::collection::vec((prop::sample::select(CODES.to_vec()), 1..6_usize), 0..5)
}

/// An `I`, `J`, `M` or `X` record that declares the entries back to back from
/// the 1-based byte `first_byte`.
fn layout_line(letter: u8, first_byte: usize, entries: &[(&[u8; 3], usize)]) -> Vec<u8> {
    let digits = if letter == b'X' { 3 } else { 2 };
    let mut line = format!("{}{:0digits$}", letter as char, entries.len()).into_bytes();
    let mut start = first_byte;
    for (code, width) in entries {
        let end = start + width - 1;
        line.extend(
            format!("{start:0digits$}{end:0digits$}")
                .bytes()
                .chain(code.iter().copied()),
        );
        start = end + 1;
    }
    line
}

/// A line without its line ending after the `I`, `X`, `J` and `M` records,
/// which often is a `B`, `K` or `N` record with extensions of `width` bytes.
fn line(width: usize) -> impl Strategy<Value = Vec<u8>> {
    let any_letter = (
        prop::sample::select(b"ABCDEFGHIJKLMNXZ".to_vec()),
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

/// A line ending, which mostly is CRLF.
fn ending() -> impl Strategy<Value = &'static [u8]> {
    let other = prop::sample::select(vec![&b"\n"[..], b"\r", b"\r\r\n", b""]);
    prop_oneof![8 => Just(&b"\r\n"[..]), 1 => other]
}

/// A `DTE` header and `I`, `X`, `J` and `M` records of one extension layout,
/// followed by lines that often fit it.
///
/// The `I` record declares the first entries of the layout, and the `X` record
/// declares the others.
fn file() -> impl Strategy<Value = Vec<u8>> {
    (layout(), any::<prop::sample::Index>()).prop_flat_map(|(entries, i_entries)| {
        let widths = |entries: &[(_, usize)]| entries.iter().map(|(_, width)| width).sum();
        let width = widths(&entries);
        let (i_entries, x_entries) = entries.split_at(i_entries.index(entries.len() + 1));
        let first_x_byte: usize = 36 + widths(i_entries);
        let mut header = b"HFDTE010524\r\n".to_vec();
        // Extensions start at byte 36 in `B` records and at byte 8 in `K` and
        // `N` records.
        let layouts = [
            (b'I', 36, i_entries),
            (b'X', first_x_byte, x_entries),
            (b'J', 8, &entries),
            (b'M', 8, &entries),
        ];
        for (letter, first_byte, entries) in layouts {
            header.extend(layout_line(letter, first_byte, entries));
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

/// The presets, a policy that allows any step back and never dates a record on
/// the next day, and a strict policy that dates any time behind the latest fix
/// time on the next day.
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

/// Reads the bytes under each of [`policies()`], calls the accessors of each
/// fix and decodes every typed value of each `B`, `K` and `N` record.
fn read(bytes: Vec<u8>) {
    for policy in policies() {
        for line in Reader::new(bytes.clone(), policy).flatten() {
            let extensions = match &line.record {
                Record::B(fix) => {
                    let _ = (fix.lat(), fix.lon(), fix.time());
                    let _ = (fix.pressure_altitude(), fix.gnss_altitude());
                    &fix.extensions
                }
                Record::K(data) => &data.extensions,
                Record::N(data) => &data.extensions,
                _ => continue,
            };
            let _ = (
                extensions.get::<FixAccuracy>(),
                extensions.get::<SatellitesInUse>(),
                extensions.get::<EngineNoiseLevel>(),
                extensions.get::<PropulsionLevel>(),
                extensions.get::<GroundSpeed>(),
                extensions.get::<TrueTrack>(),
                extensions.get::<TrueAirspeed>(),
                extensions.get::<TotalEnergyVario>(),
                extensions.get::<VerticalAcceleration>(),
                extensions.get::<OutsideAirTemperature>(),
                extensions.get::<WindDirection>(),
                extensions.get::<WindVelocity>(),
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
