//! Five-field cron expressions + shorthands (`@hourly`, `@daily`, `@weekly`, `@monthly`),
//! evaluated in the schedule's IANA time zone via `jiff` with proper DST handling
//! (skipped spring-forward hour runs once immediately after the gap; repeated fall-back
//! hour runs once), impossible date rejection (e.g. Feb 31), and arbitrary-downtime
//! `next_time` / `last_missed_time` calculation (Milestone 9).

use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::{AmbiguousOffset, Disambiguation, TimeZone};
use jiff::Timestamp;

#[cfg(test)]
const MINUTE_MS: u64 = 60_000;
/// Maximum years scanned ahead for `next_time` (covers leap years cleanly).
const MAX_SCAN_DAYS: i64 = 366 * 8;

/// Normalized 5-field representation of a cron expression.
struct ParsedCron {
    minutes: [bool; 60],
    hours: [bool; 24],
    days: [bool; 32],    // 1..=31
    months: [bool; 13],  // 1..=12
    weekdays: [bool; 7], // 0 = Sunday .. 6 = Saturday
    dom_wildcard: bool,
    dow_wildcard: bool,
}

fn expand_shorthand(raw: &str) -> &str {
    match raw.trim() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    }
}

fn parse_field(field: &str, min: u32, max: u32) -> Result<Vec<u32>, String> {
    if field.trim().is_empty() {
        return Err("empty cron field".into());
    }
    let mut values = Vec::new();
    for part in field.split(',') {
        let part = part.trim();
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => {
                let step = s.parse::<u32>().map_err(|_| format!("bad step '{s}'"))?;
                if step == 0 {
                    return Err("step must be >= 1".into());
                }
                (r.trim(), step)
            }
            None => (part, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            let start = a.parse::<u32>().map_err(|_| format!("bad start '{a}'"))?;
            let end = b.parse::<u32>().map_err(|_| format!("bad end '{b}'"))?;
            if start < min || end > max || start > end {
                return Err(format!("range {start}-{end} outside {min}..={max}"));
            }
            (start, end)
        } else {
            let only = range
                .parse::<u32>()
                .map_err(|_| format!("bad value '{range}'"))?;
            if only < min || only > max {
                return Err(format!("value {only} outside {min}..={max}"));
            }
            (only, if step > 1 { max } else { only })
        };
        let mut cur = start;
        while cur <= end {
            values.push(cur);
            match cur.checked_add(step) {
                Some(next) => cur = next,
                None => break,
            }
        }
    }
    if values.is_empty() {
        return Err(format!("field '{field}' matched no values"));
    }
    Ok(values)
}

