use bytes::Bytes;
use igcfile::{InvalidText, Text};

#[test]
fn from_bytes_keeps_the_bytes_as_read() {
    let text = Text::from_bytes(Bytes::from_static(b"M\xfcller")).unwrap();
    assert_eq!(text.as_bytes(), b"M\xfcller");
}

#[test]
fn from_bytes_rejects_bytes_below_0x20() {
    for bytes in [&b"A\0B"[..], b"A\tB", b"AB\r", b"\x1f"] {
        assert_eq!(Text::from_bytes(bytes), Err(InvalidText), "{bytes:?}");
    }
}

#[test]
fn from_bytes_accepts_bytes_from_0x20_up() {
    let bytes: Vec<u8> = (0x20..=0xff).collect();
    assert_eq!(Text::from_bytes(bytes.clone()).unwrap().as_bytes(), bytes);
}

#[test]
fn from_static_accepts_text_without_control_bytes() {
    const TEXT: Text = Text::from_static("Max Müller");
    assert_eq!(TEXT.as_bytes(), "Max Müller".as_bytes());
}

#[test]
#[should_panic(expected = "byte below 0x20")]
fn from_static_panics_on_control_bytes() {
    Text::from_static("A\tB");
}

#[test]
fn to_str_requires_utf8() {
    assert_eq!(Text::from_static("Müller").to_str(), Ok("Müller"));
    let windows_1252 = Text::from_bytes(&b"M\xfcller"[..]).unwrap();
    assert!(windows_1252.to_str().is_err());
}

#[test]
fn decode_returns_utf8_unchanged() {
    assert_eq!(Text::from_static("Müller €").decode(), "Müller €");
}

#[test]
fn decode_falls_back_to_windows_1252() {
    // Windows-1252 maps 0x80 to `€` and 0x9F to `Ÿ`. It leaves 0x81
    // undefined, so the byte becomes the control character U+0081.
    let text = Text::from_bytes(&b"M\xfcller \x80 \x9f \x81"[..]).unwrap();
    assert_eq!(text.decode(), "Müller € Ÿ \u{81}");
}

#[test]
fn debug_shows_the_bytes_escaped() {
    let text = Text::from_bytes(&b"M\xfcller \"X\""[..]).unwrap();
    assert_eq!(format!("{text:?}"), r#"Text("M\xfcller \"X\"")"#);
}
