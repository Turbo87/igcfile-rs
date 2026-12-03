/// Files from the go-igc test suite in three sizes: about 11 kB, 240 kB and
/// 3 MB.
pub const FILES: [(&str, &str); 3] = [
    ("0050.igc", include_str!("../../tests/go-igc/0050.igc")),
    ("0010.igc", include_str!("../../tests/go-igc/0010.igc")),
    (
        "45bvafx1.igc",
        include_str!("../../tests/go-igc/45bvafx1.igc"),
    ),
];
