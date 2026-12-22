use std::fmt;

#[cfg(feature = "jiff")]
mod jiff;
#[cfg(feature = "time")]
mod time;

/// A calendar date in the proleptic Gregorian calendar, with a year from 0 to
/// 9999.
///
/// The records of an IGC file hold dates as `DDMMYY`, such as the
/// [flight date](crate::FlightDate) and the dates of a [task
/// declaration](crate::TaskDeclaration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// The error for a date that doesn't exist or that has a year above 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the date doesn't exist or has a year above 9999")]
pub struct InvalidDate;

impl Date {
    /// Creates a date from a year, a month from 1 to 12 and a day of the month
    /// from 1.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDate`] when the year is above 9999, or when the month
    /// or the day doesn't exist, such as February 29 in a year that isn't a
    /// leap year.
    pub const fn new(year: u16, month: u8, day: u8) -> Result<Date, InvalidDate> {
        if year > 9999 || month < 1 || month > 12 || day < 1 || day > days_in_month(year, month) {
            return Err(InvalidDate);
        }
        Ok(Date { year, month, day })
    }

    /// The year, from 0 to 9999.
    pub const fn year(&self) -> u16 {
        self.year
    }

    /// The month, from 1 for January to 12 for December.
    pub const fn month(&self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub const fn day(&self) -> u8 {
        self.day
    }
}

/// The number of days in a month from 1 to 12 of the year.
const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Whether the year is a leap year of the Gregorian calendar.
const fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// A time of day in UTC, from `00:00:00` to `23:59:59.999999999`.
///
/// The `B`, `C`, `E`, `F`, `K` and `N` records hold a time of day as `HHMMSS`,
/// in whole seconds. Only a [fix] can add a fraction of a second, with the
/// digits of its `TDS` extension (see [`BRecord::time()`]). A time stores the
/// fraction in nanoseconds, so it holds up to nine `TDS` digits exactly.
/// Without a fraction, the nanoseconds are zero.
///
/// The time of day has no leap second. For the date of a time, see
/// [`Timestamp`].
///
/// The `Debug` output shows the time of day, such as `11:01:35`. It adds the
/// nanoseconds only when they aren't zero, such as `11:01:35.700000000`.
///
/// [fix]: crate::BRecord
/// [`BRecord::time()`]: crate::BRecord::time
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Time {
    hour: u8,
    minute: u8,
    second: u8,
    nanosecond: u32,
}

/// The error for a time of day that doesn't exist.
///
/// The hour is above 23, the minute or the second is above 59, or the
/// fraction of the second is a full second or more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the time of day is out of range")]
pub struct InvalidTime;

impl Time {
    /// Creates a time of day in whole seconds.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTime`] when the hour is above 23, or when the minute or
    /// the second is above 59.
    pub const fn new(hour: u8, minute: u8, second: u8) -> Result<Time, InvalidTime> {
        if hour > 23 || minute > 59 || second > 59 {
            return Err(InvalidTime);
        }
        Ok(Time {
            hour,
            minute,
            second,
            nanosecond: 0,
        })
    }

    /// The same time of day with `nanosecond` as the fraction of the second.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTime`] when `nanosecond` is `1_000_000_000` or more,
    /// which is a full second.
    pub const fn with_nanosecond(self, nanosecond: u32) -> Result<Time, InvalidTime> {
        if nanosecond >= 1_000_000_000 {
            return Err(InvalidTime);
        }
        Ok(Time { nanosecond, ..self })
    }

