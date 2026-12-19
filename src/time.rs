use std::time::Duration;

use anyhow::Context;
use jiff::{Timestamp, civil::Date, tz::TimeZone};

pub const DEFAULT_OFFICE_TIMEZONE: &str = "Asia/Jakarta";

#[must_use]
pub fn now_utc() -> Timestamp {
    Timestamp::now()
}

pub fn unix_timestamp_secs(ts: Timestamp) -> anyhow::Result<u64> {
    u64::try_from(ts.as_second()).context("timestamp precedes Unix epoch")
}

pub fn now_unix_secs() -> anyhow::Result<u64> {
    unix_timestamp_secs(now_utc())
}

pub fn expires_after(now: Timestamp, ttl: Duration) -> anyhow::Result<Timestamp> {
    now.checked_add(ttl)
        .context("TTL duration overflows timestamp range")
}

#[must_use]
pub fn office_date(ts: Timestamp, office_tz: &TimeZone) -> Date {
    ts.to_zoned_datetime(office_tz.clone()).date()
}

#[must_use]
pub fn current_office_date(office_tz: &TimeZone) -> Date {
    office_date(now_utc(), office_tz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_utc_to_wib_calendar_date() -> anyhow::Result<()> {
        let wib = TimeZone::get(DEFAULT_OFFICE_TIMEZONE)?;
        let ts: Timestamp = "2026-12-19T17:30:00Z".parse()?;

        assert_eq!(office_date(ts, &wib), Date::new(2026, 12, 20)?);
        Ok(())
    }

    #[test]
    fn computes_expiry_from_base_timestamp() -> anyhow::Result<()> {
        let base: Timestamp = "2026-12-19T10:00:00Z".parse()?;
        let exp = expires_after(base, Duration::from_secs(900))?;

        assert_eq!(exp.to_string(), "2026-12-19T10:15:00Z");
        Ok(())
    }
}