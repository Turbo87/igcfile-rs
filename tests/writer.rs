use std::assert_matches;
use std::sync::Arc;

use bytes::Bytes;
use igcfile::{
    ARecord, AltitudeDatum, BRecord, CRecord, DRecord, Date, ERecord, ExtensionEntry,
    ExtensionRecord, Extensions, FRecord, FlightDate, GRecord, HRecord, HSource, HValue,
    InvalidRecord, KRecord, LRecord, NRecord, Record, TaskDeclaration, TaskPoint, Text, Time, Tlc,
    WriteError, Writer, split_altitude, split_latitude, split_longitude,
};

fn a_record(
    serial: &'static str,
    flight_number: Option<u8>,
    extra_data: Option<&'static str>,
) -> Record {
    Record::A(ARecord {
        manufacturer: Tlc::new(*b"LXV"),
        serial: Text::from_static(serial),
        flight_number,
        extra_data: extra_data.map(Text::from_static),
    })
}

fn h_record(source: HSource, friendly_name: Option<&'static str>, value: HValue) -> Record {
    let friendly_name = friendly_name.map(Text::from_static);
    Record::H(HRecord::new(source, friendly_name, value))
}

fn write(record: &Record) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    writer.write(record).unwrap();
    writer.into_inner()
}

/// The error of a new writer for `record`, after asserting that the writer
/// wrote no byte of the record.
#[track_caller]
fn rejection(record: &Record) -> WriteError {
    let mut writer = Writer::new(Vec::new());
    let error = writer.write(record).unwrap_err();
    assert_eq!(writer.into_inner(), b"");
    error
}

#[test]
fn writes_a_records_with_crlf() {
    assert_eq!(write(&a_record("AAA", None, None)), b"ALXVAAA\r\n");
    let record = a_record("200851", None, Some("X1"));
    assert_eq!(write(&record), b"ALXV200851-X1\r\n");
    let record = a_record("FBT", Some(1), None);
    assert_eq!(write(&record), b"ALXVFBTFLIGHT:1\r\n");
    let record = a_record("AB", Some(21), Some("C D"));
    assert_eq!(write(&record), b"ALXVABFLIGHT:21-C D\r\n");
}

fn e_record(time: Time) -> Record {
    Record::E(ERecord {
        time,
        code: Tlc::new(*b"ATS"),
        text: Text::from_static("102312"),
    })
}

#[test]
fn writes_e_records_with_crlf() {
    let record = e_record(Time::new(10, 45, 33).unwrap());
    assert_eq!(write(&record), b"E104533ATS102312\r\n");
}

#[test]
fn rejects_e_records_with_a_fraction_of_a_second() {
    let time = Time::new(10, 45, 33).unwrap().with_nanosecond(1).unwrap();
    let fraction = InvalidRecord::FractionalSecond;
    assert_matches!(rejection(&e_record(time)), WriteError::Invalid(error) if error == fraction);
}

fn f_record(time: Time, satellites: &'static [u8]) -> Record {
    let satellites = Bytes::from_static(satellites);
    Record::F(FRecord { time, satellites })
}

#[test]
fn writes_f_records_with_crlf() {
    let record = f_record(Time::new(10, 45, 33).unwrap(), b"0102");
    assert_eq!(write(&record), b"F1045330102\r\n");
}

#[test]
fn rejects_f_records_with_a_fraction_of_a_second() {
    let time = Time::new(10, 45, 33).unwrap().with_nanosecond(1).unwrap();
    let fraction = InvalidRecord::FractionalSecond;
    let record = f_record(time, b"0102");
    assert_matches!(rejection(&record), WriteError::Invalid(error) if error == fraction);
}

#[test]
fn rejects_f_records_with_control_bytes() {
    let time = Time::new(10, 45, 33).unwrap();
    for satellites in [&b"01\r\n"[..], b"0\x002", b"\t"] {
        let control = InvalidRecord::ControlBytes;
        let record = f_record(time, satellites);
        assert_matches!(rejection(&record), WriteError::Invalid(error) if error == control);
    }
}

fn declaration_record() -> TaskDeclaration {
    TaskDeclaration {
        date: Date::new(2026, 1, 10).unwrap(),
        time: Time::new(1, 41, 9).unwrap(),
        flight_date: None,
        task_number: 7,
        turnpoints: 1,
        text: Text::from_static("Task 1"),
    }
}

