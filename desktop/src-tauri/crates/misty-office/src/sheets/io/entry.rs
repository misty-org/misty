#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Bool,
    Grouped,
    Percent,
    Currency,
    Scientific,
    Fraction,
    Date,
    Time,
    DateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub number: f64,
    pub boolean: Option<bool>,
    pub format: Option<String>,
    pub kind: Kind,
}

impl Entry {
    fn number(number: f64, format: Option<String>, kind: Kind) -> Option<Self> {
        number.is_finite().then_some(Self {
            number,
            boolean: None,
            format,
            kind,
        })
    }
}

pub fn parse(text: &str, now: f64) -> Option<Entry> {
    if text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") {
        let b = text.eq_ignore_ascii_case("TRUE");
        return Some(Entry {
            number: f64::from(u8::from(b)),
            boolean: Some(b),
            format: None,
            kind: Kind::Bool,
        });
    }
    if let Some(entry) = numeric(text) {
        return Some(entry);
    }
    if let Some(entry) = fraction(text) {
        return Some(entry);
    }
    date_time(text, now)
}

struct Core {
    value: f64,
    grouped: bool,
    decimals: bool,
    exponent: bool,
}

fn core(text: &str) -> Option<Core> {
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(at) => (&text[..at], Some(&text[at + 1..])),
        None => (text, None),
    };
    let (int, frac) = match mantissa.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (mantissa, None),
    };
    if !frac.is_none_or(|f| f.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let grouped = int.contains(',');
    let digits: String = if grouped {
        let mut groups = int.split(',');
        let first = groups.next()?;
        if first.is_empty() || first.len() > 3 || !first.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut all = first.to_owned();
        for g in groups {
            if g.len() != 3 || !g.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            all.push_str(g);
        }
        all
    } else {
        if !int.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        int.to_owned()
    };
    if digits.is_empty() && frac.is_none_or(str::is_empty) {
        return None;
    }
    if let Some(e) = exponent {
        let body = e.strip_prefix(['+', '-']).unwrap_or(e);
        if grouped || body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let mut normal = digits;
    if let Some(f) = frac {
        normal.push('.');
        normal.push_str(f);
    }
    if let Some(e) = exponent {
        normal.push('e');
        normal.push_str(e);
    }
    let value: f64 = normal.parse().ok()?;
    Some(Core {
        value,
        grouped,
        decimals: frac.is_some(),
        exponent: exponent.is_some(),
    })
}

const GROUPED: [&str; 2] = ["#,##0", "#,##0.00"];
const PERCENT: [&str; 2] = ["0%", "0.00%"];
const CURRENCY: [&str; 2] = ["\"$\"#,##0", "\"$\"#,##0.00"];
const SCIENTIFIC: &str = "0.00E+00";

fn numeric(text: &str) -> Option<Entry> {
    let mut rest = text;
    let mut negative = false;
    let mut paren = false;
    if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        paren = true;
        negative = true;
        rest = inner;
    }
    let sign = |rest: &mut &str| -> bool {
        if let Some(r) = rest.strip_prefix('-') {
            *rest = r;
            true
        } else if let Some(r) = rest.strip_prefix('+') {
            *rest = r;
            true
        } else {
            false
        }
    };
    let before = rest.starts_with('-');
    let signed_before = sign(&mut rest);
    let currency = if let Some(r) = rest.strip_prefix('$') {
        rest = r;
        true
    } else {
        false
    };
    let mut signed_after = false;
    let mut after_negative = false;
    if currency && !signed_before {
        after_negative = rest.starts_with('-');
        signed_after = sign(&mut rest);
    }
    if paren && (signed_before || signed_after) {
        return None;
    }
    if before || after_negative {
        negative = true;
    }
    let percent = if let Some(r) = rest.strip_suffix('%') {
        rest = r;
        true
    } else {
        false
    };
    if currency && percent {
        return None;
    }
    let core = core(rest)?;
    if core.exponent && (currency || percent || paren) {
        return None;
    }
    let mut value = if negative { -core.value } else { core.value };
    let pick = |pair: [&str; 2]| Some(pair[usize::from(core.decimals)].to_owned());
    let (format, kind) = if currency {
        (pick(CURRENCY), Kind::Currency)
    } else if percent {
        value /= 100.0;
        (pick(PERCENT), Kind::Percent)
    } else if core.exponent {
        (Some(SCIENTIFIC.to_owned()), Kind::Scientific)
    } else if core.grouped {
        (pick(GROUPED), Kind::Grouped)
    } else if paren {
        (None, Kind::Plain)
    } else {
        return None;
    };
    Entry::number(value, format, kind)
}

