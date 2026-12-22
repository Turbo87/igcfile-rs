use igcfile::{ExtensionEntry, ExtensionRecord, InvalidExtensionRecord, Tlc};

fn entry(code: Tlc, offset: u16, width: u16) -> ExtensionEntry {
    ExtensionEntry {
        code,
        offset,
        width,
    }
}

/// The results of the strict and the lenient constructor for the same entries.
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
    // An entry that starts before the end of the entry before it is an overlap,
    // even when it lies wholly before that entry.
    let out_of_order = [entry(Tlc::FXA, 3, 3), entry(Tlc::ENL, 0, 3)];
    assert_both_reject(&out_of_order, InvalidExtensionRecord::Overlap);
}

#[test]
fn both_reject_more_entries_than_the_count_field_holds() {
    // The count field of an `I`, `J` or `M` record has 2 digits. The TLCs
    // `A00` to `A99` keep the 100 entries distinct.
    let code = |index: u8| Tlc::try_from([b'A', b'0' + index / 10, b'0' + index % 10]).unwrap();
    let entries = (0..100).map(|index| entry(code(index), index.into(), 1));
    let entries: Vec<_> = entries.collect();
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
fn contiguous_rejects_offsets_above_65535() {
    // An offset is a `u16`, so an entry can start at 65535 but not at 65536.
    let record = ExtensionRecord::contiguous([(Tlc::FXA, 65535), (Tlc::ENL, 1)]);
    assert_eq!(record.unwrap().entries()[1], entry(Tlc::ENL, 65535, 1));
    let entries = [(Tlc::FXA, 65535), (Tlc::ENL, 1), (Tlc::TAS, 1)];
    let record = ExtensionRecord::contiguous(entries);
    assert_eq!(record, Err(InvalidExtensionRecord::OffsetOverflow));
}
