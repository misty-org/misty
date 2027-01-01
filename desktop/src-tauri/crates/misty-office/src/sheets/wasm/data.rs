use super::*;

const LIST_SCAN_BUDGET: usize = 20_000;
const LIST_MAX_VALUES: usize = 1_000;

fn list_values(wb: &Workbook, sheet: usize, v: &DataValidation) -> Vec<String> {
    if !v.values.is_empty() {
        return v.values.clone();
    }
    let source = v.formula1.trim().trim_start_matches('=').trim();
    if source.is_empty() {
        return Vec::new();
    }
    let (target, area) = match source.rsplit_once('!') {
        Some((name, rest)) => {
            let name = name.trim().trim_matches('\'').replace("''", "'");
            match wb.sheets.iter().position(|sh| sh.name == name) {
                Some(i) => (i, rest),
                None => return Vec::new(),
            }
        }
        None => (sheet, source),
    };
    let (from, to) = match area.split_once(':') {
        Some((a, b)) => (a, b),
        None => (area, area),
    };
    let (Some(a), Some(b)) = (
        crate::sheets::formula::parse_a1(from),
        crate::sheets::formula::parse_a1(to),
    ) else {
        return Vec::new();
    };
    let Some(sh) = wb.sheets.get(target) else {
        return Vec::new();
    };
    let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
    let (c0, c1) = (a.col.min(b.col), a.col.max(b.col));

    let mut out = Vec::new();
    let mut scanned = 0usize;
    'rows: for r in r0..=r1 {
        for c in c0..=c1 {
            scanned += 1;
            if scanned > LIST_SCAN_BUDGET || out.len() >= LIST_MAX_VALUES {
                break 'rows;
            }
            if let Some(cell) = sh.cells.get(CellRef::new(r, c)) {
                let text = display_text(wb, cell);
                if !text.trim().is_empty() {
                    out.push(text);
                }
            }
        }
    }
    out
}

#[wasm_bindgen]
pub fn session_validation_at(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "null".to_owned();
        };
        match sh
            .validations
            .iter()
            .find(|v| v.covers(row, col))
            .filter(|v| v.kind == crate::sheets::model::DvKind::List)
            .filter(|v| !v.hide_dropdown)
        {
            Some(v) => {
                let values = list_values(s.workbook(), sheet, v);
                if values.is_empty() {
                    return "null".to_owned();
                }
                let items: Vec<String> = values.iter().map(|x| json_string(x)).collect();
                format!("[{}]", items.join(","))
            }
            None => "null".to_owned(),
        }
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_validation_error(sheet: usize, row: u32, col: u32, input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let out = with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return String::new();
        };
        let Some(rule) = sh.validations.iter().find(|v| v.covers(row, col)) else {
            return String::new();
        };
        if rule.kind == crate::sheets::model::DvKind::List && rule.values.is_empty() {
            let resolved = list_values(s.workbook(), sheet, rule);
            if resolved.is_empty() {
                return String::new();
            }
            if resolved.iter().any(|v| v.eq_ignore_ascii_case(trimmed)) {
                return String::new();
            }
            if !rule.error_text.is_empty() {
                return rule.error_text.clone();
            }
            let shown: Vec<&str> = resolved.iter().take(6).map(String::as_str).collect();
            let ellipsis = if resolved.len() > shown.len() {
                ", …"
            } else {
                ""
            };
            return format!("must be one of: {}{ellipsis}", shown.join(", "));
        }
        let number = s.typed_number(sheet, CellRef::new(row, col), input);
        if rule.accepts(trimmed, number) != Some(false) {
            return String::new();
        }
        if !rule.error_text.is_empty() {
            return rule.error_text.clone();
        }
        if rule.kind == crate::sheets::model::DvKind::List {
            let shown: Vec<&str> = rule.values.iter().take(6).map(String::as_str).collect();
            let ellipsis = if rule.values.len() > shown.len() {
                ", …"
            } else {
                ""
            };
            return format!("must be one of: {}{ellipsis}", shown.join(", "));
        }
        let what = match rule.kind {
            crate::sheets::model::DvKind::Whole => "a whole number",
            crate::sheets::model::DvKind::Decimal => "a number",
            crate::sheets::model::DvKind::Date => "a date",
            crate::sheets::model::DvKind::Time => "a time",
            crate::sheets::model::DvKind::TextLength => "text of an allowed length",
            _ => "a permitted value",
        };
        let bound = match rule.operator {
            crate::sheets::model::DvOperator::Between => {
                format!(" between {} and {}", rule.formula1, rule.formula2)
            }
            crate::sheets::model::DvOperator::NotBetween => {
                format!(" outside {} to {}", rule.formula1, rule.formula2)
            }
            crate::sheets::model::DvOperator::Equal => format!(" equal to {}", rule.formula1),
            crate::sheets::model::DvOperator::NotEqual => {
                format!(" not equal to {}", rule.formula1)
            }
            crate::sheets::model::DvOperator::GreaterThan => {
                format!(" greater than {}", rule.formula1)
            }
            crate::sheets::model::DvOperator::LessThan => format!(" less than {}", rule.formula1),
            crate::sheets::model::DvOperator::GreaterThanOrEqual => {
                format!(" at least {}", rule.formula1)
            }
            crate::sheets::model::DvOperator::LessThanOrEqual => {
                format!(" at most {}", rule.formula1)
            }
        };
        format!(
            "must be {what}{}",
            if rule.formula1.is_empty() {
                String::new()
            } else {
                bound
            }
        )
    })
    .unwrap_or_default();
    if out.is_empty() {
        return out;
    }
    let (style, title, own) = with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.validations.iter().find(|v| v.covers(row, col)))
            .map(|r| {
                (
                    r.error_style.clone().unwrap_or_else(|| "stop".to_owned()),
                    r.error_title.clone(),
                    !r.error_text.is_empty(),
                )
            })
    })
    .flatten()
    .unwrap_or_else(|| ("stop".to_owned(), String::new(), false));
    format!(
        "{{\"style\":{},\"title\":{},\"text\":{},\"own\":{own}}}",
        json_string(&style),
        json_string(&title),
        json_string(&out)
    )
}

#[wasm_bindgen]
pub fn session_validation_prompt(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let rule = s
            .workbook()
            .sheets
            .get(sheet)?
            .validations
            .iter()
            .find(|v| v.covers(row, col))?;
        if rule.prompt_title.is_empty() && rule.prompt_text.is_empty() {
            return None;
        }
        Some(format!(
            "{{\"title\":{},\"text\":{}}}",
            json_string(&rule.prompt_title),
            json_string(&rule.prompt_text)
        ))
    })
    .flatten()
    .unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_validation_messages(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let r = s
            .workbook()
            .sheets
            .get(sheet)?
            .validations
            .iter()
            .find(|v| v.covers(row, col))?;
        let values: Vec<String> = r.values.iter().map(|v| json_string(v)).collect();
        Some(format!(
            "{{\"kind\":{},\"operator\":{},\"formula1\":{},\"formula2\":{},\
             \"values\":[{}],\"allowBlank\":{},\
             \"style\":{},\"errorTitle\":{},\"errorText\":{},\
             \"promptTitle\":{},\"promptText\":{},\"hideDropdown\":{}}}",
            json_string(r.kind.ooxml()),
            json_string(r.operator.ooxml()),
            json_string(&r.formula1),
            json_string(&r.formula2),
            values.join(","),
            r.allow_blank,
            json_string(r.error_style.as_deref().unwrap_or("stop")),
            json_string(&r.error_title),
            json_string(&r.error_text),
            json_string(&r.prompt_title),
            json_string(&r.prompt_text),
            r.hide_dropdown,
        ))
    })
    .flatten()
    .unwrap_or_default()
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_validation_messages(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    style: &str,
    titles: Vec<String>,
    hide_dropdown: bool,
) -> Result<(), JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    let get = |i: usize| titles.get(i).cloned().unwrap_or_default();
    let (et, ex, pt, px) = (get(0), get(1), get(2), get(3));
    let style = style.to_owned();
    edit_sheet_metadata(sheet, move |_, data| {
        for v in data.validations.iter_mut() {
            if v.range.start.row <= rr1
                && v.range.end.row >= rr0
                && v.range.start.col <= cc1
                && v.range.end.col >= cc0
            {
                v.error_style = (!style.is_empty() && style != "stop").then(|| style.clone());
                v.error_title = et.clone();
                v.error_text = ex.clone();
                v.prompt_title = pt.clone();
                v.prompt_text = px.clone();
                v.hide_dropdown = hide_dropdown;
            }
        }
    })
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_validation(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    kind: &str,
    op: &str,
    f1: &str,
    f2: &str,
    allow_blank: bool,
    error_text: &str,
) -> Result<(), JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    let kind = crate::sheets::model::DvKind::from_ooxml(kind);
    let numeric = matches!(
        kind,
        crate::sheets::model::DvKind::Whole
            | crate::sheets::model::DvKind::Decimal
            | crate::sheets::model::DvKind::Date
            | crate::sheets::model::DvKind::Time
            | crate::sheets::model::DvKind::TextLength
    );
    let operand = |text: &str| {
        let text = text.trim();
        if !numeric {
            return text.to_owned();
        }
        with_session(|s| s.operand_number(text))
            .flatten()
            .map_or_else(|| text.to_owned(), |n| format!("{n}"))
    };
    let (f1, f2) = (operand(f1), operand(f2));
    edit_sheet_metadata(sheet, move |_, data| {
        data.validations.retain(|v| {
            !(v.range.start.row <= rr1
                && v.range.end.row >= rr0
                && v.range.start.col <= cc1
                && v.range.end.col >= cc0)
        });
        let range = CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1));
        data.validations.push(crate::sheets::model::DataValidation {
            kind,
            operator: crate::sheets::model::DvOperator::from_ooxml(op),
            formula1: f1,
            formula2: f2,
            allow_blank,
            error_text: error_text.trim().to_owned(),
            ..crate::sheets::model::DataValidation::none(range)
        });
    })
}

