use super::*;

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) const PHANTOM_LEAP_DAY: i64 = 60;

pub(crate) fn ymd_to_serial(y: i64, m: i64, d: i64) -> i64 {
    if (y, m, d) == (1900, 2, 29) {
        return PHANTOM_LEAP_DAY;
    }
    let serial = days_from_civil(y, m, d) + 25_569;
    if serial > PHANTOM_LEAP_DAY {
        serial
    } else {
        serial - 1
    }
}

pub(crate) fn serial_to_ymd(serial_days: i64) -> (i64, i64, i64) {
    if serial_days == PHANTOM_LEAP_DAY {
        return (1900, 2, 29);
    }
    let serial_days = if serial_days < PHANTOM_LEAP_DAY {
        serial_days + 1
    } else {
        serial_days
    };
    let mut z = serial_days - 25_569 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    z -= era * 146_097;
    let doe = z;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

pub(crate) fn days_in_month(y: i64, m: i64) -> i64 {
    let ny = y + (m - 1).div_euclid(12);
    let nm = (m - 1).rem_euclid(12) + 1;
    let next = if nm == 12 {
        ymd_to_serial(ny + 1, 1, 1)
    } else {
        ymd_to_serial(ny, nm + 1, 1)
    };
    next - ymd_to_serial(ny, nm, 1)
}

pub(crate) fn eval_date(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let mut year = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let month = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let day = match ev.eval_expr(sheet, &args[2]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    if (0..1900).contains(&year) {
        year += 1900;
    }
    let ny = year + (month - 1).div_euclid(12);
    let nm = (month - 1).rem_euclid(12) + 1;
    let serial = ymd_to_serial(ny, nm, 1) + (day - 1);
    if serial < 0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(serial as f64)
}

#[derive(Clone, Copy)]
pub(crate) enum DatePart {
    Year,
    Month,
    Day,
}

pub(crate) fn eval_date_part(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    part: DatePart,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let serial = match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => n.trunc() as i64,
        Err(e) => return Value::Error(e),
    };
    if serial < 0 {
        return Value::Error(ErrorValue::Num);
    }
    let (y, m, d) = serial_to_ymd(serial);
    let out = match part {
        DatePart::Year => y,
        DatePart::Month => m,
        DatePart::Day => d,
    };
    Value::Number(out as f64)
}

pub(crate) fn eval_weekday(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let serial = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n.trunc() as i64,
        Err(e) => return Value::Error(e),
    };
    let kind = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i64,
            Err(e) => return Value::Error(e),
        },
        None => 1,
    };
    if serial < 0 {
        return Value::Error(ErrorValue::Num);
    }
    let unix = serial - 25_569;
    let dow_sun0 = (unix + 4).rem_euclid(7);
    let out = match kind {
        1 => dow_sun0 + 1,
        2 => (dow_sun0 + 6).rem_euclid(7) + 1,
        3 => (dow_sun0 + 6).rem_euclid(7),
        _ => return Value::Error(ErrorValue::Num),
    };
    Value::Number(out as f64)
}

pub(crate) fn eval_edate(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    eomonth: bool,
) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let serial = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n.trunc() as i64,
        Err(e) => return Value::Error(e),
    };
    let months = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    if serial < 0 {
        return Value::Error(ErrorValue::Num);
    }
    let (y, m, d) = serial_to_ymd(serial);
    let total = m - 1 + months;
    let ny = y + total.div_euclid(12);
    let nm = total.rem_euclid(12) + 1;
    let last = days_in_month(ny, nm);
    let day = if eomonth { last } else { d.min(last) };
    let out = ymd_to_serial(ny, nm, day);
    if out < 0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number(out as f64)
}

pub(crate) fn eval_time(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let mut parts = [0.0f64; 3];
    for (i, slot) in parts.iter_mut().enumerate() {
        match ev.eval_expr(sheet, &args[i]).as_number() {
            Ok(v) => *slot = v.trunc(),
            Err(e) => return Value::Error(e),
        }
    }
    let seconds = parts[0] * 3600.0 + parts[1] * 60.0 + parts[2];
    if seconds < 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    Value::Number((seconds % 86_400.0) / 86_400.0)
}