#[test]
fn writes_c_records_with_crlf() {
    // Without a flight date, the declaration holds `000000` in its place.
    let declaration = CRecord::Declaration(declaration_record());
    assert_eq!(
        write(&Record::C(declaration)),
        b"C100126014109000000000701Task 1\r\n"
    );
    // Real files hold negative turnpoint counts, so the writer keeps them.
    let negative = CRecord::Declaration(TaskDeclaration {
        turnpoints: -2,
        ..declaration_record()
    });
    let line = b"C1001260141090000000007-2Task 1\r\n";
    assert_eq!(write(&Record::C(negative)), line);
    let flight_date = Date::new(2026, 1, 11).ok();
    let declaration = CRecord::Declaration(TaskDeclaration {
        flight_date,
        ..declaration_record()
    });
    let line = b"C100126014109110126000701Task 1\r\n";
    assert_eq!(write(&Record::C(declaration)), line);
    let point = CRecord::Point(TaskPoint {
        latitude: -33.5,
        longitude: -0.1033,
        name: Text::from_static("Start"),
    });
    assert_eq!(write(&Record::C(point)), b"C3330000S00006198WStart\r\n");
}

#[test]
fn rejects_c_records_that_the_line_cant_hold() {
    // A two-digit year holds 1993 to 2092. The task number has 4 digits and
    // the turnpoint count 2, which leaves one byte for the digit after a minus.
    let cases = [
        (
            TaskDeclaration {
                date: Date::new(2093, 1, 1).unwrap(),
                ..declaration_record()
            },
            InvalidRecord::DeclarationDateYear,
        ),
        (
            TaskDeclaration {
                flight_date: Date::new(1992, 12, 31).ok(),
                ..declaration_record()
            },
            InvalidRecord::FlightDateYear,
        ),
        (
            TaskDeclaration {
                time: Time::new(1, 41, 9).unwrap().with_nanosecond(1).unwrap(),
                ..declaration_record()
            },
            InvalidRecord::FractionalSecond,
        ),
        (
            TaskDeclaration {
                task_number: 10_000,
                ..declaration_record()
            },
            InvalidRecord::TaskNumber,
        ),
        (
            TaskDeclaration {
                turnpoints: 100,
                ..declaration_record()
            },
            InvalidRecord::Turnpoints,
        ),
        (
            TaskDeclaration {
                turnpoints: -10,
                ..declaration_record()
            },
            InvalidRecord::Turnpoints,
        ),
    ];
    for (declaration, expected) in cases {
        let record = Record::C(CRecord::Declaration(declaration));
        assert_matches!(rejection(&record), WriteError::Invalid(error) if error == expected);
    }
    let point = |latitude, longitude| {
        let name = Text::from_static("Start");
        Record::C(CRecord::Point(TaskPoint {
            latitude,
            longitude,
            name,
        }))
    };
    let latitude = InvalidRecord::Latitude;
    assert_matches!(rejection(&point(f64::NAN, 0.0)), WriteError::Invalid(error) if error == latitude);
    let longitude = InvalidRecord::Longitude;
    assert_matches!(rejection(&point(0.0, 180.1)), WriteError::Invalid(error) if error == longitude);
}

#[test]
fn writes_d_records_with_crlf() {
    let record = |differential, station_id| {
        Record::D(DRecord {
            differential,
            station_id,
        })
    };
    assert_eq!(write(&record(true, 331)), b"D20331\r\n");
    assert_eq!(write(&record(false, 0)), b"D10000\r\n");
    let station_id = InvalidRecord::StationId;
    let rejected = rejection(&record(true, 10_000));
    assert_matches!(rejected, WriteError::Invalid(error) if error == station_id);
}

#[test]
fn writes_g_records_with_crlf() {
    let record = |data| {
        Record::G(GRecord {
            data: Bytes::from_static(data),
        })
    };
    assert_eq!(write(&record(b"REJNGJJJGJJ1J")), b"GREJNGJJJGJJ1J\r\n");
    let control = InvalidRecord::ControlBytes;
    let rejected = rejection(&record(b"REJ\r\nG"));
    assert_matches!(rejected, WriteError::Invalid(error) if error == control);
}

#[test]
fn writes_l_records_with_crlf() {
    let source = Some(Tlc::new_lenient(b"CU:").unwrap());
    let text = Text::from_static(":HPPLTPILOT:Max");
    let record = Record::L(LRecord { source, text });
    // SoaringSpot writes such lines, with the source `CU:`.
    assert_eq!(write(&record), b"LCU::HPPLTPILOT:Max\r\n");
}