    /// The hour, from 0 to 23.
    pub const fn hour(&self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    pub const fn minute(&self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 59.
    pub const fn second(&self) -> u8 {
        self.second
    }

    /// The fraction of the second in nanoseconds, from 0 to 999 999 999.
    pub const fn nanosecond(&self) -> u32 {
        self.nanosecond
    }

    /// The nanoseconds from midnight to this time of day.
    pub(crate) fn nanoseconds_since_midnight(self) -> i64 {
        let minutes = i64::from(self.hour) * 60 + i64::from(self.minute);
        let seconds = minutes * 60 + i64::from(self.second);
        seconds * NANOSECONDS_PER_SECOND + i64::from(self.nanosecond)
    }
}

impl fmt::Debug for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Time {
            hour,
            minute,
            second,
            nanosecond,
        } = self;
        write!(f, "{hour:02}:{minute:02}:{second:02}")?;
        match nanosecond {
            0 => Ok(()),
            nanosecond => write!(f, ".{nanosecond:09}"),
        }
    }
}

pub(crate) const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;
/// The nanoseconds in one day of 24 hours without a leap second.
pub(crate) const NANOSECONDS_PER_DAY: i64 = 24 * 60 * 60 * NANOSECONDS_PER_SECOND;

/// The UTC date and time of a timed record, such as a fix.
///
/// A timestamp holds the date of the [`DTE` header](crate::FlightDate) and
/// the time in UTC since the midnight at the start of that date.
///
/// The `B`, `E`, `F`, `K` and `N` [records](crate::Record) are the timed
/// records. Each of them holds only a time of day. A [`Reader`] dates them and
/// puts the result in [`Line::timestamp`]. The date comes from the
/// [flight date] of the `DTE` header. When a flight crosses midnight UTC, the
/// time of day starts again at `000000`, but the header still gives the date of
/// the first day. So the reader finds how many days after the flight date each
/// record lies.
///
/// For a record after the midnight at the end of the flight date,
/// [`nanoseconds`](Timestamp::nanoseconds) is one day or more. Before the
/// midnight at the start of the flight date, it is below zero. So dating needs
/// no calendar arithmetic. With the `jiff` or `time` feature, a timestamp
/// converts to a `jiff::Timestamp` or a `time::UtcDateTime`, which gives the
/// calendar date.
///
/// # Dating
///
/// The reader keeps the latest fix time: the highest time of the
/// [fixes](crate::BRecord) since the last accepted `DTE` header. It dates each
/// timed record with these rules:
///
/// 1. A timed record before the first `DTE` header has no date. Its line is a
///    [`LineError`] with [`Violation::TimedRecordBeforeDate`].
/// 2. Before the first fix after the `DTE` header, there is no latest fix time.
///    The record gets the flight date and its time of day.
/// 3. After that, the record lies within one day of the latest fix time. A time
///    of day that is at most [`rollover_after`] behind it is a step back. Any
///    other time of day is a step forward. Both steps can cross midnight.
/// 4. A step back that is larger than [`max_backward_time_step`] makes the
///    line a [`LineError`] with [`Violation::BackwardTimeStep`].
/// 5. Only a fix changes the latest fix time, and only to a later time. `E`,
///    `F`, `K` and `N` records, and fixes that step back, leave it as it is.
///
/// Only a fix can hold a [fraction of a second](Time). When a time has no
/// fraction, or a fraction of zero, the reader ignores the fraction of the
/// latest fix time. So an `E` record at 12:00:00 is no step back from a fix at
/// 12:00:00.5. The timestamp of the `E` record is still 12:00:00.
///
/// A `DTE` header with no fix since the last accepted `DTE` header must give
/// the same date. Otherwise its line is a [`LineError`] with
/// [`Violation::ConflictingDate`]. A `DTE` header after a fix starts a new
/// flight with its date and no latest fix time. The reader accepts such a
/// header only with
/// [`allow_headers_after_first_fix()`](crate::Policy::allow_headers_after_first_fix()).
///
/// # Examples
///
/// The second fix is two seconds after the first one, on the next day:
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use igcfile::{Policy, Reader};
///
/// let file: &'static [u8] = b"HFDTEDATE:240624,01\r\n\
///     B2359594807123N01117456EA0050000600\r\n\
///     B0000014807123N01117456EA0050000600\r\n";
/// let lines = Reader::new(file, Policy::strict()).collect::<Result<Vec<_>, _>>()?;
/// let timestamp = lines[2].timestamp.ok_or("a fix has a timestamp")?;
/// assert_eq!(timestamp.nanoseconds, (24 * 60 * 60 + 1) * 1_000_000_000);
/// assert_eq!(format!("{timestamp:?}"), "2024-06-24 (+1) 00:00:01");
/// # Ok(()) }
/// ```
///
/// The `Debug` output shows the date, then the number of days from it when it
/// isn't zero, then the time of day.
///
/// [`Reader`]: crate::Reader
/// [`Line::timestamp`]: crate::Line::timestamp
/// [flight date]: crate::FlightDate
/// [`LineError`]: crate::LineError
/// [`Violation::TimedRecordBeforeDate`]: crate::Violation::TimedRecordBeforeDate
/// [`Violation::BackwardTimeStep`]: crate::Violation::BackwardTimeStep
/// [`Violation::ConflictingDate`]: crate::Violation::ConflictingDate
/// [`rollover_after`]: crate::Policy::rollover_after()
/// [`max_backward_time_step`]: crate::Policy::max_backward_time_step()
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timestamp {
    /// The date of the `DTE` header.
    pub date: Date,
    /// The nanoseconds since midnight UTC at the start of `date`.
    ///
    /// It is one day or more for a record after the midnight at the end of
    /// `date`. It is below zero for a record that steps back across the
    /// midnight at the start of `date`.
    pub nanoseconds: i64,
}

/// The error for a [`Timestamp`] outside the range of the date and time type
/// it converts to.
///
/// The range of `jiff::Timestamp` ends in the year 9999, and so does the range
/// of `time::UtcDateTime` without the `large-dates` feature of the time crate.
/// A timestamp can lie beyond that, because its time can count past its date.
#[cfg(any(feature = "jiff", feature = "time"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the timestamp is out of range")]
pub struct TimestampOutOfRange;

impl fmt::Debug for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Date { year, month, day } = self.date;
        write!(f, "{year:04}-{month:02}-{day:02}")?;
        let days = self.nanoseconds.div_euclid(NANOSECONDS_PER_DAY);
        if days != 0 {
            write!(f, " ({days:+})")?;
        }
        // The remainder is below a day, so each field fits its type.
        let time_of_day = self.nanoseconds.rem_euclid(NANOSECONDS_PER_DAY);
        let seconds = time_of_day / NANOSECONDS_PER_SECOND;
        let time = Time {
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
            nanosecond: (time_of_day % NANOSECONDS_PER_SECOND) as u32,
        };
        write!(f, " {time:?}")
    }
}
