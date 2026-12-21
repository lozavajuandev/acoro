// SPDX-License-Identifier: GPL-3.0-or-later

//! Conversions between stored times (Unix milliseconds) and RFC 3339 text.

use jiff::Timestamp;

/// Milliseconds in a minute.
pub(crate) const MINUTE_MS: i64 = 60 * 1000;

/// Milliseconds in a day.
pub(crate) const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// RFC 3339 text, in UTC, of a time in Unix milliseconds.
pub(crate) fn rfc3339(millis: i64) -> String {
    Timestamp::from_millisecond(millis)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_string()
}

/// Unix milliseconds of an RFC 3339 time, if it is one.
pub(crate) fn parse_millis(text: &str) -> Option<i64> {
    text.parse::<Timestamp>()
        .ok()
        .map(Timestamp::as_millisecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_round_trip() {
        let millis = parse_millis("2026-12-18T15:20:00Z").unwrap();
        assert_eq!(rfc3339(millis), "2026-12-18T15:20:00Z");
        assert_eq!(parse_millis("2026-12-18T10:20:00-05:00"), Some(millis));
        assert_eq!(parse_millis("2026-12-18T15:20:00.000Z"), Some(millis));
        assert_eq!(parse_millis("mañana"), None);
    }
}