#[test]
fn writes_l_records_without_a_source() {
    let record = |text| {
        Record::L(LRecord {
            source: None,
            text: Text::from_static(text),
        })
    };
    assert_eq!(write(&record("   FlyChart")), b"L   FlyChart\r\n");
    assert_eq!(write(&record("CU")), b"LCU\r\n");
    // Text whose first three bytes form a TLC would read back as the source.
    let source = InvalidRecord::LRecordSource;
    assert_matches!(rejection(&record("XCSa b")), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record("CU:")), WriteError::Invalid(error) if error == source);
}

#[test]
fn writes_h_records_with_crlf() {
    let recorder = HSource::FlightRecorder;
    let pilot = HValue::Pilot(Text::from_static("John Doe"));
    let record = h_record(recorder, Some("PILOTINCHARGE"), pilot.clone());
    assert_eq!(write(&record), b"HFPLTPILOTINCHARGE:John Doe\r\n");
    let record = h_record(HSource::Other, None, pilot);
    assert_eq!(write(&record), b"HOPLTJohn Doe\r\n");

    let code = Tlc::new(*b"SIT");
    let text = Text::from_static("Lake Keepit");
    let source = HSource::Nonstandard(b'P');
    let record = h_record(source, Some("SITE"), HValue::other(code, text));
    assert_eq!(write(&record), b"HPSITSITE:Lake Keepit\r\n");
}

#[test]
fn rejects_friendly_names_with_a_colon() {
    let pilot = HValue::Pilot(Text::from_static("Max"));
    let record = h_record(HSource::FlightRecorder, Some("PILOT:"), pilot);
    let colon = InvalidRecord::FriendlyNameWithColon;
    assert_matches!(rejection(&record), WriteError::Invalid(error) if error == colon);
}

#[test]
fn rejects_nonstandard_sources_that_read_back_differently() {
    // `F` and `O` read back as the standard sources. The reader reads no
    // source from a byte that isn't an uppercase letter.
    let pilot = HValue::Pilot(Text::from_static("Max"));
    let record = |byte| h_record(HSource::Nonstandard(byte), None, pilot.clone());
    let source = InvalidRecord::HRecordSource;
    assert_matches!(rejection(&record(b'F')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'O')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'p')), WriteError::Invalid(error) if error == source);
    assert_matches!(rejection(&record(b'1')), WriteError::Invalid(error) if error == source);
}

fn flight_date(year: u16, flight_number: Option<u8>) -> HValue {
    let date = Date::new(year, 5, 1).unwrap();
    HValue::FlightDate(FlightDate {
        date,
        flight_number,
    })
}

fn write_value(value: HValue) -> Vec<u8> {
    write(&h_record(HSource::FlightRecorder, None, value))
}

#[test]
fn writes_typed_h_values_canonically() {
    assert_eq!(write_value(flight_date(2024, None)), b"HFDTE010524\r\n");
    assert_eq!(
        write_value(flight_date(1999, Some(1))),
        b"HFDTE010599,01\r\n"
    );
    // `TZN` holds hours with as few decimals as they need, from an offset in
    // minutes.
    assert_eq!(write_value(HValue::TimeZoneOffset(120)), b"HFTZN2\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(-330)), b"HFTZN-5.5\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(345)), b"HFTZN5.75\r\n");
    assert_eq!(write_value(HValue::TimeZoneOffset(0)), b"HFTZN0\r\n");
    assert_eq!(write_value(HValue::FixAccuracy(5)), b"HFFXA005\r\n");
    let datum = HValue::AltitudeDatum;
    assert_eq!(
        write_value(datum(AltitudeDatum::Ellipsoid)),
        b"HFALGELL\r\n"
    );
    assert_eq!(write_value(datum(AltitudeDatum::Geoid)), b"HFALGGEO\r\n");
    let msl = AltitudeDatum::Other(Text::from_static("MSL"));
    assert_eq!(write_value(datum(msl)), b"HFALGMSL\r\n");
}

#[test]
fn keeps_the_friendly_name_of_typed_h_values() {
    let record = h_record(
        HSource::FlightRecorder,
        Some("DATE"),
        flight_date(2024, Some(2)),
    );
    assert_eq!(write(&record), b"HFDTEDATE:010524,02\r\n");
}

