// SPDX-License-Identifier: Apache-2.0
//! Reads a CSV file as a database: its columns, their types and its rows.

use std::collections::HashSet;

use serde_json::{json, Map as JsonMap, Value};

use super::import::{invalid, too_large, Failure, MAX_IMPORT_ROWS};

const MAX_IMPORT_COLUMNS: usize = 200;
const SELECT_MAX_OPTIONS: usize = 20;
const CSV_TYPES: &[&str] = &["text", "number", "date", "checkbox", "select"];

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| !(row.len() == 1 && row[0].trim().is_empty()));
    rows
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&text[5..7].parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&text[8..10].parse::<u32>().unwrap_or(0))
}

fn as_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "true" | "yes" => Some(true),
        "false" | "no" => Some(false),
        _ => None,
    }
}

fn as_number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn detect(values: &[&str]) -> &'static str {
    let filled: Vec<&str> = values
        .iter()
        .copied()
        .filter(|value| !value.is_empty())
        .collect();
    if filled.is_empty() {
        return "text";
    }
    if filled.iter().all(|value| as_number(value).is_some()) {
        return "number";
    }
    if filled.iter().all(|value| is_date(value)) {
        return "date";
    }
    if filled.iter().all(|value| as_bool(value).is_some()) {
        return "checkbox";
    }
    let distinct: HashSet<&str> = filled.iter().copied().collect();
    if distinct.len() <= SELECT_MAX_OPTIONS && distinct.len() * 2 <= filled.len() {
        return "select";
    }
    "text"
}

pub(super) fn csv_to_database(text: &str, chosen: Option<&[String]>) -> Result<Value, Failure> {
    let records = parse_csv(text);
    let Some((header, data)) = records.split_first() else {
        return Err(invalid("the CSV is empty"));
    };
    if header.len() > MAX_IMPORT_COLUMNS {
        return Err(too_large(format!("at most {MAX_IMPORT_COLUMNS} columns")));
    }
    if data.len() > MAX_IMPORT_ROWS {
        return Err(too_large(format!("at most {MAX_IMPORT_ROWS} rows")));
    }
    let mut seen = HashSet::new();
    let names: Vec<String> = header
        .iter()
        .enumerate()
        .map(|(i, heading)| {
            let base = match heading.trim() {
                "" => format!("Column {}", i + 1),
                trimmed => trimmed.chars().take(100).collect(),
            };
            let mut name = base.clone();
            let mut n = 2;
            while !seen.insert(name.to_lowercase()) {
                name = format!("{base} {n}");
                n += 1;
            }
            name
        })
        .collect();
    fn cell(row: &[String], column: usize) -> &str {
        row.get(column).map_or("", |value| value.trim())
    }
    if let Some(chosen) = chosen {
        if chosen.len() != names.len() {
            return Err(invalid(format!(
                "types has {} entries for {} columns",
                chosen.len(),
                names.len()
            )));
        }
        if chosen[0] != "title"
            || chosen[1..]
                .iter()
                .any(|kind| !CSV_TYPES.contains(&kind.as_str()))
        {
            return Err(invalid(format!(
                "types: the first column is title, the others one of {CSV_TYPES:?}"
            )));
        }
    }
    let mut fields = Vec::new();
    let mut types = Vec::new();
    for (column, name) in names.iter().enumerate() {
        let values: Vec<&str> = data.iter().map(|row| cell(row, column)).collect();
        let kind = match chosen {
            Some(chosen) => CSV_TYPES
                .iter()
                .copied()
                .find(|kind| *kind == chosen[column])
                .unwrap_or("title"),
            None if column == 0 => "title",
            None => detect(&values),
        };
        let mut field = json!({"name": name, "type": kind});
        if kind == "select" {
            let mut options: Vec<&str> = Vec::new();
            for value in values.iter().filter(|value| !value.is_empty()) {
                if !options.contains(value) {
                    options.push(value);
                }
            }
            field["options"] = json!(options);
        }
        fields.push(field);
        types.push(kind);
    }
    let rows: Vec<Value> = data
        .iter()
        .map(|row| {
            let mut values = JsonMap::new();
            for (column, name) in names.iter().enumerate() {
                let value = cell(row, column);
                if value.is_empty() {
                    continue;
                }
                let value = match types[column] {
                    "number" => as_number(value).map_or(json!(value), |n| json!(n)),
                    "checkbox" => json!(as_bool(value).unwrap_or(false)),
                    _ => json!(value),
                };
                values.insert(name.clone(), value);
            }
            json!({"values": values})
        })
        .collect();
    Ok(json!({"fields": fields, "rows": rows}))
}