fn max_days_in_month(month: u32) -> u32 {
    match month {
        2 => 29,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn parse_cron(cron: &str) -> Result<ParsedCron, String> {
    let expanded = expand_shorthand(cron);
    let fields: Vec<&str> = expanded.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(format!(
            "\"{cron}\" isn't a schedule. Use five fields (for example 0 9 * * 1-5) or @hourly/@daily/@weekly/@monthly."
        ));
    }
    let minutes_vec = parse_field(fields[0], 0, 59)?;
    let hours_vec = parse_field(fields[1], 0, 23)?;
    let days_vec = parse_field(fields[2], 1, 31)?;
    let months_vec = parse_field(fields[3], 1, 12)?;
    let weekdays_vec = parse_field(fields[4], 0, 7)?;

    let dom_wildcard = fields[2].trim() == "*";
    let dow_wildcard = fields[4].trim() == "*";

    // Reject impossible calendar dates (e.g. Feb 30/31, Apr 31, Jun 31, Sep 31, Nov 31)
    // when day-of-month is constrained and weekday is not rescuing it.
    if !dom_wildcard && dow_wildcard {
        let possible = months_vec.iter().any(|&m| {
            let cap = max_days_in_month(m);
            days_vec.iter().any(|&d| d <= cap)
        });
        if !possible {
            return Err(format!(
                "\"{cron}\" names a calendar date that never occurs."
            ));
        }
    }

    let mut parsed = ParsedCron {
        minutes: [false; 60],
        hours: [false; 24],
        days: [false; 32],
        months: [false; 13],
        weekdays: [false; 7],
        dom_wildcard,
        dow_wildcard,
    };
    for m in minutes_vec {
        parsed.minutes[m as usize] = true;
    }
    for h in hours_vec {
        parsed.hours[h as usize] = true;
    }
    for d in days_vec {
        parsed.days[d as usize] = true;
    }
    for mo in months_vec {
        parsed.months[mo as usize] = true;
    }
    for w in weekdays_vec {
        let idx = if w == 7 { 0 } else { w as usize };
        parsed.weekdays[idx] = true;
    }
    Ok(parsed)
}

fn zone(name: &str) -> Result<TimeZone, String> {
    if name.trim().is_empty() || name.trim() == "UTC" {
        return Ok(TimeZone::UTC);
    }
    TimeZone::get(name.trim()).map_err(|_| format!("Misty doesn't know the time zone \"{name}\"."))
}

impl ParsedCron {
    fn date_matches(&self, date: Date) -> bool {
        let month = date.month() as usize;
        if !self.months[month] {
            return false;
        }
        let day = date.day() as usize;
        let weekday = match date.weekday() {
            Weekday::Sunday => 0,
            other => other.to_monday_one_offset() as usize,
        };
        let on_dom = self.days[day];
        let on_dow = self.weekdays[weekday];
        if !self.dom_wildcard && !self.dow_wildcard {
            on_dom || on_dow
        } else {
            on_dom && on_dow
        }
    }

    /// Resolves all unique UTC trigger timestamps (in ms) for one civil calendar date
    /// in `tz`, handling DST transitions cleanly:
    /// - Repeated fall-back hour: `Disambiguation::Earlier` maps each civil (hour, min)
    ///   to its FIRST occurrence only (runs once, never twice).
    /// - Skipped spring-forward gap: `Disambiguation::Compatible` / gap detection maps any
    ///   skipped civil time to the first instant immediately after the gap, deduplicating
    ///   multiple skipped minutes if needed or running right after the gap.
    fn day_triggers_ms(&self, date: Date, tz: &TimeZone) -> Vec<u64> {
        if !self.date_matches(date) {
            return Vec::new();
        }
        let mut triggers = Vec::new();
        for hour in 0..24_u8 {
            if !self.hours[hour as usize] {
                continue;
            }
            for minute in 0..60_u8 {
                if !self.minutes[minute as usize] {
                    continue;
                }
                let dt = DateTime::new(
                    date.year(),
                    date.month(),
                    date.day(),
                    hour as i8,
                    minute as i8,
                    0,
                    0,
                )
                .expect("valid civil datetime");
                let amb = tz.to_ambiguous_zoned(dt);
                let zoned = if matches!(amb.offset(), AmbiguousOffset::Gap { .. }) {
                    // Spring-forward skipped hour: run immediately after the DST gap!
                    // Using `Disambiguation::Later` lands on the transition/after-gap instant.
                    let after_gap = tz
                        .to_ambiguous_zoned(dt)
                        .disambiguate(Disambiguation::Later)
                        .ok();
                    match after_gap {
                        Some(z) => {
                            // Snap to the exact transition instant (start of the post-gap hour)
                            // if the gap jumped forward (e.g. 02:30 -> 03:00).
                            if let Some(prev) = tz.preceding(z.timestamp()).next() {
                                prev.timestamp().to_zoned(tz.clone())
                            } else {
                                z
                            }
                        }
                        None => continue,
                    }
                } else {
                    // Unambiguous or fall-back repeated hour: pick the FIRST occurrence only!
                    match amb.disambiguate(Disambiguation::Earlier) {
                        Ok(z) => z,
                        Err(_) => continue,
                    }
                };
                if let Ok(ms) = u64::try_from(zoned.timestamp().as_millisecond()) {
                    triggers.push(ms);
                }
            }
        }
        triggers.sort_unstable();
        triggers.dedup();
        triggers
    }
}

pub(crate) fn check(cron: &str, timezone: &str) -> Result<(), String> {
    parse_cron(cron)?;
    zone(timezone).map(|_| ())
}

/// Computes the next scheduled execution timestamp (ms) strictly after `after_ms`.
pub(crate) fn next_time(cron: &str, timezone: &str, after_ms: u64) -> Option<u64> {
    let parsed = parse_cron(cron).ok()?;
    let tz = zone(timezone).ok()?;
    let start_ts = Timestamp::from_millisecond(i64::try_from(after_ms).ok()?).ok()?;
    let start_date = start_ts.to_zoned(tz.clone()).date();
    // Start one day earlier to catch edge cases around DST transitions near midnight.
    let mut date = start_date.yesterday().unwrap_or(start_date);
    for _ in 0..MAX_SCAN_DAYS {
        for ms in parsed.day_triggers_ms(date, &tz) {
            if ms > after_ms {
                return Some(ms);
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

/// Computes the most recent missed scheduled time `(last_missed_ms, total_missed_count)`
/// strictly after `since_ms` and at or before `now_ms`, across ARBITRARY downtime
/// (days, weeks, or months — NO 24-hour cap!).
pub(crate) fn last_missed_time(
    cron: &str,
    timezone: &str,
    since_ms: u64,
    now_ms: u64,
) -> Option<(u64, u32)> {
    if now_ms <= since_ms {
        return None;
    }
    let parsed = parse_cron(cron).ok()?;
    let tz = zone(timezone).ok()?;
    let since_ts = Timestamp::from_millisecond(i64::try_from(since_ms).ok()?).ok()?;
    let now_ts = Timestamp::from_millisecond(i64::try_from(now_ms).ok()?).ok()?;

    let start_date = since_ts
        .to_zoned(tz.clone())
        .date()
        .yesterday()
        .unwrap_or_else(|_| since_ts.to_zoned(tz.clone()).date());
    let end_date = now_ts
        .to_zoned(tz.clone())
        .date()
        .tomorrow()
        .unwrap_or_else(|_| now_ts.to_zoned(tz.clone()).date());

    let mut last_ms: Option<u64> = None;
    let mut count: u32 = 0;
    let mut date = start_date;
    let mut days_scanned = 0;
    while date <= end_date && days_scanned < MAX_SCAN_DAYS {
        for ms in parsed.day_triggers_ms(date, &tz) {
            if ms > since_ms && ms <= now_ms {
                last_ms = Some(last_ms.map_or(ms, |prev| prev.max(ms)));
                count = count.saturating_add(1);
            }
        }
        date = date.tomorrow().ok()?;
        days_scanned += 1;
    }
    last_ms.map(|ms| (ms, count))
}

/// Every minute the schedule names strictly after `from_ms`, up to and including `now_ms`
/// (preserving legacy API without the 24-hour cap).
#[cfg(test)]
pub(crate) fn due(cron: &str, timezone: &str, from_ms: u64, now_ms: u64) -> Vec<u64> {
    if now_ms <= from_ms {
        return Vec::new();
    }
    let Ok(parsed) = parse_cron(cron) else {
        return Vec::new();
    };
    let Ok(tz) = zone(timezone) else {
        return Vec::new();
    };
    let Some(from_ts) = i64::try_from(from_ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
    else {
        return Vec::new();
    };
    let Some(now_ts) = i64::try_from(now_ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
    else {
        return Vec::new();
    };
    let start_date = from_ts
        .to_zoned(tz.clone())
        .date()
        .yesterday()
        .unwrap_or_else(|_| from_ts.to_zoned(tz.clone()).date());
    let end_date = now_ts
        .to_zoned(tz.clone())
        .date()
        .tomorrow()
        .unwrap_or_else(|_| now_ts.to_zoned(tz.clone()).date());

    let mut out = Vec::new();
    let mut date = start_date;
    let mut days = 0;
    let from_min_floor = (from_ms / MINUTE_MS) * MINUTE_MS + MINUTE_MS - 1;
    while date <= end_date && days < MAX_SCAN_DAYS {
        for ms in parsed.day_triggers_ms(date, &tz) {
            if ms > from_min_floor && ms <= now_ms {
                out.push(ms);
            }
        }
        let Ok(next) = date.tomorrow() else { break };
        date = next;
        days += 1;
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub(crate) fn iso(ms: u64) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .map(|at| at.to_string())
        .unwrap_or_default()
}

pub(crate) fn parse_iso_ms(text: &str) -> Option<u64> {
    let ts: Timestamp = text.trim().parse().ok()?;
    u64::try_from(ts.as_millisecond()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> u64 {
        u64::try_from(text.parse::<Timestamp>().unwrap().as_millisecond()).unwrap()
    }

    fn times(cron: &str, zone: &str, from: &str, to: &str) -> Vec<String> {
        due(cron, zone, at(from), at(to))
            .into_iter()
            .map(iso)
            .collect()
    }

    #[test]
    fn nine_in_the_morning_means_nine_where_the_person_is() {
        let day = ("2026-07-06T00:00:00Z", "2026-07-06T23:59:00Z");
        assert_eq!(
            times("0 9 * * *", "UTC", day.0, day.1),
            ["2026-07-06T09:00:00Z"]
        );
        assert_eq!(
            times("0 9 * * *", "America/New_York", day.0, day.1),
            ["2026-07-06T13:00:00Z"]
        );
    }

    #[test]
    fn shorthands_weekdays_steps_ranges_and_either_kind_of_day() {
        assert!(check("@hourly", "UTC").is_ok());
        assert!(check("@daily", "America/New_York").is_ok());
        assert!(check("@weekly", "UTC").is_ok());
        assert!(check("@monthly", "UTC").is_ok());

        let sunday = ("2026-07-05T00:00:00Z", "2026-07-05T23:59:00Z");
        assert!(times("0 9 * * 1-5", "UTC", sunday.0, sunday.1).is_empty());
        assert_eq!(times("0 9 * * 7", "UTC", sunday.0, sunday.1).len(), 1);
        assert_eq!(times("0 9 5 * 1", "UTC", sunday.0, sunday.1).len(), 1);
        assert_eq!(times("0 8-18/5 * * *", "UTC", sunday.0, sunday.1).len(), 3);
        assert_eq!(times("*/20 1 * * *", "UTC", sunday.0, sunday.1).len(), 3);
    }

    #[test]
    fn impossible_dates_and_bad_zones_are_rejected() {
        assert!(check("0 9 * * 1-5", "Europe/Madrid").is_ok());
        for bad in [
            "",
            "0 9 * *",
            "61 * * * *",
            "0 9 * * mon",
            "*/0 * * * *",
            "0 9 31 2 *",
            "0 9 30 2 *",
            "0 9 31 4 *",
            "0 9 31 6 *",
        ] {
            assert!(check(bad, "UTC").is_err(), "{bad}");
        }
        assert!(check("0 9 29 2 *", "UTC").is_ok());
        assert!(check("0 9 * * *", "Mars/Base").is_err());
    }

    #[test]
    fn dst_spring_forward_runs_after_gap_and_fall_back_runs_once() {
        // 2026 US Spring Forward in America/New_York: 2026-03-08 02:00 jumps to 03:00 (EDT = UTC-4).
        // 02:30 local does not exist; it should fire once at 03:00 EDT = 07:00Z.
        let spring = times(
            "30 2 * * *",
            "America/New_York",
            "2026-03-08T05:00:00Z",
            "2026-03-08T10:00:00Z",
        );
        assert_eq!(spring, ["2026-03-08T07:00:00Z"]);

        // 2026 US Fall Back in America/New_York: 2026-11-01 01:30 occurs twice (05:30Z EDT and 06:30Z EST).
        // Must run ONCE at the first occurrence (05:30Z).
        let fall = times(
            "30 1 * * *",
            "America/New_York",
            "2026-11-01T04:00:00Z",
            "2026-11-01T09:00:00Z",
        );
        assert_eq!(fall, ["2026-11-01T05:30:00Z"]);
    }

    #[test]
    fn arbitrary_downtime_finds_last_missed_time_beyond_24_hours() {
        // Offline for 10 days -> should find the 10th day's 09:00 run and report 10 missed runs!
        let since = at("2026-07-01T10:00:00Z");
        let now = at("2026-07-11T12:00:00Z");
        let (last, count) = last_missed_time("0 9 * * *", "UTC", since, now).unwrap();
        assert_eq!(iso(last), "2026-07-11T09:00:00Z");
        assert_eq!(count, 10);

        let next = next_time("@daily", "UTC", now).unwrap();
        assert_eq!(iso(next), "2026-07-12T00:00:00Z");
    }
}