pub(crate) fn eval_time_part(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    unit: f64,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let serial = match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    if serial < 0.0 {
        return Value::Error(ErrorValue::Num);
    }
    let seconds = ((serial - serial.floor()) * 86_400.0).round() as i64;
    let value = match unit as i64 {
        3600 => seconds / 3600,
        60 => (seconds / 60) % 60,
        _ => seconds % 60,
    };
    Value::Number(value as f64)
}

pub(crate) fn eval_days360(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let (start, end) = match pair_of_numbers(ev, sheet, &args[..2]) {
        Ok([a, b]) => (a, b),
        Err(e) => return e,
    };
    let european = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_bool() {
            Ok(b) => b,
            Err(e) => return Value::Error(e),
        },
        None => false,
    };
    let (y1, m1, mut d1) = serial_to_ymd(start.trunc() as i64);
    let (y2, m2, mut d2) = serial_to_ymd(end.trunc() as i64);
    if european {
        d1 = d1.min(30);
        d2 = d2.min(30);
    } else {
        if d1 == 31 {
            d1 = 30;
        }
        if d2 == 31 && d1 == 30 {
            d2 = 30;
        }
    }
    Value::Number(((y2 - y1) * 360 + (m2 - m1) * 30 + (d2 - d1)) as f64)
}

pub(crate) fn eval_datedif(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 3 {
        return Value::Error(ErrorValue::Value);
    }
    let (start, end) = match pair_of_numbers(ev, sheet, &args[..2]) {
        Ok([a, b]) => (a.trunc() as i64, b.trunc() as i64),
        Err(e) => return e,
    };
    let unit = match ev.eval_expr(sheet, &args[2]) {
        Value::Text(t) => t.to_ascii_uppercase(),
        Value::Error(e) => return Value::Error(e),
        _ => return Value::Error(ErrorValue::Value),
    };
    if end < start {
        return Value::Error(ErrorValue::Num);
    }
    let (y1, m1, d1) = serial_to_ymd(start);
    let (y2, m2, d2) = serial_to_ymd(end);
    let mut months = (y2 - y1) * 12 + (m2 - m1);
    if d2 < d1 {
        months -= 1;
    }
    Value::Number(match unit.as_str() {
        "D" => (end - start) as f64,
        "M" => months as f64,
        "Y" => (months / 12) as f64,
        "YM" => (months % 12) as f64,
        "MD" => {
            let anchor = ymd_to_serial(y2, m2 - i64::from(d2 < d1), d1);
            (end - anchor) as f64
        }
        "YD" => {
            let anchor = ymd_to_serial(y2 - i64::from((m2, d2) < (m1, d1)), m1, d1);
            (end - anchor) as f64
        }
        _ => return Value::Error(ErrorValue::Num),
    })
}

pub(crate) fn weekday_of(serial: i64) -> i64 {
    (serial + 6).rem_euclid(7)
}

pub(crate) fn eval_weeknum(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let serial = match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => n.trunc() as i64,
        Err(e) => return Value::Error(e),
    };
    let start_day = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i64,
            Err(e) => return Value::Error(e),
        },
        None => 1,
    };
    let first_weekday = match start_day {
        1 | 17 => 0,
        2 | 11 => 1,
        12..=16 => (start_day - 10) % 7,
        21 => return eval_isoweeknum(ev, sheet, &args[..1]),
        _ => return Value::Error(ErrorValue::Num),
    };
    let (year, _, _) = serial_to_ymd(serial);
    let jan1 = ymd_to_serial(year, 1, 1);
    let offset = (weekday_of(jan1) - first_weekday).rem_euclid(7);
    Value::Number(((serial - jan1 + offset) / 7 + 1) as f64)
}