#[wasm_bindgen]
pub fn session_clear_validation(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        data.validations.retain(|v| {
            !(v.range.start.row <= r1
                && v.range.end.row >= r0
                && v.range.start.col <= c1
                && v.range.end.col >= c0)
        });
    })
}

fn cf_rule_from_kind(kind: &str, a: f64, b: f64, text: &str) -> Result<CfRule, String> {
    Ok(match kind {
        "gt" => CfRule::GreaterThan(a),
        "lt" => CfRule::LessThan(a),
        "eq" => CfRule::EqualTo(a),
        "between" => CfRule::Between(a.min(b), a.max(b)),
        "contains" => CfRule::TextContains(text.to_owned()),
        "colorscale" => {
            let colors: Vec<String> = text
                .split(',')
                .map(|c| c.trim().trim_start_matches('#').to_ascii_uppercase())
                .filter(|c| c.len() == 6)
                .collect();
            if colors.len() < 2 {
                return Err("a colour scale needs at least two colours".to_owned());
            }
            CfRule::ColorScale(colors)
        }
        "databar" => CfRule::DataBar(text.trim().trim_start_matches('#').to_ascii_uppercase()),
        "top" | "bottom" | "toppct" | "bottompct" => CfRule::Top10 {
            rank: (a as u32).max(1),
            bottom: kind.starts_with("bottom"),
            percent: kind.ends_with("pct"),
        },
        "above" | "below" => CfRule::AboveAverage {
            below: kind == "below",
            equal: false,
        },
        "duplicate" => CfRule::DuplicateValues { unique: false },
        "unique" => CfRule::DuplicateValues { unique: true },
        "formula" => {
            let body = text.trim().strip_prefix('=').unwrap_or(text.trim()).trim();
            if body.is_empty() {
                return Err("a formula rule needs a formula".to_owned());
            }
            crate::sheets::formula::parse(body)
                .map_err(|e| format!("that formula does not parse: {e}"))?;
            CfRule::Expression(body.to_owned())
        }
        _ => return Err("unknown conditional-format rule".to_owned()),
    })
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_add_cf(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    kind: &str,
    a: f64,
    b: f64,
    text: &str,
    fill: &str,
) -> Result<(), JsError> {
    session_add_cf_styled(sheet, r0, c0, r1, c1, kind, a, b, text, fill, "")
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_add_cf_styled(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    kind: &str,
    a: f64,
    b: f64,
    text: &str,
    fill: &str,
    font_color: &str,
) -> Result<(), JsError> {
    let rule = cf_rule_from_kind(kind, a, b, text).map_err(|e| JsError::new(&e))?;
    let fill = fill.trim().trim_start_matches('#').to_ascii_uppercase();
    let font = font_color
        .trim()
        .trim_start_matches('#')
        .to_ascii_uppercase();
    let font = (font.len() == 6 && font.chars().all(|c| c.is_ascii_hexdigit())).then_some(font);
    edit_sheet_metadata(sheet, move |_, data| {
        let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
        let next = data
            .conditional_formats
            .iter()
            .map(|c| c.priority)
            .max()
            .unwrap_or(0)
            + 1;
        let mut cf = ConditionalFormat::new(
            CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
            rule,
            fill,
        );
        cf.priority = next;
        cf.font_color = font;
        data.conditional_formats.push(cf);
    })
}

#[wasm_bindgen]
pub fn session_clear_cf(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        data.conditional_formats.retain(|cf| {
            !(cf.range.start.row <= r1
                && cf.range.end.row >= r0
                && cf.range.start.col <= c1
                && cf.range.end.col >= c0)
        });
    })
}

#[wasm_bindgen]
pub fn session_set_comment(
    sheet: usize,
    row: u32,
    col: u32,
    text: &str,
    author: &str,
    created: &str,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        let existing = data
            .comments
            .iter()
            .position(|c| c.at.row == row && c.at.col == col);
        let text = text.trim();
        if text.is_empty() {
            if let Some(i) = existing {
                data.comments.remove(i);
            }
            return;
        }
        let mut thread = match existing {
            Some(i) => data.comments.remove(i),
            None => CellComment::note(CellRef::new(row, col), "", None),
        };
        thread.text = text.to_owned();
        if !author.is_empty() {
            thread.author = Some(author.to_owned());
        }
        if !created.is_empty() {
            thread.created = Some(created.to_owned());
        }
        data.comments.push(thread);
    })
}

#[wasm_bindgen]
pub fn session_create_table(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    name: &str,
    has_headers: bool,
) -> Result<String, JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    let taken: Vec<String> = with_session(|s| {
        s.workbook()
            .sheets
            .iter()
            .flat_map(|sh| sh.tables.iter().map(|t| t.name.to_ascii_lowercase()))
            .collect()
    })
    .unwrap_or_default();
    let base = {
        let trimmed = name.trim();
        if trimmed.is_empty() { "Table" } else { trimmed }
    };
    let mut final_name = base.to_owned();
    let mut n = 1;
    while taken.contains(&final_name.to_ascii_lowercase()) {
        n += 1;
        final_name = format!("{base}{n}");
    }

    let headers: Vec<String> = with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return Vec::new();
        };
        (cc0..=cc1)
            .map(|c| {
                if !has_headers {
                    return String::new();
                }
                sh.cells
                    .get(CellRef::new(rr0, c))
                    .map(|cell| value_text(s.workbook(), &cell.value))
                    .unwrap_or_default()
            })
            .collect()
    })
    .unwrap_or_default();

    let mut names: Vec<String> = Vec::new();
    for (i, header) in headers.iter().enumerate() {
        let mut candidate = header.trim().to_owned();
        if candidate.is_empty() {
            candidate = format!("Column{}", i + 1);
        }
        let mut unique = candidate.clone();
        let mut k = 1;
        while names
            .iter()
            .any(|n: &String| n.eq_ignore_ascii_case(&unique))
        {
            k += 1;
            unique = format!("{candidate}{k}");
        }
        names.push(unique);
    }

    let id = with_session(|s| {
        s.workbook()
            .sheets
            .iter()
            .flat_map(|sh| sh.tables.iter().map(|t| t.id))
            .max()
            .unwrap_or(0)
            + 1
    })
    .unwrap_or(1);

    let created = final_name.clone();
    let columns: Vec<crate::sheets::model::TableColumn> = names
        .into_iter()
        .enumerate()
        .map(|(i, n)| crate::sheets::model::TableColumn {
            id: i as u32 + 1,
            name: n,
            totals_row_function: None,
            totals_row_label: None,
            calculated_column_formula: None,
            totals_row_formula: None,
        })
        .collect();
    edit_sheet_metadata(sheet, move |_, data| {
        data.tables.push(Table {
            id,
            name: final_name.clone(),
            display_name: final_name,
            range: CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
            header_row_count: u32::from(has_headers),
            totals_row_count: 0,
            columns,
            auto_filter: Some(AutoFilter::new(CellRange::new(
                CellRef::new(rr0, cc0),
                CellRef::new(rr1, cc1),
            ))),
            style: [
                ("name".to_owned(), "TableStyleMedium2".to_owned()),
                ("showRowStripes".to_owned(), "1".to_owned()),
            ]
            .into_iter()
            .collect(),
            attrs: Default::default(),
        });
    })?;
    Ok(created)
}

