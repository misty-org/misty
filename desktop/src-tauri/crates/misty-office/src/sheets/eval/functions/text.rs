use super::*;

pub(crate) fn eval_substitute(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 3 || args.len() > 4 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let old = match ev.eval_expr(sheet, &args[1]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let new = match ev.eval_expr(sheet, &args[2]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    if old.is_empty() {
        return Value::Text(text);
    }
    let instance = match args.get(3) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) if n < 1.0 => return Value::Error(ErrorValue::Value),
            Ok(n) => Some(n as usize),
            Err(e) => return Value::Error(e),
        },
        None => None,
    };
    match instance {
        None => Value::Text(text.replace(&old, &new)),
        Some(target) => {
            let mut out = String::with_capacity(text.len());
            let mut rest = text.as_str();
            let mut seen = 0usize;
            while let Some(pos) = rest.find(&old) {
                seen += 1;
                if seen == target {
                    out.push_str(&rest[..pos]);
                    out.push_str(&new);
                    out.push_str(&rest[pos + old.len()..]);
                    return Value::Text(out);
                }
                out.push_str(&rest[..pos + old.len()]);
                rest = &rest[pos + old.len()..];
            }
            out.push_str(rest);
            Value::Text(out)
        }
    }
}

pub(crate) fn eval_replace(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 4 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let start = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let count = match ev.eval_expr(sheet, &args[2]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    let new = match ev.eval_expr(sheet, &args[3]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    if start < 1 || count < 0 {
        return Value::Error(ErrorValue::Value);
    }
    let chars: Vec<char> = text.chars().collect();
    let begin = (start as usize - 1).min(chars.len());
    let end = (begin + count as usize).min(chars.len());
    let mut out: String = chars[..begin].iter().collect();
    out.push_str(&new);
    out.extend(chars[end..].iter());
    Value::Text(out)
}

pub(crate) fn eval_find_search(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    case_sensitive: bool,
) -> Value {
    if args.len() < 2 || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let needle = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let haystack = match ev.eval_expr(sheet, &args[1]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let start = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n as i64,
            Err(e) => return Value::Error(e),
        },
        None => 1,
    };
    let hay_chars: Vec<char> = haystack.chars().collect();
    if start < 1 || start as usize > hay_chars.len() + 1 {
        return Value::Error(ErrorValue::Value);
    }
    let skip = start as usize - 1;
    let (needle, tail): (String, String) = if case_sensitive {
        (needle, hay_chars[skip..].iter().collect())
    } else {
        (
            needle.to_uppercase(),
            hay_chars[skip..].iter().collect::<String>().to_uppercase(),
        )
    };
    match tail.find(&needle) {
        Some(byte_pos) => {
            let char_off = tail[..byte_pos].chars().count();
            Value::Number((skip + char_off + 1) as f64)
        }
        None => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_value(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let text = match ev.eval_expr(sheet, arg).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    match crate::sheets::eval::value::text_to_number(&text) {
        Some(n) => Value::Number(n),
        None => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn proper_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut at_word_start = true;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if at_word_start {
                out.extend(ch.to_uppercase());
            } else {
                out.extend(ch.to_lowercase());
            }
            at_word_start = false;
        } else {
            out.push(ch);
            at_word_start = true;
        }
    }
    out
}

pub(crate) fn eval_rept(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let count = match ev.eval_expr(sheet, &args[1]).as_number() {
        Ok(n) => n as i64,
        Err(e) => return Value::Error(e),
    };
    if count < 0 {
        return Value::Error(ErrorValue::Value);
    }
    let fits = (text.chars().count() as u64)
        .checked_mul(count as u64)
        .is_some_and(|n| n <= MAX_TEXT_CHARS as u64);
    if !fits {
        return Value::Error(ErrorValue::Value);
    }
    Value::Text(text.repeat(count as usize))
}

pub(crate) fn eval_exact(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let a = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let b = match ev.eval_expr(sheet, &args[1]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    Value::Bool(a == b)
}

pub(crate) fn eval_text(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 2 {
        return Value::Error(ErrorValue::Value);
    }
    let code = match ev.eval_expr(sheet, &args[1]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    match ev.eval_expr(sheet, &args[0]) {
        Value::Error(e) => Value::Error(e),
        Value::Number(n) => Value::Text(crate::sheets::layout::format_number(n, &code)),
        Value::Bool(b) => Value::Text(if b { "TRUE" } else { "FALSE" }.to_owned()),
        v => Value::Text(v.as_text().unwrap_or_default()),
    }
}

pub(crate) fn eval_textjoin(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() < 3 {
        return Value::Error(ErrorValue::Value);
    }
    let delim = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(s) => s,
        Err(e) => return Value::Error(e),
    };
    let ignore_empty = match ev.eval_expr(sheet, &args[1]).as_bool() {
        Ok(b) => b,
        Err(e) => return Value::Error(e),
    };
    let mut out = String::new();
    let mut first = true;
    for arg in &args[2..] {
        for v in flatten_values(ev, sheet, arg) {
            if let Value::Error(e) = v {
                return Value::Error(e);
            }
            let s = v.as_text().unwrap_or_default();
            if ignore_empty && s.is_empty() {
                continue;
            }
            if !first {
                out.push_str(&delim);
            }
            first = false;
            out.push_str(&s);
            if exceeds_text_limit(&out) {
                return Value::Error(ErrorValue::Value);
            }
        }
    }
    Value::Text(out)
}

pub(crate) fn eval_char(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    unicode: bool,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let code = match ev.eval_expr(sheet, arg).as_number() {
        Ok(n) => n.trunc(),
        Err(e) => return Value::Error(e),
    };
    if code < 1.0 || (!unicode && code > 255.0) {
        return Value::Error(ErrorValue::Value);
    }
    match u32::try_from(code as i64).ok().and_then(char::from_u32) {
        Some(ch) => Value::Text(ch.to_string()),
        None => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_code(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    unicode: bool,
) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    let text = match ev.eval_expr(sheet, arg) {
        Value::Text(t) => t,
        Value::Error(e) => return Value::Error(e),
        other => match other.as_number() {
            Ok(n) => number_to_text(n),
            Err(e) => return Value::Error(e),
        },
    };
    let Some(ch) = text.chars().next() else {
        return Value::Error(ErrorValue::Value);
    };
    let code = ch as u32;
    if !unicode && code > 255 {
        return Value::Error(ErrorValue::Value);
    }
    Value::Number(f64::from(code))
}

pub(crate) fn eval_clean(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let Some(arg) = args.first() else {
        return Value::Error(ErrorValue::Value);
    };
    match ev.eval_expr(sheet, arg) {
        Value::Error(e) => Value::Error(e),
        other => {
            let text = match other {
                Value::Text(t) => t,
                Value::Empty => String::new(),
                v => match v.as_number() {
                    Ok(n) => number_to_text(n),
                    Err(e) => return Value::Error(e),
                },
            };
            Value::Text(text.chars().filter(|c| !c.is_control()).collect())
        }
    }
}

const MAX_FIXED_DECIMALS: i32 = 127;

pub(crate) fn eval_fixed(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let value = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let decimals = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n.trunc() as i32,
            Err(e) => return Value::Error(e),
        },
        None => 2,
    };
    let no_commas = match args.get(2) {
        Some(a) => match ev.eval_expr(sheet, a).as_bool() {
            Ok(b) => b,
            Err(e) => return Value::Error(e),
        },
        None => false,
    };
    if decimals > MAX_FIXED_DECIMALS {
        return Value::Error(ErrorValue::Value);
    }
    let (rounded, places) = if decimals < 0 {
        let factor = 10f64.powi(-decimals);
        ((value / factor).round() * factor, 0usize)
    } else {
        (value, decimals as usize)
    };
    let mut text = format!("{rounded:.places$}");
    if !no_commas {
        text = group_thousands(&text);
    }
    Value::Text(text)
}

pub(crate) fn eval_dollar(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 2 {
        return Value::Error(ErrorValue::Value);
    }
    let value = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(n) => n,
        Err(e) => return Value::Error(e),
    };
    let decimals = match args.get(1) {
        Some(a) => match ev.eval_expr(sheet, a).as_number() {
            Ok(n) => n.trunc() as i32,
            Err(e) => return Value::Error(e),
        },
        None => 2,
    };
    if decimals > MAX_FIXED_DECIMALS {
        return Value::Error(ErrorValue::Value);
    }
    let (rounded, places) = if decimals < 0 {
        let factor = 10f64.powi(-decimals);
        ((value / factor).round() * factor, 0usize)
    } else {
        (value, decimals as usize)
    };
    let body = group_thousands(&format!("{:.places$}", rounded.abs()));
    Value::Text(if rounded < 0.0 {
        format!("($={body})").replace("$=", "$")
    } else {
        format!("${body}")
    })
}

pub(crate) fn group_thousands(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (int, frac) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

pub(crate) fn eval_numbervalue(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.is_empty() || args.len() > 3 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]) {
        Value::Text(t) => t,
        Value::Error(e) => return Value::Error(e),
        other => match other.as_number() {
            Ok(n) => return Value::Number(n),
            Err(e) => return Value::Error(e),
        },
    };
    let mut separator = |i: usize, default: char| -> Result<char, Value> {
        match args.get(i) {
            Some(a) => match ev.eval_expr(sheet, a) {
                Value::Text(t) => Ok(t.chars().next().unwrap_or(default)),
                Value::Error(e) => Err(Value::Error(e)),
                _ => Ok(default),
            },
            None => Ok(default),
        }
    };
    let decimal = match separator(1, '.') {
        Ok(c) => c,
        Err(e) => return e,
    };
    let group = match separator(2, ',') {
        Ok(c) => c,
        Err(e) => return e,
    };
    let mut cleaned = String::new();
    for ch in text.chars() {
        if ch == group || ch.is_whitespace() {
            continue;
        }
        cleaned.push(if ch == decimal { '.' } else { ch });
    }
    let percents = cleaned.chars().rev().take_while(|c| *c == '%').count();
    let body = cleaned.trim_end_matches('%');
    match body.parse::<f64>() {
        Ok(n) => Value::Number(n / 100f64.powi(percents as i32)),
        Err(_) => Value::Error(ErrorValue::Value),
    }
}

