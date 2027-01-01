use crate::sheets::model::{
    Cell, CellRef, CellValue, Id, Sheet, SheetId, Style, StyleId, Workbook,
};

pub const COMMA: u8 = b',';
pub const TAB: u8 = b'\t';
pub const PIPE: u8 = b'|';

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum IoError {
    InvalidUtf8,
}

impl core::fmt::Display for IoError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            IoError::InvalidUtf8 => write!(f, "[SHEETS-IO-0001] input is not valid UTF-8"),
        }
    }
}

impl std::error::Error for IoError {}

pub fn delimiter_for_extension(ext: &str) -> Option<u8> {
    match ext.to_ascii_lowercase().as_str() {
        "csv" => Some(COMMA),
        "tsv" | "tab" => Some(TAB),
        "psv" => Some(PIPE),
        _ => None,
    }
}

pub fn read_delimited(bytes: &[u8], delimiter: u8) -> Result<Workbook, IoError> {
    let text = std::str::from_utf8(bytes).map_err(|_| IoError::InvalidUtf8)?;
    let records = parse_records(text, delimiter as char);

    let mut workbook = Workbook::new(Id::from_parts(0x4353_5600_0000_0001, 1));
    let mut sheet = Sheet::new(SheetId(Id::from_parts(0x4353_5600_0000_0002, 1)), "Sheet1");

    for (r, record) in records.iter().enumerate() {
        for (c, field) in record.iter().enumerate() {
            let (value, format) = type_field(field, &mut workbook);
            if value.is_empty() {
                continue;
            }
            let mut cell = Cell::value(value);
            if let Some(code) = format {
                cell.style = Some(date_style(&mut workbook, code));
            }
            sheet.cells.set(CellRef::new(r as u32, c as u32), cell);
        }
    }
    workbook.sheets.push(sheet);
    workbook.strings.preserve_all();
    Ok(workbook)
}

fn date_style(workbook: &mut Workbook, code: &str) -> StyleId {
    workbook.intern_style(Style {
        number_format: Some(code.to_owned()),
        ..Style::default()
    })
}

pub fn write_delimited(workbook: &Workbook, sheet_index: usize, delimiter: u8) -> String {
    let Some(sheet) = workbook.sheets.get(sheet_index) else {
        return String::new();
    };

    let delim = delimiter as char;
    let mut out = String::new();
    let (mut row, mut delims) = (0u32, 0u32);
    let mut started = false;

    for (at, cell) in sheet.cells.iter() {
        let field = field_text(workbook, &cell.value, cell.style);
        if field.is_empty() {
            continue;
        }
        started = true;
        for _ in row..at.row {
            out.push_str("\r\n");
        }
        if at.row != row {
            row = at.row;
            delims = 0;
        }
        for _ in delims..at.col {
            out.push(delim);
        }
        delims = at.col;
        push_quoted(&mut out, &field, delimiter);
    }

    if started {
        out.push_str("\r\n");
    }
    out
}

fn type_field(field: &str, workbook: &mut Workbook) -> (CellValue, Option<&'static str>) {
    if field.is_empty() {
        return (CellValue::Empty, None);
    }
    if field.eq_ignore_ascii_case("true") {
        return (CellValue::Bool(true), None);
    }
    if field.eq_ignore_ascii_case("false") {
        return (CellValue::Bool(false), None);
    }
    if let Some((serial, code)) = parse_iso_datetime(field) {
        return (CellValue::Number(serial), Some(code));
    }
    if !has_leading_zero(field)
        && let Ok(number) = field.parse::<f64>()
        && number.is_finite()
    {
        return (CellValue::Number(number), None);
    }
    (CellValue::SharedString(workbook.intern_string(field)), None)
}

fn has_leading_zero(field: &str) -> bool {
    let digits = field.strip_prefix(['+', '-']).unwrap_or(field);
    let mut chars = digits.chars();
    chars.next() == Some('0') && chars.next().is_some_and(|c| c.is_ascii_digit())
}

pub fn parse_iso_datetime(field: &str) -> Option<(f64, &'static str)> {
    let field = field.trim();
    if let Some((frac, with_seconds)) = parse_time(field) {
        return Some((frac, if with_seconds { "hh:mm:ss" } else { "hh:mm" }));
    }

    let (date_part, time_part) = match field.split_once(['T', ' ']) {
        Some((d, t)) => (d, Some(t)),
        None => (field, None),
    };
    let days = parse_date(date_part)?;
    let Some(time_part) = time_part else {
        return Some((days, "yyyy-mm-dd"));
    };
    let (frac, with_seconds) = parse_time(time_part)?;
    Some((
        days + frac,
        if with_seconds {
            "yyyy-mm-dd hh:mm:ss"
        } else {
            "yyyy-mm-dd hh:mm"
        },
    ))
}

fn parse_date(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    if !(1900..=9999).contains(&year) {
        return None;
    }
    let serial = days_from_civil(year, month, day) - days_from_civil(1899, 12, 30);
    Some(if serial <= 60 { serial - 1 } else { serial } as f64)
}

