use std::time::Duration;

use bytes::Bytes;
use igcfile::{Date, Line, LineError, LineErrorKind, Policy, Reader, Timestamp, Violation};

type Item = Result<Line, LineError>;

const HOUR: Duration = Duration::from_secs(3600);

fn read(input: &str, policy: Policy) -> Vec<Item> {
    Reader::new(Bytes::copy_from_slice(input.as_bytes()), policy).collect()
}

/// The timestamps of the lines, with `None` for line errors and untimed
/// records.
fn timestamps(input: &str, policy: Policy) -> Vec<Option<Timestamp>> {
    let lines = read(input, policy);
    lines.into_iter().map(|line| line.ok()?.timestamp).collect()
}

/// The violations of the lines, with `None` for lines without errors.
///
/// Panics on a malformed line, because these tests expect only violations.
fn violations(input: &str, policy: Policy) -> Vec<Option<Violation>> {
    let lines = read(input, policy);
    let violation = |line: Item| match line.err()?.kind {
        LineErrorKind::Policy(violation) => Some(violation),
        LineErrorKind::Malformed => panic!("malformed line"),
    };
    lines.into_iter().map(violation).collect()
}

/// The timestamp at a UTC time of day, `day` days after 2024-05-01, the date
/// of [`DTE`].
fn at(day: i64, time: (i64, i64, i64)) -> Timestamp {
    on((2024, 5, 1), day, time)
}

/// The timestamp at a UTC time of day, `days` days after the given date.
fn on(
    (year, month, day): (u16, u8, u8),
    days: i64,
    (hour, minute, second): (i64, i64, i64),
) -> Timestamp {
    let seconds = ((days * 24 + hour) * 60 + minute) * 60 + second;
    Timestamp {
        date: Date::new(year, month, day).unwrap(),
        nanoseconds: seconds * 1_000_000_000,
    }
}

fn fix(time: &str) -> String {
    format!("B{time}5206343N00006198WA0058700558\r\n")
}

/// A fix with a `TDS` value of 1 byte, for the layout of [`TDS`].
fn fix_with_tds(time: &str, tds: char) -> String {
    format!("B{time}5206343N00006198WA0058700558{tds}\r\n")
}

fn event(time: &str) -> String {
    format!("E{time}PEV\r\n")
}

/// An `F` record.
fn satellites(time: &str) -> String {
    format!("F{time}0102\r\n")
}

/// A `K` record without extensions.
fn data(time: &str) -> String {
    format!("K{time}\r\n")
}

/// An `N` record without extensions.
fn more_data(time: &str) -> String {
    format!("N{time}\r\n")
}

/// The `DTE` header for 2024-05-01.
const DTE: &str = "HFDTE010524\r\n";

/// The `I` record that declares a `TDS` extension of 1 byte.
const TDS: &str = "I013636TDS\r\n";

#[test]
fn timed_records_take_the_date_from_the_dte_line() {
    let input = [DTE, &event("093000"), &fix("100000"), "LXXXtext\r\n"].concat();
    let expected = [None, Some(at(0, (9, 30, 0))), Some(at(0, (10, 0, 0))), None];
    assert_eq!(timestamps(&input, Policy::strict()), expected);
    assert_eq!(timestamps(&input, Policy::lenient()), expected);
}

#[test]
fn fix_timestamps_include_the_tds_fraction() {
    // A `TDS` extension of 1 byte holds the tenths of the second.
    let input = format!("{DTE}I013636TDS\r\nB1000005206343N00006198WA00587005587\r\n");
    let mut expected = at(0, (10, 0, 0));
    expected.nanoseconds += 700_000_000;
    assert_eq!(timestamps(&input, Policy::strict())[2], Some(expected));
}

