use jiff::civil;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp as JiffTimestamp};

use crate::{Date, InvalidDate, Time, Timestamp, TimestampOutOfRange};

impl From<Date> for civil::Date {
    fn from(date: Date) -> civil::Date {
        let (year, month, day) = (date.year(), date.month(), date.day());
        // Each field of a `Date` fits the range of jiff.
        civil::date(year as i16, month as i8, day as i8)
    }
}

impl TryFrom<civil::Date> for Date {
    type Error = InvalidDate;

    /// Fails for a year before 0.
    fn try_from(date: civil::Date) -> Result<Date, InvalidDate> {
        let year = u16::try_from(date.year()).map_err(|_| InvalidDate)?;
        Date::new(year, date.month() as u8, date.day() as u8)
    }
}

impl From<Time> for civil::Time {
    fn from(time: Time) -> civil::Time {
        // Each field of a `Time` fits the range of jiff.
        let (hour, minute, second) = (time.hour() as i8, time.minute() as i8, time.second() as i8);
        civil::time(hour, minute, second, time.nanosecond() as i32)
    }
}

impl From<civil::Time> for Time {
    fn from(time: civil::Time) -> Time {
        // jiff keeps each field in the range of a time of day.
        let (hour, minute, second) = (time.hour() as u8, time.minute() as u8, time.second() as u8);
        let nanosecond = time.subsec_nanosecond() as u32;
        let whole_seconds = Time::new(hour, minute, second);
        let time = whole_seconds.and_then(|time| time.with_nanosecond(nanosecond));
        time.expect("the times of jiff are times of day")
    }
}

impl TryFrom<Timestamp> for JiffTimestamp {
    type Error = TimestampOutOfRange;

    /// Fails for a point in time outside the range of jiff, which ends in
    /// 9999.
    fn try_from(timestamp: Timestamp) -> Result<JiffTimestamp, TimestampOutOfRange> {
        let midnight = civil::Date::from(timestamp.date).to_datetime(civil::Time::midnight());
        let midnight = Offset::UTC
            .to_timestamp(midnight)
            .map_err(|_| TimestampOutOfRange)?;
        let since_midnight = SignedDuration::from_nanos(timestamp.nanoseconds);
        midnight
            .checked_add(since_midnight)
            .map_err(|_| TimestampOutOfRange)
    }
}
