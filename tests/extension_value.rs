use std::sync::Arc;

use igcfile::{
    EngineNoiseLevel, ExtensionRecord, ExtensionValue, Extensions, FixAccuracy, GroundSpeed,
    InvalidExtensionValue, OutsideAirTemperature, PropulsionLevel, SatellitesInUse, Tlc,
    TotalEnergyVario, TrueAirspeed, TrueTrack, VerticalAcceleration, WindDirection, WindSpeed,
    WindVelocity,
};

/// Extensions in a back-to-back layout of `entries`.
///
/// The length of `bytes` may differ from the layout.
fn extensions_of(entries: &[(Tlc, u16)], bytes: &[u8]) -> Extensions {
    let layout = ExtensionRecord::contiguous(entries.iter().copied()).unwrap();
    Extensions::new_lenient(Arc::new(layout), bytes.to_vec()).unwrap()
}

#[test]
fn whole_unit_values_decode_from_three_digits() {
    assert_eq!(FixAccuracy::decode(b"012"), Some(12));
    assert_eq!(EngineNoiseLevel::decode(b"999"), Some(999));
    assert_eq!(PropulsionLevel::decode(b"850"), Some(850));
    assert_eq!(TrueTrack::decode(b"359"), Some(359));
    assert_eq!(WindDirection::decode(b"000"), Some(0));
}

#[test]
fn satellite_counts_decode_from_two_digits() {
    assert_eq!(SatellitesInUse::decode(b"09"), Some(9));
    assert_eq!(SatellitesInUse::decode(b"12"), Some(12));
}

#[test]
fn scales_depend_on_the_width() {
    assert_eq!(GroundSpeed::decode(b"12345"), Some(123.45));
    assert_eq!(GroundSpeed::decode(b"123"), Some(123.0));
    assert_eq!(TrueAirspeed::decode(b"09876"), Some(98.76));
    assert_eq!(TrueAirspeed::decode(b"098"), Some(98.0));
    assert_eq!(TotalEnergyVario::decode(b"00125"), Some(1.25));
    assert_eq!(TotalEnergyVario::decode(b"0013"), Some(1.3));
    assert_eq!(VerticalAcceleration::decode(b"0102"), Some(1.02));
    assert_eq!(VerticalAcceleration::decode(b"011"), Some(1.1));
    assert_eq!(OutsideAirTemperature::decode(b"0215"), Some(21.5));
    assert_eq!(WindVelocity::decode(b"01250"), Some(12.5));
    assert_eq!(WindVelocity::decode(b"012"), Some(12.0));
    assert_eq!(WindSpeed::decode(b"08193"), Some(81.93));
    assert_eq!(WindSpeed::decode(b"089"), Some(89.0));
}

#[test]
fn signed_values_take_a_leading_minus() {
    // The minus takes one byte of the width.
    assert_eq!(TotalEnergyVario::decode(b"-0125"), Some(-1.25));
    assert_eq!(TotalEnergyVario::decode(b"-013"), Some(-1.3));
    assert_eq!(VerticalAcceleration::decode(b"-050"), Some(-0.5));
    assert_eq!(OutsideAirTemperature::decode(b"-125"), Some(-12.5));
    // A minus in an unsigned value or after the first byte decodes to `None`,
    // and so does a minus without digits.
    assert_eq!(GroundSpeed::decode(b"-1234"), None);
    assert_eq!(FixAccuracy::decode(b"-12"), None);
    assert_eq!(OutsideAirTemperature::decode(b"012-"), None);
    assert_eq!(OutsideAirTemperature::decode(b"-"), None);
}

#[test]
fn unavailable_values_and_sentinels_decode_to_none() {
    // Bytes other than digits, such as the `?` of an unavailable value, decode
    // to `None`.
    assert_eq!(FixAccuracy::decode(b"???"), None);
    assert_eq!(PropulsionLevel::decode(b"???"), None);
    assert_eq!(GroundSpeed::decode(b"12 45"), None);
    // A number that stands for an unknown value does so only at one width.
    assert_eq!(TrueAirspeed::decode(b"999"), None);
    assert_eq!(TrueAirspeed::decode(b"99999"), Some(999.99));
    assert_eq!(VerticalAcceleration::decode(b"9999"), None);
    assert_eq!(VerticalAcceleration::decode(b"999"), Some(99.9));
    // The specification has no unknown value for the wind speed.
    assert_eq!(WindSpeed::decode(b"999"), Some(999.0));
}

#[test]
fn unlisted_widths_decode_to_none() {
    assert_eq!(FixAccuracy::decode(b"0012"), None);
    assert_eq!(SatellitesInUse::decode(b"009"), None);
    assert_eq!(GroundSpeed::decode(b"1234"), None);
    assert_eq!(OutsideAirTemperature::decode(b"021"), None);
    assert_eq!(EngineNoiseLevel::decode(b""), None);
    assert_eq!(PropulsionLevel::decode(b"0850"), None);
}

