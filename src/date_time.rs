use std::fmt;

#[cfg(feature = "jiff")]
mod jiff;
#[cfg(feature = "time")]
mod time;

/// A calendar date in the proleptic Gregorian calendar, with a year from 0 to
/// 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// The error for a date that doesn't exist or has a year above 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the date doesn't exist or has a year above 9999")]
pub struct InvalidDate;

impl Date {
    pub const fn new(year: u16, month: u8, day: u8) -> Result<Date, InvalidDate> {
        if year > 9999 || month < 1 || month > 12 || day < 1 || day > days_in_month(year, month) {
            return Err(InvalidDate);
        }
        Ok(Date { year, month, day })
    }

    pub const fn year(&self) -> u16 {
        self.year
    }

    /// The month, from 1 for January to 12.
    pub const fn month(&self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub const fn day(&self) -> u8 {
        self.day
    }
}

const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// A time of day in UTC, with the fraction of a second in nanoseconds.
///
/// The nanoseconds hold the decimal fraction of a TDS extension exactly, and
/// are zero without one. The `Debug` output shows the time of day, such as
/// `11:01:35` or `11:01:35.700000000`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Time {
    hour: u8,
    minute: u8,
    second: u8,
    nanosecond: u32,
}

/// The error for an hour above 23, minutes or seconds above 59, or a fraction
/// of a full second or more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the time of day is out of range")]
pub struct InvalidTime;

impl Time {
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

    /// The same time with the fraction of a second replaced.
    pub const fn with_nanosecond(self, nanosecond: u32) -> Result<Time, InvalidTime> {
        if nanosecond >= 1_000_000_000 {
            return Err(InvalidTime);
        }
        Ok(Time { nanosecond, ..self })
    }

    pub const fn hour(&self) -> u8 {
        self.hour
    }

    pub const fn minute(&self) -> u8 {
        self.minute
    }

    pub const fn second(&self) -> u8 {
        self.second
    }

    /// The fraction of the second in nanoseconds.
    pub const fn nanosecond(&self) -> u32 {
        self.nanosecond
    }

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

const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;
pub(crate) const NANOSECONDS_PER_DAY: i64 = 24 * 60 * 60 * NANOSECONDS_PER_SECOND;

/// A point in time as the date of a DTE line and the time since its midnight
/// in UTC.
///
/// The time counts past a day after midnight and below zero before it, so
/// dating needs no calendar arithmetic. The `Debug` output shows the date, the
/// days from it when not zero and the time of day, such as
/// `2024-06-24 (+1) 00:12:43`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timestamp {
    pub date: Date,
    /// The nanoseconds since midnight UTC at the start of `date`.
    pub nanoseconds: i64,
}

/// The error for a [`Timestamp`] outside the range of the type it converts
/// to.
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
