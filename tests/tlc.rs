use igcfile::{InvalidTlc, Tlc};

#[test]
fn new_accepts_uppercase_letters_and_digits() {
    let code = Tlc::new(*b"CU1");
    assert_eq!(code.as_bytes(), b"CU1");
    assert_eq!(code.as_str(), "CU1");
}

#[test]
fn constants_hold_their_code() {
    assert_eq!(Tlc::PLT, Tlc::new(*b"PLT"));
    assert_eq!(Tlc::CM2.as_str(), "CM2");
}

#[test]
#[should_panic(expected = "uppercase ASCII letters and digits")]
fn new_panics_on_lowercase_letters() {
    Tlc::new(*b"plt");
}

#[test]
fn try_from_rejects_bytes_outside_uppercase_letters_and_digits() {
    for code in [b"plt", b"PL ", b"PL-", b"PL\xc4", b"PL\0"] {
        assert_eq!(Tlc::try_from(*code), Err(InvalidTlc), "{code:?}");
    }
}

#[test]
fn try_from_slice_requires_three_bytes() {
    assert_eq!(Tlc::try_from(&b"GFO"[..]), Ok(Tlc::new(*b"GFO")));
    assert_eq!(Tlc::try_from(&b"GF"[..]), Err(InvalidTlc));
    assert_eq!(Tlc::try_from(&b"GFOX"[..]), Err(InvalidTlc));
}

#[test]
fn debug_shows_the_code_as_text() {
    assert_eq!(format!("{:?}", Tlc::ENL), r#"Tlc("ENL")"#);
}
