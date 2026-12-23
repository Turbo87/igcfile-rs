# igcfile

A Rust crate for reading and writing [IGC](https://www.fai.org/sport/gliding)
flight recorder files.

Flight recorders in gliders and other aircraft write IGC files, which hold the
position fixes of a flight and are used for competitions and badge claims.

The file format is defined in the
[IGC Specification](https://www.fai.org/sites/default/files/2026-12/IGC%20Specification%20V3.0%20-%202026-12-01.pdf)
for IGC-approved flight recorders. The crate follows the 3rd edition (V3.0) of
December 2026, and also reads files that follow earlier editions.

## Features

- **Configurable strictness:** `Policy::strict()`, `Policy::lenient()` or any
  mix of their settings. The reader reports each malformed line or violation
  and continues.
- **Dating:** a UTC timestamp for each fix, event and other timed record after
  the header with the flight date (`DTE`), also when the flight crosses midnight
  UTC. Support for `jiff` and `time` is optional.
- **Extensions:** typed values for extra data in `B` records (fixes) and `K`
  records, such as the engine noise level (`ENL`), the propulsion level (`MOP`)
  and the true airspeed (`TAS`). The `LAD`, `LOD`, `TDS`, `DAG` and `DAP`
  extensions give more precise positions, times and altitudes.

The reader is tested against the test files of
[go-igc](https://github.com/twpayne/go-igc) and was validated against tens of
thousands of real-world files during development.

## Limitations

- `Policy::strict()` checks each line and some rules about the order of the
  lines. It doesn't check every rule of the specification. For example, it
  accepts a file without a mandatory record, a line that is too long, or a
  three-letter code in a record type that the specification doesn't list for it.
- Only the headers for the flight date (`DTE`), the time zone (`TZN`), the fix
  accuracy (`FXA`) and the altitude datum (`ALG`) have typed values. The other
  headers, such as the description of the propulsion sensor (`MOP`), are text.
  So are the data of an event and the waypoints that a pilot claims after the
  flight (`LPFC` lines).
- Extensions without a typed value, such as the heart rate (`HRT`), are bytes.
  Implement `ExtensionValue` to add a type for one of them.
- The crate doesn't verify the security signature in the `G` records.

## Usage

This example reads a file with two fixes that cross midnight UTC. The input
starts with an `A` record and the `DTE` header with the flight date. The `I`
record then declares a fix accuracy (`FXA`) extension of 3 bytes:

```rust
use igcfile::{FixAccuracy, Policy, Reader, Record};

let input = b"AXXXABC\r\n\
    HFDTEDATE:240624,01\r\n\
    I013638FXA\r\n\
    B2359594749000N01318000EA0050000600025\r\n\
    B0000044749010N01318010EA0050100601023\r\n";

let mut fixes = Vec::new();
for line in Reader::new(input.to_vec(), Policy::strict()) {
    let line = line?;
    let (Record::B(fix), Some(timestamp)) = (&line.record, line.timestamp) else {
        continue;
    };
    let accuracy = fix.extensions.get::<FixAccuracy>();
    fixes.push((timestamp, fix.lat(), fix.lon(), accuracy));
}

assert_eq!(format!("{:?}", fixes[1].0), "2024-06-24 (+1) 00:00:04");
assert_eq!(fixes[1].3, Some(23));
# Ok::<(), igcfile::LineError>(())
```

The `(+1)` means one day after the flight date. `Timestamp` explains how the
reader dates each fix, and `Record` explains the file format.

Many real files break some rules of the specification, and the `?` in this
example stops at the first error. To read as much as possible of such a file,
use `Policy::lenient()` and handle the error of each line, as the example of
`Reader` does.

Writing a file:

```rust
use igcfile::{
    ARecord, Date, FlightDate, HRecord, HSource, HValue, Record, Text, Tlc, Writer,
};

let mut writer = Writer::new(Vec::new());
writer.write(&Record::A(ARecord {
    manufacturer: Tlc::new(*b"XXX"),
    serial: Text::from_static("ABC"),
    flight_number: None,
    extra_data: None,
}))?;
writer.write(&Record::H(HRecord::new(
    HSource::FlightRecorder,
    Some(Text::from_static("DATE")),
    HValue::FlightDate(FlightDate {
        date: Date::new(2024, 6, 24)?,
        flight_number: Some(1),
    }),
)))?;

assert_eq!(writer.into_inner(), b"AXXXABC\r\nHFDTEDATE:240624,01\r\n");
# Ok::<(), Box<dyn std::error::Error>>(())
```

To write fixes with extensions, first write a `Record::I`. Its
`ExtensionRecord` is the layout: the three-letter code and the width of each
extension. Then build the extensions of each fix from the same layout with
`ExtensionsBuilder`. The writer rejects a fix whose layout differs from the last
`I` or `X` record that it wrote. The docs of `ExtensionsBuilder` show how to
build the extensions, and the docs of `Writer` show how to write the `I` record
and a fix.

## Cargo features

- `jiff`: conversions between `Date` and `Time` and the types of
  [`jiff`](https://crates.io/crates/jiff), and from `Timestamp` to
  `jiff::Timestamp`.
- `time`: conversions between `Date` and `Time` and the types of
  [`time`](https://crates.io/crates/time), and from `Timestamp` to
  `time::UtcDateTime`.

## Related projects

- [`igc`](https://crates.io/crates/igc) (Rust): a fast, minimal parser whose
  records borrow from the input line. It mirrors the raw record structure and
  is meant as a base for higher level representations.
- [`igc_parser`](https://crates.io/crates/igc_parser) (Rust): a high-level
  parser with owned records and a builder that parses only the record types
  the caller asks for.
- [`rustigc`](https://crates.io/crates/rustigc) (Rust): an IGC toolbox with
  flight scoring, takeoff and landing detection, GeoJSON export, CLI tools and
  bindings for Python and WebAssembly.
- [`go-igc`](https://pkg.go.dev/github.com/twpayne/go-igc)
  (Go): a parser for real IGC files, including common deviations from the
  specification, with a client for the CIVL Open Validation Server.
- [`aerofiles`](https://pypi.org/project/aerofiles/) (Python): readers and
  writers for IGC files and other aviation formats such as OpenAir, SeeYou CUP
  and AIXM.
- [`igc-parser`](https://www.npmjs.com/package/igc-parser) (JavaScript): a
  parser that turns an IGC file into one object with the flight metadata, task
  and fixes.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/Turbo87/igcfile-rs/blob/main/LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](https://github.com/Turbo87/igcfile-rs/blob/main/LICENSE-MIT) or
  <https://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