pub(crate) fn eval_width_convert(
    ev: &mut Evaluator<'_>,
    sheet: usize,
    args: &[Expr],
    to_full: bool,
) -> Value {
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    let text = match ev.eval_expr(sheet, &args[0]).as_text() {
        Ok(t) => t,
        Err(e) => return Value::Error(e),
    };
    let converted: String = text
        .chars()
        .map(|c| {
            let code = c as u32;
            if to_full {
                match code {
                    0x21..=0x7E => char::from_u32(code + 0xFEE0).unwrap_or(c),
                    0x20 => '\u{3000}',
                    _ => c,
                }
            } else {
                match code {
                    0xFF01..=0xFF5E => char::from_u32(code - 0xFEE0).unwrap_or(c),
                    0x3000 => ' ',
                    _ => c,
                }
            }
        })
        .collect();
    Value::Text(converted)
}

pub(crate) fn thai_number(mut n: u64) -> String {
    const DIGITS: [&str; 10] = [
        "",
        "หนึ่ง",
        "สอง",
        "สาม",
        "สี่",
        "ห้า",
        "หก",
        "เจ็ด",
        "แปด",
        "เก้า",
    ];
    const PLACES: [&str; 6] = ["", "สิบ", "ร้อย", "พัน", "หมื่น", "แสน"];
    if n == 0 {
        return "ศูนย์".to_owned();
    }
    let mut out = String::new();
    if n >= 1_000_000 {
        out.push_str(&thai_number(n / 1_000_000));
        out.push_str("ล้าน");
        n %= 1_000_000;
        if n == 0 {
            return out;
        }
    }
    let digits: Vec<u32> = n
        .to_string()
        .chars()
        .filter_map(|c| c.to_digit(10))
        .collect();
    let len = digits.len();
    for (i, d) in digits.iter().enumerate() {
        if *d == 0 {
            continue;
        }
        let place = len - 1 - i;
        if place == 1 && *d == 1 {
            out.push_str(PLACES[1]);
        } else if place == 1 && *d == 2 {
            out.push_str("ยี่");
            out.push_str(PLACES[1]);
        } else if place == 0 && *d == 1 && len > 1 {
            out.push_str("เอ็ด");
        } else {
            out.push_str(DIGITS[*d as usize]);
            out.push_str(PLACES[place]);
        }
    }
    out
}

