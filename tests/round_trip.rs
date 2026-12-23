use std::iter;
use std::sync::Arc;

use bytes::Bytes;
use igcfile::{
    ARecord, AltitudeDatum, BRecord, CRecord, DRecord, Date, ERecord, ExtensionEntry,
    ExtensionRecord, Extensions, FRecord, FlightDate, GRecord, HRecord, HSource, HValue, KRecord,
    LRecord, NRecord, Policy, Reader, Record, TaskDeclaration, TaskPoint, Text, Time, Tlc, Writer,
    split_altitude, split_latitude, split_longitude,
};
use proptest::prelude::*;
use proptest::sample::Index;

/// The TLCs whose values are all digits or all `?`, as `Extensions` requires.
const DIGIT_CODES: [Tlc; 5] = [Tlc::LAD, Tlc::LOD, Tlc::TDS, Tlc::DAG, Tlc::DAP];

fn tlc() -> impl Strategy<Value = Tlc> {
    "[A-Z0-9]{3}".prop_map(|code| Tlc::try_from(code.as_bytes()).unwrap())
}

fn text(pattern: &str) -> impl Strategy<Value = Text> {
    let strategy = proptest::string::string_regex(pattern).unwrap();
    strategy.prop_map(|text| Text::from_bytes(text).unwrap())
}

fn a_record() -> impl Strategy<Value = Record> {
    // When a serial ends with `FLIGHT` and the extra data starts with a digit,
    // the reader can take the hyphen between them for a part of a flight number
    // such as `FLIGHT-1`, and not for the start of the extra data.
    let serial = text("[A-Za-z0-9]{1,40}");
    let serial = serial.prop_filter("no FLIGHT suffix", |serial| {
        !serial.as_bytes().ends_with(b"FLIGHT")
    });
    let extra_data = proptest::option::of(text("[ -}]{0,20}"));
    let fields = (tlc(), serial, any::<Option<u8>>(), extra_data);
    fields.prop_map(|(manufacturer, serial, flight_number, extra_data)| {
        Record::A(ARecord {
            manufacturer,
            serial,
            flight_number,
            extra_data,
        })
    })
}

fn h_value() -> impl Strategy<Value = HValue> {
    let variants: [fn(Text) -> HValue; 15] = [
        HValue::Pilot,
        HValue::SecondCrewMember,
        HValue::GliderType,
        HValue::GliderId,
        HValue::CompetitionId,
        HValue::CompetitionClass,
        HValue::RecorderType,
        HValue::FirmwareVersion,
        HValue::HardwareVersion,
        HValue::GnssReceiver,
        HValue::PressureSensor,
        HValue::RecorderSecurity,
        HValue::PropulsionSensor,
        HValue::GeodeticDatum,
        HValue::PressureAltitudeDatum,
    ];
    let empty = Text::from_static("");
    let text_codes = variants.map(|variant| variant(empty.clone()).code());
    let typed_codes = [Tlc::DTE, Tlc::TZN, Tlc::FXA, Tlc::ALG];
    // An `HValue::other()` with the TLC of a variant reads back as that variant.
    let code = tlc().prop_filter("code without a variant", move |code| {
        !text_codes.contains(code) && !typed_codes.contains(code)
    });
    let other = (code, text("[ -}]{0,40}"));
    let other = other.prop_map(|(code, text)| HValue::other(code, text));
    let variant = proptest::sample::select(variants.to_vec());
    let known = (variant, text("[ -}]{0,40}"));
    let known = known.prop_map(|(variant, text)| variant(text));
    prop_oneof![typed_h_value(), known, other]
}

fn typed_h_value() -> impl Strategy<Value = HValue> {
    let date = (1993u16..2093, 1u8..=12, 1u8..=31);
    let date = date.prop_filter_map("valid date", |(year, month, day)| {
        Date::new(year, month, day).ok()
    });
    let flight_date = (date, proptest::option::of(0u8..100));
    let flight_date = flight_date.prop_map(|(date, flight_number)| FlightDate {
        date,
        flight_number,
    });
    // The reader reads `TZN` only in quarter hours.
    let quarters = i16::MIN / 15..=i16::MAX / 15;
    let offset = quarters.prop_map(|quarters| HValue::TimeZoneOffset(quarters * 15));
    let accuracy = any::<u16>().prop_map(HValue::FixAccuracy);
    let flight_date = flight_date.prop_map(HValue::FlightDate);
    prop_oneof![flight_date, offset, accuracy, altitude_datum()]
}