#[test]
fn encodes_for_the_width_of_the_field() {
    // Values round to the nearest step, with halves away from zero. A negative
    // value that rounds to zero is written without a minus.
    let mut field = [0; 5];
    GroundSpeed::encode(123.454, &mut field).unwrap();
    assert_eq!(&field, b"12345");
    TotalEnergyVario::encode(-1.25, &mut field).unwrap();
    assert_eq!(&field, b"-0125");
    let mut field = [0; 3];
    GroundSpeed::encode(122.5, &mut field).unwrap();
    assert_eq!(&field, b"123");
    FixAccuracy::encode(7, &mut field).unwrap();
    assert_eq!(&field, b"007");
    let mut field = [0; 4];
    OutsideAirTemperature::encode(-0.04, &mut field).unwrap();
    assert_eq!(&field, b"0000");
}

#[test]
fn encoding_rejects_values_that_dont_fit() {
    let unfit = Err(InvalidExtensionValue);
    let mut field = [b'x'; 3];
    assert_eq!(FixAccuracy::encode(1000, &mut field), unfit);
    assert_eq!(SatellitesInUse::encode(100, &mut [b'x'; 2]), unfit);
    assert_eq!(GroundSpeed::encode(999.5, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(-1.0, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(f64::NAN, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(f64::INFINITY, &mut field), unfit);
    assert_eq!(TotalEnergyVario::encode(1.0, &mut field), unfit);
    // At 3 digits, `999` stands for an unknown true airspeed.
    assert_eq!(TrueAirspeed::encode(999.0, &mut field), unfit);
    assert_eq!(VerticalAcceleration::encode(-10.0, &mut field), unfit);
    // A failed encode leaves the field unchanged.
    assert_eq!(&field, b"xxx");
    let mut field = [b'x'; 4];
    assert_eq!(VerticalAcceleration::encode(99.99, &mut field), unfit);
    assert_eq!(OutsideAirTemperature::encode(-100.0, &mut field), unfit);
}

/// Asserts that every value that decodes from `width` digits encodes back to the
/// same bytes.
fn assert_decoded_values_encode_back<T: ExtensionValue>(width: u32) {
    let limit = 10_i32.pow(width);
    let width = width as usize;
    // A negative number has one digit less, because the minus takes a byte.
    for integer in -limit / 10 + 1..limit {
        let bytes = format!("{integer:0width$}");
        let Some(value) = T::decode(bytes.as_bytes()) else {
            continue;
        };
        let mut field = vec![0; width];
        T::encode(value, &mut field).unwrap();
        assert_eq!(field, bytes.as_bytes());
    }
}

#[test]
fn decoded_values_encode_back_to_the_same_bytes() {
    assert_decoded_values_encode_back::<FixAccuracy>(3);
    assert_decoded_values_encode_back::<SatellitesInUse>(2);
    assert_decoded_values_encode_back::<EngineNoiseLevel>(3);
    assert_decoded_values_encode_back::<PropulsionLevel>(3);
    assert_decoded_values_encode_back::<GroundSpeed>(5);
    assert_decoded_values_encode_back::<GroundSpeed>(3);
    assert_decoded_values_encode_back::<TrueTrack>(3);
    assert_decoded_values_encode_back::<TrueAirspeed>(5);
    assert_decoded_values_encode_back::<TrueAirspeed>(3);
    assert_decoded_values_encode_back::<TotalEnergyVario>(5);
    assert_decoded_values_encode_back::<TotalEnergyVario>(4);
    assert_decoded_values_encode_back::<VerticalAcceleration>(4);
    assert_decoded_values_encode_back::<VerticalAcceleration>(3);
    assert_decoded_values_encode_back::<OutsideAirTemperature>(4);
    assert_decoded_values_encode_back::<WindDirection>(3);
    assert_decoded_values_encode_back::<WindVelocity>(5);
    assert_decoded_values_encode_back::<WindVelocity>(3);
    assert_decoded_values_encode_back::<WindSpeed>(5);
    assert_decoded_values_encode_back::<WindSpeed>(3);
}

#[test]
fn get_decodes_the_extension_with_the_tlc_of_the_value_type() {
    let entries = [(Tlc::FXA, 3), (Tlc::GSP, 5), (Tlc::OAT, 4)];
    let extensions = extensions_of(&entries, b"01212345-125");
    assert_eq!(extensions.get::<FixAccuracy>(), Some(12));
    assert_eq!(extensions.get::<GroundSpeed>(), Some(123.45));
    assert_eq!(extensions.get::<OutsideAirTemperature>(), Some(-12.5));
    assert_eq!(extensions.get::<EngineNoiseLevel>(), None);
    // A length that differs from the layout hides every extension.
    let extensions = extensions_of(&entries, b"01212345-12");
    assert_eq!(extensions.get::<FixAccuracy>(), None);
}