#[test]
fn rejects_typed_h_values_that_the_reader_would_read_differently() {
    let record = |value| h_record(HSource::FlightRecorder, None, value);
    // A two-digit year holds 1993 to 2092, a flight number 2 digits, and the
    // reader reads `TZN` only in quarter hours.
    let year = InvalidRecord::FlightDateYear;
    let rejected = rejection(&record(flight_date(1992, None)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == year);
    let rejected = rejection(&record(flight_date(2093, None)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == year);
    let number = InvalidRecord::FlightNumber;
    let rejected = rejection(&record(flight_date(2024, Some(100))));
    assert_matches!(rejected, WriteError::Invalid(error) if error == number);
    let offset = InvalidRecord::TimeZoneOffset;
    let rejected = rejection(&record(HValue::TimeZoneOffset(3)));
    assert_matches!(rejected, WriteError::Invalid(error) if error == offset);
}

fn b_record(latitude: f64, longitude: f64) -> BRecord {
    BRecord {
        time: Time::new(11, 1, 35).unwrap(),
        latitude,
        longitude,
        valid: true,
        pressure_altitude: 587.0,
        gnss_altitude: 558.0,
        extensions: Extensions::default(),
    }
}

#[test]
fn writes_b_records() {
    let record = b_record((52.0 * 60_000.0 + 6_343.0) / 60_000.0, -6_198.0 / 60_000.0);
    let line = b"B1101355206343N00006198WA0058700558\r\n";
    assert_eq!(write(&Record::B(record)), line);
    // A fix with the fix validity `V` and negative altitudes. -9999 is the
    // lowest that 5 bytes hold.
    let record = BRecord {
        time: Time::new(23, 59, 59).unwrap(),
        valid: false,
        pressure_altitude: -12.0,
        gnss_altitude: -9999.0,
        ..b_record(-33.5, 180.0)
    };
    let line = b"B2359593330000S18000000EV-0012-9999\r\n";
    assert_eq!(write(&Record::B(record)), line);
}

#[test]
fn rounds_coordinates_once_to_thousandths_of_a_minute() {
    // Rounding carries into the degrees rather than writing 60 minutes.
    let record = b_record(0.999_999_999, -179.999_999_9);
    let line = b"B1101350100000N18000000WA0058700558\r\n";
    assert_eq!(write(&Record::B(record)), line);
    // A negative value that rounds to zero keeps its hemisphere.
    let record = b_record(-0.000_000_1, 0.000_008_4);
    let line = b"B1101350000000S00000001EA0058700558\r\n";
    assert_eq!(write(&Record::B(record)), line);
}

#[test]
fn rounds_altitudes_to_whole_metres() {
    let record = |pressure_altitude, gnss_altitude| {
        Record::B(BRecord {
            pressure_altitude,
            gnss_altitude,
            ..b_record(0.0, 0.0)
        })
    };
    let line = b"B1101350000000N00000000EA0058700558\r\n";
    assert_eq!(write(&record(586.5, 558.4)), line);
    // The highest and the lowest altitude that 5 bytes hold.
    let line = b"B1101350000000N00000000EA99999-9999\r\n";
    assert_eq!(write(&record(99_999.4, -9_999.4)), line);
    // A negative value that rounds to zero keeps its sign.
    let line = b"B1101350000000N00000000EA-0000-0000\r\n";
    assert_eq!(write(&record(-0.4, -0.0)), line);
}

#[test]
fn rejects_b_records_that_the_line_cant_hold() {
    let latitude = InvalidRecord::Latitude;
    for value in [f64::NAN, f64::INFINITY, 90.000_01, -90.000_01] {
        let rejected = rejection(&Record::B(b_record(value, 0.0)));
        assert_matches!(rejected, WriteError::Invalid(error) if error == latitude, "{value}");
    }
    let longitude = InvalidRecord::Longitude;
    for value in [f64::NAN, f64::NEG_INFINITY, 180.000_01, -180.000_01] {
        let rejected = rejection(&Record::B(b_record(0.0, value)));
        assert_matches!(rejected, WriteError::Invalid(error) if error == longitude, "{value}");
    }
    let altitude = InvalidRecord::Altitude;
    for value in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        99_999.5,
        -9_999.5,
    ] {
        let record = BRecord {
            pressure_altitude: value,
            ..b_record(0.0, 0.0)
        };
        let rejected = rejection(&Record::B(record));
        assert_matches!(rejected, WriteError::Invalid(error) if error == altitude, "{value}");
        let record = BRecord {
            gnss_altitude: value,
            ..b_record(0.0, 0.0)
        };
        let rejected = rejection(&Record::B(record));
        assert_matches!(rejected, WriteError::Invalid(error) if error == altitude, "{value}");
    }
    let fraction = InvalidRecord::FractionalSecond;
    let time = Time::new(11, 1, 35).unwrap().with_nanosecond(1).unwrap();
    let record = BRecord {
        time,
        ..b_record(0.0, 0.0)
    };
    assert_matches!(rejection(&Record::B(record)), WriteError::Invalid(error) if error == fraction);
}

fn i_record(entries: &[(&[u8; 3], u16, u16)]) -> Record {
    let entries = entries.iter().map(|&(code, offset, width)| ExtensionEntry {
        code: Tlc::new(*code),
        offset,
        width,
    });
    Record::I(Arc::new(ExtensionRecord::new_lenient(entries).unwrap()))
}

fn j_record(entries: &[(&[u8; 3], u16, u16)]) -> Record {
    let Record::I(layout) = i_record(entries) else {
        unreachable!()
    };
    Record::J(layout)
}

#[test]
fn writes_m_records_with_byte_positions_from_byte_8() {
    // The record letter and the time of an `N` record take bytes 1 to 7, so
    // offset 0 is byte 8.
    let Record::I(layout) = i_record(&[(b"ABC", 0, 3), (b"DEF", 3, 95)]) else {
        unreachable!()
    };
    assert_eq!(write(&Record::M(layout)), b"M020810ABC11105DEF\r\n");
}

#[test]
fn writes_j_records_with_byte_positions_from_byte_8() {
    // The record letter and the time of a `K` record take bytes 1 to 7, so
    // offset 0 is byte 8.
    let record = j_record(&[(b"WDI", 0, 3), (b"WVE", 3, 5)]);
    assert_eq!(write(&record), b"J020810WDI1115WVE\r\n");
    let record = j_record(&[(b"ABC", 0, 50), (b"DEF", 50, 60)]);
    assert_eq!(write(&record), b"J020857ABC58117DEF\r\n");
}

#[test]
fn writes_j_records_with_wide_ranges_from_byte_8() {
    let record = j_record(&[(b"ABC", 0, 93)]);
    assert_eq!(write(&record), b"J0108100ABC\r\n");
    let record = j_record(&[(b"ABC", 93, 1)]);
    assert_eq!(write(&record), b"J01101101ABC\r\n");
    let record = j_record(&[(b"ABC", 92, 1)]);
    assert_eq!(write(&record), b"J01100100ABC\r\n");
}

#[test]
fn writes_i_records_with_one_based_byte_positions() {
    // The basic data of a fix takes bytes 1 to 35, so offset 0 is byte 36.
    let record = i_record(&[(b"FXA", 0, 3), (b"ENL", 3, 3)]);
    assert_eq!(write(&record), b"I023638FXA3941ENL\r\n");
    assert_eq!(write(&i_record(&[])), b"I00\r\n");
    // The writer keeps gaps and duplicate TLCs, which a strict reader rejects.
    let record = i_record(&[(b"FXA", 1, 3), (b"FXA", 5, 3)]);
    assert_eq!(write(&record), b"I023739FXA4143FXA\r\n");
}

#[test]
fn writes_byte_positions_above_99_with_three_digits() {
    // The specification gives a byte position 2 digits. LXNAV flight recorders
    // write 3 above 99, which a reader accepts through
    // `Policy::allow_three_digit_byte_positions()`.
    let record = i_record(&[(b"ABC", 0, 62), (b"DEF", 62, 3), (b"GHI", 65, 3)]);
    assert_eq!(write(&record), b"I033697ABC98100DEF101103GHI\r\n");
}

#[test]
fn rejects_layouts_with_byte_positions_above_999() {
    // Extensions start at byte 36 of a `B` record and at byte 8 of a `K` or
    // `N` record.
    assert_eq!(write(&i_record(&[(b"ABC", 0, 964)])), b"I0136999ABC\r\n");
    assert_eq!(write(&j_record(&[(b"ABC", 0, 992)])), b"J0108999ABC\r\n");
    let Record::J(wide_layout) = j_record(&[(b"ABC", 0, 992), (b"DEF", 992, 1)]) else {
        unreachable!()
    };
    let records = [
        i_record(&[(b"ABC", 0, 965)]),
        i_record(&[(b"ABC", u16::MAX, u16::MAX)]),
        Record::J(wide_layout.clone()),
        Record::M(wide_layout),
    ];
    let position = InvalidRecord::BytePosition;
    for record in records {
        assert_matches!(rejection(&record), WriteError::Invalid(error) if error == position);
    }
}

#[test]
fn rejects_i_j_and_m_records_with_more_than_99_extensions() {
    // Their count field has 2 digits. The TLCs `A00` to `A99` are distinct.
    let layout = |count| {
        let code = |index: u8| Tlc::new([b'A', b'0' + index / 10, b'0' + index % 10]);
        let entries = (0..count).map(|index| (code(index), 1));
        Arc::new(ExtensionRecord::contiguous(entries).unwrap())
    };
    let count = InvalidRecord::ExtensionCount;
    let records: [fn(_) -> _; 3] = [Record::I, Record::J, Record::M];
    for record in records {
        assert_eq!(write(&record(layout(99)))[1..3], *b"99");
        let rejected = rejection(&record(layout(100)));
        assert_matches!(rejected, WriteError::Invalid(error) if error == count);
    }
}

fn extended_b_record(extensions: Extensions) -> Record {
    Record::B(BRecord {
        extensions,
        ..b_record(0.0, 0.0)
    })
}

#[test]
fn writes_b_record_extensions_as_they_are() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)]).unwrap());
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout.clone())).unwrap();
    let extensions = Extensions::new(layout, &b"012"[..]).unwrap();
    writer.write(&extended_b_record(extensions)).unwrap();
    // An equal layout in another `Arc` matches the `I` record. The writer writes
    // bytes of a length that differs from the layout unchanged.
    let equal = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)]).unwrap());
    let mismatch = Extensions::new_lenient(equal, &b"0?"[..]).unwrap();
    writer.write(&extended_b_record(mismatch)).unwrap();
    let lines = b"I013638FXA\r\nB1101350000000N00000000EA0058700558012\r\nB1101350000000N00000000EA00587005580?\r\n";
    assert_eq!(writer.into_inner(), lines);
}