fn altitude_datum() -> impl Strategy<Value = HValue> {
    // Without a friendly name, the reader would read the text before a `:` as
    // one. `ELL`, `GEO` and `WGS84 ELLIPSOID` read back as the named datums.
    let other = text("[ -9;-}]{0,20}").prop_filter("no named datum", |text| {
        let datum = text.as_bytes().trim_ascii_end();
        !matches!(datum, b"ELL" | b"GEO" | b"WGS84 ELLIPSOID")
    });
    let datum = prop_oneof![
        Just(AltitudeDatum::Ellipsoid),
        Just(AltitudeDatum::Geoid),
        other.prop_map(AltitudeDatum::Other),
    ];
    datum.prop_map(HValue::AltitudeDatum)
}

fn h_record() -> impl Strategy<Value = Record> {
    let source = prop_oneof![
        Just(HSource::FlightRecorder),
        Just(HSource::Other),
        "[A-EG-NP-Z]".prop_map(|letter| HSource::Nonstandard(letter.as_bytes()[0])),
    ];
    let friendly_name = proptest::option::of(text("[ -9;-}]{0,20}"));
    let fields = (source, friendly_name, h_value());
    // Without a friendly name, the reader would read the text before a `:` as
    // one.
    let fields = fields.prop_filter("`:` without a friendly name", |(_, name, value)| {
        let text = value.text().map_or(&b""[..], Text::as_bytes);
        name.is_some() || !text.contains(&b':')
    });
    fields.prop_map(|(source, name, value)| Record::H(HRecord::new(source, name, value)))
}

fn time() -> impl Strategy<Value = Time> {
    let time = (0u8..24, 0u8..60, 0u8..60);
    time.prop_map(|(hour, minute, second)| Time::new(hour, minute, second).unwrap())
}

/// A date from 1993 to 2092, which a two-digit year holds.
///
/// Days up to 28 exist in every month.
fn two_digit_year_date() -> impl Strategy<Value = Date> {
    (1993u16..2093, 1u8..=12, 1u8..=28)
        .prop_map(|(year, month, day)| Date::new(year, month, day).unwrap())
}

fn c_record() -> impl Strategy<Value = Record> {
    let flight_date = proptest::option::of(two_digit_year_date());
    let declaration = (
        two_digit_year_date(),
        time(),
        flight_date,
        0u16..10_000,
        -9i8..100,
    );
    let declaration = (declaration, text("[ -}]{0,40}")).prop_map(|(fields, text)| {
        let (date, time, flight_date, task_number, turnpoints) = fields;
        CRecord::Declaration(TaskDeclaration {
            date,
            time,
            flight_date,
            task_number,
            turnpoints,
            text,
        })
    });
    let point = (coordinate(90), coordinate(180), text("[ -}]{0,40}"));
    let point = point.prop_map(|(latitude, longitude, name)| {
        CRecord::Point(TaskPoint {
            latitude,
            longitude,
            name,
        })
    });
    prop_oneof![declaration, point].prop_map(Record::C)
}

fn d_record() -> impl Strategy<Value = Record> {
    (any::<bool>(), 0u16..10_000).prop_map(|(differential, station_id)| {
        Record::D(DRecord {
            differential,
            station_id,
        })
    })
}

/// Bytes from 0x20, because no line can hold a byte below 0x20.
fn raw_bytes() -> impl Strategy<Value = Bytes> {
    proptest::collection::vec(0x20u8..=0xff, 0..24).prop_map(Bytes::from)
}

fn g_record() -> impl Strategy<Value = Record> {
    raw_bytes().prop_map(|data| Record::G(GRecord { data }))
}

