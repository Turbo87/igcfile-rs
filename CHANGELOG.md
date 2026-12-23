# Changelog

## v0.2.0 (2026-12-23)

### Breaking changes

- `WindSpeed` now reads the `WSP` extension. The type for the `WVE` extension is now called `WindVelocity`. Code that uses `WindSpeed` for `WVE` still compiles but no longer finds the value, so rename the type there. ([#11](https://github.com/Turbo87/igcfile-rs/pull/11))
- The `pressure_altitude` and `gnss_altitude` fields of `BRecord` are now `f32` instead of `i16`. ([#21](https://github.com/Turbo87/igcfile-rs/pull/21))
- A `DAG` or `DAP` value must now be all digits or all `?`. The reader reports a line with any other value as `Malformed` with every policy. ([#21](https://github.com/Turbo87/igcfile-rs/pull/21))
- `Record` has the new variant `Record::X`, so a `match` on all variants needs a new arm. ([#20](https://github.com/Turbo87/igcfile-rs/pull/20))
- `ExtensionRecord` can now have more than 99 entries, and `InvalidExtensionRecord::TooManyEntries` is gone. The writer rejects an `I`, `J` or `M` record with more than 99 extensions with `InvalidRecord::ExtensionCount` instead. ([#20](https://github.com/Turbo87/igcfile-rs/pull/20))
- The `offset` and `width` fields of `ExtensionEntry` and the widths for `ExtensionRecord::contiguous()` are now `u16` instead of `u8`. ([#19](https://github.com/Turbo87/igcfile-rs/pull/19))
- `InvalidExtensions::NotDigits` and `InvalidExtensionField::NotDigits` are now called `InvalidDigits`. ([#13](https://github.com/Turbo87/igcfile-rs/pull/13))
- `Violation` and `InvalidRecord` are now `#[non_exhaustive]`, so a `match` on them needs a wildcard arm. ([#31](https://github.com/Turbo87/igcfile-rs/pull/31))
- `Policy::strict()` now reports the reserved characters `!`, `$`, `*`, `\` and `^` outside name fields as `Violation::BytesOutsideCharset`. Use `Policy::allow_bytes_outside_charset()` to accept them. ([#18](https://github.com/Turbo87/igcfile-rs/pull/18))
- `Policy::strict()` now reports fixes after a `G` record as `Violation::FixAfterGRecord`. Use the new `Policy::allow_fixes_after_g_record()` to accept them, for example in files with several flights. ([#25](https://github.com/Turbo87/igcfile-rs/pull/25))

### Features

- The reader and the writer support the `X` record from the 3rd edition of the IGC specification, which declares more extensions of the `B` record. `Record::X` holds the combined layout of the `I` and `X` records. ([#20](https://github.com/Turbo87/igcfile-rs/pull/20))
- `BRecord::pressure_altitude()` and `BRecord::gnss_altitude()` return the altitudes with the decimals from the `DAP` and `DAG` extensions. `split_altitude()` splits an altitude for writing. ([#21](https://github.com/Turbo87/igcfile-rs/pull/21))
- The new types `SatellitesInUse` (`SIU`), `WindSpeed` (`WSP`) and `PropulsionLevel` (`MOP`) read and write the values of these extensions. ([#11](https://github.com/Turbo87/igcfile-rs/pull/11), [#15](https://github.com/Turbo87/igcfile-rs/pull/15), [#26](https://github.com/Turbo87/igcfile-rs/pull/26))
- `WindVelocity` reads and writes `WVE` values with 3 digits, as Zander flight recorders write them. ([#16](https://github.com/Turbo87/igcfile-rs/pull/16))
- `Policy::strict()` accepts UTF-8 in name fields, such as the pilot or a waypoint. ([#17](https://github.com/Turbo87/igcfile-rs/pull/17))
- `Policy::strict()` accepts any text in the extra data of the `A` record that the character set of the specification allows. ([#22](https://github.com/Turbo87/igcfile-rs/pull/22))
- Writing a file takes 9% to 20% less time in the benchmarks. ([#21](https://github.com/Turbo87/igcfile-rs/pull/21))
- The crate now declares Rust 1.88 as its minimum supported version. v0.1.0 already needed this version but didn't declare it. ([#30](https://github.com/Turbo87/igcfile-rs/pull/30))

### Fixes

- The reader accepts `LAD`, `LOD` and `TDS` values of only `?`, which mean that the data is not available. It previously rejected the whole line. ([#13](https://github.com/Turbo87/igcfile-rs/pull/13))
- The reader ignores a UTF-8 byte order mark at the start of the input. It previously lost the first line. ([#14](https://github.com/Turbo87/igcfile-rs/pull/14))
- The reader accepts `I`, `J` and `M` records with extension offsets or widths above 255 when the policy allows 3-digit byte positions. ([#19](https://github.com/Turbo87/igcfile-rs/pull/19))
- The reader accepts altitudes from 32768 to 99999 metres and keeps the sign of `-0000`. ([#21](https://github.com/Turbo87/igcfile-rs/pull/21))
- `Policy::strict()` no longer reports a time in whole seconds as a `BackwardTimeStep` when it follows a fix with a fraction in the same second. ([#24](https://github.com/Turbo87/igcfile-rs/pull/24))
- The reader no longer panics in debug builds, or returns a wrong offset in release builds, when a `TZN` header has a huge time zone offset. ([#29](https://github.com/Turbo87/igcfile-rs/pull/29))

### Documentation

- The documentation follows the 3rd edition (V3.0) of the IGC specification, and the README lists the limitations of the crate. ([#23](https://github.com/Turbo87/igcfile-rs/pull/23), [#27](https://github.com/Turbo87/igcfile-rs/pull/27), [#28](https://github.com/Turbo87/igcfile-rs/pull/28))
- docs.rs now shows the conversions of the `jiff` and `time` features. ([#28](https://github.com/Turbo87/igcfile-rs/pull/28))

## v0.1.0 (2026-12-04)

- First release with a reader and a writer for IGC files. It includes configurable strictness, UTC timestamps for timed records, typed extension values, and optional support for `jiff` and `time`. ([#1](https://github.com/Turbo87/igcfile-rs/pull/1))