fn fraction(text: &str) -> Option<Entry> {
    let (negative, body) = match text.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, frac) = body.split_once(' ')?;
    let (num, den) = frac.split_once('/')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(num) || !digits(den) {
        return None;
    }
    let den_value: f64 = den.parse().ok()?;
    if den_value == 0.0 {
        return None;
    }
    let width = den.trim_start_matches('0').len();
    if width == 0 || width > 3 {
        return None;
    }
    let value = whole.parse::<f64>().ok()? + num.parse::<f64>().ok()? / den_value;
    let format = match width {
        1 => Some("# ?/?".to_owned()),
        2 => Some("# ??/??".to_owned()),
        _ => None,
    };
    Entry::number(
        if negative { -value } else { value },
        format,
        Kind::Fraction,
    )
}

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn month_name(token: &str) -> Option<u32> {
    let lower = token.to_ascii_lowercase();
    MONTHS
        .iter()
        .position(|m| lower == *m || (lower.len() == 3 && m.starts_with(lower.as_str())))
        .map(|i| i as u32 + 1)
}

fn all_digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
}

fn year(s: &str) -> Option<i32> {
    let n: i32 = s.parse().ok()?;
    match s.len() {
        1 | 2 => Some(if n < 30 { 2000 + n } else { 1900 + n }),
        4 => Some(n),
        _ => None,
    }
}

fn serial(year: i32, month: u32, day: u32) -> Option<f64> {
    if !(1900..=9999).contains(&year) {
        return None;
    }
    let iso = format!("{year:04}-{month:02}-{day:02}");
    crate::sheets::io::parse_iso_datetime(&iso).map(|(s, _)| s)
}

fn current_year(now: f64) -> Option<i32> {
    if !now.is_finite() || now < 1.0 {
        return None;
    }
    let day = now.floor();
    let mut y = 1900 + (day / 365.2425) as i32;
    while y > 1900 && serial(y, 1, 1).is_none_or(|s| s > day) {
        y -= 1;
    }
    while serial(y + 1, 1, 1).is_some_and(|s| s <= day) {
        y += 1;
    }
    (1900..=9999).contains(&y).then_some(y)
}

fn days_in(year: i32, month: u32) -> u32 {
    (28..=31)
        .rev()
        .find(|&d| serial(year, month, d).is_some())
        .unwrap_or(0)
}

fn month_and_number(month: u32, n: &str, now: f64) -> Option<(f64, &'static str)> {
    if !all_digits(n, 4) || !(1..=12).contains(&month) {
        return None;
    }
    let value: u32 = n.parse().ok()?;
    if n.len() <= 2 && (1..=31).contains(&value) {
        if let Some(y) = current_year(now) {
            if value <= days_in(y, month) {
                return Some((serial(y, month, value)?, "d-mmm"));
            }
        } else {
            return None;
        }
    }
    Some((serial(year(n)?, month, 1)?, "mmm-yy"))
}

fn date(text: &str, now: f64) -> Option<(f64, &'static str)> {
    for sep in ['/', '-'] {
        if !text.contains(sep) {
            continue;
        }
        let parts: Vec<&str> = text.split(sep).collect();
        if !parts.iter().all(|p| all_digits(p, 4)) {
            break;
        }
        return match parts.as_slice() {
            [y, m, d] if y.len() == 4 => {
                let iso = sep == '-' && m.len() == 2 && d.len() == 2;
                if iso || m.len() > 2 || d.len() > 2 {
                    return None;
                }
                Some((
                    serial(year(y)?, m.parse().ok()?, d.parse().ok()?)?,
                    "m/d/yyyy",
                ))
            }
            [m, d, y] if m.len() <= 2 && d.len() <= 2 => Some((
                serial(year(y)?, m.parse().ok()?, d.parse().ok()?)?,
                "m/d/yyyy",
            )),
            [m, n] if m.len() <= 2 => month_and_number(m.parse().ok()?, n, now),
            _ => None,
        };
    }

    if !text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | ','))
    {
        return None;
    }
    let tokens: Vec<&str> = text
        .split([' ', '-', ','])
        .filter(|t| !t.is_empty())
        .collect();
    let at = tokens.iter().position(|t| month_name(t).is_some())?;
    let month = month_name(tokens[at])?;
    let day = |s: &str| all_digits(s, 2).then(|| s.parse::<u32>().ok()).flatten();
    match (at, tokens.len()) {
        (1, 3) => Some((
            serial(year(tokens[2])?, month, day(tokens[0])?)?,
            "d-mmm-yy",
        )),
        (0, 3) => Some((
            serial(year(tokens[2])?, month, day(tokens[1])?)?,
            "d-mmm-yy",
        )),
        (1, 2) => {
            let y = current_year(now)?;
            Some((serial(y, month, day(tokens[0])?)?, "d-mmm"))
        }
        (0, 2) => month_and_number(month, tokens[1], now),
        _ => None,
    }
}