#[test]
fn rejects_b_record_extensions_that_the_last_i_record_doesnt_declare() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)]).unwrap());
    let extensions = Extensions::new(layout.clone(), &b"012"[..]).unwrap();
    // Before the first `I` record, `B` records must have the empty layout.
    let undeclared = InvalidRecord::ExtensionLayoutMismatch;
    let rejected = rejection(&extended_b_record(extensions));
    assert_matches!(rejected, WriteError::Invalid(error) if error == undeclared);

    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout)).unwrap();
    let error = writer.write(&extended_b_record(Extensions::default()));
    assert_matches!(error, Err(WriteError::Invalid(error)) if error == undeclared);
    assert_eq!(writer.into_inner(), b"I013638FXA\r\n");
}

#[test]
fn rejected_i_records_leave_the_previous_layout_active() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)]).unwrap());
    let extensions = Extensions::new(layout.clone(), &b"012"[..]).unwrap();
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout)).unwrap();
    writer.write(&i_record(&[(b"ABC", 0, 965)])).unwrap_err();
    writer.write(&extended_b_record(extensions)).unwrap();
    // An `X` record also extends the layout of the accepted `I` record.
    writer.write(&x_record(&[(b"FXA", 0, 3)])).unwrap();
    let lines = b"I013638FXA\r\nB1101350000000N00000000EA0058700558012\r\nX000\r\n";
    assert_eq!(writer.into_inner(), lines);
}