#[wasm_bindgen]
pub fn session_remove_table(sheet: usize, row: u32, col: u32) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        data.tables.retain(|t| {
            !(row >= t.range.start.row
                && row <= t.range.end.row
                && col >= t.range.start.col
                && col <= t.range.end.col)
        });
    })
}

pub(crate) fn totals_subtotal_code(func: &str) -> Option<u32> {
    Some(match func {
        "average" => 101,
        "count" => 103,
        "countNums" => 102,
        "max" => 104,
        "min" => 105,
        "stdDev" => 107,
        "sum" => 109,
        "var" => 110,
        _ => return None,
    })
}

#[wasm_bindgen]
pub fn session_set_totals_function(
    sheet: usize,
    row: u32,
    col: u32,
    func: &str,
) -> Result<(), JsError> {
    let func = func.to_owned();
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(sh) = session.workbook().sheets.get(sheet).cloned() else {
            return Ok(());
        };
        let Some(t) = sh.tables.iter().find(|t| {
            row >= t.range.start.row
                && row <= t.range.end.row
                && col >= t.range.start.col
                && col <= t.range.end.col
        }) else {
            return Ok(());
        };
        if t.totals_row_count == 0 {
            return Err(JsError::new("this table has no totals row"));
        }
        let Some(index) = (col.checked_sub(t.range.start.col)).map(|i| i as usize) else {
            return Ok(());
        };
        let Some(column) = t.columns.get(index) else {
            return Ok(());
        };
        let at = CellRef::new(t.range.end.row, col);
        let text = match totals_subtotal_code(&func) {
            Some(code) => format!("=SUBTOTAL({code},{}[{}])", t.name, column.name),
            None => String::new(),
        };

        let mut data = SheetMetadata::capture(&sh);
        if let Some(t) = table_at_mut(&mut data.tables, row, col)
            && let Some(c) = t.columns.get_mut(index)
        {
            c.totals_row_function = (!func.is_empty()).then(|| func.clone());
            if !func.is_empty() {
                c.totals_row_label = None;
            }
        }
        let cell_op = session.input_edit(sheet, at, &text);
        session
            .edit(EditOperation::Batch(vec![
                EditOperation::set_sheet_metadata(sheet, data),
                cell_op,
            ]))
            .map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_totals_functions(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(t) = s.workbook().sheets.get(sheet).and_then(|sh| {
            sh.tables.iter().find(|t| {
                row >= t.range.start.row
                    && row <= t.range.end.row
                    && col >= t.range.start.col
                    && col <= t.range.end.col
            })
        }) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = t
            .columns
            .iter()
            .map(|c| json_string(c.totals_row_function.as_deref().unwrap_or_default()))
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_rename_table(sheet: usize, row: u32, col: u32, name: &str) -> Result<(), JsError> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err(JsError::new("a table needs a name"));
    }
    if name.chars().next().is_some_and(|c| c.is_ascii_digit())
        || name
            .chars()
            .any(|c| !(c.is_alphanumeric() || c == '_' || c == '.'))
    {
        return Err(JsError::new(
            "a table name must start with a letter and hold only letters, digits, _ or .",
        ));
    }
    let clash = with_session(|s| {
        s.workbook().sheets.iter().enumerate().any(|(i, sh)| {
            sh.tables.iter().any(|t| {
                t.name.eq_ignore_ascii_case(&name)
                    && !(i == sheet
                        && row >= t.range.start.row
                        && row <= t.range.end.row
                        && col >= t.range.start.col
                        && col <= t.range.end.col)
            })
        })
    })
    .unwrap_or(false);
    if clash {
        return Err(JsError::new("another table already has that name"));
    }
    edit_sheet_metadata(sheet, move |_, data| {
        if let Some(t) = table_at_mut(&mut data.tables, row, col) {
            t.name = name.clone();
            t.display_name = name.clone();
        }
    })
}

#[wasm_bindgen]
pub fn session_set_table_style(
    sheet: usize,
    row: u32,
    col: u32,
    style: &str,
    flags: u32,
) -> Result<(), JsError> {
    let style = style.to_owned();
    edit_sheet_metadata(sheet, move |_, data| {
        if let Some(t) = table_at_mut(&mut data.tables, row, col) {
            for (bit, key) in [
                (1, "showRowStripes"),
                (2, "showColumnStripes"),
                (4, "showFirstColumn"),
                (8, "showLastColumn"),
            ] {
                t.style
                    .insert(key.to_owned(), u8::from(flags & bit != 0).to_string());
            }
            if style.is_empty() {
                t.style.remove("name");
            } else {
                t.style.insert("name".to_owned(), style.clone());
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_set_table_headers(
    sheet: usize,
    row: u32,
    col: u32,
    on: bool,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        if let Some(t) = table_at_mut(&mut data.tables, row, col) {
            t.header_row_count = u32::from(on);
        }
    })
}

#[wasm_bindgen]
pub fn session_table_style_preview(style: &str) -> String {
    with_session(|s| {
        let c = table_style_colors(s.workbook(), style);
        format!(
            "{{\"headerFill\":{},\"headerText\":{},\"bodyFill\":{},\"bandFill\":{},\"border\":{}}}",
            json_string(&c.header_fill),
            json_string(&c.header_text),
            json_string(&c.body_fill),
            json_string(&c.band_fill),
            json_string(&c.border),
        )
    })
    .unwrap_or_else(|| "null".to_owned())
}

pub(crate) fn table_at_mut(tables: &mut [Table], row: u32, col: u32) -> Option<&mut Table> {
    tables.iter_mut().find(|t| {
        row >= t.range.start.row
            && row <= t.range.end.row
            && col >= t.range.start.col
            && col <= t.range.end.col
    })
}

#[wasm_bindgen]
pub fn session_table_totals(sheet: usize, row: u32, col: u32, on: bool) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(sh) = session.workbook().sheets.get(sheet).cloned() else {
            return Ok(());
        };
        let Some(t) = sh.tables.iter().find(|t| {
            row >= t.range.start.row
                && row <= t.range.end.row
                && col >= t.range.start.col
                && col <= t.range.end.col
        }) else {
            return Ok(());
        };
        if (t.totals_row_count > 0) == on {
            return Ok(());
        }
        let first_col = t.range.start.col;
        let last_col = t.range.end.col;
        let totals_row = if on {
            t.range.end.row + 1
        } else {
            t.range.end.row
        };

        let mut data = SheetMetadata::capture(&sh);
        if let Some(t) = table_at_mut(&mut data.tables, row, col) {
            t.totals_row_count = u32::from(on);
            if on {
                t.range.end.row += 1;
            } else {
                t.range.end.row = t.range.end.row.saturating_sub(1);
            }
            if let Some(c) = t.columns.first_mut() {
                c.totals_row_label = on.then(|| "Total".to_owned());
            }
            if !on {
                for c in t.columns.iter_mut() {
                    c.totals_row_function = None;
                    c.totals_row_label = None;
                }
            }
        }

        let mut ops = vec![EditOperation::set_sheet_metadata(sheet, data)];
        for c in first_col..=last_col {
            let at = CellRef::new(totals_row, c);
            let text = if on && c == first_col { "Total" } else { "" };
            ops.push(session.input_edit(sheet, at, text));
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_table_autoexpand(sheet: usize, row: u32, col: u32) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        for table in data.tables.iter_mut() {
            let bottom = table.range.end.row;
            let within_cols = col >= table.range.start.col && col <= table.range.end.col;
            let within_rows = row >= table.range.start.row && row <= table.range.end.row;
            if within_cols && table.totals_row_count == 0 && row == bottom + 1 {
                table.range.end.row = row;
                if let Some(filter) = table.auto_filter.as_mut() {
                    filter.range = table.range;
                }
                return;
            }
            if within_rows && col == table.range.end.col + 1 {
                table.range.end.col = col;
                let next = table.columns.len() + 1;
                let mut name = format!("Column{next}");
                let mut k = next;
                while table
                    .columns
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(&name))
                {
                    k += 1;
                    name = format!("Column{k}");
                }
                table.columns.push(crate::sheets::model::TableColumn {
                    id: table.columns.len() as u32 + 1,
                    name,
                    totals_row_function: None,
                    totals_row_label: None,
                    calculated_column_formula: None,
                    totals_row_formula: None,
                });
                if let Some(filter) = table.auto_filter.as_mut() {
                    filter.range = table.range;
                }
                return;
            }
        }
    })
}