pub(crate) fn eval_isoweeknum(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let serial = match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => n.trunc() as i64,
        Err(e) => return Value::Error(e),
    };
    let iso_weekday = (weekday_of(serial) + 6).rem_euclid(7);
    let thursday = serial - iso_weekday + 3;
    let (year, _, _) = serial_to_ymd(thursday);
    let jan1 = ymd_to_serial(year, 1, 1);
    Value::Number(((thursday - jan1) / 7 + 1) as f64)
}

pub(crate) fn eval_yearfrac(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let (start, end) = match pair_of_numbers(ev, sheet, &args[..2]) {
        Ok([a, b]) => (a.trunc() as i64, b.trunc() as i64),
        Err(e) => return e,
    };
    let basis = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i64,
            Err(e) => return Value::Error(e),
        },
        None => 0,
    };
    let (lo, hi) = (start.min(end), start.max(end));
    let days = (hi - lo) as f64;
    let frac = match basis {
        0 => {
            let d = match eval_days360_serials(lo, hi, false) {
                Some(d) => d,
                None => return Value::Error(ErrorValue::Num),
            };
            d as f64 / 360.0
        }
        1 => days / average_year_length(lo, hi),
        2 => days / 360.0,
        3 => days / 365.0,
        4 => {
            let d = match eval_days360_serials(lo, hi, true) {
                Some(d) => d,
                None => return Value::Error(ErrorValue::Num),
            };
            d as f64 / 360.0
        }
        _ => return Value::Error(ErrorValue::Num),
    };
    Value::Number(frac)
}

pub(crate) fn eval_days360_serials(start: i64, end: i64, european: bool) -> Option<i64> {
    let (y1, m1, mut d1) = serial_to_ymd(start);
    let (y2, m2, mut d2) = serial_to_ymd(end);
    if european {
        d1 = d1.min(30);
        d2 = d2.min(30);
    } else {
        if d1 == 31 {
            d1 = 30;
        }
        if d2 == 31 && d1 == 30 {
            d2 = 30;
        }
    }
    Some((y2 - y1) * 360 + (m2 - m1) * 30 + (d2 - d1))
}

pub(crate) fn average_year_length(start: i64, end: i64) -> f64 {
    let (y1, _, _) = serial_to_ymd(start);
    let (y2, _, _) = serial_to_ymd(end);
    let mut total = 0.0;
    for year in y1..=y2 {
        total += if is_leap(year) { 366.0 } else { 365.0 };
    }
    total / ((y2 - y1 + 1) as f64)
}

pub(crate) fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub(crate) fn eval_workdays(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    advance: bool,
) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let (start, second) = match pair_of_numbers(ev, sheet, &args[..2]) {
        Ok([a, b]) => (a.trunc() as i64, b.trunc()),
        Err(e) => return e,
    };
    let holidays: Vec<i64> = match args.get(2) {
        Some(_) => match flatten_numbers(ev, sheet, &args[2..]) {
            Ok(ns) => ns.into_iter().map(|n| n.trunc() as i64).collect(),
            Err(e) => return Value::Error(e),
        },
        None => Vec::new(),
    };
    let is_workday = |serial: i64| {
        let day = weekday_of(serial);
        day != 0 && day != 6 && !holidays.contains(&serial)
    };

    if advance {
        let mut remaining = second as i64;
        let step = if remaining >= 0 { 1 } else { -1 };
        let mut at = start;
        while remaining != 0 {
            at += step;
            if is_workday(at) {
                remaining -= step;
            }
        }
        return Value::Number(at as f64);
    }
    let end = second as i64;
    let (lo, hi) = (start.min(end), start.max(end));
    let count = (lo..=hi).filter(|d| is_workday(*d)).count() as f64;
    Value::Number(if end < start { -count } else { count })
}

