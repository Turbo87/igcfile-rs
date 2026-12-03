use igcfile::{ExtensionEntry, ExtensionRecord, InvalidExtensionRecord, Tlc};

fn entry(code: Tlc, offset: u8, width: u8) -> ExtensionEntry {
    ExtensionEntry {
        code,
        offset,
        width,
    }
}

fn both(entries: &[ExtensionEntry]) -> [Result<ExtensionRecord, InvalidExtensionRecord>; 2] {
    [
        ExtensionRecord::new(entries.iter().copied()),
        ExtensionRecord::new_lenient(entries.iter().copied()),
    ]
}

#[track_caller]
fn assert_both_reject(entries: &[ExtensionEntry], error: InvalidExtensionRecord) {
    assert_eq!(both(entries), [Err(error), Err(error)]);
}

#[test]
fn new_accepts_entries_back_to_back_from_offset_zero() {
    let entries = [entry(Tlc::FXA, 0, 3), entry(Tlc::ENL, 3, 3)];
    for record in both(&entries) {
        assert_eq!(record.unwrap().entries(), entries);
    }
    for record in both(&[]) {
        assert_eq!(record.unwrap().entries(), []);
    }
}

#[test]
fn only_new_lenient_accepts_gaps() {
    let gaps = [
        [entry(Tlc::FXA, 1, 3), entry(Tlc::ENL, 4, 3)],
        [entry(Tlc::FXA, 0, 3), entry(Tlc::ENL, 4, 3)],
    ];
    for entries in gaps {
        let record = ExtensionRecord::new(entries);
        assert_eq!(record, Err(InvalidExtensionRecord::Gap), "{entries:?}");
        let record = ExtensionRecord::new_lenient(entries).unwrap();
        assert_eq!(record.entries(), entries);
    }
}

#[test]
fn only_new_lenient_accepts_duplicate_codes() {
    let entries = [entry(Tlc::FXA, 0, 3), entry(Tlc::FXA, 3, 3)];
    let record = ExtensionRecord::new(entries);
    assert_eq!(record, Err(InvalidExtensionRecord::DuplicateCode));
    let record = ExtensionRecord::new_lenient(entries).unwrap();
    assert_eq!(record.entries(), entries);
}

#[test]
fn both_reject_empty_ranges() {
    let entries = [entry(Tlc::FXA, 0, 3), entry(Tlc::ENL, 3, 0)];
    assert_both_reject(&entries, InvalidExtensionRecord::EmptyRange);
}

#[test]
fn both_reject_ranges_that_overlap_or_are_out_of_order() {
    let overlap = [entry(Tlc::FXA, 0, 3), entry(Tlc::ENL, 2, 3)];
    assert_both_reject(&overlap, InvalidExtensionRecord::Overlap);
    let out_of_order = [entry(Tlc::FXA, 3, 3), entry(Tlc::ENL, 0, 3)];
    assert_both_reject(&out_of_order, InvalidExtensionRecord::Overlap);
}

#[test]
fn both_reject_more_entries_than_the_count_field_holds() {
    let code = |index: u8| Tlc::try_from([b'A', b'0' + index / 10, b'0' + index % 10]).unwrap();
    let entries: Vec<_> = (0..100).map(|index| entry(code(index), index, 1)).collect();
    assert_both_reject(&entries, InvalidExtensionRecord::TooManyEntries);
    assert!(ExtensionRecord::new(entries[..99].iter().copied()).is_ok());
}

#[test]
fn contiguous_places_entries_back_to_back() {
    let record = ExtensionRecord::contiguous([(Tlc::FXA, 3), (Tlc::TAS, 5), (Tlc::ENL, 3)]);
    let entries = [
        entry(Tlc::FXA, 0, 3),
        entry(Tlc::TAS, 3, 5),
        entry(Tlc::ENL, 8, 3),
    ];
    assert_eq!(record.unwrap().entries(), entries);
}

#[test]
fn contiguous_rejects_what_new_rejects() {
    let record = ExtensionRecord::contiguous([(Tlc::FXA, 3), (Tlc::FXA, 3)]);
    assert_eq!(record, Err(InvalidExtensionRecord::DuplicateCode));
    let record = ExtensionRecord::contiguous([(Tlc::FXA, 3), (Tlc::ENL, 0)]);
    assert_eq!(record, Err(InvalidExtensionRecord::EmptyRange));
}

#[test]
fn contiguous_rejects_offsets_above_255() {
    let record = ExtensionRecord::contiguous([(Tlc::FXA, 255), (Tlc::ENL, 1)]);
    assert_eq!(record.unwrap().entries()[1], entry(Tlc::ENL, 255, 1));
    let entries = [(Tlc::FXA, 255), (Tlc::ENL, 1), (Tlc::TAS, 1)];
    let record = ExtensionRecord::contiguous(entries);
    assert_eq!(record, Err(InvalidExtensionRecord::OffsetOverflow));
}
