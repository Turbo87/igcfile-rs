use time::{Duration, Month, UtcDateTime};

use crate::{Date, InvalidDate, Time, Timestamp, TimestampOutOfRange};

impl From<Date> for time::Date {
    fn from(date: Date) -> time::Date {
        let month = Month::try_from(date.month()).expect("months are from 1 to 12");
        let date = time::Date::from_calendar_date(i32::from(date.year()), month, date.day());
        date.expect("the dates of years 0 to 9999 are in the range of time")
    }
}

impl TryFrom<time::Date> for Date {
    type Error = InvalidDate;

    /// Fails for a year before 0 or after 9999.
    fn try_from(date: time::Date) -> Result<Date, InvalidDate> {
        let year = u16::try_from(date.year()).map_err(|_| InvalidDate)?;
        Date::new(year, u8::from(date.month()), date.day())
    }
}

impl From<Time> for time::Time {
    fn from(time: Time) -> time::Time {
        let (hour, minute, second) = (time.hour(), time.minute(), time.second());
        let time = time::Time::from_hms_nano(hour, minute, second, time.nanosecond());
        time.expect("times of day are in the range of time")
    }
}

impl From<time::Time> for Time {
    fn from(time: time::Time) -> Time {
        let (hour, minute, second, nanosecond) = time.as_hms_nano();
        let whole_seconds = Time::new(hour, minute, second);
        let time = whole_seconds.and_then(|time| time.with_nanosecond(nanosecond));
        time.expect("the times of the time crate are times of day")
    }
}

impl TryFrom<Timestamp> for UtcDateTime {
    type Error = TimestampOutOfRange;

    /// Fails for a point in time outside the range of time, which ends in
    /// 9999 without its `large-dates` feature.
    fn try_from(timestamp: Timestamp) -> Result<UtcDateTime, TimestampOutOfRange> {
        let midnight = UtcDateTime::new(timestamp.date.into(), time::Time::MIDNIGHT);
        let since_midnight = Duration::nanoseconds(timestamp.nanoseconds);
        midnight
            .checked_add(since_midnight)
            .ok_or(TimestampOutOfRange)
    }
}