pub(crate) fn eval_bahttext(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    if args.len() != 1 {
        return Value::Error(ErrorValue::Value);
    }
    let n = match ev.eval_expr(sheet, &args[0]).as_number() {
        Ok(v) => v,
        Err(e) => return Value::Error(e),
    };
    let negative = n < 0.0;
    let abs = n.abs();
    let baht = abs.trunc() as u64;
    let satang = ((abs - abs.trunc()) * 100.0).round() as u64;
    let mut out = String::new();
    if negative {
        out.push_str("ลบ");
    }
    out.push_str(&thai_number(baht));
    out.push_str("บาท");
    if satang == 0 {
        out.push_str("ถ้วน");
    } else {
        out.push_str(&thai_number(satang));
        out.push_str("สตางค์");
    }
    Value::Text(out)
}

pub(crate) fn bessel_j(n: i32, x: f64) -> f64 {
    let mut term = (x / 2.0).powi(n) / factorial_f64(n as u32);
    let mut sum = term;
    let half_sq = (x / 2.0) * (x / 2.0);
    for k in 1..200 {
        term *= -half_sq / (k as f64 * (k + n) as f64);
        sum += term;
        if term.abs() < 1e-18 * sum.abs().max(1e-300) {
            break;
        }
    }
    sum
}