struct Clock {
    fraction: f64,
    seconds: bool,
    tenths: bool,
    twelve_hour: bool,
    elapsed: bool,
}

fn time(text: &str) -> Option<Clock> {
    let upper = text.to_ascii_uppercase();
    let (body, meridiem) = if let Some(b) = upper.strip_suffix("AM") {
        (b.trim_end(), Some(false))
    } else if let Some(b) = upper.strip_suffix("PM") {
        (b.trim_end(), Some(true))
    } else {
        (upper.as_str(), None)
    };
    let mut parts = body.split(':');
    let hours = parts.next()?;
    let minutes = parts.next();
    let seconds = parts.next();
    if parts.next().is_some() {
        return None;
    }
    if minutes.is_none() && meridiem.is_none() {
        return None;
    }
    let field = |s: Option<&str>| -> Option<u32> {
        match s {
            None => Some(0),
            Some(s) if all_digits(s, 2) => s.parse().ok().filter(|&v| v < 60),
            Some(_) => None,
        }
    };
    if !all_digits(hours, 4) {
        return None;
    }
    let mut h: u32 = hours.parse().ok()?;
    let m = field(minutes)?;
    let (whole, tenths) = match seconds.map(|s| s.split_once('.')) {
        Some(Some((w, f))) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => {
            (Some(w), Some(f))
        }
        Some(Some(_)) => return None,
        Some(None) => (seconds, None),
        None => (None, None),
    };
    let s = f64::from(field(whole)?)
        + match tenths {
            Some(f) => format!("0.{f}").parse::<f64>().ok()?,
            None => 0.0,
        };
    match meridiem {
        Some(pm) => {
            if h > 12 {
                return None;
            }
            h %= 12;
            if pm {
                h += 12;
            }
        }
        None if hours.len() > 2 && h < 24 => return None,
        None => {}
    }
    let fraction = (f64::from(h) * 3600.0 + f64::from(m) * 60.0 + s) / 86400.0;
    Some(Clock {
        fraction,
        seconds: seconds.is_some(),
        tenths: tenths.is_some(),
        twelve_hour: meridiem.is_some(),
        elapsed: h >= 24,
    })
}

fn time_format(clock: &Clock) -> &'static str {
    match (clock.seconds, clock.tenths, clock.twelve_hour) {
        (false, _, false) => "h:mm",
        (true, false, false) => "h:mm:ss",
        (true, true, false) => "mm:ss.0",
        (false, _, true) => "h:mm AM/PM",
        (true, false, true) => "h:mm:ss AM/PM",
        (true, true, true) => "h:mm:ss.0 AM/PM",
    }
}

fn date_then_time(text: &str, now: f64) -> Option<(f64, Clock)> {
    let iso_date = |d: &str| {
        crate::sheets::io::parse_iso_datetime(text)
            .is_none()
            .then(|| crate::sheets::io::parse_iso_datetime(d))
            .flatten()
            .filter(|(_, code)| *code == "yyyy-mm-dd")
            .map(|(day, _)| day)
    };
    for (at, _) in text.match_indices(' ') {
        let (d, t) = (&text[..at], text[at + 1..].trim_start());
        let Some(clock) = time(t) else {
            continue;
        };
        if clock.elapsed {
            continue;
        }
        let d = d.trim_end();
        let Some(day) = date(d, now).map(|(day, _)| day).or_else(|| iso_date(d)) else {
            continue;
        };
        return Some((day, clock));
    }
    None
}

fn date_time(text: &str, now: f64) -> Option<Entry> {
    if let Some(clock) = time(text) {
        let format = if clock.elapsed {
            "[h]:mm:ss"
        } else {
            time_format(&clock)
        };
        return Entry::number(clock.fraction, Some(format.to_owned()), Kind::Time);
    }
    if let Some((serial, format)) = date(text, now) {
        return Entry::number(serial, Some(format.to_owned()), Kind::Date);
    }
    let (day, clock) = date_then_time(text, now)?;
    let format = format!("m/d/yyyy {}", time_format(&clock));
    Entry::number(day + clock.fraction, Some(format), Kind::DateTime)
}

pub fn value_of(text: &str, now: f64) -> Option<(f64, Kind)> {
    let text = text.trim();
    if let Some(entry) = parse(text, now) {
        return entry
            .boolean
            .is_none()
            .then_some((entry.number, entry.kind));
    }
    if let Some((serial, code)) = crate::sheets::io::parse_iso_datetime(text) {
        let kind = match (code.starts_with("yyyy"), code.contains("hh")) {
            (true, true) => Kind::DateTime,
            (true, false) => Kind::Date,
            (false, _) => Kind::Time,
        };
        return Some((serial, kind));
    }
    plain_decimal(text).map(|n| (n, Kind::Plain))
}

