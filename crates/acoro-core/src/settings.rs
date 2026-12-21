// SPDX-License-Identifier: GPL-3.0-or-later

//! Working hours, the moment of the day and the next workday.

use jiff::Timestamp;
use jiff::civil::{DateTime, Time, Weekday};
use jiff::tz::TimeZone;

use crate::time::DAY_MS;
use crate::view::Moment;

/// Provisional defaults, used until the owner decides them (plan, section 9).
/// They live here and nowhere else in the core.
pub mod defaults {
    use jiff::civil::{Time, Weekday, time};

    /// Rest starts at 19:00.
    pub const REST_STARTS: Time = time(19, 0, 0, 0);
    /// Rest ends at 08:00.
    pub const REST_ENDS: Time = time(8, 0, 0, 0);
    /// The day closes at 17:30 on workdays.
    pub const DAY_CLOSE: Time = time(17, 30, 0, 0);
    /// What is left goes to the next workday at 09:00.
    pub const DEFER_TO: Time = time(9, 0, 0, 0);
    /// Monday to Friday; the weekend is rest.
    pub const WORKDAYS: [Weekday; 5] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ];
    /// Opening a conversation marks it read at the source.
    pub const MARK_READ_ON_OPEN: bool = true;
}

/// The person's settings that the core needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Time zone of the working hours.
    pub time_zone: TimeZone,
    /// Days with working hours. The rest of the week is rest.
    pub workdays: Vec<Weekday>,
    /// Rest starts at this time on workdays.
    pub rest_starts: Time,
    /// Rest ends at this time on workdays.
    pub rest_ends: Time,
    /// The day closes at this time on workdays.
    pub day_close: Time,
    /// The day close and the default snooze move conversations to this time
    /// of the next workday.
    pub defer_to: Time,
    /// Opening a conversation marks it read at the source, when the
    /// connector can.
    pub mark_read_on_open: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::in_time_zone(TimeZone::system())
    }
}

impl Settings {
    /// The default settings in `time_zone`.
    pub fn in_time_zone(time_zone: TimeZone) -> Settings {
        Settings {
            time_zone,
            workdays: defaults::WORKDAYS.to_vec(),
            rest_starts: defaults::REST_STARTS,
            rest_ends: defaults::REST_ENDS,
            day_close: defaults::DAY_CLOSE,
            defer_to: defaults::DEFER_TO,
            mark_read_on_open: defaults::MARK_READ_ON_OPEN,
        }
    }

    /// Whether `day` has working hours.
    pub fn is_workday(&self, day: Weekday) -> bool {
        self.workdays.contains(&day)
    }

    /// The moment of the day at `now`: rest at night and on days without
    /// working hours, close after the day close, work otherwise.
    pub fn moment_at(&self, now: Timestamp) -> Moment {
        let local = now.to_zoned_datetime(self.time_zone.clone());
        if !self.is_workday(local.weekday()) {
            return Moment::Rest;
        }
        let time = local.time();
        let resting = if self.rest_starts >= self.rest_ends {
            time >= self.rest_starts || time < self.rest_ends
        } else {
            time >= self.rest_starts && time < self.rest_ends
        };
        if resting {
            Moment::Rest
        } else if time >= self.day_close {
            Moment::Close
        } else {
            Moment::Work
        }
    }

    /// The first workday after the day of `now`, at [`Settings::defer_to`].
    ///
    /// Without workdays it is the next day at that time.
    pub fn next_workday(&self, now: Timestamp) -> Timestamp {
        let mut date = now.to_zoned_datetime(self.time_zone.clone()).date();
        let mut first = None;
        for _ in 0..14 {
            let Ok(next) = date.tomorrow() else { break };
            date = next;
            first.get_or_insert(date);
            if self.is_workday(date.weekday()) {
                return self.at_defer_time(date).unwrap_or(now);
            }
        }
        first
            .and_then(|date| self.at_defer_time(date))
            .unwrap_or_else(|| {
                Timestamp::from_millisecond(now.as_millisecond().saturating_add(DAY_MS))
                    .unwrap_or(now)
            })
    }

    fn at_defer_time(&self, date: jiff::civil::Date) -> Option<Timestamp> {
        DateTime::from_parts(date, self.defer_to)
            .to_zoned_datetime(self.time_zone.clone())
            .ok()
            .map(|zoned| zoned.timestamp())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::offset;

    fn settings() -> Settings {
        Settings::in_time_zone(TimeZone::fixed(offset(-5)))
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn the_moment_follows_the_working_hours() {
        let s = settings();
        // Friday 18 December 2026.
        assert_eq!(s.moment_at(at("2026-12-18T15:24:00-05:00")), Moment::Work);
        assert_eq!(s.moment_at(at("2026-12-18T17:29:59-05:00")), Moment::Work);
        assert_eq!(s.moment_at(at("2026-12-18T17:30:00-05:00")), Moment::Close);
        assert_eq!(s.moment_at(at("2026-12-18T18:59:00-05:00")), Moment::Close);
        assert_eq!(s.moment_at(at("2026-12-18T19:00:00-05:00")), Moment::Rest);
        assert_eq!(s.moment_at(at("2026-12-18T23:59:00-05:00")), Moment::Rest);
        // The weekend is rest all day.
        assert_eq!(s.moment_at(at("2026-12-19T11:00:00-05:00")), Moment::Rest);
        assert_eq!(s.moment_at(at("2026-12-20T15:00:00-05:00")), Moment::Rest);
        // Monday morning.
        assert_eq!(s.moment_at(at("2026-12-21T07:59:00-05:00")), Moment::Rest);
        assert_eq!(s.moment_at(at("2026-12-21T08:00:00-05:00")), Moment::Work);
        // The time zone matters: 15:24 in UTC is 10:24 here.
        assert_eq!(s.moment_at(at("2026-12-18T23:30:00Z")), Moment::Close);
    }

    #[test]
    fn the_next_workday_skips_the_weekend() {
        let s = settings();
        let friday = at("2026-12-18T17:45:00-05:00");
        assert_eq!(s.next_workday(friday), at("2026-12-21T09:00:00-05:00"));
        let wednesday_early = at("2026-12-16T07:00:00-05:00");
        assert_eq!(
            s.next_workday(wednesday_early),
            at("2026-12-17T09:00:00-05:00")
        );
        let saturday = at("2026-12-19T10:00:00-05:00");
        assert_eq!(s.next_workday(saturday), at("2026-12-21T09:00:00-05:00"));
    }

    #[test]
    fn without_workdays_everything_is_rest_and_tomorrow_is_next() {
        let mut s = settings();
        s.workdays.clear();
        let friday = at("2026-12-18T10:00:00-05:00");
        assert_eq!(s.moment_at(friday), Moment::Rest);
        assert_eq!(s.next_workday(friday), at("2026-12-19T09:00:00-05:00"));
    }

    #[test]
    fn rest_inside_the_day_also_works() {
        let mut s = settings();
        s.rest_starts = jiff::civil::time(13, 0, 0, 0);
        s.rest_ends = jiff::civil::time(14, 0, 0, 0);
        s.day_close = jiff::civil::time(23, 0, 0, 0);
        assert_eq!(s.moment_at(at("2026-12-18T13:30:00-05:00")), Moment::Rest);
        assert_eq!(s.moment_at(at("2026-12-18T14:30:00-05:00")), Moment::Work);
        assert_eq!(s.moment_at(at("2026-12-18T07:00:00-05:00")), Moment::Work);
    }
}