pub(crate) fn table_json(workbook: &Workbook, t: &Table) -> String {
    let flag = |key: &str| {
        matches!(
            t.style.get(key).map(String::as_str),
            Some("1") | Some("true")
        )
    };
    let style = t.style.get("name").map(String::as_str).unwrap_or_default();
    let c = table_style_colors(workbook, style);
    let cols: Vec<String> = t.columns.iter().map(|c| json_string(&c.name)).collect();
    format!(
        "{{\"name\":{},\"style\":{},\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{},\
         \"headers\":{},\"totals\":{},\"stripes\":{},\"colStripes\":{},\
         \"firstCol\":{},\"lastCol\":{},\
         \"headerFill\":{},\"headerText\":{},\"bodyFill\":{},\"bodyText\":{},\
         \"bandFill\":{},\"border\":{},\"cols\":[{}]}}",
        json_string(&t.name),
        json_string(style),
        t.range.start.row,
        t.range.start.col,
        t.range.end.row,
        t.range.end.col,
        t.header_row_count,
        t.totals_row_count,
        flag("showRowStripes"),
        flag("showColumnStripes"),
        flag("showFirstColumn"),
        flag("showLastColumn"),
        json_string(&c.header_fill),
        json_string(&c.header_text),
        json_string(&c.body_fill),
        json_string(&c.body_text),
        json_string(&c.band_fill),
        json_string(&c.border),
        cols.join(","),
    )
}

#[wasm_bindgen]
pub fn session_table_at(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(t) = s.workbook().sheets.get(sheet).and_then(|sh| {
            sh.tables.iter().find(|t| {
                row >= t.range.start.row
                    && row <= t.range.end.row
                    && col >= t.range.start.col
                    && col <= t.range.end.col
            })
        }) else {
            return "null".to_owned();
        };
        table_json(s.workbook(), t)
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_tables(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = sh
            .tables
            .iter()
            .map(|t| table_json(s.workbook(), t))
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_chart_defs(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<ChartWire> = sh
            .charts
            .iter()
            .enumerate()
            .map(|(i, c)| chart_to_wire(c, i))
            .collect();
        serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_owned())
    })
    .unwrap_or_else(|| "[]".to_owned())
}

pub(crate) fn range_a1(range: &CellRange) -> String {
    let cell = |c: CellRef| {
        format!(
            "{}{}",
            crate::sheets::formula::column_to_letters(c.col),
            c.row + 1
        )
    };
    if range.start == range.end {
        cell(range.start)
    } else {
        format!("{}:{}", cell(range.start), cell(range.end))
    }
}

pub(crate) fn describe_cf_rule(rule: &CfRule) -> String {
    match rule {
        CfRule::GreaterThan(x) => format!("greater than {x}"),
        CfRule::LessThan(x) => format!("less than {x}"),
        CfRule::EqualTo(x) => format!("equal to {x}"),
        CfRule::Between(a, b) => format!("between {a} and {b}"),
        CfRule::GreaterThanOrEqual(x) => format!("greater than or equal to {x}"),
        CfRule::LessThanOrEqual(x) => format!("less than or equal to {x}"),
        CfRule::NotEqualTo(x) => format!("not equal to {x}"),
        CfRule::NotBetween(a, b) => format!("not between {a} and {b}"),
        CfRule::TextContains(t) => format!("text contains \"{t}\""),
        CfRule::ColorScale(c) => format!("colour scale ({} stops)", c.len()),
        CfRule::DataBar(_) => "data bar".to_owned(),
        CfRule::Top10 {
            rank,
            bottom,
            percent,
        } => format!(
            "{} {rank}{}",
            if *bottom { "bottom" } else { "top" },
            if *percent { "%" } else { "" }
        ),
        CfRule::AboveAverage { below, equal } => format!(
            "{} average{}",
            if *below { "below" } else { "above" },
            if *equal { " (or equal)" } else { "" }
        ),
        CfRule::DuplicateValues { unique } => if *unique {
            "appears only once"
        } else {
            "duplicated"
        }
        .to_owned(),
        CfRule::Expression(f) => format!("formula ={f}"),
    }
}

#[wasm_bindgen]
pub fn session_delete_cf_rule(sheet: usize, index: usize) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        if index < data.conditional_formats.len() {
            data.conditional_formats.remove(index);
        }
    })
}

#[wasm_bindgen]
pub fn session_reorder_cf_rule(sheet: usize, index: usize, up: bool) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        let n = data.conditional_formats.len();
        if index >= n {
            return;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| {
            let p = data.conditional_formats[i].priority;
            (if p == 0 { u32::MAX } else { p }, i)
        });
        let Some(pos) = order.iter().position(|&i| i == index) else {
            return;
        };
        let swap_with = if up {
            if pos == 0 {
                return;
            }
            pos - 1
        } else {
            if pos + 1 >= n {
                return;
            }
            pos + 1
        };
        order.swap(pos, swap_with);
        for (rank, &i) in order.iter().enumerate() {
            data.conditional_formats[i].priority = rank as u32 + 1;
        }
    })
}

#[wasm_bindgen]
pub fn session_set_cf_stop(sheet: usize, index: usize, stop: bool) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        if let Some(cf) = data.conditional_formats.get_mut(index) {
            cf.stop_if_true = stop;
        }
    })
}