fn x_record(entries: &[(&[u8; 3], u16, u16)]) -> Record {
    let Record::I(layout) = i_record(entries) else {
        unreachable!()
    };
    Record::X(layout)
}

fn write_all(records: &[Record]) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new());
    for record in records {
        writer.write(record).unwrap();
    }
    writer.into_inner()
}

#[test]
fn writes_only_the_x_record_extensions_that_the_i_record_doesnt_have() {
    // Byte positions always have 3 digits.
    let entries = [(b"ABC", 0, 3), (b"DEF", 3, 60), (b"GHI", 63, 3)];
    let records = [i_record(&entries[..1]), x_record(&entries)];
    assert_eq!(
        write_all(&records),
        b"I013638ABC\r\nX002039098DEF099101GHI\r\n"
    );
    let records = [i_record(&entries[..1]), x_record(&entries[..1])];
    assert_eq!(write_all(&records), b"I013638ABC\r\nX000\r\n");
    // Without an `I` record, the `X` record holds every extension.
    let written = write(&x_record(&entries[1..]));
    assert_eq!(written, b"X002039098DEF099101GHI\r\n");
}

#[test]
fn writes_later_x_records_as_additions_to_the_last_i_record() {
    let records = [
        i_record(&[(b"ABC", 0, 3)]),
        x_record(&[(b"ABC", 0, 3), (b"DEF", 3, 3)]),
        x_record(&[(b"ABC", 0, 3), (b"GHI", 3, 3)]),
        i_record(&[(b"DEF", 0, 3)]),
        x_record(&[(b"DEF", 0, 3), (b"GHI", 3, 3)]),
    ];
    let lines = b"I013638ABC\r\nX001039041DEF\r\nX001039041GHI\r\n\
        I013638DEF\r\nX001039041GHI\r\n";
    assert_eq!(write_all(&records), lines);
}