fn e_record() -> impl Strategy<Value = Record> {
    let code = "[!-~]{3}".prop_map(|code| Tlc::new_lenient(code.as_bytes()).unwrap());
    let fields = (time(), code, text("[ -}]{0,40}"));
    fields.prop_map(|(time, code, text)| Record::E(ERecord { time, code, text }))
}

fn f_record() -> impl Strategy<Value = Record> {
    let fields = (time(), raw_bytes());
    fields.prop_map(|(time, satellites)| Record::F(FRecord { time, satellites }))
}

fn l_record() -> impl Strategy<Value = Record> {
    let source = "[!-~]{3}".prop_map(|code| Tlc::new_lenient(code.as_bytes()).unwrap());
    let with_source = (source.prop_map(Some), text("[ -}]{0,40}"));
    // At most two bytes come before a space, so the first three bytes never
    // form a TLC that would read back as the source.
    let without_source = (Just(None), text("[!-}]{0,2}( [ -}]{0,40})?"));
    prop_oneof![with_source, without_source]
        .prop_map(|(source, text)| Record::L(LRecord { source, text }))
}

/// A coordinate in degrees from a whole number of thousandths of a minute.
///
/// The reader computes coordinates the same way, so the value reads back
/// exactly.
fn coordinate(max_degrees: u32) -> impl Strategy<Value = f64> {
    let thousandths = 0..=max_degrees * 60_000;
    (any::<bool>(), thousandths).prop_map(|(negative, thousandths)| {
        let degrees = f64::from(thousandths) / 60_000.0;
        if negative { -degrees } else { degrees }
    })
}

/// An altitude in whole metres, some of them zero with a negative sign.
fn altitude() -> impl Strategy<Value = f32> {
    let positive = (0..=99_999u32).prop_map(|metres| metres as f32);
    let negative = (0..=9_999u16).prop_map(|metres| -f32::from(metres));
    prop_oneof![positive, negative, Just(-0.0)]
}

/// A fix without extensions.
fn fix() -> impl Strategy<Value = BRecord> {
    let position = (coordinate(90), coordinate(180), any::<bool>());
    let altitudes = (altitude(), altitude());
    (time(), position, altitudes).prop_map(|(time, (latitude, longitude, valid), altitudes)| {
        BRecord {
            time,
            latitude,
            longitude,
            valid,
            pressure_altitude: altitudes.0,
            gnss_altitude: altitudes.1,
            extensions: Extensions::default(),
        }
    })
}

/// Extensions for `layout`, some of them with a length that differs from it.
///
/// The values of [`DIGIT_CODES`] are all digits or all `?`.
fn extensions(layout: Arc<ExtensionRecord>) -> impl Strategy<Value = Extensions> {
    let last_entry = layout.entries().last();
    let length = last_entry.map_or(0, |entry| {
        usize::from(entry.offset) + usize::from(entry.width)
    });
    let bytes = prop_oneof![
        3 => proptest::string::string_regex(&format!("[ -}}]{{{length}}}")).unwrap(),
        1 => proptest::string::string_regex("[ -}]{0,20}").unwrap(),
    ];
    let digits = prop_oneof![
        3 => proptest::string::string_regex(&format!("[0-9]{{{length}}}")).unwrap(),
        1 => Just("?".repeat(length)),
    ];
    (bytes, digits).prop_map(move |(bytes, digits)| {
        let bytes = with_digits(&layout, bytes.into_bytes(), digits.as_bytes());
        Extensions::new_lenient(layout.clone(), bytes).unwrap()
    })
}