#[wasm_bindgen]
pub fn session_trace(sheet: usize, row: u32, col: u32, deps: bool) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let at = CellRef::new(row, col);
        let blocks: Vec<(usize, u32, u32, u32, u32)> = if deps {
            crate::sheets::eval::dependents_of(wb, sheet, at)
                .into_iter()
                .map(|(si, r, c)| (si, r, c, r, c))
                .collect()
        } else {
            crate::sheets::eval::precedents_of(wb, sheet, at)
        };
        let items: Vec<String> = blocks
            .iter()
            .map(|(si, r0, c0, r1, c1)| {
                format!("{{\"s\":{si},\"r0\":{r0},\"c0\":{c0},\"r1\":{r1},\"c1\":{c1}}}")
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_filter_regions(sheet: usize) -> String {
    with_session(|s| {
        let sh = s.workbook().sheets.get(sheet)?;
        let regions: Vec<String> = sheet_filters(sh)
            .map(|(_, f)| {
                let cols: Vec<String> = f
                    .rules
                    .keys()
                    .map(|off| (f.range.start.col.saturating_add(*off)).to_string())
                    .collect();
                format!(
                    "{{\"r0\":{},\"c0\":{},\"c1\":{},\"cols\":[{}]}}",
                    f.range.start.row,
                    f.range.start.col,
                    f.range.end.col,
                    cols.join(",")
                )
            })
            .collect();
        Some(format!(
            "{{\"hidden\":{},\"regions\":[{}]}}",
            sh.filter_hidden.len(),
            regions.join(",")
        ))
    })
    .flatten()
    .unwrap_or_else(|| "{\"hidden\":0,\"regions\":[]}".to_owned())
}

#[wasm_bindgen]
pub fn session_set_filter_range(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let range = CellRange::new(
        CellRef::new(r0.min(r1), c0.min(c1)),
        CellRef::new(r1.max(r0), c1.max(c0)),
    );
    commit_filter(sheet, FilterSite::Sheet, Some(AutoFilter::new(range)))
}

#[wasm_bindgen]
pub fn session_clear_filter(sheet: usize) -> Result<(), JsError> {
    commit_filter(sheet, FilterSite::Sheet, None)
}

#[wasm_bindgen]
pub fn session_clear_filter_rules(sheet: usize) -> Result<(), JsError> {
    let Some(mut f) = sheet_filter(sheet) else {
        return Ok(());
    };
    f.rules.clear();
    commit_filter(sheet, FilterSite::Sheet, Some(f))
}

#[wasm_bindgen]
pub fn session_rows_hidden_by_values(sheet: usize, col: u32, values: &str) -> String {
    let kept: Vec<String> = serde_json::from_str(values).unwrap_or_default();
    let out = with_session(|s| {
        let wb = s.workbook();
        let sh = wb.sheets.get(sheet)?;
        let (_, filter) = filter_at_col(sh, col)?;
        if kept.is_empty() {
            return Some(String::from("[]"));
        }
        let hidden: Vec<String> = (filter.body_start()..=filter.range.end.row)
            .filter(|&row| {
                let value = filter_operands(wb, sh, row, col).0;
                !kept.iter().any(|k| k.eq_ignore_ascii_case(&value))
            })
            .map(|row| row.to_string())
            .collect();
        Some(format!("[{}]", hidden.join(",")))
    })
    .flatten();
    out.unwrap_or_else(|| "[]".to_owned())
}

fn filter_value_kind(text: &str, num: Option<f64>) -> u8 {
    if text.is_empty() {
        2
    } else if num.is_some() {
        0
    } else {
        1
    }
}

fn filter_value_order(a: &(String, Option<f64>), b: &(String, Option<f64>)) -> Ordering {
    let (at, an) = (a.0.as_str(), a.1);
    let (bt, bn) = (b.0.as_str(), b.1);
    filter_value_kind(at, an)
        .cmp(&filter_value_kind(bt, bn))
        .then_with(|| match (an, bn) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            _ => Ordering::Equal,
        })
        .then_with(|| {
            at.chars()
                .flat_map(char::to_lowercase)
                .cmp(bt.chars().flat_map(char::to_lowercase))
        })
        .then_with(|| at.cmp(bt))
}

#[wasm_bindgen]
pub fn session_filter_values(sheet: usize, col: u32) -> String {
    let empty = "{\"values\":[],\"truncated\":0,\"custom\":0}".to_owned();
    let out = with_session(|s| {
        let wb = s.workbook();
        let sh = wb.sheets.get(sheet)?;
        let (_, filter) = filter_at_col(sh, col)?;
        let off = col - filter.range.start.col;
        let checked: Option<&Vec<String>> = match filter.rules.get(&off) {
            Some(FilterRule::Values(v)) => Some(v),
            _ => None,
        };
        let custom = matches!(filter.rules.get(&off), Some(FilterRule::Custom { .. }));

        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut values: Vec<(String, Option<f64>)> = Vec::new();
        let mut truncated = false;
        for row in filter.body_start()..=filter.range.end.row {
            if !row_passes(wb, sh, filter, row, Some(off)) {
                continue;
            }
            if seen.len() >= MAX_FILTER_VALUES {
                truncated = true;
                break;
            }
            let (text, num) = filter_operands(wb, sh, row, col);
            if seen.insert(text.clone()) {
                values.push((text, num));
            }
        }
        values.sort_by(filter_value_order);
        let items: Vec<String> = values
            .iter()
            .map(|(v, _)| {
                let on = checked.is_none_or(|c| c.iter().any(|x| x.eq_ignore_ascii_case(v)));
                format!("{{\"v\":{},\"c\":{}}}", json_string(v), u8::from(on))
            })
            .collect();
        Some(format!(
            "{{\"values\":[{}],\"truncated\":{},\"custom\":{}}}",
            items.join(","),
            u8::from(truncated),
            u8::from(custom)
        ))
    })
    .flatten();
    out.unwrap_or(empty)
}

#[wasm_bindgen]
pub fn session_set_filter_values(
    sheet: usize,
    col: u32,
    values: Vec<String>,
) -> Result<(), JsError> {
    let Some((site, mut f)) = filter_for_col(sheet, col) else {
        return Ok(());
    };
    let off = col - f.range.start.col;
    if values.is_empty() {
        f.rules.remove(&off);
    } else {
        f.rules.insert(off, FilterRule::Values(values));
    }
    commit_filter(sheet, site, Some(f))
}

#[wasm_bindgen]
pub fn session_set_filter_custom(
    sheet: usize,
    col: u32,
    op: &str,
    val: &str,
    op2: &str,
    val2: &str,
    and: bool,
) -> Result<(), JsError> {
    let Some((site, mut f)) = filter_for_col(sheet, col) else {
        return Ok(());
    };
    let off = col - f.range.start.col;
    if op.is_empty() {
        f.rules.remove(&off);
    } else {
        f.rules.insert(
            off,
            FilterRule::Custom {
                first: CustomFilter {
                    op: FilterOp::from_ooxml(op),
                    value: val.to_owned(),
                },
                second: (!op2.is_empty()).then(|| CustomFilter {
                    op: FilterOp::from_ooxml(op2),
                    value: val2.to_owned(),
                }),
                and,
            },
        );
    }
    commit_filter(sheet, site, Some(f))
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_font_color(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    hex: &str,
    theme_slot: i32,
    theme_tint: f64,
) -> Result<(), JsError> {
    let color = (!hex.is_empty()).then(|| hex.to_owned());
    let theme = theme_link(theme_slot, theme_tint);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.set_font_color(color.clone(), theme)
    })
}

#[derive(Clone, Copy)]
pub(crate) struct StatsLimits {
    pub scan: usize,
    pub distinct: usize,
    pub key_bytes: usize,
    pub top: usize,
}

impl Default for StatsLimits {
    fn default() -> Self {
        Self {
            scan: 2_000_000,
            distinct: 100_000,
            key_bytes: 4 << 20,
            top: 10,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ValueKind {
    Number,
    Date,
    Text,
    Bool,
    Error,
}

impl ValueKind {
    fn tag(self) -> &'static str {
        match self {
            ValueKind::Number => "number",
            ValueKind::Date => "date",
            ValueKind::Text => "text",
            ValueKind::Bool => "boolean",
            ValueKind::Error => "error",
        }
    }
}

fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TypeCounts {
    pub number: u64,
    pub date: u64,
    pub text: u64,
    pub number_as_text: u64,
    pub boolean: u64,
    pub error: u64,
    pub formula: u64,
}

#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NumericStats {
    pub count: u64,
    pub sum: Option<f64>,
    pub avg: Option<f64>,
    pub median: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub stdev: Option<f64>,
    pub stdevp: Option<f64>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FreqEntry {
    pub value: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub count: u64,
}

#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FreqOther {
    pub values: u64,
    pub count: u64,
}

#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ColumnStats {
    pub rows: u64,
    pub cols: u64,
    pub cells: u64,
    pub count: u64,
    pub empty: u64,
    pub unique: u64,
    pub unique_exact: bool,
    pub truncated: bool,
    pub types: TypeCounts,
    pub errors: std::collections::BTreeMap<String, u64>,
    pub numeric: NumericStats,
    pub frequency: Vec<FreqEntry>,
    pub frequency_other: FreqOther,
}

fn clamp_rect(r0: u32, c0: u32, r1: u32, c1: u32) -> (u32, u32, u32, u32) {
    use crate::sheets::model::{GRID_MAX_COL, GRID_MAX_ROW};
    (
        r0.min(r1).min(GRID_MAX_ROW),
        c0.min(c1).min(GRID_MAX_COL),
        r0.max(r1).min(GRID_MAX_ROW),
        c0.max(c1).min(GRID_MAX_COL),
    )
}

