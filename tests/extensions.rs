use std::sync::Arc;

use igcfile::{ExtensionEntry, ExtensionRecord, Extensions, InvalidExtensions, Tlc};

/// A layout with a gap and a duplicate TLC: `FXA` at offsets 0 to 2, nothing
/// at 3, `ENL` at 4 to 6 and `FXA` again at 7 and 8.
fn layout() -> Arc<ExtensionRecord> {
    let entries = [(Tlc::FXA, 0, 3), (Tlc::ENL, 4, 3), (Tlc::FXA, 7, 2)];
    let entries = entries.map(|(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    Arc::new(ExtensionRecord::new_lenient(entries).unwrap())
}

#[test]
fn looks_up_values_by_code() {
    let extensions = Extensions::new(layout(), &b"012?345ab"[..]).unwrap();
    // A lookup finds the first `FXA`, and iteration yields both.
    assert_eq!(extensions.get_bytes(Tlc::FXA), Some(&b"012"[..]));
    assert_eq!(extensions.get_bytes(Tlc::ENL), Some(&b"345"[..]));
    assert_eq!(extensions.get_bytes(Tlc::TAS), None);
    let values: Vec<_> = extensions.iter().collect();
    let expected = [
        (Tlc::FXA, &b"012"[..]),
        (Tlc::ENL, b"345"),
        (Tlc::FXA, b"ab"),
    ];
    assert_eq!(values, expected);
    assert_eq!(extensions.as_bytes(), b"012?345ab");
}

#[test]
fn only_new_lenient_accepts_a_length_that_differs_from_the_layout() {
    for bytes in [&b"012?345a"[..], b"012?345abc"] {
        let extensions = Extensions::new(layout(), bytes);
        assert_eq!(extensions, Err(InvalidExtensions::LengthMismatch));
        let extensions = Extensions::new_lenient(layout(), bytes).unwrap();
        assert_eq!(extensions.as_bytes(), bytes);
        // The positions of the extensions are unreliable, so nothing is found.
        assert_eq!(extensions.get_bytes(Tlc::FXA), None);
        assert_eq!(extensions.iter().count(), 0);
    }
}

#[test]
fn both_reject_control_bytes() {
    let control = Err(InvalidExtensions::ControlByte);
    assert_eq!(Extensions::new(layout(), &b"012\t345ab"[..]), control);
    assert_eq!(Extensions::new_lenient(layout(), &b"0\0"[..]), control);
}

#[test]
fn default_has_an_empty_layout_and_no_bytes() {
    let extensions = Extensions::default();
    assert_eq!(extensions.layout().entries(), []);
    assert_eq!(extensions.as_bytes(), b"");
}

#[test]
fn lad_lod_and_tds_values_are_all_digits_or_all_unavailable() {
    // `LAD`, `LOD` and `TDS` add digits to the coordinates and time of a fix.
    let entries = [(Tlc::LAD, 2), (Tlc::FXA, 3), (Tlc::LOD, 2), (Tlc::TDS, 1)];
    let layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let invalid = Err(InvalidExtensions::InvalidDigits);
    for bytes in [&b"4????120"[..], b"-1???120", b"45???-10", b"45???1?0"] {
        assert_eq!(Extensions::new(layout.clone(), bytes), invalid);
        assert_eq!(Extensions::new_lenient(layout.clone(), bytes), invalid);
    }
    for bytes in [&b"45???120"[..], b"??012120", b"45012???"] {
        let extensions = Extensions::new(layout.clone(), bytes).unwrap();
        assert_eq!(extensions.get_bytes(Tlc::LAD), Some(&bytes[..2]));
        assert_eq!(extensions.get_bytes(Tlc::LOD), Some(&bytes[5..7]));
        assert_eq!(extensions.get_bytes(Tlc::TDS), Some(&bytes[7..]));
    }
    // With a length that differs from the layout, the positions of the values
    // are unreliable, so the digit check does not apply.
    assert!(Extensions::new_lenient(layout, &b"4????1200"[..]).is_ok());
}

#[test]
fn dag_and_dap_values_are_all_digits_or_all_unavailable() {
    let entries = [(Tlc::DAG, 2), (Tlc::DAP, 1)];
    let layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let invalid = Err(InvalidExtensions::InvalidDigits);
    for bytes in [&b"4?1"[..], b"-1?", b"45a"] {
        assert_eq!(Extensions::new(layout.clone(), bytes), invalid);
        assert_eq!(Extensions::new_lenient(layout.clone(), bytes), invalid);
    }
    for bytes in [&b"451"[..], b"??1", b"45?"] {
        let extensions = Extensions::new(layout.clone(), bytes).unwrap();
        assert_eq!(extensions.get_bytes(Tlc::DAG), Some(&bytes[..2]));
        assert_eq!(extensions.get_bytes(Tlc::DAP), Some(&bytes[2..]));
    }
}

#[test]
fn checks_the_digits_of_every_entry_of_a_duplicate_code() {
    let entries = [(Tlc::LAD, 0, 1), (Tlc::FXA, 1, 1), (Tlc::LAD, 2, 1)];
    let entries = entries.map(|(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    let layout = Arc::new(ExtensionRecord::new_lenient(entries).unwrap());
    let extensions = Extensions::new(layout.clone(), &b"1?2"[..]).unwrap();
    assert_eq!(extensions.get_bytes(Tlc::LAD), Some(&b"1"[..]));
    let invalid = Err(InvalidExtensions::InvalidDigits);
    assert_eq!(Extensions::new(layout, &b"1?a"[..]), invalid);
}
