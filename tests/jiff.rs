#![cfg(feature = "jiff")]

use igcfile::{Date, InvalidDate, Time, Timestamp, TimestampOutOfRange};
use jiff::civil;

const NANOSECONDS_PER_HOUR: i64 = 3_600_000_000_000;

#[test]
fn dates_convert_both_ways() {
    let date = Date::new(2024, 2, 29).unwrap();
    assert_eq!(civil::Date::from(date), civil::date(2024, 2, 29));
    assert_eq!(Date::try_from(civil::date(2024, 2, 29)), Ok(date));
    let year_zero = Date::new(0, 1, 1).unwrap();
    assert_eq!(civil::Date::from(year_zero), civil::date(0, 1, 1));
}

#[test]
fn dates_before_year_zero_dont_convert() {
    assert_eq!(Date::try_from(civil::date(-1, 12, 31)), Err(InvalidDate));
}

#[test]
fn times_convert_both_ways() {
    let time = Time::new(23, 59, 58).unwrap().with_nanosecond(7).unwrap();
    assert_eq!(civil::Time::from(time), civil::time(23, 59, 58, 7));
    assert_eq!(Time::from(civil::time(23, 59, 58, 7)), time);
}

#[test]
fn timestamps_add_their_nanoseconds_to_midnight_utc() {
    let date = Date::new(2024, 12, 31).unwrap();
    let timestamp = |nanoseconds| jiff::Timestamp::try_from(Timestamp { date, nanoseconds });
    let midnight = civil::date(2024, 12, 31).at(0, 0, 0, 0);
    let utc = |datetime: civil::DateTime| jiff::tz::Offset::UTC.to_timestamp(datetime).unwrap();
    assert_eq!(timestamp(0), Ok(utc(midnight)));
    let next_day = civil::date(2025, 1, 1).at(1, 0, 0, 5);
    assert_eq!(timestamp(25 * NANOSECONDS_PER_HOUR + 5), Ok(utc(next_day)));
    let day_before = civil::date(2024, 12, 30).at(23, 0, 0, 0);
    assert_eq!(timestamp(-NANOSECONDS_PER_HOUR), Ok(utc(day_before)));
}

#[test]
fn timestamps_beyond_the_range_of_jiff_dont_convert() {
    // Midnight after 9999-12-31 is in year 10000.
    let date = Date::new(9999, 12, 31).unwrap();
    let timestamp = Timestamp {
        date,
        nanoseconds: 24 * NANOSECONDS_PER_HOUR,
    };
    assert_eq!(
        jiff::Timestamp::try_from(timestamp),
        Err(TimestampOutOfRange)
    );
}