pub(crate) fn coupon_period(settlement: i64, maturity: i64, frequency: i64) -> Option<(i64, i64)> {
    if !matches!(frequency, 1 | 2 | 4) || settlement >= maturity {
        return None;
    }
    let months = 12 / frequency;
    let (my, mm, md) = serial_to_ymd(maturity);
    let step = |k: i64| -> i64 {
        let total = my * 12 + (mm - 1) - k * months;
        let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
        let last = days_in_month(y, m);
        ymd_to_serial(y, m, md.min(last))
    };
    let mut k = 0;
    while k < 1200 {
        let date = step(k);
        if date <= settlement {
            return Some((date, step(k - 1)));
        }
        k += 1;
    }
    None
}

pub(crate) fn eval_coupon(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Value {
    if args.len() < 3 || args.len() > 4 {
        return Value::Error(ErrorValue::Value);
    }
    let [settle, mature, frequency, basis] =
        match opt_numbers(ev, sheet, args, 3, [0.0, 0.0, 0.0, 0.0]) {
            Ok(v) => v,
            Err(e) => return e,
        };
    let basis = basis as i64;
    if !(0..=4).contains(&basis) {
        return Value::Error(ErrorValue::Num);
    }
    let (settle, mature) = (settle.trunc() as i64, mature.trunc() as i64);
    let Some((prev, next)) = coupon_period(settle, mature, frequency as i64) else {
        return Value::Error(ErrorValue::Num);
    };
    let freq = frequency as i64;

    let period_days = |a: i64, b: i64| -> f64 {
        match basis {
            0 => eval_days360_serials(a, b, false).unwrap_or(0) as f64,
            4 => eval_days360_serials(a, b, true).unwrap_or(0) as f64,
            _ => (b - a) as f64,
        }
    };

    match name {
        "COUPPCD" => Value::Number(prev as f64),
        "COUPNCD" => Value::Number(next as f64),
        "COUPDAYBS" => Value::Number(period_days(prev, settle)),
        "COUPDAYSNC" => Value::Number(period_days(settle, next)),
        "COUPDAYS" => Value::Number(match basis {
            0 | 4 => 360.0 / freq as f64,
            1 => (next - prev) as f64,
            2 => 360.0 / freq as f64,
            _ => 365.0 / freq as f64,
        }),
        "COUPNUM" => {
            let (my, mm, _) = serial_to_ymd(mature);
            let (ny, nm, _) = serial_to_ymd(next);
            let months = (my * 12 + mm) - (ny * 12 + nm);
            Value::Number((months / (12 / freq)) as f64 + 1.0)
        }
        _ => Value::Error(ErrorValue::Name),
    }
}

pub(crate) fn eval_datevalue(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    time: bool,
) -> Value {
    use crate::sheets::io::entry::date_and_time_of;
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]) {
        Value::Error(e) => return Value::Error(e),
        v => v.as_text().unwrap_or_default(),
    };
    match (time, date_and_time_of(&text, 0.0)) {
        (false, Some((Some(day), _))) => Value::Number(day.floor()),
        (true, Some((_, Some(fraction)))) => Value::Number(fraction.fract()),
        _ => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_volatile(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    name: &str,
    args: &[Expr],
) -> Value {
    match name {
        "TODAY" | "NOW" => {
            if !args.is_empty() {
                return Value::Error(ErrorValue::Value);
            }
            let now = ev.now_serial();
            Value::Number(if name == "TODAY" { now.floor() } else { now })
        }
        "RAND" => {
            if !args.is_empty() {
                return Value::Error(ErrorValue::Value);
            }
            Value::Number(ev.next_random())
        }
        "RANDBETWEEN" => {
            let [lo, hi] = match pair_of_numbers(ev, sheet, args) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let (lo, hi) = (lo.ceil(), hi.floor());
            if hi < lo {
                return Value::Error(ErrorValue::Num);
            }
            let span = hi - lo + 1.0;
            Value::Number((lo + (ev.next_random() * span).floor()).min(hi))
        }
        _ => Value::Error(ErrorValue::Name),
    }
}