impl ColumnStats {
    fn over(r0: u32, c0: u32, r1: u32, c1: u32) -> Self {
        let (lo_row, lo_col, hi_row, hi_col) = clamp_rect(r0, c0, r1, c1);
        let rows = u64::from(hi_row - lo_row) + 1;
        let cols = u64::from(hi_col - lo_col) + 1;
        Self {
            rows,
            cols,
            cells: rows * cols,
            empty: rows * cols,
            unique_exact: true,
            ..Self::default()
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn column_stats(
    wb: &Workbook,
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    limits: StatsLimits,
) -> ColumnStats {
    use std::collections::hash_map::Entry;

    let (lo_row, lo_col, hi_row, hi_col) = clamp_rect(r0, c0, r1, c1);
    let mut out = ColumnStats::over(r0, c0, r1, c1);
    let Some(sh) = wb.sheets.get(sheet) else {
        return out;
    };

    let mut nums: Vec<f64> = Vec::new();
    let mut freq: std::collections::HashMap<(ValueKind, String), (u64, String)> =
        std::collections::HashMap::new();
    let mut tracked = 0u64;
    let mut key_bytes = 0usize;
    let mut untracked = 0u64;

    for (examined, (at, cell)) in sh.cells.row_band(lo_row, hi_row).enumerate() {
        if examined >= limits.scan {
            out.truncated = true;
            break;
        }
        if at.col < lo_col || at.col > hi_col {
            continue;
        }
        if cell.value.is_empty() {
            continue;
        }
        out.count += 1;
        if cell.formula.is_some() {
            out.types.formula += 1;
        }

        let (kind, key) = match &cell.value {
            CellValue::Number(n) => {
                out.numeric.count += 1;
                nums.push(*n);
                let is_date = crate::sheets::layout::cell_number_format(wb, cell)
                    .is_some_and(crate::sheets::io::is_date_format);
                if is_date {
                    out.types.date += 1;
                    (ValueKind::Date, format!("{n}"))
                } else {
                    out.types.number += 1;
                    (ValueKind::Number, format!("{n}"))
                }
            }
            CellValue::Bool(b) => {
                out.types.boolean += 1;
                (
                    ValueKind::Bool,
                    if *b { "TRUE" } else { "FALSE" }.to_owned(),
                )
            }
            CellValue::Error(e) => {
                out.types.error += 1;
                *out.errors.entry(e.to_string()).or_default() += 1;
                (ValueKind::Error, e.to_string())
            }
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                let text = wb.strings.get(*id).unwrap_or_default();
                out.types.text += 1;
                if text.trim().parse::<f64>().is_ok_and(f64::is_finite) {
                    out.types.number_as_text += 1;
                }
                (ValueKind::Text, text.to_owned())
            }
            CellValue::Empty => continue,
        };

        let cost = key.len();
        match freq.entry((kind, key)) {
            Entry::Occupied(mut seen) => seen.get_mut().0 += 1,
            Entry::Vacant(slot) => {
                if tracked < limits.distinct as u64 && key_bytes + cost <= limits.key_bytes {
                    slot.insert((1, display_text(wb, cell)));
                    tracked += 1;
                    key_bytes += cost;
                } else {
                    untracked += 1;
                    out.unique_exact = false;
                }
            }
        }
    }

    out.empty = out.cells.saturating_sub(out.count);
    out.unique = tracked;

    if !nums.is_empty() {
        nums.sort_unstable_by(f64::total_cmp);
        let n = nums.len();
        let sum: f64 = nums.iter().sum();
        let mean = sum / n as f64;
        let median = if n % 2 == 1 {
            nums[n / 2]
        } else {
            (nums[n / 2 - 1] + nums[n / 2]) / 2.0
        };
        let ss: f64 = nums.iter().map(|v| (v - mean) * (v - mean)).sum();
        out.numeric.sum = finite(sum);
        out.numeric.avg = finite(mean);
        out.numeric.median = finite(median);
        out.numeric.min = finite(nums[0]);
        out.numeric.max = finite(nums[n - 1]);
        out.numeric.stdev = (n > 1)
            .then(|| (ss / (n - 1) as f64).sqrt())
            .and_then(finite);
        out.numeric.stdevp = finite((ss / n as f64).sqrt());
    }

    let mut ranked: Vec<(ValueKind, String, u64, String)> = freq
        .into_iter()
        .map(|((kind, key), (count, label))| (kind, key, count, label))
        .collect();
    ranked.sort_unstable_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    let listed = ranked.len().min(limits.top);
    out.frequency_other.values = (ranked.len() - listed) as u64;
    out.frequency_other.count = ranked[listed..].iter().map(|e| e.2).sum::<u64>() + untracked;
    out.frequency = ranked
        .into_iter()
        .take(listed)
        .map(|(kind, _, count, label)| FreqEntry {
            value: label,
            kind: kind.tag().to_owned(),
            count,
        })
        .collect();
    out
}

#[wasm_bindgen]
pub fn session_column_stats(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    let stats =
        with_session(|s| column_stats(s.workbook(), sheet, r0, c0, r1, c1, StatsLimits::default()))
            .unwrap_or_else(|| ColumnStats::over(r0, c0, r1, c1));
    serde_json::to_string(&stats).unwrap_or_else(|_| "null".to_owned())
}

#[cfg(test)]
mod filter_value_order_tests {
    use super::{
        session_filter_values, session_new, session_set_cell, session_set_filter_range,
        session_set_number_format,
    };

    fn listed(col: u32) -> Vec<String> {
        let payload: serde_json::Value =
            serde_json::from_str(&session_filter_values(0, col)).expect("payload is json");
        payload["values"]
            .as_array()
            .expect("values is an array")
            .iter()
            .map(|v| v["v"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    fn column(body: &[&str]) {
        session_new();
        session_set_cell(0, 0, 0, "n").unwrap();
        for (i, v) in body.iter().enumerate() {
            session_set_cell(0, i as u32 + 1, 0, v).unwrap();
        }
        session_set_filter_range(0, 0, 0, body.len() as u32, 0).unwrap();
    }

    #[test]
    fn numbers_list_in_numeric_order() {
        column(&["9", "10", "100", "2"]);
        assert_eq!(listed(0), ["2", "9", "10", "100"]);
    }

    #[test]
    fn kinds_do_not_interleave_and_text_ignores_case() {
        column(&["Zebra", "9", "", "apple", "100", "Apple", "2"]);
        assert_eq!(listed(0), ["2", "9", "100", "Apple", "apple", "Zebra", ""]);
    }

    #[test]
    fn a_number_held_as_text_is_text() {
        column(&["7", "'007", "2"]);
        assert_eq!(listed(0), ["2", "7", "007"]);
    }

    #[test]
    fn dates_order_chronologically() {
        column(&["2024-03-01", "2023-12-31", "2024-01-02"]);
        session_set_number_format(0, 1, 0, 3, 0, "dd/mm/yyyy").unwrap();
        assert_eq!(listed(0), ["31/12/2023", "02/01/2024", "01/03/2024"]);
    }

    #[test]
    fn the_same_column_lists_the_same_way_every_time() {
        column(&["Apple", "apple", "10", "10.0", "", "APPLE", "2"]);
        let first = listed(0);
        for _ in 0..5 {
            assert_eq!(listed(0), first);
        }
        assert_eq!(
            first
                .iter()
                .filter(|v| v.eq_ignore_ascii_case("apple"))
                .count(),
            3
        );
    }
}

#[cfg(test)]
mod filter_sort_range_tests {
    use super::{
        session_cells, session_create_table, session_filter_info, session_filter_regions,
        session_hide_rows, session_new, session_set_cell, session_set_filter_range,
        session_set_filter_values, session_sort_range_multi, session_table_at,
        session_table_totals, session_undo, with_session,
    };

    fn shown(row: u32, col: u32) -> String {
        let cells: Vec<serde_json::Value> =
            serde_json::from_str(&session_cells(0, row, col, row, col)).expect("cells are json");
        cells
            .iter()
            .find(|c| c["r"] == row && c["c"] == col)
            .and_then(|c| c["t"].as_str())
            .unwrap_or_default()
            .to_owned()
    }

    /// `filterSortRange(col)`, transcribed from misty-ui's
    /// `desktop/sheets/src/editor.dialogs.ts`.
    fn filter_sort_range(col: u32) -> Option<(u32, u32, u32, u32)> {
        let regions: serde_json::Value =
            serde_json::from_str(&session_filter_regions(0)).expect("regions are json");
        let regions = regions["regions"].as_array().expect("an array").clone();
        let num = |v: &serde_json::Value, k: &str| v[k].as_u64().unwrap_or_default() as u32;
        let i = regions
            .iter()
            .position(|r| col >= num(r, "c0") && col <= num(r, "c1"))?;
        let region = &regions[i];
        let info = session_filter_info(0);
        if i == 0 && info != "null" {
            let info: serde_json::Value = serde_json::from_str(&info).expect("info is json");
            return Some((
                num(region, "r0"),
                num(region, "c0"),
                num(&info, "r1"),
                num(region, "c1"),
            ));
        }
        let table = session_table_at(0, num(region, "r0"), col);
        if table == "null" {
            return None;
        }
        let table: serde_json::Value = serde_json::from_str(&table).expect("table is json");
        Some((
            num(region, "r0"),
            num(region, "c0"),
            num(&table, "r1") - num(&table, "totals"),
            num(region, "c1"),
        ))
    }

    fn sort_from_filter_menu(col: u32, asc: bool) {
        let (r0, c0, r1, c1) = filter_sort_range(col).expect("the column is under a filter");
        session_sort_range_multi(0, r0 + 1, c0, r1, c1, vec![col], vec![u8::from(asc)]).unwrap();
    }

    fn grid() {
        session_new();
        for (r, (a, b)) in [("n", "tag"), ("3", "c"), ("1", "a"), ("2", "b")]
            .iter()
            .enumerate()
        {
            session_set_cell(0, r as u32, 0, a).unwrap();
            session_set_cell(0, r as u32, 1, b).unwrap();
        }
    }

    #[test]
    fn a_sheet_filter_sorts_its_body_and_keeps_its_header() {
        grid();
        session_set_filter_range(0, 0, 0, 3, 1).unwrap();
        assert_eq!(filter_sort_range(0), Some((0, 0, 3, 1)));
        sort_from_filter_menu(0, true);
        assert_eq!(
            (0..4).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["n", "1", "2", "3"]
        );
        assert_eq!(
            (0..4).map(|r| shown(r, 1)).collect::<Vec<_>>(),
            ["tag", "a", "b", "c"]
        );
        sort_from_filter_menu(0, false);
        assert_eq!(
            (0..4).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["n", "3", "2", "1"]
        );
    }

    #[test]
    fn a_table_filter_sorts_only_the_table() {
        grid();
        session_set_cell(0, 4, 0, "0").unwrap();
        session_set_cell(0, 4, 1, "outside").unwrap();
        session_create_table(0, 0, 0, 3, 1, "T", true).unwrap();
        assert_eq!(session_filter_info(0), "null");
        assert_eq!(filter_sort_range(0), Some((0, 0, 3, 1)));
        sort_from_filter_menu(0, true);
        assert_eq!(
            (0..5).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["n", "1", "2", "3", "0"]
        );
        assert_eq!(shown(4, 1), "outside");
    }

    #[test]
    fn a_totals_row_stays_at_the_bottom() {
        grid();
        session_create_table(0, 0, 0, 3, 1, "T", true).unwrap();
        session_table_totals(0, 1, 0, true).unwrap();
        let table: serde_json::Value =
            serde_json::from_str(&session_table_at(0, 0, 0)).expect("table is json");
        assert_eq!(table["r1"], 4, "the totals row grew the table's range");
        assert_eq!(table["totals"], 1);
        assert_eq!(filter_sort_range(0), Some((0, 0, 3, 1)));
        let totals_before = shown(4, 1);
        sort_from_filter_menu(0, true);
        assert_eq!(
            (0..4).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["n", "1", "2", "3"]
        );
        assert_eq!(shown(4, 1), totals_before, "the totals row did not move");
    }

    fn filter_hidden() -> Vec<u32> {
        with_session(|s| {
            s.workbook().sheets[0]
                .filter_hidden
                .iter()
                .copied()
                .collect()
        })
        .unwrap_or_default()
    }

    fn hidden_flags() -> Vec<bool> {
        with_session(|s| {
            let sh = &s.workbook().sheets[0];
            (1..=3).map(|r| sh.is_row_hidden(r)).collect()
        })
        .unwrap_or_default()
    }

    fn filtered_grid() {
        session_new();
        for (r, (region, n)) in [("region", "n"), ("West", "3"), ("East", "1"), ("West", "2")]
            .iter()
            .enumerate()
        {
            session_set_cell(0, r as u32, 0, region).unwrap();
            session_set_cell(0, r as u32, 1, n).unwrap();
        }
        session_set_filter_range(0, 0, 0, 3, 1).unwrap();
        session_set_filter_values(0, 0, vec!["West".to_owned()]).unwrap();
    }

    #[test]
    fn remove_duplicates_ignores_the_rows_a_filter_is_hiding() {
        session_new();
        for (r, (region, n)) in [
            ("region", "n"),
            ("East", "1"),
            ("West", "1"),
            ("West", "1"),
            ("East", "2"),
        ]
        .iter()
        .enumerate()
        {
            session_set_cell(0, r as u32, 0, region).unwrap();
            session_set_cell(0, r as u32, 1, n).unwrap();
        }
        session_set_filter_range(0, 0, 0, 4, 1).unwrap();
        session_set_filter_values(0, 0, vec!["West".to_owned()]).unwrap();
        assert_eq!(
            filter_hidden(),
            [1, 4],
            "the two East rows are filtered out"
        );

        let removed =
            crate::sheets::wasm::clipboard::session_remove_duplicates(0, 1, 1, 4, 1).unwrap();
        assert_eq!(removed, 1, "one visible duplicate, not both visible rows");

        let regions: Vec<String> = (0..4).map(|r| shown(r, 0)).collect();
        assert_eq!(
            regions,
            ["region", "East", "West", "East"],
            "both East rows are hidden and must survive; exactly one West goes"
        );
    }

    #[test]
    fn sorting_under_a_filter_keeps_hiding_the_rows_the_filter_excludes() {
        filtered_grid();
        assert_eq!(filter_hidden(), [2], "the East row is the one filtered out");

        sort_from_filter_menu(1, true);

        for r in 1..=3 {
            let region = shown(r, 0);
            let hidden = with_session(|s| s.workbook().sheets[0].is_row_hidden(r)).unwrap();
            assert_eq!(
                hidden,
                region != "West",
                "row {r} holds {region:?} and hidden={hidden}; the filter keeps West"
            );
        }
        assert_eq!(
            (0..4).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["region", "West", "East", "West"]
        );
        assert_eq!(
            (0..4).map(|r| shown(r, 1)).collect::<Vec<_>>(),
            ["n", "2", "1", "3"]
        );
        assert_eq!(filter_hidden(), [2]);
    }

    #[test]
    fn a_row_hidden_by_hand_does_not_move_when_the_range_is_sorted() {
        session_new();
        for (r, (a, b)) in [("n", "tag"), ("3", "c"), ("1", "a"), ("2", "b")]
            .iter()
            .enumerate()
        {
            session_set_cell(0, r as u32, 0, a).unwrap();
            session_set_cell(0, r as u32, 1, b).unwrap();
        }
        session_hide_rows(0, 2, 2).unwrap();
        session_sort_range_multi(0, 1, 0, 3, 1, vec![0], vec![1]).unwrap();

        assert_eq!(
            (0..4).map(|r| shown(r, 0)).collect::<Vec<_>>(),
            ["n", "2", "1", "3"],
            "the hidden row kept its `1`; the two visible rows sorted around it"
        );
        assert_eq!(
            (0..4).map(|r| shown(r, 1)).collect::<Vec<_>>(),
            ["tag", "b", "a", "c"]
        );
        let still: Vec<bool> = with_session(|s| {
            (1..=3)
                .map(|r| s.workbook().sheets[0].is_row_hidden(r))
                .collect()
        })
        .unwrap();
        assert_eq!(still, [false, true, false]);
    }

    #[test]
    fn undoing_a_sort_under_a_filter_restores_the_order_and_the_hidden_set() {
        filtered_grid();
        let before: Vec<String> = (0..4).map(|r| shown(r, 1)).collect();
        let hidden_before = hidden_flags();
        assert_eq!(hidden_before, [false, true, false]);

        sort_from_filter_menu(1, true);
        assert_ne!(
            (0..4).map(|r| shown(r, 1)).collect::<Vec<_>>(),
            before,
            "the sort has to change something for the undo to be worth testing"
        );

        session_undo().unwrap();
        assert_eq!((0..4).map(|r| shown(r, 1)).collect::<Vec<_>>(), before);
        assert_eq!(hidden_flags(), hidden_before);
        assert_eq!(filter_hidden(), [2]);
    }

    #[test]
    fn a_filtered_list_reopens_with_its_filter_and_its_subtotal() {
        filtered_grid();
        crate::sheets::wasm::session_set_cell(0, 5, 1, "=SUBTOTAL(9,B2:B4)").unwrap();
        assert_eq!(shown(5, 1), "5", "the control: West rows 3 + 2");
        let bytes = crate::sheets::wasm::session_save_as("xlsx").unwrap();
        crate::sheets::wasm::session_open_as("xlsx", &bytes).unwrap();
        assert_eq!(filter_hidden(), [2], "the East row is the filter's again");
        assert_eq!(hidden_flags(), [false, true, false]);
        assert_eq!(shown(5, 1), "5", "SUBTOTAL(9) counted the filtered row");
    }
}

#[cfg(test)]
mod validation_readback_tests {
    use super::{
        session_clear_validation, session_new, session_set_cell, session_set_list_validation,
        session_set_list_validation_range, session_set_validation, session_validation_messages,
    };

    fn rule(row: u32, col: u32) -> serde_json::Value {
        let raw = session_validation_messages(0, row, col);
        assert!(!raw.is_empty(), "the cell has a rule");
        serde_json::from_str(&raw).expect("the binding returns json")
    }

    #[test]
    fn a_whole_number_rule_reopens_with_its_operands() {
        session_new();
        session_set_validation(
            0, 0, 0, 0, 0, "whole", "between", "1", "10", true, "1 to 10",
        )
        .unwrap();
        let r = rule(0, 0);
        assert_eq!(r["kind"], "whole");
        assert_eq!(r["operator"], "between");
        assert_eq!(r["formula1"], "1");
        assert_eq!(r["formula2"], "10");
        assert_eq!(r["allowBlank"], true);
        assert_eq!(r["errorText"], "1 to 10");
    }

    #[test]
    fn a_one_sided_rule_keeps_its_operator_and_leaves_the_second_operand_empty() {
        session_new();
        session_set_validation(0, 0, 0, 0, 0, "textLength", "lessThan", "5", "", false, "")
            .unwrap();
        let r = rule(0, 0);
        assert_eq!(r["kind"], "textLength");
        assert_eq!(r["operator"], "lessThan");
        assert_eq!(r["formula1"], "5");
        assert_eq!(r["formula2"], "");
        assert_eq!(r["allowBlank"], false);
    }

    #[test]
    fn a_list_rule_reopens_with_the_source_it_was_given() {
        session_new();
        session_set_list_validation(0, 0, 0, 0, 0, vec!["Yes".to_owned(), "No".to_owned()])
            .unwrap();
        let r = rule(0, 0);
        assert_eq!(r["kind"], "list");
        assert_eq!(r["values"], serde_json::json!(["Yes", "No"]));
        assert_eq!(r["formula1"], "");

        session_set_cell(0, 5, 5, "a").unwrap();
        session_set_list_validation_range(0, 1, 0, 1, 0, "$F$1:$F$3").unwrap();
        let r = rule(1, 0);
        assert_eq!(r["kind"], "list");
        assert_eq!(r["formula1"], "$F$1:$F$3");
        assert_eq!(r["values"], serde_json::json!([]));
    }

    #[test]
    fn a_cell_without_a_rule_returns_nothing() {
        session_new();
        session_set_validation(0, 0, 0, 0, 0, "whole", "between", "1", "10", true, "").unwrap();
        assert!(!session_validation_messages(0, 0, 0).is_empty());
        session_clear_validation(0, 0, 0, 0, 0).unwrap();
        assert_eq!(session_validation_messages(0, 0, 0), "");
        assert_eq!(session_validation_messages(0, 9, 9), "");
    }
}

#[cfg(test)]
mod formula_cf_tests {
    use super::{cf_rule_from_kind, session_add_cf, session_new, session_set_cell};
    use crate::sheets::wasm::axis::session_cells;
    use crate::sheets::wasm::formula::session_cf_rules;

    fn fill_at(row: u32, col: u32) -> String {
        let cells: serde_json::Value =
            serde_json::from_str(&session_cells(0, 0, 0, 20, 20)).expect("json");
        cells
            .as_array()
            .expect("an array")
            .iter()
            .find(|c| c["r"] == row && c["c"] == col)
            .and_then(|c| c["bg"].as_str())
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn a_whole_row_rule_paints_the_blank_cells_in_the_row_too() {
        session_new();
        session_set_cell(0, 1, 1, "Widget").unwrap();
        session_set_cell(0, 1, 3, "150").unwrap();
        session_set_cell(0, 2, 1, "Gadget").unwrap();
        session_set_cell(0, 2, 3, "20").unwrap();
        session_add_cf(0, 1, 1, 5, 4, "formula", 0.0, 0.0, "$D2>100", "FFD166").unwrap();

        for col in 1..=4 {
            assert_eq!(
                fill_at(1, col),
                "FFD166",
                "row 2 has D over a hundred, so every cell of it paints — \
                 including column {col}, which holds nothing"
            );
        }
        for col in 1..=4 {
            assert_eq!(fill_at(2, col), "", "row 3 has D at 20 and must not paint");
        }
    }

    #[test]
    fn a_formula_rule_highlights_whole_rows() {
        session_new();
        session_set_cell(0, 1, 3, "150").unwrap();
        session_set_cell(0, 2, 3, "50").unwrap();
        session_set_cell(0, 3, 3, "900").unwrap();
        session_add_cf(0, 1, 0, 9, 7, "formula", 0.0, 0.0, "=$D2>100", "FFC7CE").unwrap();

        assert_eq!(fill_at(1, 3), "FFC7CE", "D2's own row is highlighted");
        assert_eq!(fill_at(2, 3), "", "D3's is not");
        assert_eq!(fill_at(3, 3), "FFC7CE", "D4's is");

        let rules: serde_json::Value = serde_json::from_str(&session_cf_rules(0)).expect("json");
        assert_eq!(rules[0]["desc"], "formula =$D2>100");
        assert_eq!(rules[0]["range"], "A2:H10");
    }

    #[test]
    fn a_formula_that_does_not_parse_is_refused() {
        assert!(
            cf_rule_from_kind("formula", 0.0, 0.0, "=$D2>").is_err(),
            "an unparseable formula is not accepted"
        );
        assert!(
            cf_rule_from_kind("formula", 0.0, 0.0, "   ").is_err(),
            "and neither is an empty one"
        );
        assert_eq!(
            cf_rule_from_kind("formula", 0.0, 0.0, " =$D2>100 "),
            Ok(crate::sheets::model::CfRule::Expression(
                "$D2>100".to_owned()
            )),
            "a good one loses its `=` and its whitespace and keeps the rest"
        );
    }

    fn field_at(row: u32, col: u32, key: &str) -> String {
        let cells: serde_json::Value =
            serde_json::from_str(&session_cells(0, 0, 0, 20, 20)).expect("json");
        cells
            .as_array()
            .expect("an array")
            .iter()
            .find(|c| c["r"] == row && c["c"] == col)
            .and_then(|c| c[key].as_str())
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn a_styled_rule_paints_its_text_colour_as_well_as_its_fill() {
        use super::session_add_cf_styled;
        session_new();
        session_set_cell(0, 0, 0, "150").unwrap();
        session_set_cell(0, 1, 0, "20").unwrap();
        session_add_cf_styled(0, 0, 0, 1, 0, "gt", 100.0, 0.0, "", "FFC7CE", "9C0006").unwrap();
        assert_eq!(
            field_at(0, 0, "bg"),
            "FFC7CE",
            "the matching cell takes the fill"
        );
        assert_eq!(field_at(0, 0, "fc"), "9C0006", "and the text colour");
        assert_eq!(
            field_at(1, 0, "fc"),
            "",
            "the cell that does not match keeps its own text"
        );
        let rules: serde_json::Value = serde_json::from_str(&session_cf_rules(0)).expect("json");
        assert_eq!(
            rules[0]["font"], "9C0006",
            "the rules list reports the text colour"
        );
    }
}

#[wasm_bindgen]
pub fn session_convert_text_to_numbers(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<u32, JsError> {
    guard_protected(sheet, r0, c0, r1, c1)?;
    with_session_mut(|session| {
        let mut pending: Vec<(u32, u32, f64)> = Vec::new();
        {
            let wb = session.workbook();
            let Some(sh) = wb.sheets.get(sheet) else {
                return Ok(0);
            };
            for row in r0..=r1 {
                for col in c0..=c1 {
                    let Some(cell) = sh.cells.get(CellRef::new(row, col)) else {
                        continue;
                    };
                    if cell.formula.is_some() {
                        continue;
                    }
                    if !matches!(
                        cell.value,
                        CellValue::SharedString(_) | CellValue::InlineString(_)
                    ) {
                        continue;
                    }
                    let text = value_text(wb, &cell.value);
                    let trimmed = text.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if trimmed.eq_ignore_ascii_case("nan")
                        || trimmed.eq_ignore_ascii_case("inf")
                        || trimmed.eq_ignore_ascii_case("infinity")
                        || trimmed.eq_ignore_ascii_case("-inf")
                        || trimmed.eq_ignore_ascii_case("-infinity")
                    {
                        continue;
                    }
                    if let Ok(n) = trimmed.parse::<f64>()
                        && n.is_finite()
                    {
                        pending.push((row, col, n));
                    }
                }
            }
        }
        if pending.is_empty() {
            return Ok(0);
        }
        let changed = u32::try_from(pending.len()).unwrap_or(u32::MAX);
        let mut ops: Vec<EditOperation> = Vec::new();
        for (row, col, number) in pending {
            let at = CellRef::new(row, col);
            let style = session
                .workbook()
                .sheets
                .get(sheet)
                .and_then(|sh| sh.cells.get(at))
                .and_then(|cell| cell.style)
                .and_then(|id| session.workbook().styles.get(id))
                .cloned();
            if let Some(mut style) = style
                && style.number_format.as_deref() == Some("@")
            {
                style.number_format = None;
                let style_id = if style.is_default() {
                    None
                } else {
                    Some(session.workbook_mut().intern_style(style))
                };
                ops.push(EditOperation::SetStyle {
                    sheet,
                    at,
                    style: style_id,
                });
            }
            ops.push(EditOperation::SetValue {
                sheet,
                at,
                value: CellValue::Number(number),
            });
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)?;
        Ok(changed)
    })
}
