use jiff::civil;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp as JiffTimestamp};

use crate::{Date, InvalidDate, Time, Timestamp, TimestampOutOfRange};

impl From<Date> for civil::Date {
    fn from(date: Date) -> civil::Date {
        let (year, month, day) = (date.year(), date.month(), date.day());
        // A year up to 9999, a month up to 12 and a day up to 31 fit the `i16`
        // and `i8` fields of jiff, which then accepts the date.
        civil::date(year as i16, month as i8, day as i8)
    }
}

impl TryFrom<civil::Date> for Date {
    type Error = InvalidDate;

    /// Converts a jiff date to a date with a year from 0 to 9999.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDate`] for a year before 0.
    fn try_from(date: civil::Date) -> Result<Date, InvalidDate> {
        let year = u16::try_from(date.year()).map_err(|_| InvalidDate)?;
        Date::new(year, date.month() as u8, date.day() as u8)
    }
}

impl From<Time> for civil::Time {
    fn from(time: Time) -> civil::Time {
        // Each field of a time of day fits its `i8` or `i32` field in jiff.
        let (hour, minute, second) = (time.hour() as i8, time.minute() as i8, time.second() as i8);
        civil::time(hour, minute, second, time.nanosecond() as i32)
    }
}

impl From<civil::Time> for Time {
    fn from(time: civil::Time) -> Time {
        // jiff keeps each field in the range of a time of day, so the casts
        // and the checks of `Time` don't fail.
        let (hour, minute, second) = (time.hour() as u8, time.minute() as u8, time.second() as u8);
        let nanosecond = time.subsec_nanosecond() as u32;
        let whole_seconds = Time::new(hour, minute, second);
        let time = whole_seconds.and_then(|time| time.with_nanosecond(nanosecond));
        time.expect("the times of jiff are times of day")
    }
}

impl TryFrom<Timestamp> for JiffTimestamp {
    type Error = TimestampOutOfRange;

    /// Converts a timestamp to a jiff timestamp in UTC.
    ///
    /// # Errors
    ///
    /// Returns [`TimestampOutOfRange`] for a point in time outside the range
    /// of jiff, which ends in the year 9999.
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
