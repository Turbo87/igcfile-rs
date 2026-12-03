use std::sync::Arc;

use igcfile::{ExtensionEntry, ExtensionRecord, Extensions, InvalidExtensions, Tlc};

/// FXA at offsets 0 to 2, a gap, ENL at 4 to 6 and FXA again at 7 and 8.
fn declaration() -> Arc<ExtensionRecord> {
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
    let extensions = Extensions::new(declaration(), &b"012?345ab"[..]).unwrap();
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
fn only_new_lenient_accepts_a_length_that_differs_from_the_declaration() {
    for bytes in [&b"012?345a"[..], b"012?345abc"] {
        let extensions = Extensions::new(declaration(), bytes);
        assert_eq!(extensions, Err(InvalidExtensions::LengthMismatch));
        let extensions = Extensions::new_lenient(declaration(), bytes).unwrap();
        assert_eq!(extensions.as_bytes(), bytes);
        assert_eq!(extensions.get_bytes(Tlc::FXA), None);
        assert_eq!(extensions.iter().count(), 0);
    }
}

#[test]
fn both_reject_control_bytes() {
    let control = Err(InvalidExtensions::ControlByte);
    assert_eq!(Extensions::new(declaration(), &b"012\t345ab"[..]), control);
    assert_eq!(Extensions::new_lenient(declaration(), &b"0\0"[..]), control);
}

#[test]
fn default_has_an_empty_declaration_and_no_bytes() {
    let extensions = Extensions::default();
    assert_eq!(extensions.declaration().entries(), []);
    assert_eq!(extensions.as_bytes(), b"");
}

#[test]
fn both_reject_lad_lod_and_tds_values_that_arent_all_digits() {
    let entries = [(Tlc::LAD, 2), (Tlc::FXA, 3), (Tlc::LOD, 2), (Tlc::TDS, 1)];
    let declaration = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let not_digits = Err(InvalidExtensions::NotDigits);
    for bytes in [&b"4????120"[..], b"-1???120", b"45???-10", b"45???12?"] {
        assert_eq!(Extensions::new(declaration.clone(), bytes), not_digits);
        assert_eq!(
            Extensions::new_lenient(declaration.clone(), bytes),
            not_digits
        );
    }
    assert!(Extensions::new(declaration.clone(), &b"45???120"[..]).is_ok());
    // The positions of a value are unreliable when the length differs.
    assert!(Extensions::new_lenient(declaration, &b"4????1200"[..]).is_ok());
}

#[test]
fn checks_the_digits_of_every_entry_of_a_duplicate_code() {
    let entries = [(Tlc::LAD, 0, 1), (Tlc::FXA, 1, 1), (Tlc::LAD, 2, 1)];
    let entries = entries.map(|(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    let declaration = Arc::new(ExtensionRecord::new_lenient(entries).unwrap());
    let extensions = Extensions::new(declaration.clone(), &b"1?2"[..]).unwrap();
    assert_eq!(extensions.get_bytes(Tlc::LAD), Some(&b"1"[..]));
    let not_digits = Err(InvalidExtensions::NotDigits);
    assert_eq!(Extensions::new(declaration, &b"1?a"[..]), not_digits);
}