#[test]
fn writes_x_records_with_more_than_99_extensions() {
    let code = |index: u8| Tlc::new([b'A', b'0' + index / 10, b'0' + index % 10]);
    let entries = (0..100).map(|index| (code(index), 1));
    let layout = ExtensionRecord::contiguous(entries).unwrap();
    let written = write(&Record::X(Arc::new(layout)));
    assert!(written.starts_with(b"X100036036A00037037A01"));
    assert!(written.ends_with(b"135135A99\r\n"));
}

#[test]
fn rejects_x_records_that_dont_start_with_the_i_record_extensions() {
    let layouts = [
        &[][..],
        &[(b"ABC", 0, 3)],
        &[(b"ABC", 0, 3), (b"DEF", 3, 4)],
        &[(b"DEF", 3, 3), (b"GHI", 6, 3)],
    ];
    let mut writer = Writer::new(Vec::new());
    let codes = [b"ABC", b"DEF"].map(|code| (Tlc::new(*code), 3));
    let i_layout = Arc::new(ExtensionRecord::contiguous(codes).unwrap());
    writer.write(&Record::I(i_layout.clone())).unwrap();
    for entries in layouts {
        let rejected = writer.write(&x_record(entries)).unwrap_err();
        let error = InvalidRecord::XRecordLayout;
        assert_matches!(rejected, WriteError::Invalid(rejected) if rejected == error);
    }
    // The layout of the `I` record stays active.
    let extensions = Extensions::new(i_layout, &b"012345"[..]).unwrap();
    writer.write(&extended_b_record(extensions)).unwrap();
    let lines = b"I023638ABC3941DEF\r\nB1101350000000N00000000EA0058700558012345\r\n";
    assert_eq!(writer.into_inner(), lines);
}

#[test]
fn rejects_x_records_with_byte_positions_above_999() {
    assert_eq!(write(&x_record(&[(b"ABC", 0, 964)])), b"X001036999ABC\r\n");
    let position = InvalidRecord::BytePosition;
    let rejected = rejection(&x_record(&[(b"ABC", 0, 965)]));
    assert_matches!(rejected, WriteError::Invalid(error) if error == position);
}

#[test]
fn b_records_after_an_x_record_must_use_its_layout() {
    let i_layout = Arc::new(ExtensionRecord::contiguous([(Tlc::FXA, 3)]).unwrap());
    let entries = [(Tlc::FXA, 3), (Tlc::ENL, 3)];
    let x_layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let extensions = Extensions::new(i_layout.clone(), &b"012"[..]).unwrap();
    let i_fix = extended_b_record(extensions);
    let extensions = Extensions::new(x_layout.clone(), &b"012345"[..]).unwrap();
    let x_fix = extended_b_record(extensions);

    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(i_layout.clone())).unwrap();
    writer.write(&i_fix).unwrap();
    writer.write(&Record::X(x_layout)).unwrap();
    writer.write(&x_fix).unwrap();
    let undeclared = InvalidRecord::ExtensionLayoutMismatch;
    let rejected = writer.write(&i_fix).unwrap_err();
    assert_matches!(rejected, WriteError::Invalid(error) if error == undeclared);
    // A new `I` record drops the extensions of the `X` record.
    writer.write(&Record::I(i_layout)).unwrap();
    writer.write(&i_fix).unwrap();
    let rejected = writer.write(&x_fix).unwrap_err();
    assert_matches!(rejected, WriteError::Invalid(error) if error == undeclared);
}

fn k_record(time: Time, extensions: Extensions) -> Record {
    Record::K(KRecord { time, extensions })
}

#[test]
fn writes_k_record_extensions_after_the_time() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::WDI, 3)]).unwrap());
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::J(layout.clone())).unwrap();
    let extensions = Extensions::new(layout, &b"270"[..]).unwrap();
    let time = Time::new(11, 1, 35).unwrap();
    writer.write(&k_record(time, extensions)).unwrap();
    assert_eq!(writer.into_inner(), b"J010810WDI\r\nK110135270\r\n");
    assert_eq!(
        write(&k_record(time, Extensions::default())),
        b"K110135\r\n"
    );
}

