use std::time::Duration;

use crate::date_time::NANOSECONDS_PER_DAY;
use crate::{Date, LineErrorKind, Policy, Time, Timestamp, Violation};

/// The date from the DTE line and the clock that B records advance.
#[derive(Debug, Clone, Default)]
pub(crate) struct Dating {
    date: Option<Date>,
    /// The nanoseconds of the latest B record since midnight of `date`.
    clock: Option<i64>,
}

impl Dating {
    /// Takes the date of a DTE line. After a B record, it resets the clock.
    pub(crate) fn set_date(&mut self, date: Date) -> Result<(), LineErrorKind> {
        if self.clock.is_none() && self.date.is_some_and(|current| current != date) {
            return Err(LineErrorKind::Policy(Violation::ConflictingDate));
        }
        self.date = Some(date);
        self.clock = None;
        Ok(())
    }

    /// Dates a B record and advances the clock to it.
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
    /// The record lies within a day of the clock. Up to `rollover_after`
    /// behind it, the record steps back, and otherwise it steps forward. Both
    /// can cross midnight.
    pub(crate) fn date(&self, time: Time, policy: &Policy) -> Result<Timestamp, LineErrorKind> {
        let date = self
            .date
            .ok_or(LineErrorKind::Policy(Violation::TimedRecordBeforeDate))?;
        let time = time.nanoseconds_since_midnight();
        let Some(clock) = self.clock else {
            return Ok(Timestamp {
                date,
                nanoseconds: time,
            });
        };
        let rollover_after = nanoseconds(policy.rollover_after).min(NANOSECONDS_PER_DAY);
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
        // Only a crafted file of hundreds of thousands of fixes, each nearly
        // half a day after the one before, runs 292 years past the DTE date.
        let nanoseconds = clock.checked_add(step).ok_or(LineErrorKind::Malformed)?;
        Ok(Timestamp { date, nanoseconds })
    }
}

fn nanoseconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX)
}