/// An `I` record, in some cases an `X` record, and fixes whose extensions they
/// declare.
fn extended_fixes() -> impl Strategy<Value = Vec<Record>> {
    let i_entries = proptest::option::of(any::<Index>());
    (layout(), i_entries).prop_flat_map(|(layout, i_entries)| {
        let fixes = proptest::collection::vec((fix(), extensions(layout.clone())), 1..3);
        fixes.prop_map(move |fixes| {
            let mut records = match i_entries {
                // The `I` record declares the entries before the index.
                Some(index) => {
                    let count = index.index(layout.entries().len() + 1);
                    let entries = layout.entries()[..count].iter().copied();
                    let i_layout = ExtensionRecord::new_lenient(entries).unwrap();
                    vec![Record::I(Arc::new(i_layout)), Record::X(layout.clone())]
                }
                None => vec![Record::I(layout.clone())],
            };
            let fixes = fixes.into_iter();
            records.extend(fixes.map(|(fix, extensions)| Record::B(BRecord { extensions, ..fix })));
            records
        })
    })
}

/// A `J` or `M` record and `K` or `N` records whose extensions it declares.
fn extended_data(
    declare: fn(Arc<ExtensionRecord>) -> Record,
    record: fn(Time, Extensions) -> Record,
) -> impl Strategy<Value = Vec<Record>> {
    layout().prop_flat_map(move |layout| {
        let data = proptest::collection::vec((time(), extensions(layout.clone())), 1..3);
        data.prop_map(move |data| {
            let data = data
                .into_iter()
                .map(|(time, extensions)| record(time, extensions));
            iter::once(declare(layout.clone())).chain(data).collect()
        })
    })
}

/// `bytes` with the bytes of the [`DIGIT_CODES`] entries replaced by the bytes
/// of `digits` at the same positions, as far as `bytes` reaches.
fn with_digits(layout: &ExtensionRecord, mut bytes: Vec<u8>, digits: &[u8]) -> Vec<u8> {
    for entry in layout.entries() {
        if DIGIT_CODES.contains(&entry.code) {
            let start = usize::from(entry.offset).min(bytes.len());
            let end = (usize::from(entry.offset) + usize::from(entry.width)).min(bytes.len());
            bytes[start..end].copy_from_slice(&digits[start..end]);
        }
    }
    bytes
}

/// A layout with gaps, wide entries and byte positions above 99.
///
/// Positions above 99 have 3 digits, and a TLC can start with digits. Together
/// they test how the reader splits an `I`, `J` or `M` record into positions
/// and TLCs. The strategy drops layouts with a byte position above 999 in an
/// `I` record.
fn layout() -> impl Strategy<Value = Arc<ExtensionRecord>> {
    let gap = prop_oneof![4 => 0u16..3, 1 => 0u16..=300];
    let width = prop_oneof![4 => 1u16..=40, 1 => 1u16..=600];
    let digit_codes = proptest::sample::select(&DIGIT_CODES[..]);
    let code = prop_oneof![4 => tlc(), 1 => digit_codes];
    let entry = (code, gap, width);
    let entries = proptest::collection::vec(entry, 0..8);
    entries.prop_filter_map("byte positions above 999", |entries| {
        let mut next_offset = 0;
        let entries = entries.into_iter().map(|(code, gap, width)| {
            let offset = next_offset + gap;
            next_offset = offset + width;
            ExtensionEntry {
                code,
                offset,
                width,
            }
        });
        let layout = ExtensionRecord::new_lenient(entries).unwrap();
        // Offset 0 is byte 36 of a fix.
        (next_offset <= 964).then(|| Arc::new(layout))
    })
}

fn record() -> impl Strategy<Value = Record> {
    let b_record = fix().prop_map(Record::B);
    let i_record = layout().prop_map(Record::I);
    prop_oneof![
        a_record(),
        b_record,
        c_record(),
        d_record(),
        e_record(),
        f_record(),
        g_record(),
        h_record(),
        i_record,
        layout().prop_map(Record::J),
        layout().prop_map(Record::M),
        layout().prop_map(Record::X),
        l_record()
    ]
}

/// The `DTE` header that gives the date of the timed records after it.
fn dte() -> Record {
    let date = Date::new(2024, 5, 1).unwrap();
    let flight_date = FlightDate {
        date,
        flight_number: None,
    };
    let value = HValue::FlightDate(flight_date);
    Record::H(HRecord::new(HSource::FlightRecorder, None, value))
}

