use igcfile::{Date, InvalidDate, InvalidTime, Time, Timestamp};

#[test]
fn date_holds_its_fields() {
    let date = Date::new(2024, 5, 31).unwrap();
    assert_eq!((date.year(), date.month(), date.day()), (2024, 5, 31));
}

#[test]
fn date_rejects_days_outside_the_month() {
    // A century year is a leap year only when 400 divides it.
    assert_eq!(Date::new(2024, 2, 29).map(|date| date.day()), Ok(29));
    assert_eq!(Date::new(2023, 2, 29), Err(InvalidDate));
    assert_eq!(Date::new(2000, 2, 29).map(|date| date.day()), Ok(29));
    assert_eq!(Date::new(1900, 2, 29), Err(InvalidDate));
    assert_eq!(Date::new(2024, 4, 31), Err(InvalidDate));
    assert_eq!(Date::new(2024, 1, 0), Err(InvalidDate));
}

#[test]
fn date_rejects_invalid_months_and_years() {
    assert_eq!(Date::new(2024, 0, 1), Err(InvalidDate));
    assert_eq!(Date::new(2024, 13, 1), Err(InvalidDate));
    assert_eq!(Date::new(10_000, 1, 1), Err(InvalidDate));
}

#[test]
fn dates_order_chronologically() {
    let dates = [(2023, 12, 31), (2024, 1, 1), (2024, 1, 2), (2024, 2, 1)]
        .map(|(year, month, day)| Date::new(year, month, day).unwrap());
    assert!(dates.is_sorted_by(|a, b| a < b));
}

#[test]
fn time_holds_its_fields() {
    let time = Time::new(23, 59, 58).unwrap();
    let time = time.with_nanosecond(500_000_000).unwrap();
    assert_eq!((time.hour(), time.minute(), time.second()), (23, 59, 58));
    assert_eq!(time.nanosecond(), 500_000_000);
}

#[test]
fn time_without_fraction_has_zero_nanoseconds() {
    assert_eq!(Time::new(12, 0, 0).unwrap().nanosecond(), 0);
}

#[test]
fn time_rejects_fields_out_of_range() {
    assert_eq!(Time::new(24, 0, 0), Err(InvalidTime));
    assert_eq!(Time::new(0, 60, 0), Err(InvalidTime));
    assert_eq!(Time::new(0, 0, 60), Err(InvalidTime));
    let midnight = Time::new(0, 0, 0).unwrap();
    assert!(midnight.with_nanosecond(999_999_999).is_ok());
    assert_eq!(midnight.with_nanosecond(1_000_000_000), Err(InvalidTime));
}

#[test]
fn times_order_by_their_fraction_within_a_second() {
    let time = Time::new(10, 0, 0).unwrap();
    let times = [
        time.with_nanosecond(200_000_000).unwrap(),
        time.with_nanosecond(500_000_000).unwrap(),
        Time::new(10, 0, 1).unwrap(),
        Time::new(10, 1, 0).unwrap(),
        Time::new(11, 0, 0).unwrap(),
    ];
    assert!(times.is_sorted_by(|a, b| a < b));
}

#[test]
fn timestamps_debug_print_as_date_day_and_time_of_day() {
    // A time outside the date shows its day offset in parentheses.
    let debug = |nanoseconds| {
        let date = Date::new(2024, 6, 24).unwrap();
        format!("{:?}", Timestamp { date, nanoseconds })
    };
    let hour = 3_600_000_000_000;
    assert_eq!(debug(9 * hour + 5_000_000_000), "2024-06-24 09:00:05");
    assert_eq!(
        debug(24 * hour + 763_500_000_000),
        "2024-06-24 (+1) 00:12:43.500000000"
    );
    assert_eq!(debug(-1), "2024-06-24 (-1) 23:59:59.999999999");
}

#[test]
fn times_debug_print_as_time_of_day() {
    let time = Time::new(11, 1, 35).unwrap();
    assert_eq!(format!("{time:?}"), "11:01:35");
    let time = time.with_nanosecond(700_000_000).unwrap();
    assert_eq!(format!("{time:?}"), "11:01:35.700000000");
}
