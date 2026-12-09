//! The time as the session sees it: now, with the computer's time zone,
//! which decides what "today" is for the once-a-day backup (003 research.md §7).
//! The tests put a clock of their own in its place.

use jiff::ZonedDateTime;
use jiff::tz::TimeZone;

pub trait Clock: Send + Sync {
    /// Now, at the computer's local offset from UTC.
    fn now(&self) -> ZonedDateTime;
}

/// The computer's clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> ZonedDateTime {
        // Fixed at the offset in force now, as chrono's `fixed_offset` was.
        let now = ZonedDateTime::now();
        now.with_time_zone(TimeZone::fixed(now.offset()))
    }
}
