use std::sync::Arc;

use igcfile::{BRecord, ExtensionRecord, Extensions, Time, Tlc, split_latitude, split_longitude};

/// 52°06.343' N, a whole number of thousandths of a minute.
const LATITUDE: f64 = (52.0 * 60_000.0 + 6_343.0) / 60_000.0;
/// 0°06.198' W, a whole number of thousandths of a minute.
const LONGITUDE: f64 = -6_198.0 / 60_000.0;

fn fix(latitude: f64, longitude: f64, extensions: Extensions) -> BRecord {
    BRecord {
        time: Time::new(11, 1, 35).unwrap(),
        latitude,
        longitude,
        valid: true,
        pressure_altitude: 587.0,
        gnss_altitude: 558.0,
        extensions,
    }
}

/// Extensions in a back-to-back layout of `entries`.
///
/// The length of `bytes` may differ from the layout.
fn extensions(entries: &[(Tlc, u16)], bytes: &'static [u8]) -> Extensions {
    let layout = ExtensionRecord::contiguous(entries.iter().copied()).unwrap();
    Extensions::new_lenient(Arc::new(layout), bytes).unwrap()
}

#[track_caller]
fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
}

#[test]
fn lat_and_lon_add_the_lad_and_lod_digits_to_the_minutes() {
    // `LOD` comes before `LAD` and after another TLC, so the digits must come
    // from the positions that the layout declares.
    let entries = [(Tlc::FXA, 3), (Tlc::LOD, 1), (Tlc::LAD, 2)];
    let record = fix(LATITUDE, LONGITUDE, extensions(&entries, b"012745"));
    assert_close(record.lat(), (52.0 * 60_000.0 + 6_343.45) / 60_000.0);
    assert_close(record.lon(), -6_198.7 / 60_000.0);
}

#[test]
fn lat_and_lon_keep_the_hemisphere_of_a_zero_coordinate() {
    let entries = [(Tlc::LAD, 2), (Tlc::LOD, 3)];
    let record = fix(-0.0, 0.0, extensions(&entries, b"50005"));
    assert_close(record.lat(), -0.5 / 60_000.0);
    assert_close(record.lon(), 0.005 / 60_000.0);
}

#[test]
fn time_takes_the_fraction_of_the_second_from_tds() {
    let time = Time::new(11, 1, 35).unwrap();
    for (bytes, nanosecond) in [
        (&b"7"[..], 700_000_000),
        (b"25", 250_000_000),
        (b"000000001", 1),
        // A tenth digit is below a nanosecond and does not count.
        (b"1234567899", 123_456_789),
    ] {
        let width = u16::try_from(bytes.len()).unwrap();
        let layout = ExtensionRecord::contiguous([(Tlc::TDS, width)]).unwrap();
        let extensions = Extensions::new(Arc::new(layout), bytes).unwrap();
        let record = fix(LATITUDE, LONGITUDE, extensions);
        assert_eq!(record.time(), time.with_nanosecond(nanosecond).unwrap());
    }
}

#[test]
fn lat_lon_and_time_return_the_fields_without_their_extensions() {
    let time = Time::new(11, 1, 35).unwrap();
    let entries = [(Tlc::LAD, 1), (Tlc::LOD, 1), (Tlc::TDS, 1)];
    for extensions in [
        Extensions::default(),
        extensions(&[(Tlc::FXA, 3)], b"123"),
        // A length that differs from the layout hides every extension.
        extensions(&entries, b"12"),
        extensions(&entries, b"1234"),
        // `?` bytes mean that the digits are not available.
        extensions(&entries, b"???"),
    ] {
        let record = fix(LATITUDE, LONGITUDE, extensions);
        assert_eq!(record.lat(), LATITUDE);
        assert_eq!(record.lon(), LONGITUDE);
        assert_eq!(record.time(), time);
    }
}

#[test]
fn split_latitude_and_longitude_separate_the_digits_beyond_thousandths() {
    let latitude = (52.0 * 60_000.0 + 6_343.45) / 60_000.0;
    assert_eq!(split_latitude::<2>(latitude), (LATITUDE, *b"45"));
    let longitude = -6_198.7 / 60_000.0;
    assert_eq!(split_longitude::<3>(longitude), (LONGITUDE, *b"700"));
    assert_eq!(split_longitude::<0>(longitude), (-6_199.0 / 60_000.0, []));
    assert_eq!(split_latitude::<8>(-0.0), (-0.0, *b"00000000"));
}

#[test]
fn split_latitude_and_longitude_round_once_over_all_digits() {
    assert_eq!(split_latitude::<2>(47.999_999_999), (48.0, *b"00"));
    assert_eq!(split_longitude::<2>(-179.999_999_999), (-180.0, *b"00"));
    let latitude = (52.0 * 60_000.0 + 6_343.996) / 60_000.0;
    let rounded = (52.0 * 60_000.0 + 6_344.0) / 60_000.0;
    assert_eq!(split_latitude::<2>(latitude), (rounded, *b"00"));
}

#[test]
fn split_latitude_and_longitude_return_values_too_large_to_split() {
    // An `f64` holds whole numbers exactly only up to 2^53, so these values
    // come back unchanged with zero digits.
    let (latitude, digits) = split_latitude::<3>(f64::NAN);
    assert!(latitude.is_nan());
    assert_eq!(digits, *b"000");
    let large = [f64::INFINITY, -1e300];
    assert_eq!(
        large.map(split_longitude::<1>),
        large.map(|value| (value, *b"0"))
    );
}
