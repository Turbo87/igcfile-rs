use std::sync::Arc;

use igcfile::{
    EngineNoiseLevel, ExtensionRecord, ExtensionValue, Extensions, FixAccuracy, GroundSpeed,
    InvalidExtensionValue, OutsideAirTemperature, Tlc, TotalEnergyVario, TrueAirspeed, TrueTrack,
    VerticalAcceleration, WindDirection, WindSpeed,
};

fn extensions_of(entries: &[(Tlc, u8)], bytes: &[u8]) -> Extensions {
    let declaration = ExtensionRecord::contiguous(entries.iter().copied()).unwrap();
    Extensions::new_lenient(Arc::new(declaration), bytes.to_vec()).unwrap()
}

#[test]
fn whole_unit_values_decode_from_three_digits() {
    assert_eq!(FixAccuracy::decode(b"012"), Some(12));
    assert_eq!(EngineNoiseLevel::decode(b"999"), Some(999));
    assert_eq!(TrueTrack::decode(b"359"), Some(359));
    assert_eq!(WindDirection::decode(b"000"), Some(0));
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
    assert_eq!(WindSpeed::decode(b"01250"), Some(12.5));
}

#[test]
fn signed_values_take_a_leading_minus() {
    assert_eq!(TotalEnergyVario::decode(b"-0125"), Some(-1.25));
    assert_eq!(TotalEnergyVario::decode(b"-013"), Some(-1.3));
    assert_eq!(VerticalAcceleration::decode(b"-050"), Some(-0.5));
    assert_eq!(OutsideAirTemperature::decode(b"-125"), Some(-12.5));
    assert_eq!(GroundSpeed::decode(b"-1234"), None);
    assert_eq!(FixAccuracy::decode(b"-12"), None);
    assert_eq!(OutsideAirTemperature::decode(b"012-"), None);
    assert_eq!(OutsideAirTemperature::decode(b"-"), None);
}

#[test]
fn unavailable_values_and_sentinels_decode_to_none() {
    assert_eq!(FixAccuracy::decode(b"???"), None);
    assert_eq!(GroundSpeed::decode(b"12 45"), None);
    assert_eq!(TrueAirspeed::decode(b"999"), None);
    assert_eq!(TrueAirspeed::decode(b"99999"), Some(999.99));
    assert_eq!(VerticalAcceleration::decode(b"9999"), None);
    assert_eq!(VerticalAcceleration::decode(b"999"), Some(99.9));
}

#[test]
fn unlisted_widths_decode_to_none() {
    assert_eq!(FixAccuracy::decode(b"0012"), None);
    assert_eq!(GroundSpeed::decode(b"1234"), None);
    assert_eq!(OutsideAirTemperature::decode(b"021"), None);
    assert_eq!(WindSpeed::decode(b"012"), None);
    assert_eq!(EngineNoiseLevel::decode(b""), None);
}

#[test]
fn encodes_for_the_width_of_the_field() {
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
    assert_eq!(GroundSpeed::encode(999.5, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(-1.0, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(f64::NAN, &mut field), unfit);
    assert_eq!(GroundSpeed::encode(f64::INFINITY, &mut field), unfit);
    assert_eq!(TotalEnergyVario::encode(1.0, &mut field), unfit);
    assert_eq!(TrueAirspeed::encode(999.0, &mut field), unfit);
    assert_eq!(VerticalAcceleration::encode(-10.0, &mut field), unfit);
    assert_eq!(&field, b"xxx");
    let mut field = [b'x'; 4];
    assert_eq!(VerticalAcceleration::encode(99.99, &mut field), unfit);
    assert_eq!(OutsideAirTemperature::encode(-100.0, &mut field), unfit);
}

/// Asserts that every value that decodes from `width` bytes encodes back to
/// the same bytes.
fn assert_decoded_values_encode_back<T: ExtensionValue>(width: u32) {
    let limit = 10_i32.pow(width);
    let width = width as usize;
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
    assert_decoded_values_encode_back::<EngineNoiseLevel>(3);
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
    assert_decoded_values_encode_back::<WindSpeed>(5);
}

#[test]
fn get_decodes_the_first_extension_with_the_code() {
    let entries = [(Tlc::FXA, 3), (Tlc::GSP, 5), (Tlc::OAT, 4)];
    let extensions = extensions_of(&entries, b"01212345-125");
    assert_eq!(extensions.get::<FixAccuracy>(), Some(12));
    assert_eq!(extensions.get::<GroundSpeed>(), Some(123.45));
    assert_eq!(extensions.get::<OutsideAirTemperature>(), Some(-12.5));
    assert_eq!(extensions.get::<EngineNoiseLevel>(), None);
    let extensions = extensions_of(&entries, b"01212345-12");
    assert_eq!(extensions.get::<FixAccuracy>(), None);
}