#[test]
fn timed_records_before_the_dte_line_are_errors() {
    let records = [
        fix("100000"),
        event("100001"),
        satellites("100001"),
        data("100001"),
        more_data("100001"),
    ];
    let input = [&records.concat(), DTE, &fix("100002")].concat();
    let before = Some(Violation::TimedRecordBeforeDate);
    for policy in [Policy::strict(), Policy::lenient()] {
        let expected = [before, before, before, before, before, None, None];
        assert_eq!(violations(&input, policy), expected);
    }
}

#[test]
fn repeated_dte_lines_before_the_first_fix_must_agree() {
    let input = [DTE, DTE, "HFDTE020524\r\n", &fix("100000")].concat();
    let conflict = Some(Violation::ConflictingDate);
    for policy in [Policy::strict(), Policy::lenient()] {
        assert_eq!(violations(&input, policy), [None, None, conflict, None]);
        assert_eq!(timestamps(&input, policy)[3], Some(at(0, (10, 0, 0))));
    }
}

#[test]
fn a_step_back_of_more_than_rollover_after_starts_a_new_day() {
    // Both presets set `rollover_after` to 12 hours.
    let input = [DTE, &fix("235959"), &event("000000"), &fix("000001")].concat();
    let expected = [
        None,
        Some(at(0, (23, 59, 59))),
        Some(at(1, (0, 0, 0))),
        Some(at(1, (0, 0, 1))),
    ];
    assert_eq!(timestamps(&input, Policy::strict()), expected);
    assert_eq!(timestamps(&input, Policy::lenient()), expected);
}

#[test]
fn steps_back_across_midnight_are_steps_back() {
    // After 00:00:02 on the next day, 23:59:57 is 5 seconds back on the day
    // before, not almost 24 hours ahead on that next day.
    let times = ["235958", "000002", "235957", "000003"];
    let input = [DTE, &times.map(fix).concat()].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, None, backward, None]);
    let expected = [
        None,
        Some(at(0, (23, 59, 58))),
        Some(at(1, (0, 0, 2))),
        Some(at(0, (23, 59, 57))),
        Some(at(1, (0, 0, 3))),
    ];
    assert_eq!(timestamps(&input, Policy::lenient()), expected);
}

#[test]
fn steps_back_across_midnight_of_the_dte_date_reach_the_day_before() {
    let input = [DTE, &fix("000002"), &event("235957")].concat();
    let timestamps = timestamps(&input, Policy::lenient());
    assert_eq!(timestamps[2], Some(at(-1, (23, 59, 57))));
}

#[test]
fn strict_rejects_any_step_back_up_to_rollover_after() {
    // 00:00:00 is exactly 12 hours before 12:00:00, which does not exceed
    // `rollover_after`.
    let input = [DTE, &fix("120000"), &fix("115959"), &event("000000")].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, backward, backward]);
}

#[test]
fn lenient_dates_steps_back_up_to_rollover_after_on_the_current_day() {
    let input = [DTE, &fix("120000"), &fix("115959"), &event("000000")].concat();
    let expected = [
        None,
        Some(at(0, (12, 0, 0))),
        Some(at(0, (11, 59, 59))),
        Some(at(0, (0, 0, 0))),
    ];
    assert_eq!(timestamps(&input, Policy::lenient()), expected);
}

#[test]
fn dating_compares_the_tds_fraction() {
    let fixes = ['5', '2'].map(|tds| fix_with_tds("100000", tds));
    let input = [DTE, TDS, &fixes.concat()].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, None, backward]);
}

#[test]
fn whole_second_times_in_the_second_of_the_clock() {
    let records = [
        event("100000"),
        satellites("100000"),
        data("100000"),
        more_data("100000"),
        fix_with_tds("100000", '?'),
        fix_with_tds("100000", '0'),
    ];
    let input = [DTE, TDS, &fix_with_tds("100000", '5'), &records.concat()].concat();
    assert_eq!(violations(&input, Policy::strict()), [None; 9]);
    let timestamps = timestamps(&input, Policy::lenient());
    assert_eq!(timestamps[3..], [Some(at(0, (10, 0, 0))); 6]);
}