fn records() -> impl Strategy<Value = Vec<Record>> {
    // Even the lenient policy rejects a timed record before the `DTE` header.
    let record = record().prop_map(|record| match record {
        Record::B(_) | Record::E(_) | Record::F(_) => vec![dte(), record],
        record => vec![record],
    });
    let fixes = extended_fixes().prop_map(|fixes| [vec![dte()], fixes].concat());
    let data = prop_oneof![
        extended_data(Record::J, |time, extensions| {
            Record::K(KRecord { time, extensions })
        }),
        extended_data(Record::M, |time, extensions| {
            Record::N(NRecord { time, extensions })
        }),
    ];
    let data = data.prop_map(|data| [vec![dte()], data].concat());
    prop_oneof![record, fixes, data]
}

/// Any coordinate up to `max_degrees`, favouring values just below a whole
/// degree, where rounding can carry into the degrees.
fn coordinate_near_whole_degrees(max_degrees: u32) -> impl Strategy<Value = f64> {
    let max = f64::from(max_degrees);
    let below_whole = (1..=max_degrees, 1e-12..1e-6f64, any::<bool>());
    let below_whole = below_whole.prop_map(|(degrees, below, negative)| {
        let degrees = f64::from(degrees) - below;
        if negative { -degrees } else { degrees }
    });
    prop_oneof![-max..=max, below_whole]
}

fn write(records: &[Record]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    for record in records {
        writer.write(record).unwrap();
    }
    writer.into_inner()
}

#[test]
fn rewriting_a_negative_altitude_of_zero_keeps_its_sign() {
    let input = &b"HFDTE010524\r\nB1101355206343N00006198WA-0000-0000\r\n"[..];
    let reader = Reader::new(input, Policy::strict());
    let read: Vec<_> = reader.map(|line| line.unwrap().record).collect();
    assert_eq!(write(&read), input);
}

proptest! {
    #[test]
    fn reading_what_the_writer_wrote_gives_back_the_records(records in records()) {
        // The records include deviations from the specification, such as gaps
        // in a layout, which only the lenient policy accepts.
        let written = write(&records);
        let reader = Reader::new(written.clone(), Policy::lenient());
        let read: Vec<_> = reader.map(|line| line.unwrap().record).collect();
        prop_assert_eq!(&read, &records);
        // Records that differ only in the sign of a zero are equal, but their
        // bytes are not.
        prop_assert_eq!(write(&read), written);
    }

    #[test]
    fn rewriting_split_values_gives_back_the_same_bytes(
        latitude in coordinate_near_whole_degrees(90),
        longitude in coordinate_near_whole_degrees(180),
        pressure_altitude in -9_999.0..=99_999.0,
        gnss_altitude in -2.0..=2.0,
    ) {
        let entries = [(Tlc::LAD, 3), (Tlc::LOD, 8), (Tlc::DAP, 2), (Tlc::DAG, 8)];
        let layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
        let (latitude, lad) = split_latitude::<3>(latitude);
        let (longitude, lod) = split_longitude::<8>(longitude);
        let (whole_pressure_altitude, dap) = split_altitude::<2>(pressure_altitude);
        let (whole_gnss_altitude, dag) = split_altitude::<8>(gnss_altitude);
        let digits = [&lad[..], &lod, &dap, &dag].concat();
        let extensions = Extensions::new(layout.clone(), digits).unwrap();
        let fix = BRecord {
            time: Time::new(11, 1, 35).unwrap(),
            latitude,
            longitude,
            valid: true,
            pressure_altitude: whole_pressure_altitude,
            gnss_altitude: whole_gnss_altitude,
            extensions,
        };
        prop_assert!((fix.pressure_altitude() - pressure_altitude).abs() < 0.005_000_1);
        prop_assert!((fix.gnss_altitude() - gnss_altitude).abs() < 0.000_000_006);
        let written = write(&[dte(), Record::I(layout), Record::B(fix)]);
        let reader = Reader::new(written.clone(), Policy::strict());
        let read: Vec<_> = reader.map(|line| line.unwrap().record).collect();
        prop_assert_eq!(write(&read), written);
    }
}
