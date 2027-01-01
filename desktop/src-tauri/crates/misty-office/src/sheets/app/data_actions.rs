use std::collections::BTreeMap;

use crate::sheets::eval::goal_seek::GoalSeekOptions;
use crate::sheets::model::{
    CellRange, CellRef, CellValue, CustomFilter, DataValidation, DvKind, DvOperator, FilterOp,
    FilterRule,
};
use crate::sheets::sdk::autofilter::{filter_hidden_rows, filter_operands, row_passes};
use crate::sheets::transaction::Operation;
use serde_json::{Value, json};

use super::SheetSession;
use super::actions::{capture_meta, check_range_editable, range_args, u32_arg};
use super::address::{checked_range_args, parse_col_spec};

fn parse_dv_operator(s: &str) -> DvOperator {
    match s.to_ascii_lowercase().as_str() {
        "notbetween" | "not_between" => DvOperator::NotBetween,
        "equal" => DvOperator::Equal,
        "notequal" | "not_equal" => DvOperator::NotEqual,
        "greaterthan" | "greater_than" => DvOperator::GreaterThan,
        "lessthan" | "less_than" => DvOperator::LessThan,
        "greaterthanorequal" | "greater_than_or_equal" => DvOperator::GreaterThanOrEqual,
        "lessthanorequal" | "less_than_or_equal" => DvOperator::LessThanOrEqual,
        _ => DvOperator::Between,
    }
}

fn parse_filter_op(s: &str) -> FilterOp {
    match s.to_ascii_lowercase().as_str() {
        "notequal" | "ne" | "!=" => FilterOp::NotEqual,
        "greaterthan" | "gt" | ">" => FilterOp::GreaterThan,
        "greaterthanorequal" | "gte" | ">=" => FilterOp::GreaterThanOrEqual,
        "lessthan" | "lt" | "<" => FilterOp::LessThan,
        "lessthanorequal" | "lte" | "<=" => FilterOp::LessThanOrEqual,
        _ => FilterOp::Equal,
    }
}

pub(super) fn validate_cell_input(
    st: &SheetSession,
    sidx: usize,
    row: u32,
    col: u32,
    input: &str,
) -> Result<(), String> {
    let wb = st.session.workbook();
    let Some(sh) = wb.sheets.get(sidx) else {
        return Ok(());
    };
    let Some(dv) = sh.validations.iter().find(|v| {
        row >= v.range.start.row
            && row <= v.range.end.row
            && col >= v.range.start.col
            && col <= v.range.end.col
    }) else {
        return Ok(());
    };

    if dv.kind == DvKind::None {
        return Ok(());
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        if dv.allow_blank {
            return Ok(());
        }
    }
    if trimmed.starts_with('=') {
        return Ok(());
    }
    if dv.error_style.as_deref() == Some("information")
        || dv.error_style.as_deref() == Some("warning")
    {
        return Ok(());
    }

    let err_msg = || {
        if !dv.error_text.is_empty() {
            dv.error_text.clone()
        } else if !dv.error_title.is_empty() {
            dv.error_title.clone()
        } else {
            "The value doesn't match the data validation restrictions defined for this cell."
                .to_string()
        }
    };

    match dv.kind {
        DvKind::List => {
            let allowed: Vec<String> = if !dv.values.is_empty() {
                dv.values.clone()
            } else if !dv.formula1.is_empty() {
                let raw = dv.formula1.trim().trim_start_matches('=');
                if raw.starts_with('"') && raw.ends_with('"') {
                    raw[1..raw.len() - 1]
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .collect()
                } else {
                    crate::sheets::layout::chart_data::ref_text(wb, sidx, raw)
                }
            } else {
                Vec::new()
            };
            if !allowed.is_empty() && !allowed.iter().any(|a| a.eq_ignore_ascii_case(trimmed)) {
                return Err(err_msg());
            }
        }
        DvKind::Whole | DvKind::Decimal => {
            let Ok(num) = trimmed.parse::<f64>() else {
                return Err(err_msg());
            };
            if dv.kind == DvKind::Whole && num.fract().abs() > 1e-9 {
                return Err(err_msg());
            }
            let f1 = dv.formula1.trim().parse::<f64>().ok();
            let f2 = dv.formula2.trim().parse::<f64>().ok();
            if !compare_dv_num(num, dv.operator, f1, f2) {
                return Err(err_msg());
            }
        }
        DvKind::TextLength => {
            let len = trimmed.chars().count() as f64;
            let f1 = dv.formula1.trim().parse::<f64>().ok();
            let f2 = dv.formula2.trim().parse::<f64>().ok();
            if !compare_dv_num(len, dv.operator, f1, f2) {
                return Err(err_msg());
            }
        }
        _ => {}
    }

    Ok(())
}