#[test]
fn whole_second_fixes_in_the_second_of_the_clock_leave_the_clock() {
    let fixes = ['5', '?', '2'].map(|tds| fix_with_tds("100000", tds));
    let input = [DTE, TDS, &fixes.concat()].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, None, None, backward]);
}

#[test]
fn whole_second_times_in_the_second_of_the_clock_without_rollover_after() {
    let input = [DTE, TDS, &fix_with_tds("100000", '5'), &data("100000")].concat();
    let policy = Policy::strict().rollover_after(Duration::ZERO);
    assert_eq!(timestamps(&input, policy)[3], Some(at(0, (10, 0, 0))));
}

#[test]
fn whole_second_times_just_after_midnight() {
    let fixes = ["235959", "000000"].map(|time| fix_with_tds(time, '5'));
    let input = [DTE, TDS, &fixes.concat(), &data("000000"), &data("235959")].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, None, None, None, backward]);
    let timestamps = timestamps(&input, Policy::lenient());
    let expected = [Some(at(1, (0, 0, 0))), Some(at(0, (23, 59, 59)))];
    assert_eq!(timestamps[4..], expected);
}

#[test]
fn whole_second_steps_back_from_a_clock_with_a_fraction() {
    let events = ["095959", "095958"].map(event);
    let input = [DTE, TDS, &fix_with_tds("100000", '5'), &events.concat()].concat();
    let second = Duration::from_secs(1);
    let policy = Policy::strict().max_backward_time_step(second);
    let backward = Some(Violation::BackwardTimeStep);
    let expected = [None, None, None, None, backward];
    assert_eq!(violations(&input, policy), expected);
    let expected = [Some(at(0, (9, 59, 59))), Some(at(1, (9, 59, 58)))];
    let timestamps = timestamps(&input, policy.rollover_after(second));
    assert_eq!(timestamps[3..], expected);
}

#[test]
fn the_clock_never_moves_back() {
    let input = [DTE, &fix("120000"), &fix("110000"), &fix("113000")].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, backward, backward]);
    let timestamps = timestamps(&input, Policy::lenient());
    assert_eq!(timestamps[3], Some(at(0, (11, 30, 0))));
}

#[test]
fn only_fixes_move_the_clock() {
    // The `E`, `F`, `K` and `N` records after the first fix are later, but the last
    // fix is still a step forward from the first one.
    let records = [
        event("110000"),
        satellites("120000"),
        data("130000"),
        more_data("140000"),
        fix("103000"),
    ];
    let input = [DTE, &fix("100000"), &records.concat()].concat();
    assert_eq!(violations(&input, Policy::strict()), [None; 7]);
    let input = [DTE, &fix("100000"), &data("095959"), &more_data("095959")].concat();
    let backward = Some(Violation::BackwardTimeStep);
    let expected = [None, None, backward, backward];
    assert_eq!(violations(&input, Policy::strict()), expected);
}

#[test]
fn satellites_are_dated_against_the_clock() {
    // The first `F` record falls on the next day but doesn't change the latest
    // fix time, so the second one is one second behind that time.
    let input = [
        DTE,
        &fix("235959"),
        &satellites("000001"),
        &satellites("235958"),
    ]
    .concat();
    let backward = Some(Violation::BackwardTimeStep);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, None, None, backward]);
    let timestamps = timestamps(&input, Policy::lenient());
    let expected = [Some(at(1, (0, 0, 1))), Some(at(0, (23, 59, 58)))];
    assert_eq!(timestamps[2..], expected);
}

#[test]
fn max_backward_time_step_tolerates_steps_back_up_to_its_value() {
    let input = [DTE, &fix("120000"), &fix("113000"), &fix("110000")].concat();
    let policy = Policy::strict().max_backward_time_step(HOUR / 2);
    let backward = Some(Violation::BackwardTimeStep);
    assert_eq!(violations(&input, policy), [None, None, None, backward]);
}

