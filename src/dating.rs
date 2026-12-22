use std::time::Duration;

use crate::date_time::{NANOSECONDS_PER_DAY, NANOSECONDS_PER_SECOND};
use crate::{Date, LineErrorKind, Policy, Time, Timestamp, Violation};

/// The state of a reader that dates timed records, as [`Timestamp`] describes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dating {
    /// The date of the last accepted `DTE` header, or `None` before the first
    /// one.
    date: Option<Date>,
    /// The [latest fix time](Timestamp#dating), in nanoseconds since midnight
    /// at the start of `date`, or `None` before the first fix since the last
    /// accepted `DTE` header.
    clock: Option<i64>,
}

impl Dating {
    /// Takes the date of a `DTE` header and clears the latest fix time.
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

    /// Dates a fix, and updates the latest fix time when the fix is later.
    ///
    /// Returns the errors of [`Dating::date()`], and then leaves the latest fix
    /// time as it is.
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

    /// Dates a timed record by the [dating rules](Timestamp#dating), and leaves
    /// the latest fix time as it is.
    ///
    /// Returns [`Violation::TimedRecordBeforeDate`] without a `DTE` header, and
    /// [`Violation::BackwardTimeStep`] for a step back above
    /// `max_backward_time_step`. Returns [`LineErrorKind::Malformed`] when the
    /// timestamp is outside the range of [`Timestamp`].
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
        // `E`, `F`, `K` and `N` records can't hold a fraction, so they would
        // otherwise step back from a fix in the same second.
        if whole_seconds {
            clock -= clock.rem_euclid(NANOSECONDS_PER_SECOND);
        }
        let rollover_after = nanoseconds(policy.rollover_after).min(NANOSECONDS_PER_DAY);
        // How far the time of day lies ahead of the latest fix time, from zero
        // to just below one day. A time equal to the latest fix time stays a
        // step of zero even when `rollover_after` is a full day.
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
        // The sum overflows only 292 years past the flight date. That takes a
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
