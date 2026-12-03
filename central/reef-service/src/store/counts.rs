//! A plan's activity counted by day or by hour over a window of days in a time zone (C142)
//!
//! - **Cells by the zone's own clock.** A window is a run of days in the zone asked, and each
//!   is a cell, or 24, one an hour of its day. Each cell names its day, its hour and its
//!   weekday, so a calendar lays them out with no time zone of its own.
//! - **Each cell spans real time.** A cell starts where its day or hour starts in the zone, and
//!   ends where the next cell starts, so a write lands in the cell whose span holds it, and the
//!   timeline's filter reads the very same span.
//! - **A change of clocks bends an hour.** The hour a spring-forward skips spans nothing, and
//!   the hour a fall-back repeats spans both, so each day still has 24 hours to draw.
//! - **The default window is a calendar's.** By day it is the 53 weeks GitHub's calendar shows,
//!   from the Sunday 52 weeks before this week's to today, and by hour the 28 days ending today,
//!   today being the zone's.
//! - **A window has a cap,** of [`DAYS_BY_DAY_MAX`] days by day and [`DAYS_BY_HOUR_MAX`] by
//!   hour, so no query reads a plan's whole activity into thousands of cells.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use reef_api::{ActivityCell, ActivityCounts, CountBy, CountsQuery};
use std::ops::Range;

/// The most days a window by day may span
pub const DAYS_BY_DAY_MAX: usize = 1_100;

/// The most days a window by hour may span
pub const DAYS_BY_HOUR_MAX: usize = 100;

/// How many weeks the default window by day spans, as GitHub's calendar does
const WEEKS_SHOWN: i64 = 53;

/// How many days the default window by hour spans
const DAYS_SHOWN_BY_HOUR: i64 = 28;

/// A query for a plan's activity counts that can't be answered: a zone reef doesn't know, a day
/// that isn't one, or a window that runs backwards or too long
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadCounts(pub String);

impl std::fmt::Display for BadCounts {
    /// Says what about the query can't be answered
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for BadCounts {}

/// A window's cells, each with its span, counting the node changes of the writes in them
#[derive(Debug, Clone)]
pub(super) struct Window {
    /// What each cell spans
    by: CountBy,
    /// The time zone counted in, by the name it was asked by
    tz: String,
    /// The window's first day in that zone
    from: Date,
    /// The window's last day in that zone
    to: Date,
    /// Each cell, oldest first, its count from zero
    cells: Vec<ActivityCell>,
}

impl Window {
    /// The window a query asks for, each of its cells with its span and nothing counted yet
    ///
    /// # Arguments
    ///
    /// * `query` - What to count by, in which zone, over which days
    /// * `now` - The time now, in milliseconds since the epoch, whose day in the zone is today
    pub(super) fn new(query: &CountsQuery, now: u64) -> Result<Window, BadCounts> {
        // the zone, UTC unless one is named
        let by = query.by.unwrap_or_default();
        let (tz, zone) = match query.tz.as_deref() {
            Some(name) => (name.to_string(), zone(name)?),
            None => ("UTC".to_string(), TimeZone::UTC),
        };
        // the window's last day, today in that zone unless one is named
        let to = match query.to.as_deref() {
            Some(day) => date(day)?,
            None => today(&zone, now)?,
        };
        // and its first, the default window's unless one is named
        let from = match query.from.as_deref() {
            Some(day) => date(day)?,
            None => first_shown(by, to)?,
        };
        // each day of it, refused if it runs backwards or past the cap
        let days = days(by, from, to)?;
        // each day's cells, each spanning from its own start to the next cell's
        let starts = starts(by, &days, &zone)?;
        let cells = days
            .iter()
            .flat_map(|day| hours(by).map(move |hour| (*day, hour)))
            .zip(starts.windows(2))
            .map(|((day, hour), span)| ActivityCell {
                day: day.to_string(),
                hour,
                weekday: day.weekday().to_sunday_zero_offset() as u8,
                start: span[0],
                end: span[1],
                count: 0,
            })
            .collect();
        Ok(Window {
            by,
            tz,
            from,
            to,
            cells,
        })
    }

