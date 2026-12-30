//! When something was, in milliseconds since 1970, and how others write that.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

const NAMED: &str = "%Y-%m-%d_%H-%M-%S";

pub(crate) fn now() -> u64 {
    millis(SystemTime::now())
}

pub(crate) fn millis(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// `2026-12-26T07:30:00.000Z`
pub(crate) fn written(millis: u64) -> String {
    let at = Timestamp::from_millisecond(millis as i64).unwrap_or_default();
    format!("{at:.3}")
}

/// What `written` writes, and what sites do: with an offset or fewer digits.
pub(crate) fn read(written: &str) -> Option<u64> {
    let at: Timestamp = written.parse().ok()?;
    u64::try_from(at.as_millisecond()).ok()
}

/// `2026-12-26_16-30-00`, by the clock on the wall: what the game puts before
/// the names of its backups.
pub(crate) fn for_a_name() -> String {
    ZonedDateTime::now().strftime(NAMED).to_string()
}

/// What `for_a_name` writes.
pub(crate) fn from_a_name(name: &str) -> Option<u64> {
    let at = DateTime::strptime(NAMED, name).ok()?;
    let at = at.to_zoned_datetime(TimeZone::system()).ok()?;
    u64::try_from(at.timestamp().as_millisecond()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_and_read_as_others_do() {
        assert_eq!(written(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(written(1_798_206_763_595), "2026-12-25T13:52:43.595Z");
        assert_eq!(read("2026-12-25T13:52:43.595Z"), Some(1_798_206_763_595));
        assert_eq!(read("2026-12-25T22:52:43+09:00"), Some(1_798_206_763_000));
        assert_eq!(read("yesterday"), None);
        let named = from_a_name(&for_a_name()).unwrap();
        assert!(now().abs_diff(named) < 60_000);
        assert_eq!(from_a_name("2026-12-26"), None);
    }
}