#[test]
fn rejects_k_record_extensions_that_the_last_j_record_doesnt_declare() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::WDI, 3)]).unwrap());
    let extensions = Extensions::new(layout.clone(), &b"270"[..]).unwrap();
    let record = k_record(Time::new(11, 1, 35).unwrap(), extensions);
    let undeclared = InvalidRecord::ExtensionLayoutMismatch;
    // An `I` record declares the extensions of `B` records only.
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout)).unwrap();
    let error = writer.write(&record);
    assert_matches!(error, Err(WriteError::Invalid(error)) if error == undeclared);
    assert_eq!(writer.into_inner(), b"I013638WDI\r\n");
}

fn n_record(time: Time, extensions: Extensions) -> Record {
    Record::N(NRecord { time, extensions })
}

#[test]
fn writes_n_record_extensions_after_the_time() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::new(*b"RPM"), 3)]).unwrap());
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::M(layout.clone())).unwrap();
    let extensions = Extensions::new(layout, &b"270"[..]).unwrap();
    let time = Time::new(11, 1, 35).unwrap();
    writer.write(&n_record(time, extensions)).unwrap();
    assert_eq!(writer.into_inner(), b"M010810RPM\r\nN110135270\r\n");
}

#[test]
fn rejects_n_record_extensions_that_the_last_m_record_doesnt_declare() {
    let layout = Arc::new(ExtensionRecord::contiguous([(Tlc::new(*b"RPM"), 3)]).unwrap());
    let extensions = Extensions::new(layout.clone(), &b"270"[..]).unwrap();
    let record = n_record(Time::new(11, 1, 35).unwrap(), extensions);
    let undeclared = InvalidRecord::ExtensionLayoutMismatch;
    // A `J` record declares the extensions of `K` records only.
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::J(layout)).unwrap();
    let error = writer.write(&record);
    assert_matches!(error, Err(WriteError::Invalid(error)) if error == undeclared);
    assert_eq!(writer.into_inner(), b"J010810RPM\r\n");
}

#[test]
fn rejects_n_records_with_a_fraction_of_a_second() {
    let time = Time::new(11, 1, 35).unwrap().with_nanosecond(1).unwrap();
    let fraction = InvalidRecord::FractionalSecond;
    let rejected = rejection(&n_record(time, Extensions::default()));
    assert_matches!(rejected, WriteError::Invalid(error) if error == fraction);
}

#[test]
fn rejects_k_records_with_a_fraction_of_a_second() {
    let time = Time::new(11, 1, 35).unwrap().with_nanosecond(1).unwrap();
    let fraction = InvalidRecord::FractionalSecond;
    let rejected = rejection(&k_record(time, Extensions::default()));
    assert_matches!(rejected, WriteError::Invalid(error) if error == fraction);
}

#[test]
fn writes_dap_and_dag_digits_from_the_extensions() {
    let entries = [(Tlc::DAP, 1), (Tlc::DAG, 2)];
    let layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let (pressure_altitude, dap) = split_altitude::<1>(-0.5);
    let (gnss_altitude, dag) = split_altitude::<2>(558.25);
    let extensions = Extensions::new(layout.clone(), [&dap[..], &dag].concat()).unwrap();
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout)).unwrap();
    let record = BRecord {
        pressure_altitude,
        gnss_altitude,
        extensions,
        ..b_record(0.0, 0.0)
    };
    writer.write(&Record::B(record)).unwrap();
    let lines = b"I023636DAP3738DAG\r\nB1101350000000N00000000EA-000000558525\r\n";
    assert_eq!(writer.into_inner(), lines);
}

#[test]
fn writes_lad_and_lod_digits_from_the_extensions() {
    let entries = [(Tlc::LAD, 2), (Tlc::LOD, 3)];
    let layout = Arc::new(ExtensionRecord::contiguous(entries).unwrap());
    let (latitude, lad) = split_latitude::<2>(52.105_724_166_666_67);
    let (longitude, lod) = split_longitude::<3>(-0.103_311_666_666_666_67);
    let extensions = Extensions::new(layout.clone(), [&lad[..], &lod].concat()).unwrap();
    let mut writer = Writer::new(Vec::new());
    writer.write(&Record::I(layout)).unwrap();
    let record = BRecord {
        extensions,
        ..b_record(latitude, longitude)
    };
    writer.write(&Record::B(record)).unwrap();
    let lines = b"I023637LAD3840LOD\r\nB1101355206343N00006198WA005870055845700\r\n";
    assert_eq!(writer.into_inner(), lines);
}
