pub fn split_sections(code: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut in_brackets = false;
    let mut chars = code.char_indices().peekable();

    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '\\' => {
                let _ = chars.next();
            }
            '[' if !in_quotes => in_brackets = true,
            ']' if !in_quotes => in_brackets = false,
            ';' if !in_quotes && !in_brackets => {
                sections.push(&code[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    sections.push(&code[start..]);
    sections
}

pub fn format_number(value: f64, code: &str) -> String {
    format_number_colored(value, code).0
}

pub fn format_number_1904(value: f64, code: &str) -> String {
    format_sections(value, code, true).0
}

fn section_color(section: &str) -> Option<&'static str> {
    let mut chars = section.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                }
            }
            '\\' => {
                chars.next();
            }
            '[' => {
                let mut token = String::new();
                for b in chars.by_ref() {
                    if b == ']' {
                        break;
                    }
                    token.push(b);
                }
                let named = match token.trim().to_ascii_lowercase().as_str() {
                    "black" => "000000",
                    "blue" => "0000FF",
                    "cyan" => "00FFFF",
                    "green" => "00FF00",
                    "magenta" => "FF00FF",
                    "red" => "FF0000",
                    "white" => "FFFFFF",
                    "yellow" => "FFFF00",
                    _ => continue,
                };
                return Some(named);
            }
            _ => {}
        }
    }
    None
}

pub fn format_number_colored(value: f64, code: &str) -> (String, Option<&'static str>) {
    format_sections(value, code, false)
}

fn format_sections(value: f64, code: &str, date1904: bool) -> (String, Option<&'static str>) {
    let sections = split_sections(code);
    if sections.is_empty()
        || (sections.len() == 1
            && (sections[0].trim().is_empty() || sections[0].eq_ignore_ascii_case("General")))
    {
        return (format_general(value), None);
    }

    let (section, is_custom_negative) = match sections.len() {
        1 => (sections[0].trim(), false),
        2 => {
            if value < 0.0 {
                (sections[1].trim(), true)
            } else {
                (sections[0].trim(), false)
            }
        }
        _ => {
            if value > 0.0 {
                (sections[0].trim(), false)
            } else if value < 0.0 {
                (sections[1].trim(), true)
            } else {
                (sections[2].trim(), false)
            }
        }
    };

    let color = section_color(section);
    if section.is_empty() || section.eq_ignore_ascii_case("General") {
        return (format_general(value), color);
    }
    if is_date_or_time(section) {
        return (format_date_time(value, section, date1904), color);
    }
    if let Some(spec) = fraction_spec(section) {
        return (format_fraction(value, &spec, is_custom_negative), color);
    }
    if has_digit_placeholder(section) {
        return (
            format_numeric_section(value, section, is_custom_negative),
            color,
        );
    }

    let (prefix, pattern, suffix) = split_literal_runs(section);
    (format!("{prefix}{pattern}{suffix}"), color)
}

#[must_use]
pub fn format_text(text: &str, code: &str) -> Option<String> {
    let sections = split_sections(code);
    let section = match sections.len() {
        4 => sections[3].trim(),
        1 if sections[0].contains('@') => sections[0].trim(),
        _ => return None,
    };
    if section.is_empty() || section.eq_ignore_ascii_case("General") {
        return None;
    }
    let mut out = String::new();
    let mut chars = section.chars().peekable();
    let mut saw_placeholder = false;
    while let Some(ch) = chars.next() {
        match ch {
            '@' => {
                out.push_str(text);
                saw_placeholder = true;
            }
            '"' => {
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                    out.push(q);
                }
            }
            '\\' => {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            }
            '[' => {
                for b in chars.by_ref() {
                    if b == ']' {
                        break;
                    }
                }
            }
            '_' => {
                chars.next();
                out.push(' ');
            }
            '*' => {
                chars.next();
            }
            c => out.push(c),
        }
    }
    if !saw_placeholder && out.is_empty() {
        return None;
    }
    Some(out)
}

pub fn format_general(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return format!("{value}");
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = (14 - magnitude).clamp(0, 30) as usize;
    let rounded: f64 = format!("{value:.decimals$}").parse().unwrap_or(value);
    format!("{rounded}")
}

pub fn format_general_fit(value: f64, max_chars: usize) -> Option<String> {
    let full = format_general(value);
    if full.chars().count() <= max_chars {
        return Some(full);
    }
    if !value.is_finite() || max_chars == 0 {
        return None;
    }
    match (
        general_fit_decimal(value, max_chars),
        general_fit_scientific(value, max_chars),
    ) {
        (Some(d), Some(s)) => Some(if significant_digits(&s) > significant_digits(&d) {
            s
        } else {
            d
        }),
        (d, s) => d.or(s),
    }
}

fn general_fit_decimal(value: f64, max_chars: usize) -> Option<String> {
    let magnitude = value.abs();
    for decimals in (0..=max_chars.min(20)).rev() {
        let factor = 10f64.powi(i32::try_from(decimals).ok()?);
        let scaled = magnitude * factor;
        if !scaled.is_finite() {
            continue;
        }
        let rounded = scaled.round() / factor;
        let mut text = format!("{rounded:.decimals$}");
        if text.contains('.') {
            text = text.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        if !text.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
            return None;
        }
        if value < 0.0 {
            text.insert(0, '-');
        }
        if text.chars().count() <= max_chars {
            return Some(text);
        }
    }
    None
}

fn general_fit_scientific(value: f64, max_chars: usize) -> Option<String> {
    let raw = format!("{:.16e}", value.abs());
    let (m, e) = raw.split_once('e')?;
    let base_mantissa: f64 = m.parse().ok()?;
    let base_exp: i32 = e.parse().ok()?;
    for decimals in (0..=14usize).rev() {
        let factor = 10f64.powi(i32::try_from(decimals).ok()?);
        let mut rounded = (base_mantissa * factor).round() / factor;
        let mut exp = base_exp;
        if rounded >= 10.0 {
            rounded /= 10.0;
            exp += 1;
        }
        let digits = format!("{rounded:.decimals$}");
        let mantissa = if digits.contains('.') {
            digits.trim_end_matches('0').trim_end_matches('.')
        } else {
            digits.as_str()
        };
        let sign = if value < 0.0 { "-" } else { "" };
        let exp_sign = if exp < 0 { '-' } else { '+' };
        let text = format!("{sign}{mantissa}E{exp_sign}{:02}", exp.unsigned_abs());
        if text.chars().count() <= max_chars {
            return Some(text);
        }
    }
    None
}

fn significant_digits(text: &str) -> usize {
    let mantissa = text.split('E').next().unwrap_or(text);
    mantissa
        .chars()
        .filter(char::is_ascii_digit)
        .skip_while(|c| *c == '0')
        .count()
}

