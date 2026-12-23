//! Five-field cron expressions, read in the schedule's own time zone.

use jiff::{civil::Weekday, tz::TimeZone, Timestamp, Zoned};

const MINUTE_MS: u64 = 60_000;
/// A host that was off for longer than this doesn't look for older missed times.
const LOOK_BACK_MS: u64 = 24 * 60 * MINUTE_MS;

fn field_matches(field: &str, value: u32, min: u32, max: u32) -> bool {
    field.split(',').any(|part| {
        let (range, step) = match part.trim().split_once('/') {
            Some((range, step)) => match step.parse::<u32>() {
                Ok(step) if step > 0 => (range, step),
                _ => return false,
            },
            None => (part.trim(), 1),
        };
        let (start, end) = match range.split_once('-') {
            _ if range == "*" => (min, max),
            Some((start, end)) => match (start.parse(), end.parse()) {
                (Ok(start), Ok(end)) => (start, end),
                _ => return false,
            },
            None => match range.parse() {
                Ok(only) => (only, if step > 1 { max } else { only }),
                Err(_) => return false,
            },
        };
        (start..=end).contains(&value) && (value - start) % step == 0
    })
}

fn field_is_valid(field: &str, min: u32, max: u32) -> bool {
    field
        .split(',')
        .all(|part| (min..=max).any(|value| field_matches(part, value, min, max)))
}

/// Minute, hour, day of the month, month, day of the week (0 or 7 is Sunday).
const LIMITS: [(u32, u32); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];

pub(crate) fn check(cron: &str, timezone: &str) -> Result<(), String> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    if fields.len() != LIMITS.len()
        || !fields
            .iter()
            .zip(LIMITS)
            .all(|(field, (min, max))| field_is_valid(field, min, max))
    {
        return Err(format!(
            "\"{cron}\" isn't a schedule. Use five fields, for example 0 9 * * 1-5."
        ));
    }
    zone(timezone).map(|_| ())
}

fn zone(name: &str) -> Result<TimeZone, String> {
    if name.is_empty() || name == "UTC" {
        return Ok(TimeZone::UTC);
    }
    TimeZone::get(name).map_err(|_| format!("Misty doesn't know the time zone \"{name}\"."))
}

fn matches(fields: &[&str], at: &Zoned) -> bool {
    let number = |value: i8| u32::try_from(value).unwrap_or(0);
    let weekday = match at.weekday() {
        Weekday::Sunday => 0,
        day => number(day.to_monday_one_offset()),
    };
    let on_weekday = field_matches(fields[4], weekday, 0, 7)
        || (weekday == 0 && field_matches(fields[4], 7, 0, 7));
    let on_day = field_matches(fields[2], number(at.day()), 1, 31);
    // As in cron, naming both a day of the month and a weekday means either of them.
    let day = if fields[2] != "*" && fields[4] != "*" {
        on_day || on_weekday
    } else {
        on_day && on_weekday
    };
    field_matches(fields[0], number(at.minute()), 0, 59)
        && field_matches(fields[1], number(at.hour()), 0, 23)
        && field_matches(fields[3], number(at.month()), 1, 12)
        && day
}

/// Every minute the schedule names after `from_ms`, up to and including `now_ms`.
pub(crate) fn due(cron: &str, timezone: &str, from_ms: u64, now_ms: u64) -> Vec<u64> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    let Ok(zone) = zone(timezone) else {
        return Vec::new();
    };
    if fields.len() != LIMITS.len() {
        return Vec::new();
    }
    let last = now_ms / MINUTE_MS;
    let first = (from_ms / MINUTE_MS + 1).max(last.saturating_sub(LOOK_BACK_MS / MINUTE_MS));
    (first..=last)
        .map(|minute| minute * MINUTE_MS)
        .filter(|ms| {
            i64::try_from(*ms)
                .ok()
                .and_then(|ms| Timestamp::from_millisecond(ms).ok())
                .is_some_and(|at| matches(&fields, &at.to_zoned(zone.clone())))
        })
        .collect()
}

pub(crate) fn iso(ms: u64) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(|ms| Timestamp::from_millisecond(ms).ok())
        .map(|at| at.to_string())
        .unwrap_or_default()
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
    fn weekdays_steps_ranges_and_either_kind_of_day() {
        let sunday = ("2026-07-05T00:00:00Z", "2026-07-05T23:59:00Z");
        assert!(times("0 9 * * 1-5", "UTC", sunday.0, sunday.1).is_empty());
        assert_eq!(times("0 9 * * 7", "UTC", sunday.0, sunday.1).len(), 1);
        assert_eq!(times("0 9 5 * 1", "UTC", sunday.0, sunday.1).len(), 1);
        assert_eq!(times("0 8-18/5 * * *", "UTC", sunday.0, sunday.1).len(), 3);
        assert_eq!(times("*/20 1 * * *", "UTC", sunday.0, sunday.1).len(), 3);
    }

    #[test]
    fn the_minute_already_looked_at_is_not_due_again() {
        let nine = "2026-07-06T09:00:00Z";
        assert!(times("0 9 * * *", "UTC", nine, "2026-07-06T09:00:59Z").is_empty());
    }

    #[test]
    fn a_wrong_schedule_or_zone_is_refused() {
        assert!(check("0 9 * * 1-5", "Europe/Madrid").is_ok());
        for bad in ["", "0 9 * *", "61 * * * *", "0 9 * * mon", "*/0 * * * *"] {
            assert!(check(bad, "UTC").is_err(), "{bad}");
        }
        assert!(check("0 9 * * *", "Mars/Base").is_err());
    }
}
