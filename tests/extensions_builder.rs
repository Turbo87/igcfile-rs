use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use igcfile::{
    ExtensionEntry, ExtensionRecord, ExtensionValue, Extensions, FixAccuracy, GroundSpeed,
    InvalidExtensionField, InvalidExtensionValue, MissingExtensionValue, Tlc,
};

/// A back-to-back layout of `entries`.
fn layout(entries: &[(Tlc, u16)]) -> Arc<ExtensionRecord> {
    Arc::new(ExtensionRecord::contiguous(entries.iter().copied()).unwrap())
}

/// A layout with a gap and a duplicate TLC: `FXA` at offsets 0 to 2, nothing
/// at 3, `ENL` at 4 to 6 and `FXA` again at 7 and 8.
fn lenient_layout() -> Arc<ExtensionRecord> {
    let entries = [(Tlc::FXA, 0, 3), (Tlc::ENL, 4, 3), (Tlc::FXA, 7, 2)];
    let entries = entries.map(|(code, offset, width)| ExtensionEntry {
        code,
        offset,
        width,
    });
    Arc::new(ExtensionRecord::new_lenient(entries).unwrap())
}

#[test]
fn builds_extensions_from_values_bytes_and_unavailable_fields() {
    let layout = layout(&[(Tlc::FXA, 3), (Tlc::GSP, 5), (Tlc::LAD, 1), (Tlc::LOD, 2)]);
    let mut builder = Extensions::builder(layout.clone());
    builder.set::<FixAccuracy>(12).unwrap();
    builder.set::<GroundSpeed>(123.45).unwrap();
    builder.set_bytes(Tlc::LAD, b"7").unwrap();
    builder.set_unavailable(Tlc::LOD).unwrap();
    let extensions = builder.build().unwrap();
    assert_eq!(
        extensions,
        Extensions::new(layout, &b"012123457??"[..]).unwrap()
    );
}

#[test]
fn build_fails_until_every_field_is_set() {
    let mut builder = Extensions::builder(layout(&[(Tlc::FXA, 3), (Tlc::ENL, 3)]));
    let missing = |code| Err(MissingExtensionValue { code });
    assert_eq!(builder.build(), missing(Tlc::FXA));
    builder.set_bytes(Tlc::ENL, b"123").unwrap();
    assert_eq!(builder.build(), missing(Tlc::FXA));
    builder.set_unavailable(Tlc::FXA).unwrap();
    assert_eq!(builder.build().unwrap().as_bytes(), b"???123");
    builder.set_unavailable(Tlc::FXA).unwrap();
    assert_eq!(builder.build(), missing(Tlc::ENL));
}

#[test]
fn a_set_that_panics_leaves_the_code_unset() {
    struct Panicking;
    impl ExtensionValue for Panicking {
        const CODE: Tlc = Tlc::FXA;
        type Value = ();
        fn decode(_: &[u8]) -> Option<()> {
            None
        }
        fn encode(_: (), field: &mut [u8]) -> Result<(), InvalidExtensionValue> {
            field.fill(0);
            panic!("encode");
        }
    }

    let mut builder = Extensions::builder(layout(&[(Tlc::FXA, 3)]));
    builder.set_bytes(Tlc::FXA, b"012").unwrap();
    let set = AssertUnwindSafe(|| builder.set::<Panicking>(()));
    let panic = catch_unwind(set).unwrap_err();
    assert_eq!(panic.downcast_ref(), Some(&"encode"));
    let missing = MissingExtensionValue { code: Tlc::FXA };
    assert_eq!(builder.build(), Err(missing));
}

#[test]
fn build_resets_the_values() {
    let mut builder = Extensions::builder(layout(&[(Tlc::FXA, 3)]));
    builder.set::<FixAccuracy>(5).unwrap();
    let first = builder.build().unwrap();
    assert_eq!(
        builder.build(),
        Err(MissingExtensionValue { code: Tlc::FXA })
    );
    builder.set::<FixAccuracy>(6).unwrap();
    assert_eq!(builder.build().unwrap().as_bytes(), b"006");
    assert_eq!(first.as_bytes(), b"005");
}

