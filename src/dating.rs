use std::time::Duration;

use crate::date_time::{NANOSECONDS_PER_DAY, NANOSECONDS_PER_SECOND};
use crate::{Date, LineErrorKind, Policy, Time, Timestamp, Violation};

/// The state of a reader that dates timed records, as [`Timestamp`] describes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dating {
    /// The date of the latest accepted `DTE` header, or `None` before the
    /// first one.
    date: Option<Date>,
    /// The latest time of the fixes since the `DTE` header, in nanoseconds
    /// since midnight at the start of `date`, or `None` before the first fix.
    clock: Option<i64>,
}

impl Dating {
    /// Takes the date of a `DTE` header and clears the clock.
    ///
    /// Until a fix follows the last accepted `DTE` header, a date that differs
    /// from the date of that header is a [`Violation::ConflictingDate`]. After
    /// a fix, the `DTE` header starts a new flight, so this method accepts any
    /// date.
    pub(crate) fn set_date(&mut self, date: Date) -> Result<(), LineErrorKind> {
        if self.clock.is_none() && self.date.is_some_and(|current| current != date) {
            return Err(LineErrorKind::Policy(Violation::ConflictingDate));
        }
        self.date = Some(date);
        self.clock = None;
        Ok(())
    }

    /// Dates a fix and moves the clock to it when the fix is later than the
    /// clock.
    pub(crate) fn date_fix(
        &mut self,
        time: Time,
        policy: &Policy,
    ) -> Result<Timestamp, LineErrorKind> {
        let timestamp = self.date(time, policy)?;
        if self.clock.is_none_or(|clock| timestamp.nanoseconds > clock) {
            self.clock = Some(timestamp.nanoseconds);
        }
        Ok(timestamp)
    }

    /// Dates a timed record against the clock without moving it.
    ///
    /// Without a `DTE` header, this is a [`Violation::TimedRecordBeforeDate`].
    /// Without a clock, the record gets the time of day on the `DTE` date.
    /// Otherwise the record lies within one day of the clock. A time of day
    /// that is up to `rollover_after` behind the clock steps back, and a step
    /// back above `max_backward_time_step` is a [`Violation::BackwardTimeStep`].
    /// Any other time of day steps forward. Both steps can cross midnight.
    ///
    /// For a time without a fraction of a second, this method ignores the
    /// fraction of the clock. `E`, `F`, `K` and `N` records can't hold a
    /// fraction, so they would otherwise step back from a fix in the same
    /// second.
    pub(crate) fn date(&self, time: Time, policy: &Policy) -> Result<Timestamp, LineErrorKind> {
        let date = self
            .date
            .ok_or(LineErrorKind::Policy(Violation::TimedRecordBeforeDate))?;
        let whole_seconds = time.nanosecond() == 0;
        let time = time.nanoseconds_since_midnight();
        let Some(mut clock) = self.clock else {
            return Ok(Timestamp {
                date,
                nanoseconds: time,
            });
        };
        if whole_seconds {
            clock -= clock.rem_euclid(NANOSECONDS_PER_SECOND);
        }
        let rollover_after = nanoseconds(policy.rollover_after).min(NANOSECONDS_PER_DAY);
        // How far the time of day lies ahead of the clock, from zero to just
        // below one day. A time equal to the clock stays a step of zero even
        // when `rollover_after` is a full day.
        let forward = (time - clock).rem_euclid(NANOSECONDS_PER_DAY);
        let step = if forward == 0 || forward < NANOSECONDS_PER_DAY - rollover_after {
            forward
        } else {
            let back = NANOSECONDS_PER_DAY - forward;
            if back > nanoseconds(policy.max_backward_time_step) {
                return Err(LineErrorKind::Policy(Violation::BackwardTimeStep));
            }
            -back
        };
        // The sum overflows only 292 years past the `DTE` date. That takes a
        // crafted file of more than a hundred thousand fixes, each many hours
        // after the one before.
        let nanoseconds = clock.checked_add(step).ok_or(LineErrorKind::Malformed)?;
        Ok(Timestamp { date, nanoseconds })
    }
}

/// The nanoseconds of a duration, saturated at `i64::MAX`.
fn nanoseconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX)
}