fn compare_dv_num(val: f64, op: DvOperator, f1: Option<f64>, f2: Option<f64>) -> bool {
    let Some(a) = f1 else {
        return true;
    };
    match op {
        DvOperator::Between => f2.map_or(true, |b| val >= a.min(b) && val <= a.max(b)),
        DvOperator::NotBetween => f2.map_or(true, |b| val < a.min(b) || val > a.max(b)),
        DvOperator::Equal => (val - a).abs() < 1e-9,
        DvOperator::NotEqual => (val - a).abs() >= 1e-9,
        DvOperator::GreaterThan => val > a,
        DvOperator::LessThan => val < a,
        DvOperator::GreaterThanOrEqual => val >= a,
        DvOperator::LessThanOrEqual => val <= a,
    }
}

pub(super) fn dispatch_data(
    st: &mut SheetSession,
    sidx: usize,
    action: &str,
    p: &Value,
) -> Option<Result<Value, String>> {
    match action {
        "getFilterColumnValues" => Some(get_filter_column_values(st, sidx, p)),
        "setFilterColumn" => Some(set_filter_column(st, sidx, p)),
        "clearAllFilters" => Some(clear_all_filters(st, sidx)),
        "exitPersonalView" => {
            st.session.clear_personal_view(sidx);
            Some(Ok(Value::Null))
        }
        "sortRangeMulti" => Some(sort_range_multi(st, sidx, p)),
        "setDataValidation" => Some(set_data_validation(st, sidx, p)),
        "clearDataValidation" => Some(clear_data_validation(st, sidx, p)),
        "textToColumns" => Some(text_to_columns(st, sidx, p)),
        "convertTextToNumbers" => Some(convert_text_to_numbers(st, sidx, p)),
        "goalSeek" => Some(run_goal_seek(st, sidx, p)),
        "groupRows" => Some(adjust_outline(st, sidx, p, true, 1)),
        "ungroupRows" => Some(adjust_outline(st, sidx, p, true, -1)),
        "groupCols" => Some(adjust_outline(st, sidx, p, false, 1)),
        "ungroupCols" => Some(adjust_outline(st, sidx, p, false, -1)),
        "collapseOutline" => Some(set_outline_collapsed(st, sidx, p, true)),
        "expandOutline" => Some(set_outline_collapsed(st, sidx, p, false)),
        "columnStats" => Some(compute_column_stats(st, sidx, p)),
        _ => None,
    }
}

fn get_filter_column_values(st: &SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let col = u32_arg(p, "col", 0);
    let wb = st.session.workbook();
    let sh = wb
        .sheets
        .get(sidx)
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let af = sh
        .auto_filter
        .as_ref()
        .or_else(|| {
            sh.tables
                .iter()
                .filter_map(|t| t.auto_filter.as_ref())
                .find(|af| col >= af.range.start.col && col <= af.range.end.col)
        })
        .filter(|af| (af.range.start.col..=af.range.end.col).contains(&col))
        .ok_or_else(|| "The filters on this sheet don't reach this column.".to_string())?;

    let offset = col.saturating_sub(af.range.start.col);
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for row in af.body_start()..=af.range.end.row {
        if !row_passes(wb, sh, af, row, Some(offset)) {
            continue;
        }
        let (text, _) = filter_operands(wb, sh, row, col);
        *counts.entry(text).or_insert(0) += 1;
    }

    let current_rule = af.rules.get(&offset);
    let items: Vec<Value> = counts
        .into_iter()
        .map(|(val, count)| {
            let checked = match current_rule {
                None => true,
                Some(rule) => rule.matches(&val, val.parse::<f64>().ok()),
            };
            json!({ "value": val, "count": count, "checked": checked })
        })
        .collect();

    Ok(json!({
        "col": col,
        "hasRule": current_rule.is_some(),
        "items": items,
    }))
}