    /// The real time the window spans: from its first cell's start to its last cell's end
    pub(super) fn span(&self) -> Range<u64> {
        // a window always has a day, but an empty one spans nothing
        let start = self.cells.first().map_or(0, |cell| cell.start);
        let end = self.cells.last().map_or(0, |cell| cell.end);
        start..end
    }

    /// Counts a write's node changes in the cell whose span holds it, if any does
    ///
    /// # Arguments
    ///
    /// * `at` - When the write was made, in milliseconds since the epoch
    /// * `nodes` - How many nodes it changed
    pub(super) fn count(&mut self, at: u64, nodes: u64) {
        // the last cell starting at or before it, the later of any that start together, since
        // only an hour a change of clocks skips starts where the next one does, and spans nothing
        let after = self.cells.partition_point(|cell| cell.start <= at);
        let Some(cell) = after.checked_sub(1).and_then(|i| self.cells.get_mut(i)) else {
            return;
        };
        // which holds it unless it is past the window's end
        if at < cell.end {
            cell.count += nodes;
        }
    }

    /// The window's counts, as the route answers them
    ///
    /// # Arguments
    ///
    /// * `now` - When they were counted, in milliseconds since the epoch
    pub(super) fn into_counts(self, now: u64) -> ActivityCounts {
        ActivityCounts {
            by: self.by,
            tz: self.tz,
            from: self.from.to_string(),
            to: self.to.to_string(),
            cells: self.cells,
            now,
        }
    }
}

/// The time zone an IANA name names, from the zones built into reef
///
/// # Arguments
///
/// * `name` - Its name, such as `America/New_York`
fn zone(name: &str) -> Result<TimeZone, BadCounts> {
    TimeZone::get(name).map_err(|_| BadCounts(format!("`{name}` names no time zone reef knows")))
}

/// A day a query names, as `YYYY-MM-DD`
///
/// # Arguments
///
/// * `day` - The day as the query names it
fn date(day: &str) -> Result<Date, BadCounts> {
    day.parse()
        .map_err(|_| BadCounts(format!("`{day}` isn't a day: name one as YYYY-MM-DD")))
}

/// Today in a time zone
///
/// # Arguments
///
/// * `zone` - The time zone
/// * `now` - The time now, in milliseconds since the epoch
fn today(zone: &TimeZone, now: u64) -> Result<Date, BadCounts> {
    // a time past any a timestamp can hold is no day at all
    let ms = i64::try_from(now).map_err(|_| BadCounts(format!("{now} ms is past any day")))?;
    let now = Timestamp::from_millisecond(ms)
        .map_err(|_| BadCounts(format!("{now} ms is past any day")))?;
    Ok(zone.to_datetime(now).date())
}

/// The first day the default window shows, given its last
///
/// # Arguments
///
/// * `by` - What each cell spans
/// * `to` - The window's last day
fn first_shown(by: CountBy, to: Date) -> Result<Date, BadCounts> {
    // by day the Sunday 52 weeks before the last day's week's, by hour 27 days before it
    let back = match by {
        CountBy::Day => i64::from(to.weekday().to_sunday_zero_offset()) + (WEEKS_SHOWN - 1) * 7,
        CountBy::Hour => DAYS_SHOWN_BY_HOUR - 1,
    };
    to.checked_sub(Span::new().days(back))
        .map_err(|_| BadCounts(format!("{to} is too early to count back from")))
}

/// Each day of a window, oldest first, refused if it runs backwards or past its cap
///
/// # Arguments
///
/// * `by` - What each cell spans, which sets the cap
/// * `from` - The window's first day
/// * `to` - The window's last day
fn days(by: CountBy, from: Date, to: Date) -> Result<Vec<Date>, BadCounts> {
    // a window that ends before it starts holds no day
    if to < from {
        return Err(BadCounts(format!(
            "the window's last day, {to}, is before its first, {from}"
        )));
    }
    let cap = match by {
        CountBy::Day => DAYS_BY_DAY_MAX,
        CountBy::Hour => DAYS_BY_HOUR_MAX,
    };
    // each day from the first to the last, stopping once past the cap
    let mut days = Vec::new();
    let mut day = from;
    while day <= to {
        if days.len() == cap {
            return Err(BadCounts(format!(
                "a window by {} spans at most {cap} days, and {from} to {to} spans more",
                by.as_str()
            )));
        }
        days.push(day);
        day = day
            .tomorrow()
            .map_err(|_| BadCounts(format!("{to} is too late to count up to")))?;
    }
    Ok(days)
}

/// The hours of a day a cell each, or none for a day a cell
///
/// # Arguments
///
/// * `by` - What each cell spans
fn hours(by: CountBy) -> impl Iterator<Item = Option<u8>> + Clone {
    // a single cell with no hour by day, 24 by hour
    let count = match by {
        CountBy::Day => 1,
        CountBy::Hour => 24,
    };
    (0..count).map(move |hour| match by {
        CountBy::Day => None,
        CountBy::Hour => Some(hour),
    })
}

/// When each cell of some days starts in a zone, in milliseconds since the epoch, then when the
/// last one ends: one more than there are cells
///
/// An hour a change of clocks skips starts where the hour after it does, since the zone reads it
/// as that later time, and an hour it repeats starts at its first.
///
/// # Arguments
///
/// * `by` - What each cell spans
/// * `days` - The days, oldest first
/// * `zone` - The time zone
fn starts(by: CountBy, days: &[Date], zone: &TimeZone) -> Result<Vec<u64>, BadCounts> {
    // each cell's start, then the start of the day after the last
    let after = days
        .last()
        .map(|last| last.tomorrow())
        .transpose()
        .map_err(|_| BadCounts("the window ends too late to count".to_string()))?;
    let mut starts = Vec::with_capacity(days.len() * 24 + 1);
    for day in days {
        for hour in hours(by) {
            starts.push(start(*day, hour.unwrap_or(0), zone)?);
        }
    }
    if let Some(after) = after {
        starts.push(start(after, 0, zone)?);
    }
    Ok(starts)
}

/// When an hour of a day starts in a zone, in milliseconds since the epoch
///
/// A time the zone skips is read as the time after the skip, and one it repeats as its first,
/// so midnight skipped starts the day at its first hour.
///
/// # Arguments
///
/// * `day` - The day
/// * `hour` - The hour of it, 0 to 23
/// * `zone` - The time zone
fn start(day: Date, hour: u8, zone: &TimeZone) -> Result<u64, BadCounts> {
    // the day at that hour, as the zone's clocks read it
    let local = day.at(hour as i8, 0, 0, 0);
    let zoned = zone
        .to_zoned(local)
        .map_err(|_| BadCounts(format!("{local} can't be told as a time")))?;
    // a time before the epoch starts at it, since no write is older
    Ok(u64::try_from(zoned.timestamp().as_millisecond()).unwrap_or(0))
}

/// The real time a span of days in a zone holds: from its first day's start to where the day
/// after its last starts, in milliseconds since the epoch (C183)
///
/// A span with no first day starts at the first write, and one with no last day holds every
/// write since. One that ends before it starts is refused.
///
/// # Arguments
///
/// * `tz` - The time zone by its IANA name, UTC if none is named
/// * `from` - The span's first day, as `YYYY-MM-DD`, if it has one
/// * `to` - The span's last day, as `YYYY-MM-DD`, in it, if it has one
pub(super) fn days_span(
    tz: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<Range<u64>, BadCounts> {
    // the zone, UTC unless one is named
    let zone = match tz {
        Some(name) => zone(name)?,
        None => TimeZone::UTC,
    };
    // its days, each checked to be one
    let from = from.map(date).transpose()?;
    let to = to.map(date).transpose()?;
    // a span that ends before it starts holds no day
    if let (Some(from), Some(to)) = (from, to)
        && to < from
    {
        return Err(BadCounts(format!(
            "the span's last day, {to}, is before its first, {from}"
        )));
    }
    // from its first day's start, or the first write
    let start = match from {
        Some(from) => self::start(from, 0, &zone)?,
        None => 0,
    };
    // to where the day after its last starts, or past every write
    let end = match to {
        Some(to) => {
            let after = to
                .tomorrow()
                .map_err(|_| BadCounts(format!("{to} is too late to count up to")))?;
            self::start(after, 0, &zone)?
        }
        None => u64::MAX,
    };
    Ok(start..end)
}

#[cfg(test)]
mod tests {
    use super::{BadCounts, DAYS_BY_DAY_MAX, DAYS_BY_HOUR_MAX, Window, days_span};
    use jiff::Timestamp;
    use reef_api::{ActivityCell, CountBy, CountsQuery};

    /// An hour, in milliseconds
    const HOUR_MS: u64 = 60 * 60 * 1000;

    /// The milliseconds since the epoch of a time with its offset, such as
    /// `2026-06-02T00:00:30+09:00`
    ///
    /// # Arguments
    ///
    /// * `time` - The time, in RFC 3339
    fn ms(time: &str) -> u64 {
        let at: Timestamp = time.parse().expect("a time with its offset");
        u64::try_from(at.as_millisecond()).expect("a time after the epoch")
    }

    /// A query by a unit in a zone over a window of days
    ///
    /// # Arguments
    ///
    /// * `by` - What each cell spans
    /// * `tz` - The time zone's name
    /// * `from` - The first day
    /// * `to` - The last day
    fn query(by: CountBy, tz: &str, from: &str, to: &str) -> CountsQuery {
        CountsQuery {
            by: Some(by),
            tz: Some(tz.to_string()),
            from: Some(from.to_string()),
            to: Some(to.to_string()),
        }
    }

    /// Each cell's day and count, oldest first
    ///
    /// # Arguments
    ///
    /// * `cells` - The cells
    fn told(cells: &[ActivityCell]) -> Vec<(&str, u64)> {
        cells
            .iter()
            .map(|cell| (cell.day.as_str(), cell.count))
            .collect()
    }

    /// Counting by day or by hour in a time zone counts each node a write changed, puts a write
    /// just after local midnight in the new day, and bends the hours a change of clocks skips or
    /// repeats
    #[test]
    fn counting_by_day_and_by_hour_in_a_time_zone_counts_node_changes() -> Result<(), BadCounts> {
        // three writes of 1, 2 and 3 nodes, the second just after Tokyo's midnight, which is
        // still the day before in UTC, and one more from before the window
        let writes = [
            (ms("2026-06-01T23:59:00+09:00"), 1),
            (ms("2026-06-02T00:00:30+09:00"), 2),
            (ms("2026-06-02T12:00:00+09:00"), 3),
            (ms("2026-05-31T12:00:00+09:00"), 7),
        ];
        let count = |query: CountsQuery| -> Result<Window, BadCounts> {
            let mut window = Window::new(&query, 0)?;
            for (at, nodes) in writes {
                window.count(at, nodes);
            }
            Ok(window)
        };
        // in Tokyo the second lands on the new day with the third
        let tokyo = count(query(
            CountBy::Day,
            "Asia/Tokyo",
            "2026-06-01",
            "2026-06-02",
        ))?;
        assert_eq!(told(&tokyo.cells), [("2026-06-01", 1), ("2026-06-02", 5)]);
        assert_eq!(tokyo.cells[0].start, ms("2026-06-01T00:00:00+09:00"));
        assert_eq!(tokyo.cells[1].end, ms("2026-06-03T00:00:00+09:00"));
        assert_eq!(tokyo.cells[1].weekday, 2);
        // in UTC it is still the first day's
        let utc = count(query(CountBy::Day, "UTC", "2026-06-01", "2026-06-02"))?;
        assert_eq!(told(&utc.cells), [("2026-06-01", 3), ("2026-06-02", 3)]);
        // by hour, Tokyo's second is in the new day's first hour, its third at noon
        let hours = count(query(
            CountBy::Hour,
            "Asia/Tokyo",
            "2026-06-02",
            "2026-06-02",
        ))?;
        assert_eq!(hours.cells.len(), 24);
        let counted: Vec<(Option<u8>, u64)> = hours
            .cells
            .iter()
            .filter(|cell| cell.count > 0)
            .map(|cell| (cell.hour, cell.count))
            .collect();
        assert_eq!(counted, [(Some(0), 2), (Some(12), 3)]);
        // New York skips 02:00 on 2026-03-08: that hour spans nothing, the day 23 hours
        let spring = Window::new(
            &query(
                CountBy::Hour,
                "America/New_York",
                "2026-03-08",
                "2026-03-08",
            ),
            0,
        )?;
        let spans: Vec<u64> = spring.cells.iter().map(|c| c.end - c.start).collect();
        assert_eq!(spans[1..4], [HOUR_MS, 0, HOUR_MS]);
        assert_eq!(spans.iter().sum::<u64>(), 23 * HOUR_MS);
        let mut spring = spring;
        spring.count(ms("2026-03-08T03:30:00-04:00"), 1);
        assert_eq!(spring.cells[2].count, 0);
        assert_eq!(spring.cells[3].count, 1);
        // and repeats 01:00 on 2026-11-01: that hour spans both, holding a write in each
        let mut fall = Window::new(
            &query(
                CountBy::Hour,
                "America/New_York",
                "2026-11-01",
                "2026-11-01",
            ),
            0,
        )?;
        let spans: Vec<u64> = fall.cells.iter().map(|c| c.end - c.start).collect();
        assert_eq!(spans[0..3], [HOUR_MS, 2 * HOUR_MS, HOUR_MS]);
        assert_eq!(spans.iter().sum::<u64>(), 25 * HOUR_MS);
        fall.count(ms("2026-11-01T01:30:00-04:00"), 1);
        fall.count(ms("2026-11-01T01:30:00-05:00"), 2);
        assert_eq!(fall.cells[1].count, 3);
        // a write after the window's end is counted in none
        fall.count(ms("2026-11-02T00:00:00-05:00"), 9);
        assert_eq!(fall.cells.iter().map(|c| c.count).sum::<u64>(), 3);
        Ok(())
    }

    /// The default windows end today in the zone counted in: 53 weeks from a Sunday by day, and
    /// 28 days of 24 hours by hour
    #[test]
    fn the_default_windows_end_today_in_the_zone() -> Result<(), BadCounts> {
        // a Sunday evening in UTC, already Monday in Kiritimati
        let now = ms("2026-11-29T19:33:46Z");
        let by_day = |tz: Option<&str>| CountsQuery {
            tz: tz.map(str::to_string),
            ..CountsQuery::default()
        };
        // by day in UTC: today a Sunday, so 52 weeks and a day, from a Sunday
        let utc = Window::new(&by_day(None), now)?.into_counts(now);
        assert_eq!((utc.tz.as_str(), utc.by), ("UTC", CountBy::Day));
        assert_eq!(
            (utc.from.as_str(), utc.to.as_str()),
            ("2025-11-30", "2026-11-29")
        );
        assert_eq!(utc.cells.len(), 52 * 7 + 1);
        assert_eq!(utc.cells[0].weekday, 0);
        // in Kiritimati today is Monday, so one day more, from the same Sunday
        let line = Window::new(&by_day(Some("Pacific/Kiritimati")), now)?.into_counts(now);
        assert_eq!(
            (line.from.as_str(), line.to.as_str()),
            ("2025-11-30", "2026-11-30")
        );
        assert_eq!(line.cells.len(), 52 * 7 + 2);
        assert!(line.cells.iter().all(|cell| cell.hour.is_none()));
        // by hour: 28 days ending today, each 24 hours in order
        let hourly = CountsQuery {
            by: Some(CountBy::Hour),
            ..CountsQuery::default()
        };
        let hours = Window::new(&hourly, now)?.into_counts(now);
        assert_eq!(
            (hours.from.as_str(), hours.to.as_str()),
            ("2026-11-02", "2026-11-29")
        );
        assert_eq!(hours.cells.len(), 28 * 24);
        let last = hours.cells.last().expect("a last hour");
        assert_eq!((last.day.as_str(), last.hour), ("2026-11-29", Some(23)));
        assert!(
            hours
                .cells
                .windows(2)
                .all(|pair| pair[0].end == pair[1].start && pair[0].start < pair[1].start)
        );
        Ok(())
    }

    /// A zone reef doesn't know, a day that isn't one, and a window running backwards or past
    /// its cap are each refused, saying which
    #[test]
    fn a_query_that_cant_be_counted_is_refused() {
        let refused = |query: CountsQuery| -> String {
            Window::new(&query, 0)
                .expect_err("the query was counted")
                .to_string()
        };
        let zone = refused(query(
            CountBy::Day,
            "Mars/Olympus",
            "2026-01-01",
            "2026-01-02",
        ));
        assert!(zone.contains("no time zone"), "{zone}");
        let day = refused(query(CountBy::Day, "UTC", "2026-13-01", "2026-12-01"));
        assert!(day.contains("isn't a day"), "{day}");
        let backwards = refused(query(CountBy::Day, "UTC", "2026-01-02", "2026-01-01"));
        assert!(backwards.contains("before its first"), "{backwards}");
        // one day past each cap is too long, and the cap itself isn't
        let long = refused(query(CountBy::Day, "UTC", "2023-01-01", "2026-01-06"));
        assert!(
            long.contains(&format!("at most {DAYS_BY_DAY_MAX} days")),
            "{long}"
        );
        let hourly = refused(query(CountBy::Hour, "UTC", "2026-01-01", "2026-04-11"));
        assert!(
            hourly.contains(&format!("at most {DAYS_BY_HOUR_MAX} days")),
            "{hourly}"
        );
        let most = Window::new(&query(CountBy::Hour, "UTC", "2026-01-01", "2026-04-10"), 0)
            .expect("the cap's own window is counted");
        assert_eq!(most.cells.len(), DAYS_BY_HOUR_MAX * 24);
    }

    /// A span of days in a zone runs from its first day's start to where the day after its last
    /// starts, an end left out runs to the first or past the last write, and one that ends before
    /// it starts is refused
    #[test]
    fn a_span_of_days_runs_from_its_first_days_start_to_past_its_last() -> Result<(), BadCounts> {
        // one day in Tokyo starts and ends at its own midnights
        let tokyo = days_span(Some("Asia/Tokyo"), Some("2026-06-02"), Some("2026-06-02"))?;
        assert_eq!(
            tokyo,
            ms("2026-06-02T00:00:00+09:00")..ms("2026-06-03T00:00:00+09:00")
        );
        // two days in UTC, its zone when none is named
        let utc = days_span(None, Some("2026-06-01"), Some("2026-06-02"))?;
        assert_eq!(utc, ms("2026-06-01T00:00:00Z")..ms("2026-06-03T00:00:00Z"));
        // an end left out runs to the first write, or past the newest
        let since = days_span(None, Some("2026-06-01"), None)?;
        assert_eq!(since, ms("2026-06-01T00:00:00Z")..u64::MAX);
        let until = days_span(None, None, Some("2026-06-01"))?;
        assert_eq!(until, 0..ms("2026-06-02T00:00:00Z"));
        assert_eq!(days_span(None, None, None)?, 0..u64::MAX);
        // a span backwards, a day that isn't one and a zone reef doesn't know are refused
        let refused = |result: Result<_, BadCounts>| result.expect_err("refused").0;
        assert!(
            refused(days_span(None, Some("2026-06-02"), Some("2026-06-01"))).contains("before")
        );
        assert!(refused(days_span(None, Some("2026-13-01"), None)).contains("isn't a day"));
        assert!(refused(days_span(Some("Mars/Olympus"), None, None)).contains("no time zone"));
        Ok(())
    }
}
