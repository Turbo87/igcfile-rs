#![cfg(feature = "time")]

use igcfile::{Date, InvalidDate, Time, Timestamp, TimestampOutOfRange};
use time::Month;

const NANOSECONDS_PER_HOUR: i64 = 3_600_000_000_000;

fn date(year: i32, month: Month, day: u8) -> time::Date {
    time::Date::from_calendar_date(year, month, day).unwrap()
}

fn time(hour: u8, minute: u8, second: u8, nanosecond: u32) -> time::Time {
    time::Time::from_hms_nano(hour, minute, second, nanosecond).unwrap()
}

#[test]
fn dates_convert_both_ways() {
    let leap_day = Date::new(2024, 2, 29).unwrap();
    assert_eq!(time::Date::from(leap_day), date(2024, Month::February, 29));
    assert_eq!(
        Date::try_from(date(2024, Month::February, 29)),
        Ok(leap_day)
    );
    let year_zero = Date::new(0, 1, 1).unwrap();
    assert_eq!(time::Date::from(year_zero), date(0, Month::January, 1));
}

#[test]
fn dates_before_year_zero_dont_convert() {
    let date = date(-1, Month::December, 31);
    assert_eq!(Date::try_from(date), Err(InvalidDate));
}

#[test]
fn times_convert_both_ways() {
    let plain = Time::new(23, 59, 58).unwrap().with_nanosecond(7).unwrap();
    assert_eq!(time::Time::from(plain), time(23, 59, 58, 7));
    assert_eq!(Time::from(time(23, 59, 58, 7)), plain);
}

#[test]
fn timestamps_add_their_nanoseconds_to_midnight_utc() {
    let date_of_flight = Date::new(2024, 12, 31).unwrap();
    let timestamp = |nanoseconds| {
        let timestamp = Timestamp {
            date: date_of_flight,
            nanoseconds,
        };
        time::UtcDateTime::try_from(timestamp)
    };
    let utc = |date, time| time::UtcDateTime::new(date, time);
    let midnight = utc(date(2024, Month::December, 31), time::Time::MIDNIGHT);
    assert_eq!(timestamp(0), Ok(midnight));
    let next_day = utc(date(2025, Month::January, 1), time(1, 0, 0, 5));
    assert_eq!(timestamp(25 * NANOSECONDS_PER_HOUR + 5), Ok(next_day));
    let day_before = utc(date(2024, Month::December, 30), time(23, 0, 0, 0));
    assert_eq!(timestamp(-NANOSECONDS_PER_HOUR), Ok(day_before));
}

#[test]
fn timestamps_beyond_the_range_of_time_dont_convert() {
    // Midnight after 9999-12-31 is in year 10000.
    let date = Date::new(9999, 12, 31).unwrap();
    let timestamp = Timestamp {
        date,
        nanoseconds: 24 * NANOSECONDS_PER_HOUR,
    };
    let converted = time::UtcDateTime::try_from(timestamp);
    assert_eq!(converted, Err(TimestampOutOfRange));
}