fn parse_time(text: &str) -> Option<(f64, bool)> {
    let mut parts = text.split(':');
    let hours: u32 = parts.next()?.parse().ok()?;
    let minutes: u32 = parts.next().filter(|p| p.len() == 2)?.parse().ok()?;
    let (seconds, with_seconds) = match parts.next() {
        Some(s) if s.len() == 2 => (s.parse::<u32>().ok()?, true),
        Some(_) => return None,
        None => (0, false),
    };
    if parts.next().is_some() || hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    let frac =
        (f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + f64::from(seconds)) / 86400.0;
    Some((frac, with_seconds))
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

fn format_number(n: f64) -> String {
    if n == 0.0 {
        return "0".to_owned();
    }
    if !n.is_finite() {
        return format!("{n}");
    }
    let significant = format!("{n:.14e}");
    let exponent: i32 = significant
        .rsplit('e')
        .next()
        .and_then(|e| e.parse().ok())
        .unwrap_or(0);
    let rounded = match significant.parse::<f64>() {
        Ok(rounded) if rounded.is_finite() && rounded != 0.0 => rounded,
        _ => n,
    };
    if (-6..21).contains(&exponent) {
        format!("{rounded}")
    } else {
        format!("{rounded:e}")
    }
}

fn field_text(workbook: &Workbook, value: &CellValue, style: Option<StyleId>) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => match date_format_of(workbook, style) {
            Some(code) => crate::sheets::layout::format_number(*n, code),
            None => format_number(*n),
        },
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            workbook.strings.get(*id).unwrap_or_default().to_owned()
        }
        CellValue::Error(e) => e.to_string(),
    }
}

fn date_format_of(workbook: &Workbook, style: Option<StyleId>) -> Option<&str> {
    let code = workbook.styles.get(style?)?.number_format.as_deref()?;
    is_date_format(code).then_some(code)
}

pub fn is_date_format(code: &str) -> bool {
    let mut in_literal = false;
    let mut chars = code.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => in_literal = !in_literal,
            '\\' | '*' | '_' => {
                chars.next();
            }
            _ if in_literal => {}
            // `[h]`, `[mm]` and `[ss]` count time that has passed. Anything else
            // in brackets is a color, a condition or a locale, so the `d` of
            // `[Red]` says nothing about the value.
            '[' => {
                let token: String = chars.by_ref().take_while(|ch| *ch != ']').collect();
                let mut fields = token.chars().map(|ch| ch.to_ascii_lowercase());
                let first = fields.next();
                if matches!(first, Some('h' | 'm' | 's')) && fields.all(|ch| Some(ch) == first) {
                    return true;
                }
            }
            'y' | 'd' | 'h' | 's' | 'm' | 'Y' | 'D' | 'H' | 'S' | 'M' => return true,
            _ => {}
        }
    }
    false
}

fn push_quoted(out: &mut String, field: &str, delimiter: u8) {
    let needs_quotes = field
        .bytes()
        .any(|b| b == delimiter || b == b'"' || b == b'\n' || b == b'\r');
    if !needs_quotes {
        out.push_str(field);
        return;
    }
    out.push('"');
    for ch in field.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
}

fn parse_records(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' => in_quotes = true,
            c if c == delim => record.push(std::mem::take(&mut field)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    records
}

pub mod entry;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detected {
    Xlsx,
    Ods,
    Delimited(u8),
}

#[must_use]
pub fn detect(bytes: &[u8]) -> Option<Detected> {
    if bytes.starts_with(b"PK\x03\x04") {
        return detect_zip(bytes);
    }
    detect_delimited(bytes)
}

fn detect_zip(bytes: &[u8]) -> Option<Detected> {
    const HEADER: usize = 30;
    let name_len = usize::from(u16::from_le_bytes([*bytes.get(26)?, *bytes.get(27)?]));
    let extra_len = usize::from(u16::from_le_bytes([*bytes.get(28)?, *bytes.get(29)?]));
    let name = bytes.get(HEADER..HEADER.checked_add(name_len)?)?;

    if name.eq_ignore_ascii_case(b"[Content_Types].xml") {
        return Some(Detected::Xlsx);
    }
    if name == b"mimetype" {
        let at = HEADER.checked_add(name_len)?.checked_add(extra_len)?;
        let size = u32::from_le_bytes([
            *bytes.get(18)?,
            *bytes.get(19)?,
            *bytes.get(20)?,
            *bytes.get(21)?,
        ]) as usize;
        let media = bytes.get(at..at.checked_add(size)?)?;
        if media == b"application/vnd.oasis.opendocument.spreadsheet" {
            return Some(Detected::Ods);
        }
        return None;
    }
    None
}

fn detect_delimited(bytes: &[u8]) -> Option<Detected> {
    let head = &bytes[..bytes.len().min(8192)];
    if head.contains(&0) {
        return None;
    }
    let text = core::str::from_utf8(head).ok()?;
    let line = text.lines().next()?;
    if line.is_empty() {
        return None;
    }

    let mut best: Option<(u8, usize)> = None;
    for sep in [b',', b'\t', b'|', b';'] {
        let mut count = 0usize;
        let mut quoted = false;
        for b in line.bytes() {
            match b {
                b'"' => quoted = !quoted,
                _ if b == sep && !quoted => count += 1,
                _ => {}
            }
        }
        if count > 0 && best.is_none_or(|(_, seen)| count > seen) {
            best = Some((sep, count));
        }
    }
    best.map(|(sep, _)| Detected::Delimited(sep))
}
