use igcfile::{HValue, Text, Tlc};

#[test]
fn code_follows_from_the_variant() {
    let text = Text::from_static("Max");
    assert_eq!(HValue::Pilot(text.clone()).code(), Tlc::PLT);
    assert_eq!(HValue::PressureAltitudeDatum(text.clone()).code(), Tlc::ALP);
    let code = Tlc::new(*b"SIT");
    assert_eq!(HValue::other(code, text).code(), code);
}

#[test]
fn text_returns_the_text_of_every_variant_holding_text() {
    let text = Text::from_static("Max");
    assert_eq!(HValue::Pilot(text.clone()).text(), Some(&text));
    let other = HValue::other(Tlc::new(*b"SIT"), text.clone());
    assert_eq!(other.text(), Some(&text));
}