fn set_filter_column(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let col = u32_arg(p, "col", 0);
    let personal = p.get("personal").and_then(Value::as_bool).unwrap_or(false);
    let clear = p.get("clear").and_then(Value::as_bool).unwrap_or(false);

    let mut meta = capture_meta(st, sidx)?;
    let af = meta
        .auto_filter
        .as_mut()
        .ok_or_else(|| "No AutoFilter active on this sheet.".to_string())?;
    if !(af.range.start.col..=af.range.end.col).contains(&col) {
        return Err("The filters on this sheet don't reach this column.".to_string());
    }
    let offset = col - af.range.start.col;

    if clear {
        af.rules.remove(&offset);
    } else if let Some(values) = p.get("values").and_then(Value::as_array) {
        let allowed: Vec<String> = values
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        af.rules.insert(offset, FilterRule::Values(allowed));
    } else if let Some(op_str) = p.get("op").and_then(Value::as_str) {
        let val = p
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let first = CustomFilter {
            op: parse_filter_op(op_str),
            value: val,
        };
        let second = p
            .get("op2")
            .and_then(Value::as_str)
            .map(|op2| CustomFilter {
                op: parse_filter_op(op2),
                value: p
                    .get("value2")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        let and = p.get("and").and_then(Value::as_bool).unwrap_or(true);
        af.rules
            .insert(offset, FilterRule::Custom { and, first, second });
    }

    if personal {
        // Compute hidden rows using a scratch clone of the sheet's autofilter
        let mut scratch = st
            .session
            .workbook()
            .sheets
            .get(sidx)
            .cloned()
            .ok_or_else(|| "Sheet not found.".to_string())?;
        scratch.auto_filter = meta.auto_filter.clone();
        let hidden = filter_hidden_rows(st.session.workbook(), &scratch);
        st.session.set_personal_filter(sidx, hidden);
        return Ok(Value::Null);
    }

    // Recompute filter_hidden on a scratch copy of the sheet with the updated autofilter
    let hidden = {
        let wb = st.session.workbook();
        let mut scratch = wb
            .sheets
            .get(sidx)
            .cloned()
            .ok_or_else(|| "Sheet not found.".to_string())?;
        scratch.auto_filter = meta.auto_filter.clone();
        filter_hidden_rows(wb, &scratch)
    };
    meta.filter_hidden = hidden;
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn clear_all_filters(st: &mut SheetSession, sidx: usize) -> Result<Value, String> {
    st.session.clear_personal_view(sidx);
    let mut meta = capture_meta(st, sidx)?;
    if let Some(af) = meta.auto_filter.as_mut() {
        af.rules.clear();
    }
    for tbl in &mut meta.tables {
        if let Some(af) = tbl.auto_filter.as_mut() {
            af.rules.clear();
        }
    }
    meta.filter_hidden.clear();
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn sort_range_multi(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (mut r1, c1, r2, c2) = checked_range_args(p)?;
    let has_headers = p
        .get("hasHeaders")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if has_headers {
        r1 = r1.saturating_add(1);
    }
    if r1 >= r2 {
        return Ok(json!({ "changed": false, "count": 0 }));
    }
    check_range_editable(st, sidx, (r1, c1, r2, c2))?;

    let keys: Vec<(u32, bool)> = match p.get("keys").and_then(Value::as_array) {
        Some(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for k in arr {
                let col = match k.get("col").filter(|v| !v.is_null()) {
                    Some(v) => parse_col_spec(v)?,
                    None => c1,
                };
                let asc = k.get("ascending").and_then(Value::as_bool).unwrap_or(true);
                out.push((col, asc));
            }
            out
        }
        None => vec![(c1, true)],
    };

    if keys.is_empty() {
        return Ok(Value::Null);
    }

    let mut rows_data: Vec<(
        Vec<(String, Option<f64>)>,
        Vec<Option<crate::sheets::model::Cell>>,
    )> = Vec::new();
    for r in r1..=r2 {
        let key_vals: Vec<(String, Option<f64>)> = keys
            .iter()
            .map(|&(col, _)| {
                let disp = st.session.cell_display(sidx, CellRef::new(r, col));
                let num = st
                    .session
                    .workbook()
                    .sheets
                    .get(sidx)
                    .and_then(|sh| sh.cells.get(CellRef::new(r, col)))
                    .and_then(|cell| match cell.value {
                        CellValue::Number(n) => Some(n),
                        _ => None,
                    });
                (disp, num)
            })
            .collect();
        let mut row_cells = Vec::with_capacity((c2 - c1 + 1) as usize);
        for c in c1..=c2 {
            let cell = st
                .session
                .workbook()
                .sheets
                .get(sidx)
                .and_then(|sh| sh.cells.get(CellRef::new(r, c)))
                .cloned();
            row_cells.push(cell);
        }
        rows_data.push((key_vals, row_cells));
    }

    rows_data.sort_by(|a, b| {
        for (idx, &(_, asc)) in keys.iter().enumerate() {
            let (ad, an) = &a.0[idx];
            let (bd, bn) = &b.0[idx];
            let a_empty = ad.trim().is_empty();
            let b_empty = bd.trim().is_empty();
            if a_empty != b_empty {
                return if a_empty {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                };
            }
            let ord = match (an, bn) {
                (Some(na), Some(nb)) => na.partial_cmp(nb).unwrap_or(std::cmp::Ordering::Equal),
                _ => ad.to_lowercase().cmp(&bd.to_lowercase()),
            };
            if ord != std::cmp::Ordering::Equal {
                return if asc { ord } else { ord.reverse() };
            }
        }
        std::cmp::Ordering::Equal
    });

    let mut ops = Vec::new();
    for (idx, (_, row_cells)) in rows_data.into_iter().enumerate() {
        let r = r1 + idx as u32;
        for (offset, cell) in row_cells.into_iter().enumerate() {
            ops.push(Operation::SetCell {
                sheet: sidx,
                at: CellRef::new(r, c1 + offset as u32),
                cell,
            });
        }
    }
    if !ops.is_empty() {
        st.session
            .edit(Operation::Batch(ops))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

fn set_data_validation(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let kind_str = p.get("kind").and_then(Value::as_str).unwrap_or("list");
    let kind = DvKind::from_ooxml(kind_str);
    let operator = p
        .get("operator")
        .and_then(Value::as_str)
        .map(parse_dv_operator)
        .unwrap_or_default();
    let formula1 = p
        .get("formula1")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let formula2 = p
        .get("formula2")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let values: Vec<String> = p
        .get("values")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let allow_blank = p.get("allowBlank").and_then(Value::as_bool).unwrap_or(true);
    let hide_dropdown = p
        .get("hideDropdown")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let error_style = p
        .get("errorStyle")
        .and_then(Value::as_str)
        .map(str::to_string);
    let error_title = p
        .get("errorTitle")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let error_text = p
        .get("errorText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prompt_title = p
        .get("promptTitle")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let prompt_text = p
        .get("promptText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let range = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2));
    let mut meta = capture_meta(st, sidx)?;
    meta.validations.retain(|v| v.range != range);
    if kind != DvKind::None {
        meta.validations.push(DataValidation {
            range,
            values,
            kind,
            operator,
            formula1,
            formula2,
            allow_blank,
            error_style,
            hide_dropdown,
            ime_mode: None,
            error_title,
            error_text,
            prompt_title,
            prompt_text,
        });
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn clear_data_validation(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let mut meta = capture_meta(st, sidx)?;
    meta.validations.retain(|v| {
        v.range.end.row < r1
            || v.range.start.row > r2
            || v.range.end.col < c1
            || v.range.start.col > c2
    });
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn text_to_columns(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, _c2) = range_args(p);
    let delimiter = p.get("delimiter").and_then(Value::as_str).unwrap_or(",");
    let treat_consecutive = p
        .get("treatConsecutive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if delimiter.is_empty() {
        return Err("Delimiter cannot be empty.".to_string());
    }
    let mut ops = Vec::new();
    let mut max_parts = 0usize;
    for r in r1..=r2 {
        let text = st.session.cell_display(sidx, CellRef::new(r, c1));
        if text.is_empty() {
            continue;
        }
        let parts: Vec<&str> = if treat_consecutive {
            text.split(delimiter).filter(|s| !s.is_empty()).collect()
        } else {
            text.split(delimiter).collect()
        };
        if parts.len() > max_parts {
            max_parts = parts.len();
        }
        for (offset, part) in parts.into_iter().enumerate() {
            ops.push(
                st.session
                    .input_edit(sidx, CellRef::new(r, c1 + offset as u32), part.trim()),
            );
        }
    }
    if !ops.is_empty() {
        st.session
            .edit(Operation::Batch(ops))
            .map_err(|e| e.to_string())?;
    }
    Ok(json!({ "columnsCreated": max_parts }))
}

fn convert_text_to_numbers(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let mut ops = Vec::new();
    let mut converted = 0usize;
    for r in r1..=r2 {
        for c in c1..=c2 {
            let at = CellRef::new(r, c);
            let is_text = st
                .session
                .workbook()
                .sheets
                .get(sidx)
                .and_then(|sh| sh.cells.get(at))
                .is_some_and(|cell| {
                    cell.formula.is_none()
                        && matches!(
                            cell.value,
                            CellValue::SharedString(_) | CellValue::InlineString(_)
                        )
                });
            if !is_text {
                continue;
            }
            let disp = st.session.cell_display(sidx, at);
            let cleaned = disp.trim().replace(',', "");
            if let Ok(num) = cleaned.parse::<f64>() {
                if num.is_finite() {
                    ops.push(Operation::SetValue {
                        sheet: sidx,
                        at,
                        value: CellValue::Number(num),
                    });
                    converted += 1;
                }
            }
        }
    }
    if !ops.is_empty() {
        st.session
            .edit(Operation::Batch(ops))
            .map_err(|e| e.to_string())?;
    }
    Ok(json!({ "converted": converted }))
}

fn run_goal_seek(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let set_row = u32_arg(p, "setRow", 0);
    let set_col = u32_arg(p, "setCol", 0);
    let change_row = u32_arg(p, "changeRow", 0);
    let change_col = u32_arg(p, "changeCol", 0);
    let target = p
        .get("target")
        .and_then(Value::as_f64)
        .ok_or_else(|| "Target value must be a number.".to_string())?;
    let apply = p.get("apply").and_then(Value::as_bool).unwrap_or(true);

    let set_cell = CellRef::new(set_row, set_col);
    let changing = CellRef::new(change_row, change_col);

    let res = st
        .session
        .goal_seek(sidx, set_cell, target, changing, GoalSeekOptions::default())
        .map_err(|e| e.to_string())?;

    if apply && res.input.is_finite() {
        st.session
            .edit(Operation::SetValue {
                sheet: sidx,
                at: changing,
                value: CellValue::Number(res.input),
            })
            .map_err(|e| e.to_string())?;
    }

    Ok(json!({
        "converged": res.found,
        "input": res.input,
        "output": res.value,
        "iterations": res.iterations,
    }))
}

fn adjust_outline(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
    is_rows: bool,
    delta: i8,
) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let mut meta = capture_meta(st, sidx)?;
    if is_rows {
        for r in r1..=r2 {
            let cur = meta.row_outline_levels.get(&r).copied().unwrap_or(0) as i16;
            let next = (cur + delta as i16).clamp(0, 7) as u8;
            if next == 0 {
                meta.row_outline_levels.remove(&r);
                meta.collapsed_rows.remove(&r);
            } else {
                meta.row_outline_levels.insert(r, next);
            }
        }
    } else {
        for c in c1..=c2 {
            let cur = meta.col_outline_levels.get(&c).copied().unwrap_or(0) as i16;
            let next = (cur + delta as i16).clamp(0, 7) as u8;
            if next == 0 {
                meta.col_outline_levels.remove(&c);
                meta.collapsed_cols.remove(&c);
            } else {
                meta.col_outline_levels.insert(c, next);
            }
        }
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn set_outline_collapsed(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
    collapse: bool,
) -> Result<Value, String> {
    let mut meta = capture_meta(st, sidx)?;
    let axis = p.get("axis").and_then(Value::as_str).unwrap_or("all");
    if axis == "all" || axis == "rows" {
        let grouped: Vec<u32> = meta.row_outline_levels.keys().copied().collect();
        for r in grouped {
            if collapse {
                meta.collapsed_rows.insert(r);
                meta.hidden_rows.insert(r);
            } else {
                meta.collapsed_rows.remove(&r);
                meta.hidden_rows.remove(&r);
            }
        }
    }
    if axis == "all" || axis == "cols" {
        let grouped: Vec<u32> = meta.col_outline_levels.keys().copied().collect();
        for c in grouped {
            if collapse {
                meta.collapsed_cols.insert(c);
                meta.hidden_cols.insert(c);
            } else {
                meta.collapsed_cols.remove(&c);
                meta.hidden_cols.remove(&c);
            }
        }
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn compute_column_stats(st: &SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let col = u32_arg(p, "col", c1);
    let wb = st.session.workbook();
    let sh = wb
        .sheets
        .get(sidx)
        .ok_or_else(|| "Sheet not found.".to_string())?;

    let mut total_cells = 0usize;
    let mut non_empty = 0usize;
    let mut nums: Vec<f64> = Vec::new();
    let mut freq: BTreeMap<String, usize> = BTreeMap::new();

    // If a single cell is selected, analyze the entire populated column; otherwise the selected range.
    let single = r1 == r2 && c1 == c2;
    let max_r = if single {
        sh.cells.last_row().unwrap_or(0)
    } else {
        r2
    };
    let start_r = if single { 0 } else { r1 };
    let start_c = if single { col } else { c1 };
    let end_c = if single { col } else { c2 };

    for r in start_r..=max_r {
        for c in start_c..=end_c {
            total_cells += 1;
            let at = CellRef::new(r, c);
            if let Some(cell) = sh.cells.get(at) {
                let disp = st.session.cell_display(sidx, at);
                if !disp.is_empty() {
                    non_empty += 1;
                    *freq.entry(disp).or_insert(0) += 1;
                }
                if let CellValue::Number(n) = cell.value {
                    if n.is_finite() {
                        nums.push(n);
                    }
                }
            }
        }
    }

    nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let sum: f64 = nums.iter().sum();
    let mean = if nums.is_empty() {
        None
    } else {
        Some(sum / nums.len() as f64)
    };
    let median = if nums.is_empty() {
        None
    } else if nums.len() % 2 == 1 {
        Some(nums[nums.len() / 2])
    } else {
        Some((nums[nums.len() / 2 - 1] + nums[nums.len() / 2]) / 2.0)
    };
    let min = nums.first().copied();
    let max = nums.last().copied();
    let std_dev = if nums.len() > 1 {
        let m = mean.unwrap_or(0.0);
        let var = nums.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (nums.len() - 1) as f64;
        Some(var.sqrt())
    } else {
        None
    };

    let mut top: Vec<(String, usize)> = freq.into_iter().collect();
    let unique_count = top.len();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top.truncate(10);

    Ok(json!({
        "totalCells": total_cells,
        "nonEmpty": non_empty,
        "empty": total_cells.saturating_sub(non_empty),
        "numericCount": nums.len(),
        "uniqueCount": unique_count,
        "sum": if nums.is_empty() { Value::Null } else { json!(sum) },
        "mean": mean,
        "median": median,
        "min": min,
        "max": max,
        "stdDev": std_dev,
        "topValues": top.into_iter().map(|(value, count)| json!({ "value": value, "count": count })).collect::<Vec<_>>(),
    }))
}