fn has_digit_placeholder(section: &str) -> bool {
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    while i < chars.len() {
        match chars[i] {
            '"' => in_quotes = !in_quotes,
            '\\' if !in_quotes => i += 1,
            '[' if !in_quotes => {
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
            }
            '0' | '#' if !in_quotes => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

fn is_date_or_time(section: &str) -> bool {
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    while i < chars.len() {
        match chars[i] {
            '"' => in_quotes = !in_quotes,
            '\\' if !in_quotes => i += 1,
            '[' if !in_quotes => {
                let start = i + 1;
                let mut end = start;
                while end < chars.len() && chars[end] != ']' {
                    end += 1;
                }
                let token: String = chars[start..end.min(chars.len())]
                    .iter()
                    .collect::<String>()
                    .to_ascii_lowercase();
                if !token.is_empty()
                    && token.chars().all(|c| matches!(c, 'h' | 'm' | 's'))
                    && token
                        .chars()
                        .all(|c| c == token.chars().next().unwrap_or(' '))
                {
                    return true;
                }
                i = end;
            }
            c if !in_quotes && matches!(c.to_ascii_lowercase(), 'y' | 'm' | 'd' | 'h' | 's') => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

fn has_percent_operator(section: &str) -> bool {
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    while i < chars.len() {
        match chars[i] {
            '"' => in_quotes = !in_quotes,
            '\\' if !in_quotes => i += 1,
            '[' if !in_quotes => {
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
            }
            '%' if !in_quotes => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

fn integer_placeholders(pattern: &str) -> usize {
    let integer_part = pattern.split('.').next().unwrap_or(pattern);
    integer_part.chars().filter(|c| *c == '0').count()
}

fn decimal_places(section: &str) -> usize {
    match section.split_once('.') {
        Some((_, frac)) => frac.chars().take_while(|c| matches!(c, '0' | '#')).count(),
        None => 0,
    }
}

fn scientific_spec(section: &str) -> Option<(String, usize, bool)> {
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    i += 1;
                }
            }
            '\\' => i += 1,
            '[' => {
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
            }
            'E' | 'e' if matches!(chars.get(i + 1), Some('+') | Some('-')) => {
                let plus = chars[i + 1] == '+';
                let digits = chars[i + 2..]
                    .iter()
                    .take_while(|c| matches!(c, '0' | '#' | '?'))
                    .count();
                if digits == 0 {
                    return None;
                }
                let mantissa: String = chars[..i].iter().collect();
                return Some((mantissa, digits, plus));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn format_scientific(
    value: f64,
    mantissa_pat: &str,
    exp_digits: usize,
    plus: bool,
    is_custom_negative: bool,
) -> String {
    let target = if is_custom_negative {
        value.abs()
    } else {
        value
    };
    let decimals = decimal_places(mantissa_pat);
    let (prefix, _, suffix) = split_literal_runs(mantissa_pat);

    let mut exp = 0i32;
    let mut mantissa = target.abs();
    if mantissa != 0.0 && mantissa.is_finite() {
        exp = mantissa.log10().floor() as i32;
        mantissa /= 10f64.powi(exp);
        let rounded: f64 = format!("{mantissa:.decimals$}").parse().unwrap_or(mantissa);
        if rounded >= 10.0 {
            mantissa /= 10.0;
            exp += 1;
        }
    }
    let sign = if !is_custom_negative && target < 0.0 {
        "-"
    } else {
        ""
    };
    let exp_sign = if exp < 0 {
        "-"
    } else if plus {
        "+"
    } else {
        ""
    };
    format!(
        "{sign}{prefix}{:.*}{suffix}E{exp_sign}{:0width$}",
        decimals,
        mantissa,
        exp.unsigned_abs(),
        width = exp_digits
    )
}

fn format_numeric_section(value: f64, section: &str, is_custom_negative: bool) -> String {
    if let Some((mantissa, exp_digits, plus)) = scientific_spec(section) {
        return format_scientific(value, &mantissa, exp_digits, plus, is_custom_negative);
    }
    let percent = has_percent_operator(section);
    let target_val = if is_custom_negative {
        value.abs()
    } else {
        value
    };
    let scaled = if percent {
        target_val * 100.0
    } else {
        target_val
    };

    let (prefix, pattern, suffix) = split_literal_runs(section);
    let decimals = decimal_places(&pattern);
    let magnitude = scaled.abs();
    let factor = 10f64.powi(i32::try_from(decimals).unwrap_or(0));
    let rounded = if factor.is_finite() && factor > 0.0 && (magnitude * factor).is_finite() {
        (magnitude * factor).round() / factor
    } else {
        magnitude
    };
    let mut digits = format!("{:.*}", decimals, rounded);
    let want = integer_placeholders(&pattern);
    if want > 0 {
        let int_len = digits.split('.').next().unwrap_or(&digits).len();
        if int_len < want {
            digits.insert_str(0, &"0".repeat(want - int_len));
        }
    }
    if pattern.contains(',') {
        digits = group_thousands(&digits);
    }

    let sign = if !is_custom_negative && scaled < 0.0 {
        "-"
    } else {
        ""
    };
    format!("{sign}{prefix}{digits}{suffix}")
}

#[derive(Clone, Debug, PartialEq)]
enum FracTok {
    Ph(char),
    Comma,
    Slash,
    Digit(char),
    Lit(String),
}

#[derive(Debug, PartialEq)]
enum Denominator {
    Fixed(u64),
    UpTo(Vec<char>),
}

#[derive(Debug)]
struct FractionSpec {
    prefix: String,
    integer: Option<Vec<char>>,
    separator: String,
    numerator: Vec<char>,
    denominator: Denominator,
    suffix: String,
}

fn fraction_tokens(section: &str) -> Vec<FracTok> {
    let mut out = Vec::new();
    let mut chars = section.chars().peekable();
    let lit = |out: &mut Vec<FracTok>, s: String| out.push(FracTok::Lit(s));
    while let Some(ch) = chars.next() {
        match ch {
            '0' | '#' | '?' => out.push(FracTok::Ph(ch)),
            ',' => out.push(FracTok::Comma),
            '/' => out.push(FracTok::Slash),
            '1'..='9' => out.push(FracTok::Digit(ch)),
            '"' => {
                let mut s = String::new();
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                    s.push(q);
                }
                lit(&mut out, s);
            }
            '\\' => {
                if let Some(esc) = chars.next() {
                    lit(&mut out, esc.to_string());
                }
            }
            '[' => {
                let mut token = String::new();
                for b in chars.by_ref() {
                    if b == ']' {
                        break;
                    }
                    token.push(b);
                }
                if let Some(rest) = token.strip_prefix('$') {
                    lit(&mut out, rest.split('-').next().unwrap_or("").to_owned());
                }
            }
            '_' => {
                chars.next();
                lit(&mut out, " ".to_owned());
            }
            '*' => {
                chars.next();
            }
            c => lit(&mut out, c.to_string()),
        }
    }
    out
}

fn fraction_literal(tokens: &[FracTok]) -> String {
    tokens
        .iter()
        .map(|t| match t {
            FracTok::Lit(s) => s.clone(),
            FracTok::Ph('?') => " ".to_owned(),
            FracTok::Ph(c) | FracTok::Digit(c) => c.to_string(),
            FracTok::Comma => ",".to_owned(),
            FracTok::Slash => "/".to_owned(),
        })
        .collect()
}

fn fraction_spec(section: &str) -> Option<FractionSpec> {
    let toks = fraction_tokens(section);
    let slash = toks.iter().position(|t| *t == FracTok::Slash)?;
    let is_ph = |t: &FracTok| matches!(t, FracTok::Ph(_));

    let mut num_start = slash;
    while num_start > 0 && is_ph(&toks[num_start - 1]) {
        num_start -= 1;
    }
    if num_start == slash {
        return None;
    }
    let numerator: Vec<char> = toks[num_start..slash]
        .iter()
        .filter_map(|t| match t {
            FracTok::Ph(c) => Some(*c),
            _ => None,
        })
        .collect();

    let mut end = slash + 1;
    let denominator = match toks.get(end) {
        Some(FracTok::Digit(_)) => {
            let mut digits = String::new();
            while let Some(FracTok::Digit(c) | FracTok::Ph(c @ '0')) = toks.get(end) {
                digits.push(*c);
                end += 1;
            }
            Denominator::Fixed(digits.parse().ok().filter(|d| *d > 0)?)
        }
        Some(FracTok::Ph(_)) => {
            let mut pat = Vec::new();
            while let Some(FracTok::Ph(c)) = toks.get(end) {
                pat.push(*c);
                end += 1;
            }
            Denominator::UpTo(pat)
        }
        _ => return None,
    };

    let mut sep_start = num_start;
    while sep_start > 0 && matches!(toks[sep_start - 1], FracTok::Lit(_)) {
        sep_start -= 1;
    }
    let (prefix_end, integer, separator) =
        if sep_start > 0 && matches!(toks[sep_start - 1], FracTok::Ph(_) | FracTok::Comma) {
            let mut int_start = sep_start;
            while int_start > 0 && matches!(toks[int_start - 1], FracTok::Ph(_) | FracTok::Comma) {
                int_start -= 1;
            }
            let pat: Vec<char> = toks[int_start..sep_start]
                .iter()
                .map(|t| match t {
                    FracTok::Ph(c) => *c,
                    _ => ',',
                })
                .collect();
            (
                int_start,
                Some(pat),
                fraction_literal(&toks[sep_start..num_start]),
            )
        } else {
            (num_start, None, String::new())
        };

    Some(FractionSpec {
        prefix: fraction_literal(&toks[..prefix_end]),
        integer,
        separator,
        numerator,
        denominator,
        suffix: fraction_literal(&toks[end..]),
    })
}

fn closest_fraction(x: f64, max_den: u64) -> (u64, u64) {
    let (mut p0, mut q0, mut p1, mut q1) = (0u64, 1u64, 1u64, 0u64);
    let mut r = x;
    for _ in 0..64 {
        let mut a = r.floor();
        let mut frac = r - a;
        if frac > 1.0 - 1e-10 {
            a += 1.0;
            frac = 0.0;
        }
        if !(0.0..1e15).contains(&a) {
            break;
        }
        let a = a as u64;
        let Some(q2) = a.checked_mul(q1).and_then(|v| v.checked_add(q0)) else {
            break;
        };
        if q2 > max_den {
            break;
        }
        let Some(p2) = a.checked_mul(p1).and_then(|v| v.checked_add(p0)) else {
            break;
        };
        (p0, q0, p1, q1) = (p1, q1, p2, q2);
        if frac < 1e-10 {
            return (p1, q1);
        }
        r = 1.0 / frac;
    }
    if q1 == 0 {
        return (x.round() as u64, 1);
    }
    let k = (max_den - q0) / q1;
    let err = |p: u64, q: u64| (x - p as f64 / q as f64).abs();
    let semi = k
        .checked_mul(p1)
        .and_then(|v| v.checked_add(p0))
        .zip(k.checked_mul(q1).and_then(|v| v.checked_add(q0)));
    let Some((sp, sq)) = semi else {
        return (p1, q1);
    };
    if err(sp, sq) < err(p1, q1) {
        (sp, sq)
    } else {
        (p1, q1)
    }
}

fn pad_placeholders_left(digits: &str, pat: &[char]) -> String {
    let n = digits.chars().count();
    let mut out = String::new();
    if n < pat.len() {
        for c in &pat[..pat.len() - n] {
            match c {
                '0' => out.push('0'),
                '?' => out.push(' '),
                _ => {}
            }
        }
    }
    out.push_str(digits);
    out
}

fn pad_denominator(digits: &str, pat: &[char]) -> String {
    let n = digits.chars().count();
    if n >= pat.len() {
        return digits.to_owned();
    }
    let unused = &pat[..pat.len() - n];
    let zeros = unused.iter().filter(|c| **c == '0').count();
    let spaces = unused.iter().filter(|c| **c == '?').count();
    format!("{}{digits}{}", "0".repeat(zeros), " ".repeat(spaces))
}

fn format_fraction(value: f64, spec: &FractionSpec, is_custom_negative: bool) -> String {
    let target = if is_custom_negative {
        value.abs()
    } else {
        value
    };
    if !target.is_finite() || target.abs() >= 1e15 {
        return format_general(target);
    }
    let x = target.abs();
    let approx = |v: f64| match &spec.denominator {
        Denominator::Fixed(d) => ((v * *d as f64).round() as u64, *d),
        Denominator::UpTo(pat) => {
            let max = 10u64.saturating_pow(u32::try_from(pat.len().min(9)).unwrap_or(9)) - 1;
            closest_fraction(v, max.max(1))
        }
    };

    let (whole, num, den) = match &spec.integer {
        Some(_) => {
            let mut whole = x.trunc() as u64;
            let (mut num, den) = approx(x - x.trunc());
            if den > 0 && num >= den {
                whole += num / den;
                num %= den;
            }
            (whole, num, den)
        }
        None => {
            let (num, den) = approx(x);
            (0, num, den)
        }
    };
    let negative = target < 0.0 && (whole > 0 || num > 0);
    let sign = if negative { "-" } else { "" };
    let den_text = match &spec.denominator {
        Denominator::Fixed(d) => d.to_string(),
        Denominator::UpTo(pat) => pad_denominator(&den.to_string(), pat),
    };

    let body = match &spec.integer {
        None => format!(
            "{}/{den_text}",
            pad_placeholders_left(&num.to_string(), &spec.numerator)
        ),
        Some(int_pat) => {
            let digits: Vec<char> = int_pat.iter().copied().filter(|c| *c != ',').collect();
            let group = |s: String| {
                if int_pat.contains(&',') && !s.trim().is_empty() {
                    group_thousands(&s)
                } else {
                    s
                }
            };
            if num == 0 {
                let int_text = group(pad_placeholders_left(&whole.to_string(), &digits));
                let width = spec.separator.chars().count()
                    + spec.numerator.len()
                    + 1
                    + den_text.chars().count();
                format!("{int_text}{}", " ".repeat(width))
            } else {
                let whole_digits = if whole == 0 {
                    String::new()
                } else {
                    whole.to_string()
                };
                let int_text = group(pad_placeholders_left(&whole_digits, &digits));
                let num_text = pad_placeholders_left(&num.to_string(), &spec.numerator);
                let sep = if int_text.is_empty() {
                    ""
                } else {
                    spec.separator.as_str()
                };
                format!("{int_text}{sep}{num_text}/{den_text}")
            }
        }
    };
    format!("{sign}{}{body}{}", spec.prefix, spec.suffix)
}

fn split_literal_runs(section: &str) -> (String, String, String) {
    let mut prefix = String::new();
    let mut pattern = String::new();
    let mut suffix = String::new();
    let mut chars = section.chars().peekable();
    let mut phase = 0u8;

    while let Some(ch) = chars.next() {
        if matches!(ch, '0' | '#' | '.' | ',') {
            if phase == 0 {
                phase = 1;
            }
            if phase == 1 {
                pattern.push(ch);
                continue;
            }
        }
        if phase == 1 {
            phase = 2;
        }
        let out = if phase == 0 { &mut prefix } else { &mut suffix };
        match ch {
            '%' => out.push('%'),
            '"' => {
                for q in chars.by_ref() {
                    if q == '"' {
                        break;
                    }
                    out.push(q);
                }
            }
            '\\' => {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            }
            '[' => {
                let mut token = String::new();
                for b in chars.by_ref() {
                    if b == ']' {
                        break;
                    }
                    token.push(b);
                }
                if let Some(rest) = token.strip_prefix('$') {
                    out.push_str(rest.split('-').next().unwrap_or(""));
                }
            }
            '_' => {
                chars.next();
                out.push(' ');
            }
            '*' => {
                chars.next();
            }
            ' ' => out.push(' '),
            '?' => out.push(' '),
            c if !matches!(c, '0' | '#' | '.' | ',') => out.push(c),
            _ => {}
        }
    }
    (prefix, pattern, suffix)
}

fn group_thousands(number: &str) -> String {
    let (int_part, frac_part) = match number.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (number, None),
    };
    let bytes = int_part.as_bytes();
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    let len = bytes.len();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(*b as char);
    }
    match frac_part {
        Some(f) => format!("{grouped}.{f}"),
        None => grouped,
    }
}

enum DateToken {
    Elapsed { kind: char, count: usize },
    Field { kind: char, count: usize },
    AmPm { am: String, pm: String },
    Literal(String),
}

fn truncate_chars(name: &str, n: usize) -> String {
    name.chars().take(n).collect()
}

struct Names {
    months: [&'static str; 12],
    days: [&'static str; 7],
}

fn names_for(lang: u16) -> Option<Names> {
    Some(match lang {
        0x0C => Names {
            months: [
                "janvier",
                "février",
                "mars",
                "avril",
                "mai",
                "juin",
                "juillet",
                "août",
                "septembre",
                "octobre",
                "novembre",
                "décembre",
            ],
            days: [
                "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
            ],
        },
        0x07 => Names {
            months: [
                "Januar",
                "Februar",
                "März",
                "April",
                "Mai",
                "Juni",
                "Juli",
                "August",
                "September",
                "Oktober",
                "November",
                "Dezember",
            ],
            days: [
                "Sonntag",
                "Montag",
                "Dienstag",
                "Mittwoch",
                "Donnerstag",
                "Freitag",
                "Samstag",
            ],
        },
        0x0A => Names {
            months: [
                "enero",
                "febrero",
                "marzo",
                "abril",
                "mayo",
                "junio",
                "julio",
                "agosto",
                "septiembre",
                "octubre",
                "noviembre",
                "diciembre",
            ],
            days: [
                "domingo",
                "lunes",
                "martes",
                "miércoles",
                "jueves",
                "viernes",
                "sábado",
            ],
        },
        0x10 => Names {
            months: [
                "gennaio",
                "febbraio",
                "marzo",
                "aprile",
                "maggio",
                "giugno",
                "luglio",
                "agosto",
                "settembre",
                "ottobre",
                "novembre",
                "dicembre",
            ],
            days: [
                "domenica",
                "lunedì",
                "martedì",
                "mercoledì",
                "giovedì",
                "venerdì",
                "sabato",
            ],
        },
        0x16 => Names {
            months: [
                "janeiro",
                "fevereiro",
                "março",
                "abril",
                "maio",
                "junho",
                "julho",
                "agosto",
                "setembro",
                "outubro",
                "novembro",
                "dezembro",
            ],
            days: [
                "domingo",
                "segunda-feira",
                "terça-feira",
                "quarta-feira",
                "quinta-feira",
                "sexta-feira",
                "sábado",
            ],
        },
        0x13 => Names {
            months: [
                "januari",
                "februari",
                "maart",
                "april",
                "mei",
                "juni",
                "juli",
                "augustus",
                "september",
                "oktober",
                "november",
                "december",
            ],
            days: [
                "zondag",
                "maandag",
                "dinsdag",
                "woensdag",
                "donderdag",
                "vrijdag",
                "zaterdag",
            ],
        },
        _ => return None,
    })
}

fn section_language(section: &str) -> Option<u16> {
    let chars: Vec<char> = section.chars().collect();
    let mut i = 0;
    let mut in_quotes = false;
    while i < chars.len() {
        match chars[i] {
            '"' => in_quotes = !in_quotes,
            '\\' if !in_quotes => i += 1,
            '[' if !in_quotes => {
                let end = chars[i..].iter().position(|c| *c == ']').map(|p| i + p)?;
                let inner: String = chars[i + 1..end].iter().collect();
                if let Some(rest) = inner.strip_prefix('$')
                    && let Some((_, lcid)) = rest.rsplit_once('-')
                    && let Ok(v) = u32::from_str_radix(lcid.trim(), 16)
                {
                    return Some((v & 0x3FF) as u16);
                }
                i = end;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

fn split_fractional_seconds(section: &str) -> (String, usize) {
    let chars: Vec<char> = section.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut in_quotes = false;
    let mut last_was_seconds = false;
    let mut digits = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                last_was_seconds = false;
                out.push(ch);
            }
            '\\' if !in_quotes => {
                out.push(ch);
                i += 1;
                if i < chars.len() {
                    out.push(chars[i]);
                }
                last_was_seconds = false;
            }
            '.' if !in_quotes && last_was_seconds && digits == 0 => {
                let mut j = i + 1;
                while j < chars.len() && chars[j] == '0' {
                    j += 1;
                }
                if j > i + 1 {
                    digits = j - i - 1;
                    i = j - 1;
                } else {
                    out.push(ch);
                }
                last_was_seconds = false;
            }
            _ => {
                last_was_seconds = matches!(ch.to_ascii_lowercase(), 's') && !in_quotes;
                out.push(ch);
            }
        }
        i += 1;
    }
    (out, digits)
}

fn format_date_time(value: f64, section: &str, date1904: bool) -> String {
    let names = section_language(section).and_then(names_for);
    let month_name = |m: i64| -> &str {
        names
            .as_ref()
            .map(|n| n.months[(m - 1) as usize])
            .unwrap_or(MONTHS[(m - 1) as usize])
    };
    let day_name = |d: usize| -> &str { names.as_ref().map(|n| n.days[d]).unwrap_or(WEEKDAYS[d]) };
    let value = if date1904 {
        value + DATE1904_OFFSET as f64
    } else {
        value
    };
    if !value.is_finite() || !(-1.0..=2_958_466.0).contains(&value) {
        return format_general(value);
    }
    let (section_owned, frac_digits) = split_fractional_seconds(section);
    let section = section_owned.as_str();
    let tokens = parse_date_tokens(section);
    let has_ampm = tokens.iter().any(|t| matches!(t, DateToken::AmPm { .. }));

    let ticks_per_second: i64 = 10i64.pow(u32::try_from(frac_digits).unwrap_or(0).min(9));
    let ticks_per_day = 86_400 * ticks_per_second;
    let mut serial_days = value.trunc() as i64;
    let fraction = value - value.trunc();
    #[allow(clippy::cast_possible_truncation)]
    let mut total_ticks = (fraction * ticks_per_day as f64).round() as i64;
    if total_ticks >= ticks_per_day {
        serial_days += 1;
        total_ticks -= ticks_per_day;
    } else if total_ticks < 0 {
        serial_days -= 1;
        total_ticks += ticks_per_day;
    }
    let sub_second = total_ticks % ticks_per_second;
    let total_seconds = total_ticks / ticks_per_second;
    let hour24 = total_seconds / 3600;
    let minute = (total_seconds / 60) % 60;
    let second = total_seconds % 60;

    let (year, month, day) = serial_to_ymd(serial_days);
    let weekday = weekday_sun0(serial_days);
    let is_pm = hour24 >= 12;
    let hour = if has_ampm {
        let h = hour24 % 12;
        if h == 0 { 12 } else { h }
    } else {
        hour24
    };

    let mut out = String::new();
    for (idx, token) in tokens.iter().enumerate() {
        match token {
            DateToken::Literal(text) => out.push_str(text),
            DateToken::AmPm { am, pm } => out.push_str(if is_pm { pm } else { am }),
            DateToken::Elapsed { kind, count } => {
                let total_secs = (value * 86_400.0).round() as i64;
                let n = match kind {
                    'h' => total_secs / 3600,
                    'm' => total_secs / 60,
                    _ => total_secs,
                };
                let sign = if n < 0 { "-" } else { "" };
                out.push_str(&format!("{sign}{:0width$}", n.abs(), width = *count));
            }
            DateToken::Field { kind, count } => match kind {
                'y' => {
                    if *count <= 2 {
                        out.push_str(&format!("{:02}", year.rem_euclid(100)));
                    } else {
                        out.push_str(&format!("{year:04}"));
                    }
                }
                'd' => match count {
                    1 => out.push_str(&day.to_string()),
                    2 => out.push_str(&format!("{day:02}")),
                    3 => out.push_str(&truncate_chars(day_name(weekday as usize), 3)),
                    _ => out.push_str(day_name(weekday as usize)),
                },
                'h' => {
                    if *count >= 2 {
                        out.push_str(&format!("{hour:02}"));
                    } else {
                        out.push_str(&hour.to_string());
                    }
                }
                's' => {
                    if *count >= 2 {
                        out.push_str(&format!("{second:02}"));
                    } else {
                        out.push_str(&second.to_string());
                    }
                    if frac_digits > 0 {
                        out.push_str(&format!(".{sub_second:0frac_digits$}"));
                    }
                }
                'm' => {
                    if is_minute_context(&tokens, idx) {
                        if *count >= 2 {
                            out.push_str(&format!("{minute:02}"));
                        } else {
                            out.push_str(&minute.to_string());
                        }
                    } else {
                        let name = month_name(month);
                        match count {
                            1 => out.push_str(&month.to_string()),
                            2 => out.push_str(&format!("{month:02}")),
                            3 => out.push_str(&truncate_chars(name, 3)),
                            4 => out.push_str(name),
                            _ => out.push_str(&truncate_chars(name, 1)),
                        }
                    }
                }
                _ => {}
            },
        }
    }
    out
}

fn is_minute_context(tokens: &[DateToken], idx: usize) -> bool {
    if adjacent_field_kind(tokens, idx, false) == Some('h') {
        return true;
    }
    adjacent_field_kind(tokens, idx, true) == Some('s')
}

fn adjacent_field_kind(tokens: &[DateToken], idx: usize, forward: bool) -> Option<char> {
    let mut i = idx;
    loop {
        if forward {
            i += 1;
            if i >= tokens.len() {
                return None;
            }
        } else {
            if i == 0 {
                return None;
            }
            i -= 1;
        }
        match &tokens[i] {
            DateToken::Field { kind, .. } | DateToken::Elapsed { kind, .. } => return Some(*kind),
            DateToken::AmPm { .. } | DateToken::Literal(_) => {}
        }
    }
}

fn parse_date_tokens(section: &str) -> Vec<DateToken> {
    let chars: Vec<char> = section.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let lower = ch.to_ascii_lowercase();
        match lower {
            'y' | 'm' | 'd' | 'h' | 's' => {
                let mut count = 1;
                while i + count < chars.len() && chars[i + count].to_ascii_lowercase() == lower {
                    count += 1;
                }
                tokens.push(DateToken::Field { kind: lower, count });
                i += count;
            }
            'a' => {
                if let Some(len) = match_ampm(&chars[i..]) {
                    let raw: String = chars[i..i + len].iter().collect();
                    let (am, pm) = raw.split_once('/').unwrap_or((raw.as_str(), ""));
                    tokens.push(DateToken::AmPm {
                        am: am.to_owned(),
                        pm: pm.to_owned(),
                    });
                    i += len;
                } else {
                    push_literal(&mut tokens, ch);
                    i += 1;
                }
            }
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    push_literal(&mut tokens, chars[i]);
                    i += 1;
                }
                i += 1;
            }
            '\\' => {
                if i + 1 < chars.len() {
                    push_literal(&mut tokens, chars[i + 1]);
                }
                i += 2;
            }
            '[' => {
                let close = chars[i + 1..]
                    .iter()
                    .position(|c| *c == ']')
                    .map(|p| i + 1 + p);
                let inner: String = match close {
                    Some(end) => chars[i + 1..end].iter().collect(),
                    None => String::new(),
                };
                let lower = inner.to_ascii_lowercase();
                let unit = lower.chars().next().unwrap_or(' ');
                if !lower.is_empty()
                    && matches!(unit, 'h' | 'm' | 's')
                    && lower.chars().all(|c| c == unit)
                {
                    tokens.push(DateToken::Elapsed {
                        kind: unit,
                        count: lower.len(),
                    });
                }
                i = close.map_or(chars.len(), |end| end + 1);
            }
            _ => {
                push_literal(&mut tokens, ch);
                i += 1;
            }
        }
    }
    tokens
}

fn match_ampm(chars: &[char]) -> Option<usize> {
    let eq = |slice: &[char], pat: &str| -> bool {
        slice.len() == pat.len()
            && slice
                .iter()
                .zip(pat.chars())
                .all(|(c, p)| c.to_ascii_lowercase() == p)
    };
    if chars.len() >= 5 && eq(&chars[..5], "am/pm") {
        Some(5)
    } else if chars.len() >= 3 && eq(&chars[..3], "a/p") {
        Some(3)
    } else {
        None
    }
}

fn push_literal(tokens: &mut Vec<DateToken>, ch: char) {
    if let Some(DateToken::Literal(text)) = tokens.last_mut() {
        text.push(ch);
    } else {
        tokens.push(DateToken::Literal(ch.to_string()));
    }
}

fn weekday_sun0(serial_days: i64) -> i64 {
    (serial_days - 25_569 + 4).rem_euclid(7)
}

pub const DATE1904_OFFSET: i64 = 1462;

fn serial_to_ymd(serial_days: i64) -> (i64, i64, i64) {
    if serial_days == 60 {
        return (1900, 2, 29);
    }
    let serial_days = if serial_days < 60 {
        serial_days + 1
    } else {
        serial_days
    };
    let mut z = serial_days - 25569 + 719_468;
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

pub fn adjust_format_decimals(code: &str, delta: i32) -> String {
    if delta == 0 {
        return code.to_owned();
    }
    let sections = split_sections(code);
    if sections.is_empty() {
        return adjust_section_decimals("General", delta);
    }
    let adjusted_sections: Vec<String> = sections
        .iter()
        .map(|sec| adjust_section_decimals(sec, delta))
        .collect();
    adjusted_sections.join(";")
}

fn adjust_section_decimals(section: &str, delta: i32) -> String {
    let trimmed = section.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("General") {
        if delta > 0 {
            return format!("0.{}", "0".repeat(delta as usize));
        } else {
            return "0".to_owned();
        }
    }
    if is_date_or_time(trimmed) || fraction_spec(trimmed).is_some() {
        return trimmed.to_owned();
    }
    let Some((start, end)) = digit_run(trimmed) else {
        return trimmed.to_owned();
    };

    // Only the digits after the point change. Quoted text, colors, currencies
    // and what follows the number stay exactly as the code has them.
    let run = &trimmed[start..end];
    let is_digit = |c: char| matches!(c, '0' | '#' | '?');
    let (whole, fraction) = run
        .split_once('.')
        .unwrap_or_else(|| run.split_at(run.trim_end_matches(',').len()));
    let tail = fraction.trim_start_matches(is_digit);
    let decimals = (fraction.len() - tail.len()) as i32;
    let decimals = decimals.saturating_add(delta).clamp(0, 30) as usize;
    let whole = if whole.is_empty() { "0" } else { whole };
    let point = if decimals > 0 { "." } else { "" };
    format!(
        "{}{whole}{point}{}{tail}{}",
        &trimmed[..start],
        "0".repeat(decimals),
        &trimmed[end..]
    )
}

/// Where the number is in a section, skipping quoted text, escapes and brackets.
fn digit_run(section: &str) -> Option<(usize, usize)> {
    let mut chars = section.char_indices();
    while let Some((at, ch)) = chars.next() {
        match ch {
            '"' => drop(chars.by_ref().find(|&(_, c)| c == '"')),
            '[' => drop(chars.by_ref().find(|&(_, c)| c == ']')),
            '\\' | '_' | '*' => drop(chars.next()),
            '0' | '#' | '?' | '.' => {
                let rest = &section[at..];
                let long = rest
                    .find(|c| !matches!(c, '0' | '#' | '?' | '.' | ','))
                    .unwrap_or(rest.len());
                return Some((at, at + long));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_value_no_calendar_can_hold_is_not_rendered_as_a_date() {
        for value in [
            -1e300,
            1e300,
            f64::MIN,
            f64::MAX,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            -1.0e18,
        ] {
            let _ = super::format_number(value, "yyyy-mm-dd");
            let _ = super::format_number(value, "[$-409]d/m/yy h:mm AM/PM");
            let _ = super::format_number_1904(value, "yyyy-mm-dd hh:mm:ss");
        }
    }

    #[test]
    fn the_dates_excel_can_hold_are_still_rendered_as_dates() {
        assert_eq!(super::format_number(1.0, "yyyy-mm-dd"), "1900-01-01");
        assert_eq!(
            super::format_number(2_958_465.0, "yyyy-mm-dd"),
            "9999-12-31"
        );
    }
    use super::{
        adjust_format_decimals, format_number, format_number_colored, format_text, split_sections,
    };

    #[test]
    fn text_sections_apply_to_text() {
        assert_eq!(format_text("007", "@").as_deref(), Some("007"));
        assert_eq!(format_text("12", "@\" kg\"").as_deref(), Some("12 kg"));
        assert_eq!(format_text("x", "\"[\"@\"]\"").as_deref(), Some("[x]"));
        assert_eq!(
            format_text("hi", "#,##0;[Red]-#,##0;\"-\";\">> \"@").as_deref(),
            Some(">> hi")
        );
        assert_eq!(format_text("hi", "#,##0.00"), None);
        assert_eq!(format_text("hi", "General"), None);
        assert_eq!(format_text("hi", "#,##0;[Red]-#,##0"), None);
    }

    #[test]
    fn section_colors_are_reported() {
        let code = "#,##0;[Red]-#,##0";
        assert_eq!(
            format_number_colored(1234.0, code),
            ("1,234".to_owned(), None)
        );
        assert_eq!(
            format_number_colored(-1234.0, code),
            ("-1,234".to_owned(), Some("FF0000"))
        );
        assert_eq!(format_number(-5.0, "[Blue]0.00"), "-5.00");
        assert_eq!(format_number_colored(-5.0, "[Blue]0.00").1, Some("0000FF"));
        assert_eq!(format_number_colored(5.0, "[$€-407]0.00").1, None);
        assert_eq!(format_number_colored(5.0, "[Color 7]0.00").1, None);
        assert_eq!(format_number_colored(5.0, "0\"[Red]\"").1, None);
    }

    #[test]
    fn scientific_sections() {
        assert_eq!(format_number(12345.0, "0.00E+00"), "1.23E+04");
        assert_eq!(format_number(-12345.0, "0.00E+00"), "-1.23E+04");
        assert_eq!(format_number(0.00012, "0.00E+00"), "1.20E-04");
        assert_eq!(format_number(0.0, "0.00E+00"), "0.00E+00");
        assert_eq!(format_number(12345.0, "0.0E-0"), "1.2E4");
        assert_eq!(format_number(9_999.0, "0.0E+00"), "1.0E+04");
        assert_eq!(format_number(12.0, "0\"EACH\""), "12EACH");
    }

    #[test]
    fn general_and_fixed_decimals() {
        assert_eq!(format_number(42.0, "General"), "42");
        assert_eq!(format_number(2.345, "0.00"), "2.35");
        assert_eq!(format_number(2.345, "0"), "2");
        assert_eq!(format_number(-2.5, "0.0"), "-2.5");
    }

    #[test]
    fn thousands_grouping() {
        assert_eq!(format_number(1234567.0, "#,##0"), "1,234,567");
        assert_eq!(format_number(1234.5, "#,##0.00"), "1,234.50");
    }

    #[test]
    fn percent() {
        assert_eq!(format_number(0.5, "0%"), "50%");
        assert_eq!(format_number(0.1234, "0.0%"), "12.3%");
    }

    #[test]
    fn currency_and_literals() {
        assert_eq!(format_number(4.5, "$#,##0.00"), "$4.50");
        assert_eq!(format_number(1234.5, "$#,##0.00"), "$1,234.50");
        assert_eq!(format_number(-9.99, "$#,##0.00"), "-$9.99");
        assert_eq!(format_number(3.0, "0\" kg\""), "3 kg");
        assert_eq!(format_number(5.0, "[$€-407]#,##0.00"), "€5.00");
    }

    #[test]
    fn multi_section_formats() {
        let code = "$#,##0.00;($#,##0.00);\"-\"";
        assert_eq!(format_number(1234.5, code), "$1,234.50");
        assert_eq!(format_number(-1234.5, code), "($1,234.50)");
        assert_eq!(format_number(0.0, code), "-");

        let code4 = "0.00;[Red]-0.00;\"Zero\";\"Text\"";
        assert_eq!(format_number(5.25, code4), "5.25");
        assert_eq!(format_number(-5.25, code4), "-5.25");
        assert_eq!(format_number(0.0, code4), "Zero");
    }

    #[test]
    fn accounting_format_pads_question_marks_as_spaces() {
        let code = "_($* #,##0.00_);_($* (#,##0.00);_($* \"-\"??_);_(@_)";
        assert_eq!(format_number(1234.5, code), " $1,234.50 ");
        assert_eq!(format_number(-1234.5, code), " $(1,234.50)");
        let zero = format_number(0.0, code);
        assert!(
            !zero.contains('?'),
            "zero-section rendered a literal '?': {zero:?}"
        );
        assert_eq!(zero, " $-   ");
    }

    #[test]
    fn split_sections_honors_quotes_and_brackets() {
        let sections = split_sections("$#,##0.00;($#,##0.00);\"-\";[Red]@");
        assert_eq!(sections.len(), 4);
        assert_eq!(sections[0], "$#,##0.00");
        assert_eq!(sections[1], "($#,##0.00)");
        assert_eq!(sections[2], "\"-\"");
        assert_eq!(sections[3], "[Red]@");

        let quoted = split_sections("\"a;b\";\"c;d\"");
        assert_eq!(quoted.len(), 2);
        assert_eq!(quoted[0], "\"a;b\"");
        assert_eq!(quoted[1], "\"c;d\"");
    }

    #[test]
    fn decimal_adjustments() {
        assert_eq!(adjust_format_decimals("General", 1), "0.0");
        assert_eq!(adjust_format_decimals("General", 2), "0.00");
        assert_eq!(adjust_format_decimals("General", -1), "0");
        assert_eq!(adjust_format_decimals("0.00", 1), "0.000");
        assert_eq!(adjust_format_decimals("0.00", -1), "0.0");
        assert_eq!(adjust_format_decimals("0.00", -2), "0");
        assert_eq!(adjust_format_decimals("$#,##0.00", 1), "$#,##0.000");
        assert_eq!(adjust_format_decimals("$#,##0.00", -1), "$#,##0.0");
        // Everything around the digits stays as it is written.
        for (code, more) in [
            ("[$€-x-euro2]#,##0.00", "[$€-x-euro2]#,##0.000"),
            (
                "\"£\"#,##0;[Red]-\"£\"#,##0",
                "\"£\"#,##0.0;[Red]-\"£\"#,##0.0",
            ),
            ("0%", "0.0%"),
            ("0.0,\" k\"", "0.00,\" k\""),
            ("0,", "0.0,"),
            ("0.00E+00", "0.000E+00"),
            ("yyyy-mm-dd", "yyyy-mm-dd"),
            ("mm:ss.0", "mm:ss.0"),
            ("# ?/?", "# ?/?"),
            ("@", "@"),
        ] {
            assert_eq!(adjust_format_decimals(code, 1), more);
        }
        assert_eq!(
            adjust_format_decimals("$#,##0.00;($#,##0.00);\"-\"", 1),
            "$#,##0.000;($#,##0.000);\"-\""
        );
    }

    #[test]
    fn date_layout_honors_tokens() {
        assert_eq!(format_number(45000.0, "yyyy-mm-dd"), "2023-03-15");
        assert_eq!(format_number(45000.0, "mm/dd/yy"), "03/15/23");
        assert_eq!(format_number(45000.0, "m/d/yyyy"), "3/15/2023");
        assert_eq!(format_number(45000.0, "d-mmm-yyyy"), "15-Mar-2023");
        assert_eq!(format_number(45000.0, "mmmm d, yyyy"), "March 15, 2023");
        assert_eq!(format_number(45000.0, "mmm"), "Mar");
        assert_eq!(format_number(45000.0, "mmmmm"), "M");
    }

    #[test]
    fn weekday_names() {
        assert_eq!(format_number(45000.0, "dddd"), "Wednesday");
        assert_eq!(format_number(45000.0, "ddd"), "Wed");
        assert_eq!(format_number(45000.0, "ddd, mmm d"), "Wed, Mar 15");
    }

    #[test]
    fn time_layout_and_ampm() {
        assert_eq!(format_number(0.5, "h:mm:ss"), "12:00:00");
        assert_eq!(format_number(0.5, "hh:mm"), "12:00");
        assert_eq!(format_number(0.5, "h:mm AM/PM"), "12:00 PM");
        assert_eq!(format_number(0.25, "h:mm AM/PM"), "6:00 AM");
        assert_eq!(format_number(0.75, "h:mm AM/PM"), "6:00 PM");
        assert_eq!(format_number(45000.0, "h:mm AM/PM"), "12:00 AM");
        assert_eq!(format_number(45000.0, "h:mm A/P"), "12:00 A");
        assert_eq!(format_number(0.5, "h:mm am/pm"), "12:00 pm");
    }

    #[test]
    fn minute_vs_month_disambiguation() {
        assert_eq!(
            format_number(45000.5, "yyyy-mm-dd hh:mm"),
            "2023-03-15 12:00"
        );
        let v = 45000.0 + (5.0 * 60.0 + 9.0) / 86_400.0;
        assert_eq!(format_number(v, "mm:ss"), "05:09");
        assert_eq!(format_number(45000.5, "mm/dd hh:mm"), "03/15 12:00");
    }

    #[test]
    fn seconds_rounding_carries_into_the_next_day() {
        let v = 45000.0 + (23.0 * 3600.0 + 59.0 * 60.0 + 59.7) / 86_400.0;
        assert_eq!(
            format_number(v, "yyyy-mm-dd hh:mm:ss"),
            "2023-03-16 00:00:00"
        );
    }

    #[test]
    fn quoted_literals_in_date_codes() {
        assert_eq!(
            format_number(45000.0, "yyyy\" year \"mm\" month\""),
            "2023 year 03 month"
        );
    }
}

#[cfg(test)]
mod format_defect_tests {
    use super::format_number;

    #[test]
    fn fractional_second_time_codes_render_as_times() {
        assert_eq!(format_number(0.00358, "mmss.0"), "0509.3");
        assert_eq!(format_number(0.00358, "mm:ss.0"), "05:09.3");
        assert_eq!(format_number(0.5, "h:mm:ss.00"), "12:00:00.00");
        assert_eq!(
            format_number(0.5 - 0.04 / 86_400.0, "h:mm:ss.0"),
            "12:00:00.0"
        );
        assert_eq!(format_number(0.5, "h:mm"), "12:00");
        assert_eq!(format_number(0.0, "0.00"), "0.00");
    }

    #[test]
    fn a_field_letter_inside_a_bracket_or_a_quote_is_not_a_date() {
        assert_eq!(format_number(-5.0, "[Red]0.00"), "-5.00");
        assert_eq!(format_number(3.0, "0\" Amount\""), "3 Amount");
        assert_eq!(format_number(7.0, "0\\h"), "7h");
        assert!(!format_number(1.5, "[h]:mm").contains('['));
    }

    #[test]
    fn a_quoted_percent_sign_is_text_and_does_not_scale() {
        assert_eq!(format_number(0.5, "0.00\" %\""), "0.50 %");
        assert_eq!(format_number(0.5, "0.00\"%\""), "0.50%");
        assert_eq!(format_number(0.5, "0.00\\%"), "0.50%");
        assert_eq!(format_number(0.5, "0.00%"), "50.00%");
        assert_eq!(format_number(0.125, "0%"), "13%");
    }

    #[test]
    fn rounding_is_half_away_from_zero_as_every_spreadsheet_does_it() {
        assert_eq!(format_number(0.125, "0%"), "13%");
        assert_eq!(format_number(2.5, "0"), "3");
        assert_eq!(format_number(1.5, "0"), "2");
        assert_eq!(format_number(0.005, "0.00"), "0.01");
        assert_eq!(format_number(2.675, "0.00"), "2.68");
        assert_eq!(format_number(-2.5, "0"), "-3");
    }

    #[test]
    fn leading_zero_placeholders_pad_the_integer_part() {
        assert_eq!(format_number(42.0, "00000"), "00042");
        assert_eq!(format_number(5.0, "000"), "005");
        assert_eq!(format_number(42.0, "#####"), "42", "`#` must not pad");
        assert_eq!(format_number(4.2, "000.00"), "004.20");
        assert_eq!(format_number(123456.0, "000"), "123456");
        assert_eq!(format_number(-42.0, "00000"), "-00042");
    }
}

#[cfg(test)]
mod fraction_tests {
    use super::format_number;

    #[test]
    fn up_to_n_digit_denominators_find_the_closest_fraction() {
        assert_eq!(format_number(0.5, "# ?/?"), "1/2");
        assert_eq!(format_number(1.5, "# ?/?"), "1 1/2");
        assert_eq!(format_number(0.75, "# ?/?"), "3/4");
        assert_eq!(format_number(1.0 / 3.0, "# ?/?"), "1/3");
        assert_eq!(format_number(std::f64::consts::PI, "# ?/?"), "3 1/7");
        assert_eq!(format_number(std::f64::consts::PI, "# ??/??"), "3 14/99");
        assert_eq!(
            format_number(std::f64::consts::PI, "# ???/???"),
            "3  16/113"
        );
        assert_eq!(format_number(5.25, "# ???/???"), "5   1/4  ");
        assert_eq!(format_number(5.3, "# ???/???"), "5   3/10 ");
    }

    #[test]
    fn question_marks_pad_so_the_slashes_align() {
        assert_eq!(format_number(0.25, "# ??/??"), " 1/4 ");
        assert_eq!(format_number(1.25, "# ??/??"), "1  1/4 ");
        assert_eq!(format_number(1.2, "# ??/??"), "1  1/5 ");
        assert_eq!(format_number(0.3, "# ??/??"), " 3/10");
    }

    #[test]
    fn a_whole_number_blanks_the_fraction_part() {
        assert_eq!(format_number(2.0, "# ?/?"), "2    ");
        assert_eq!(format_number(2.0, "# ??/??"), "2      ");
        assert_eq!(format_number(0.99, "# ?/?"), "1    ");
        assert_eq!(format_number(1.97, "# ?/?"), "2    ");
        assert_eq!(format_number(0.0, "# ?/?"), "0    ");
    }

    #[test]
    fn without_an_integer_part_the_fraction_is_improper() {
        assert_eq!(format_number(1.5, "?/?"), "3/2");
        assert_eq!(format_number(2.75, "?/?"), "11/4");
        assert_eq!(format_number(2.0, "?/?"), "2/1");
        assert_eq!(format_number(0.999, "?/?"), "1/1");
        assert_eq!(format_number(0.0, "?/?"), "0/1");
    }

    #[test]
    fn a_large_improper_fraction_does_not_overflow() {
        assert_eq!(
            format_number(1e12 + 0.3, "?????????/?????????"),
            "4096000000001229/4096     "
        );
        for n in 1..=9 {
            let q = "?".repeat(n);
            let _ = format_number(9.99e14 + 0.7, &format!("{q}/{q}"));
        }
    }

    #[test]
    fn a_fixed_denominator_is_kept_and_not_reduced() {
        assert_eq!(format_number(0.5, "# ?/2"), "1/2");
        assert_eq!(format_number(0.5, "# ?/4"), "2/4");
        assert_eq!(format_number(1.3, "# ?/4"), "1 1/4");
        assert_eq!(format_number(0.5, "# ?/8"), "4/8");
        assert_eq!(format_number(0.0625, "# ??/16"), " 1/16");
        assert_eq!(format_number(0.3, "# ?/10"), "3/10");
        assert_eq!(format_number(0.25, "# ??/100"), "25/100");
        assert_eq!(format_number(0.07, "# ??/100"), " 7/100");
        assert_eq!(format_number(1.5, "?/4"), "6/4");
    }

    #[test]
    fn negatives_carry_one_sign_in_front() {
        assert_eq!(format_number(-1.5, "# ?/?"), "-1 1/2");
        assert_eq!(format_number(-0.5, "# ?/?"), "-1/2");
        assert_eq!(format_number(-1.5, "?/?"), "-3/2");
        assert_eq!(format_number(-1.5, "# ?/?;(# ?/?)"), "(1 1/2)");
    }

    #[test]
    fn literals_and_zero_padded_integers_around_a_fraction() {
        assert_eq!(format_number(1.5, "0 ?/?"), "1 1/2");
        assert_eq!(format_number(0.5, "0 ?/?"), "0 1/2");
        assert_eq!(format_number(2.5, "# ?/?\" in\""), "2 1/2 in");
        assert_eq!(format_number(1234.5, "#,### ?/?"), "1,234 1/2");
        assert_eq!(format_number(1.5, "$# ?/?"), "$1 1/2");
    }
}

#[cfg(test)]
mod general_fit_tests {
    use super::format_general_fit as fit;

    #[test]
    fn a_number_that_fits_is_left_alone() {
        assert_eq!(fit(1234567.0, 7).as_deref(), Some("1234567"));
        assert_eq!(fit(1.23456789, 10).as_deref(), Some("1.23456789"));
        assert_eq!(fit(-42.0, 3).as_deref(), Some("-42"));
    }

    #[test]
    fn decimals_are_rounded_away_first() {
        assert_eq!(fit(1.23456789, 4).as_deref(), Some("1.23"));
        assert_eq!(fit(1.23456789, 6).as_deref(), Some("1.2346"));
        assert_eq!(fit(1.23456789, 2).as_deref(), Some("1"));
        assert_eq!(fit(1.23456789, 1).as_deref(), Some("1"));
        assert_eq!(fit(2.5004, 4).as_deref(), Some("2.5"));
        assert_eq!(fit(9.996, 4).as_deref(), Some("10"));
        assert_eq!(fit(-0.123456, 5).as_deref(), Some("-0.12"));
        assert_eq!(fit(1234.5678, 6).as_deref(), Some("1234.6"));
    }

    #[test]
    fn an_integer_part_too_wide_goes_scientific() {
        assert_eq!(fit(1234567.0, 6).as_deref(), Some("1E+06"));
        assert_eq!(fit(1234567.0, 5).as_deref(), Some("1E+06"));
        assert_eq!(fit(12345678.0, 7).as_deref(), Some("1.2E+07"));
        assert_eq!(fit(1234567890.0, 9).as_deref(), Some("1.235E+09"));
        assert_eq!(fit(-12345678.0, 8).as_deref(), Some("-1.2E+07"));
        assert_eq!(fit(99_960_000.0, 7).as_deref(), Some("1E+08"));
        assert_eq!(fit(12_000_000.0, 7).as_deref(), Some("1.2E+07"));
        assert_eq!(fit(1e20, 7).as_deref(), Some("1E+20"));
        assert_eq!(fit(1.5e100, 7).as_deref(), Some("2E+100"));
    }

    #[test]
    fn a_small_number_keeps_its_significant_digits() {
        assert_eq!(fit(0.000_012_34, 7).as_deref(), Some("1.2E-05"));
        assert_eq!(fit(0.000_012_34, 5).as_deref(), Some("1E-05"));
        assert_eq!(fit(0.0123, 5).as_deref(), Some("0.012"));
    }

    #[test]
    fn nothing_fits_is_none() {
        assert_eq!(fit(1234567.0, 4), None);
        assert_eq!(fit(-1234567.0, 5), None);
        assert_eq!(fit(1.0, 0), None);
    }
}