#[test]
fn rollover_after_caps_max_backward_time_step() {
    // The latest fix time stays at 12:00, so 10:00 is 2 hours behind it. This
    // is more than `rollover_after`, so the reader dates the fix on the next
    // day.
    let input = [DTE, &fix("120000"), &fix("113000"), &fix("100000")].concat();
    let policy = Policy::strict()
        .max_backward_time_step(24 * HOUR)
        .rollover_after(HOUR);
    let expected = [
        None,
        Some(at(0, (12, 0, 0))),
        Some(at(0, (11, 30, 0))),
        Some(at(1, (10, 0, 0))),
    ];
    assert_eq!(timestamps(&input, policy), expected);
}

#[test]
fn headers_after_the_first_fix_violate_strict() {
    let headers = [
        "AXCSAAA\r\n",
        DTE,
        "HFPLTJohn Doe\r\n",
        "I013636TDS\r\n",
        "X001036036TDS\r\n",
        "J010810WDI\r\n",
        "M010810ABC\r\n",
    ];
    // The first fix fails because it comes before the `DTE` header, so the
    // `DTE` header after it still comes before the first fix.
    let input = [&fix("100000"), DTE, &fix("100000"), "LXXXtext\r\n"].concat();
    let input = [input.as_str(), &headers.concat()].concat();
    let policy = Policy::strict().allow_misplaced_a_record(true);
    let policy = policy.allow_misplaced_x_record(true);
    let header = Some(Violation::HeadersAfterFirstFix);
    let violations = violations(&input, policy);
    let expected = [Some(Violation::TimedRecordBeforeDate), None, None, None];
    assert_eq!(violations[..4], expected);
    assert_eq!(violations[4..], [header; 7]);
}

#[test]
fn fixes_after_a_g_record_violate_strict() {
    // The event steps back from the fixes after the `G` records, but not from the
    // fix before them.
    let input = [
        DTE,
        &fix("100000"),
        "GABCDEF\r\n",
        "GABCDEF\r\n",
        "LXXXtext\r\n",
        &fix("110000"),
        &fix("110001"),
        &event("100001"),
    ]
    .concat();
    let after_g = Some(Violation::FixAfterGRecord);
    let strict = violations(&input, Policy::strict());
    assert_eq!(strict[..5], [None; 5]);
    assert_eq!(strict[5..], [after_g, after_g, None]);
    let policy = Policy::strict().allow_fixes_after_g_record(true);
    let backward = Some(Violation::BackwardTimeStep);
    let allowed = violations(&input, policy);
    assert_eq!(allowed[..7], [None; 7]);
    assert_eq!(allowed[7], backward);
    let timestamps = timestamps(&input, Policy::lenient());
    let times = [(11, 0, 0), (11, 0, 1), (10, 0, 1)];
    assert_eq!(timestamps[5..], times.map(|time| Some(at(0, time))));
}

#[test]
fn g_records_with_errors_dont_count_for_the_fixes_after_them() {
    let input = [DTE, "GABC!\r\n", &fix("100000")].concat();
    let outside = Some(Violation::BytesOutsideCharset);
    let violations = violations(&input, Policy::strict());
    assert_eq!(violations, [None, outside, None]);
}

#[test]
fn dte_lines_after_the_first_fix_reset_the_date_and_the_clock() {
    let input = [DTE, &fix("100000"), "HFDTE200624\r\n", &fix("090000")].concat();
    let policy = Policy::strict().allow_headers_after_first_fix(true);
    let expected = [
        None,
        Some(at(0, (10, 0, 0))),
        None,
        Some(on((2024, 6, 20), 0, (9, 0, 0))),
    ];
    assert_eq!(timestamps(&input, policy), expected);
    assert_eq!(timestamps(&input, Policy::lenient()), expected);
}