pub fn date_and_time_of(text: &str, now: f64) -> Option<(Option<f64>, Option<f64>)> {
    let text = text.trim();
    let (serial, kind) = value_of(text, now)?;
    match kind {
        Kind::Date => Some((Some(serial), None)),
        Kind::Time => Some((None, Some(serial))),
        Kind::DateTime => {
            if let Some((day, clock)) = date_then_time(text, now) {
                return Some((Some(day), Some(clock.fraction)));
            }
            let (d, t) = text.split_once(['T', ' '])?;
            let day = crate::sheets::io::parse_iso_datetime(d)?.0;
            let fraction = crate::sheets::io::parse_iso_datetime(t)?.0;
            Some((Some(day), Some(fraction)))
        }
        _ => None,
    }
}

fn plain_decimal(text: &str) -> Option<f64> {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let mut points = 0;
    let mut digits = 0;
    for b in body.bytes() {
        match b {
            b'0'..=b'9' => digits += 1,
            b'.' => points += 1,
            _ => return None,
        }
    }
    if digits == 0 || points > 1 {
        return None;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_reads_what_typing_reads() {
        assert_eq!(value_of("1,234", 0.0), Some((1234.0, Kind::Grouped)));
        assert_eq!(value_of(" 42 ", 0.0), Some((42.0, Kind::Plain)));
        assert_eq!(value_of("007", 0.0), Some((7.0, Kind::Plain)));
        assert_eq!(value_of("2026-12-31", 0.0), Some((46387.0, Kind::Date)));
        assert_eq!(value_of("12/31/2026", 0.0), Some((46387.0, Kind::Date)));
        assert_eq!(value_of("13:30", 0.0), Some((13.5 / 24.0, Kind::Time)));
        for text in [
            "TRUE",
            "inf",
            "-infinity",
            "NaN",
            "1e400",
            "",
            ".",
            "+",
            "1.2.3",
        ] {
            assert_eq!(value_of(text, 0.0), None, "{text:?}");
        }
    }

    #[test]
    fn typing_reads_an_unpadded_iso_date() {
        let e = parse("2024-5-7", 0.0).expect("2024-5-7 is a date");
        assert_eq!((e.number, e.kind), (45419.0, Kind::Date));
        assert_eq!(parse("2024-05-07", 0.0), None);
        assert_eq!(parse("2024-05-07 13:30", 0.0), None);
        let e = parse("2024-05-07 1:30 PM", 0.0).expect("a date and a time");
        assert_eq!((e.number, e.kind), (45419.0 + 13.5 / 24.0, Kind::DateTime));
        let e = parse("2024-5-7 1:30 PM", 0.0).expect("a date and a time");
        assert_eq!((e.number, e.kind), (45419.0 + 13.5 / 24.0, Kind::DateTime));
    }

    #[test]
    fn typing_reads_fractional_seconds() {
        let e = parse("13:30:15.5", 0.0).expect("13:30:15.5 is a time");
        assert_eq!(e.number, (13.0 * 3600.0 + 30.0 * 60.0 + 15.5) / 86400.0);
        assert_eq!(e.format.as_deref(), Some("mm:ss.0"));
        for text in ["13:30:15.", "13:30:15.5.5", "13:30.5", "13:30:59.99999x"] {
            assert_eq!(parse(text, 0.0), None, "{text:?}");
        }
    }

    #[test]
    fn date_and_time_halves_are_read_apart() {
        let alone = date_and_time_of("6:01", 0.0).unwrap();
        assert_eq!(alone.0, None);
        let both = date_and_time_of("5/17/2024 6:01", 0.0).unwrap();
        assert_eq!(both, (Some(45429.0), alone.1));
        let iso = date_and_time_of("2024-05-17 06:01", 0.0).unwrap();
        assert_eq!(iso, both);
        assert_eq!(date_and_time_of("5", 0.0), None);
        assert_eq!(date_and_time_of("1,234", 0.0), None);
    }

    #[test]
    fn current_year_inverts_the_serial() {
        assert_eq!(current_year(46309.0), Some(2026));
        assert_eq!(current_year(46023.0), Some(2026));
        assert_eq!(current_year(46022.0), Some(2025));
        assert_eq!(current_year(1.0), Some(1900));
        assert_eq!(current_year(0.0), None);
    }

    #[test]
    fn a_plain_decimal_is_left_to_the_caller() {
        for text in ["42", "-0.5", "+3", ".5", "007"] {
            assert_eq!(parse(text, 46309.0), None, "{text:?}");
        }
    }
}