pub(crate) fn bessel_i(n: i32, x: f64) -> f64 {
    let mut term = (x / 2.0).powi(n) / factorial_f64(n as u32);
    let mut sum = term;
    let half_sq = (x / 2.0) * (x / 2.0);
    for k in 1..300 {
        term *= half_sq / (k as f64 * (k + n) as f64);
        sum += term;
        if term.abs() < 1e-18 * sum.abs().max(1e-300) {
            break;
        }
    }
    sum
}

pub(crate) fn factorial_f64(n: u32) -> f64 {
    (1..=n).map(f64::from).product::<f64>().max(1.0)
}

pub(crate) fn bessel_y(n: i32, x: f64) -> f64 {
    const EULER: f64 = 0.577_215_664_901_532_9;
    let y0 = {
        let mut sum = 0.0;
        let mut term = 1.0;
        let half_sq = (x / 2.0) * (x / 2.0);
        let mut harmonic = 0.0;
        for k in 1..200 {
            term *= -half_sq / (k as f64 * k as f64);
            harmonic += 1.0 / k as f64;
            sum += term * harmonic;
            if term.abs() < 1e-18 {
                break;
            }
        }
        2.0 / std::f64::consts::PI * ((x / 2.0).ln() + EULER) * bessel_j(0, x)
            - 2.0 / std::f64::consts::PI * sum
    };
    if n == 0 {
        return y0;
    }
    let y1 = 2.0 / std::f64::consts::PI * (bessel_j(1, x) * ((x / 2.0).ln() + EULER) - 1.0 / x)
        - bessel_series_y1_correction(x);
    if n == 1 {
        return y1;
    }
    let (mut prev, mut cur) = (y0, y1);
    for k in 1..n {
        let next = 2.0 * k as f64 / x * cur - prev;
        prev = cur;
        cur = next;
    }
    cur
}

pub(crate) fn bessel_series_y1_correction(x: f64) -> f64 {
    let half = x / 2.0;
    let half_sq = half * half;
    let mut term = half;
    let mut sum = 0.0;
    let mut h_k = 0.0;
    let mut h_k1 = 1.0;
    for k in 0..200 {
        if k > 0 {
            term *= -half_sq / (k as f64 * (k + 1) as f64);
            h_k += 1.0 / k as f64;
            h_k1 += 1.0 / (k + 1) as f64;
        }
        sum += term * (h_k + h_k1);
        if term.abs() < 1e-18 {
            break;
        }
    }
    sum / std::f64::consts::PI
}

pub(crate) fn bessel_k(n: i32, x: f64) -> f64 {
    const EULER: f64 = 0.577_215_664_901_532_9;
    let k0 = {
        let mut sum = 0.0;
        let mut term = 1.0;
        let half_sq = (x / 2.0) * (x / 2.0);
        let mut harmonic = 0.0;
        for k in 1..300 {
            term *= half_sq / (k as f64 * k as f64);
            harmonic += 1.0 / k as f64;
            sum += term * harmonic;
            if term.abs() < 1e-18 {
                break;
            }
        }
        -((x / 2.0).ln() + EULER) * bessel_i(0, x) + sum
    };
    if n == 0 {
        return k0;
    }
    let k1 = (1.0 / x) * (1.0 - x * k0 * 0.0) + {
        let half = x / 2.0;
        let half_sq = half * half;
        let mut term = half;
        let mut sum = 0.0;
        let mut h_k = 0.0;
        let mut h_k1 = 1.0;
        for k in 0..300 {
            if k > 0 {
                term *= half_sq / (k as f64 * (k + 1) as f64);
                h_k += 1.0 / k as f64;
                h_k1 += 1.0 / (k + 1) as f64;
            }
            sum += term * (h_k + h_k1);
            if term.abs() < 1e-18 {
                break;
            }
        }
        ((x / 2.0).ln() + EULER) * bessel_i(1, x) - sum / 2.0
    };
    if n == 1 {
        return k1;
    }
    let (mut prev, mut cur) = (k0, k1);
    for k in 1..n {
        let next = 2.0 * k as f64 / x * cur + prev;
        prev = cur;
        cur = next;
    }
    cur
}

pub(crate) fn eval_encodeurl(ev: &mut Evaluator<'_>, sheet: usize, args: &[Expr]) -> Value {
    let [arg] = args else {
        return Value::Error(ErrorValue::Value);
    };
    let text = match ev.eval_expr(sheet, arg).as_text() {
        Ok(t) => t,
        Err(e) => return Value::Error(e),
    };
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    Value::Text(out)
}