#[test]
fn an_empty_layout_builds_empty_extensions() {
    let mut builder = Extensions::builder(Arc::default());
    assert_eq!(builder.build(), Ok(Extensions::default()));
}

#[test]
fn gaps_are_unavailable_and_codes_declared_twice_are_set_in_every_entry() {
    let mut builder = Extensions::builder(lenient_layout());
    builder.set_unavailable(Tlc::FXA).unwrap();
    builder.set_bytes(Tlc::ENL, b"345").unwrap();
    assert_eq!(builder.build().unwrap().as_bytes(), b"????345??");
}

#[test]
fn setting_rejects_undeclared_codes_and_fields_that_dont_fit() {
    let layout = layout(&[(Tlc::FXA, 3), (Tlc::LAD, 1), (Tlc::TDS, 2)]);
    let mut builder = Extensions::builder(layout);
    let undeclared = Err(InvalidExtensionField::UndeclaredCode);
    assert_eq!(builder.set::<GroundSpeed>(1.0), undeclared);
    assert_eq!(builder.set_unavailable(Tlc::ENL), undeclared);
    let width = Err(InvalidExtensionField::WidthMismatch);
    assert_eq!(builder.set_bytes(Tlc::FXA, b"01"), width);
    let control = Err(InvalidExtensionField::ControlByte);
    assert_eq!(builder.set_bytes(Tlc::FXA, b"0\t1"), control);
    let value = Err(InvalidExtensionField::Value(InvalidExtensionValue));
    assert_eq!(builder.set::<FixAccuracy>(1000), value);
    // `LAD` and `TDS` values are all digits or all `?`.
    let invalid = Err(InvalidExtensionField::InvalidDigits);
    assert_eq!(builder.set_bytes(Tlc::LAD, b"a"), invalid);
    assert_eq!(builder.set_bytes(Tlc::TDS, b"1?"), invalid);
}

#[test]
fn a_failed_set_leaves_the_code_unset() {
    let mut builder = Extensions::builder(lenient_layout());
    builder.set_unavailable(Tlc::FXA).unwrap();
    builder.set_bytes(Tlc::ENL, b"345").unwrap();
    // The second `FXA` entry has 2 bytes, so 3 bytes don't fit every entry.
    let width = Err(InvalidExtensionField::WidthMismatch);
    assert_eq!(builder.set_bytes(Tlc::FXA, b"012"), width);
    assert_eq!(
        builder.build(),
        Err(MissingExtensionValue { code: Tlc::FXA })
    );
}

#[test]
fn builds_extensions_for_more_than_128_entries() {
    // The TLCs `A00` to `B99` are distinct.
    let code = |index: u8| {
        let (letter, digits) = (b'A' + index / 100, index % 100);
        Tlc::new([letter, b'0' + digits / 10, b'0' + digits % 10])
    };
    let entries: Vec<_> = (0..200).map(|index| (code(index), 1)).collect();
    let mut builder = Extensions::builder(layout(&entries));
    for (code, _) in entries {
        builder.set_bytes(code, b"1").unwrap();
    }
    let last = Tlc::new(*b"B99");
    let width = Err(InvalidExtensionField::WidthMismatch);
    assert_eq!(builder.set_bytes(last, b"12"), width);
    assert_eq!(builder.build(), Err(MissingExtensionValue { code: last }));
    builder.set_bytes(last, b"2").unwrap();
    let extensions = builder.build().unwrap();
    assert_eq!(extensions.get_bytes(Tlc::new(*b"B98")), Some(&b"1"[..]));
    assert_eq!(extensions.get_bytes(last), Some(&b"2"[..]));
}
