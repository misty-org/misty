use std::collections::BTreeMap;

use misty_sheets_formula::column_to_letters;
use misty_sheets_model::{
    AutoFilter, CellRange, CellRef, CfRule, ChartGrouping, ChartKind, ChartSeries, ChartView,
    ConditionalFormat, DefinedName, PivotAggregate, PivotAxisField, PivotSort, PivotTable,
    PivotValueField, Table, TableColumn,
};
use misty_sheets_transaction::Operation;
use serde_json::{Value, json};

use super::actions::{capture_meta, range_args, u32_arg, usize_arg};
use super::{SheetSession, clean_hex};

fn quote_sheet(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.is_empty()
    {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

fn abs_range_ref(sheet_name: &str, r1: u32, c1: u32, r2: u32, c2: u32) -> String {
    let sh = quote_sheet(sheet_name);
    let a = format!("${}${}", column_to_letters(c1), r1 + 1);
    let b = format!("${}${}", column_to_letters(c2), r2 + 1);
    if r1 == r2 && c1 == c2 {
        format!("{sh}!{a}")
    } else {
        format!("{sh}!{a}:{b}")
    }
}

fn parse_chart_kind(s: &str) -> ChartKind {
    match s.to_ascii_lowercase().as_str() {
        "bar" => ChartKind::Bar,
        "line" => ChartKind::Line,
        "area" => ChartKind::Area,
        "pie" => ChartKind::Pie,
        "doughnut" => ChartKind::Doughnut,
        "scatter" => ChartKind::Scatter,
        _ => ChartKind::Column,
    }
}

fn parse_chart_grouping(s: &str) -> Option<ChartGrouping> {
    match s.to_ascii_lowercase().as_str() {
        "clustered" => Some(ChartGrouping::Clustered),
        "stacked" => Some(ChartGrouping::Stacked),
        "percentstacked" | "percent_stacked" => Some(ChartGrouping::PercentStacked),
        "standard" => Some(ChartGrouping::Standard),
        _ => None,
    }
}

pub(super) fn dispatch_objects(
    st: &mut SheetSession,
    sidx: usize,
    action: &str,
    p: &Value,
) -> Option<Result<Value, String>> {
    match action {
        "addCfRule" => Some(add_cf_rule(st, sidx, p)),
        "deleteCfRule" => Some(delete_cf_rule(st, sidx, p)),
        "reorderCfRule" => Some(reorder_cf_rule(st, sidx, p)),
        "clearCfRules" => Some(clear_cf_rules(st, sidx, p)),
        "createTable" => Some(create_table(st, sidx, p)),
        "deleteTable" => Some(delete_table(st, sidx, p)),
        "toggleTableTotals" => Some(toggle_table_totals(st, sidx, p)),
        "createChart" => Some(create_chart(st, sidx, p)),
        "updateChart" => Some(update_chart(st, sidx, p)),
        "moveChart" => Some(move_chart(st, sidx, p)),
        "deleteChart" => Some(delete_chart(st, sidx, p)),
        "createPivot" => Some(create_pivot(st, sidx, p)),
        "updatePivot" => Some(update_pivot(st, sidx, p)),
        "refreshPivot" => Some(refresh_pivot(st, sidx, p)),
        "refreshAllPivots" => Some(refresh_all_pivots(st)),
        "deletePivot" => Some(delete_pivot(st, sidx, p)),
        "setPrintSetup" => Some(set_print_setup(st, sidx, p)),
        "setPrintArea" => Some(set_print_area(st, sidx, p)),
        "clearPrintArea" => Some(clear_print_area(st, sidx)),
        "setPrintTitles" => Some(set_print_titles(st, sidx, p)),
        "insertPageBreak" => Some(insert_page_break(st, sidx, p)),
        "removePageBreak" => Some(remove_page_break(st, sidx, p)),
        "resetPageBreaks" => Some(reset_page_breaks(st, sidx)),
        _ => None,
    }
}

fn add_cf_rule(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let rule_type = p
        .get("ruleType")
        .and_then(Value::as_str)
        .unwrap_or("greaterThan");
    let v1 = p.get("value1").and_then(Value::as_f64).unwrap_or(0.0);
    let v2 = p.get("value2").and_then(Value::as_f64).unwrap_or(0.0);
    let text = p.get("text").and_then(Value::as_str).unwrap_or("").to_string();
    let rank = u32_arg(p, "rank", 10).max(1);
    let bottom = p.get("bottom").and_then(Value::as_bool).unwrap_or(false);
    let percent = p.get("percent").and_then(Value::as_bool).unwrap_or(false);
    let below = p.get("below").and_then(Value::as_bool).unwrap_or(false);
    let unique = p.get("unique").and_then(Value::as_bool).unwrap_or(false);

    let fill = p
        .get("fill")
        .and_then(Value::as_str)
        .and_then(clean_hex)
        .unwrap_or_else(|| "FFC7CE".to_string());
    let font_color = p
        .get("fontColor")
        .and_then(Value::as_str)
        .and_then(clean_hex);
    let bold = p.get("bold").and_then(Value::as_bool).unwrap_or(false);
    let stop_if_true = p
        .get("stopIfTrue")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let (rule, effective_fill) = match rule_type {
        "greaterThan" => (CfRule::GreaterThan(v1), fill),
        "lessThan" => (CfRule::LessThan(v1), fill),
        "equalTo" => (CfRule::EqualTo(v1), fill),
        "notEqualTo" => (CfRule::NotEqualTo(v1), fill),
        "greaterThanOrEqual" => (CfRule::GreaterThanOrEqual(v1), fill),
        "lessThanOrEqual" => (CfRule::LessThanOrEqual(v1), fill),
        "between" => (CfRule::Between(v1.min(v2), v1.max(v2)), fill),
        "notBetween" => (CfRule::NotBetween(v1.min(v2), v1.max(v2)), fill),
        "textContains" => (CfRule::TextContains(text), fill),
        "top10" => (
            CfRule::Top10 {
                rank,
                bottom,
                percent,
            },
            fill,
        ),
        "aboveAverage" => (
            CfRule::AboveAverage {
                below,
                equal: false,
            },
            fill,
        ),
        "duplicateValues" => (CfRule::DuplicateValues { unique }, fill),
        "dataBar" => {
            let color = p
                .get("barColor")
                .and_then(Value::as_str)
                .and_then(clean_hex)
                .unwrap_or_else(|| "638EC6".to_string());
            (CfRule::DataBar(color), String::new())
        }
        "colorScale" => {
            let colors: Vec<String> = p
                .get("colors")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .filter_map(clean_hex)
                        .collect()
                })
                .filter(|v: &Vec<String>| v.len() >= 2)
                .unwrap_or_else(|| {
                    vec![
                        "F8696B".to_string(),
                        "FFEB84".to_string(),
                        "63BE7B".to_string(),
                    ]
                });
            (CfRule::ColorScale(colors), String::new())
        }
        "expression" => (CfRule::Expression(text.trim_start_matches('=').to_string()), fill),
        _ => (CfRule::GreaterThan(v1), fill),
    };

    let mut meta = capture_meta(st, sidx)?;
    let next_priority = meta
        .conditional_formats
        .iter()
        .map(|c| c.priority)
        .max()
        .unwrap_or(0)
        + 1;
    meta.conditional_formats.push(ConditionalFormat {
        range: CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2)),
        rule,
        fill: effective_fill,
        font_color,
        bold,
        priority: next_priority,
        stop_if_true,
    });
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn delete_cf_rule(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let mut meta = capture_meta(st, sidx)?;
    if index < meta.conditional_formats.len() {
        meta.conditional_formats.remove(index);
        st.session
            .edit(Operation::set_sheet_metadata(sidx, meta))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

fn reorder_cf_rule(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let up = p.get("up").and_then(Value::as_bool).unwrap_or(true);
    let mut meta = capture_meta(st, sidx)?;
    let len = meta.conditional_formats.len();
    if index < len {
        let target = if up {
            index.saturating_sub(1)
        } else {
            (index + 1).min(len - 1)
        };
        if target != index {
            meta.conditional_formats.swap(index, target);
            for (i, cf) in meta.conditional_formats.iter_mut().enumerate() {
                cf.priority = (i + 1) as u32;
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(Value::Null)
}

fn clear_cf_rules(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let scope = p.get("scope").and_then(Value::as_str).unwrap_or("selection");
    let mut meta = capture_meta(st, sidx)?;
    if scope == "sheet" {
        meta.conditional_formats.clear();
    } else {
        let (r1, c1, r2, c2) = range_args(p);
        meta.conditional_formats.retain(|cf| {
            cf.range.end.row < r1
                || cf.range.start.row > r2
                || cf.range.end.col < c1
                || cf.range.start.col > c2
        });
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn create_table(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let has_headers = p
        .get("hasHeaders")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let style = p
        .get("style")
        .and_then(Value::as_str)
        .unwrap_or("TableStyleMedium2")
        .to_string();

    let next_id: u32 = st
        .session
        .workbook()
        .sheets
        .iter()
        .flat_map(|s| s.tables.iter().map(|t| t.id))
        .max()
        .unwrap_or(0)
        + 1;
    let name = p
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Table{next_id}"));

    let mut columns = Vec::new();
    let mut header_ops = Vec::new();
    for (idx, c) in (c1..=c2).enumerate() {
        let existing = st.session.cell_display(sidx, CellRef::new(r1, c));
        let col_name = if has_headers && !existing.trim().is_empty() {
            existing.trim().to_string()
        } else {
            let gen = format!("Column{}", idx + 1);
            if has_headers {
                header_ops.push(st.session.input_edit(sidx, CellRef::new(r1, c), &gen));
            }
            gen
        };
        columns.push(TableColumn {
            id: (idx + 1) as u32,
            name: col_name,
            totals_row_function: None,
            totals_row_label: None,
            calculated_column_formula: None,
            totals_row_formula: None,
        });
    }

    let range = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2));
    let mut style_map = BTreeMap::new();
    style_map.insert("name".to_string(), style);
    style_map.insert("showRowStripes".to_string(), "1".to_string());
    let mut meta = capture_meta(st, sidx)?;
    meta.tables.push(Table {
        id: next_id,
        name: name.clone(),
        display_name: name,
        range,
        header_row_count: if has_headers { 1 } else { 0 },
        totals_row_count: 0,
        columns,
        auto_filter: if has_headers {
            Some(AutoFilter {
                range,
                rules: Default::default(),
            })
        } else {
            None
        },
        style: style_map,
        attrs: BTreeMap::new(),
    });

    let mut ops = header_ops;
    ops.push(Operation::set_sheet_metadata(sidx, meta));
    st.session
        .edit(Operation::Batch(ops))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn delete_table(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let id = u32_arg(p, "id", 0);
    let mut meta = capture_meta(st, sidx)?;
    meta.tables.retain(|t| t.id != id);
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn toggle_table_totals(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let id = u32_arg(p, "id", 0);
    let mut meta = capture_meta(st, sidx)?;
    let Some(tbl) = meta.tables.iter_mut().find(|t| t.id == id) else {
        return Err("Table not found.".to_string());
    };
    let mut extra_ops = Vec::new();
    if tbl.totals_row_count == 0 {
        tbl.totals_row_count = 1;
        tbl.range.end.row = tbl.range.end.row.saturating_add(1);
        let tot_row = tbl.range.end.row;
        let start_col = tbl.range.start.col;
        let end_col = tbl.range.end.col;
        let data_start = tbl.range.start.row + tbl.header_row_count;
        let data_end = tot_row.saturating_sub(1);
        extra_ops.push(
            st.session
                .input_edit(sidx, CellRef::new(tot_row, start_col), "Total"),
        );
        if end_col > start_col && data_end >= data_start {
            let col_ltr = column_to_letters(end_col);
            let formula = format!(
                "=SUBTOTAL(109,{col_ltr}{}:{col_ltr}{})",
                data_start + 1,
                data_end + 1
            );
            extra_ops.push(
                st.session
                    .input_edit(sidx, CellRef::new(tot_row, end_col), &formula),
            );
        }
    } else {
        let tot_row = tbl.range.end.row;
        for c in tbl.range.start.col..=tbl.range.end.col {
            extra_ops.push(Operation::ClearCell {
                sheet: sidx,
                at: CellRef::new(tot_row, c),
            });
        }
        tbl.totals_row_count = 0;
        tbl.range.end.row = tbl.range.end.row.saturating_sub(1);
    }
    extra_ops.push(Operation::set_sheet_metadata(sidx, meta));
    st.session
        .edit(Operation::Batch(extra_ops))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn create_chart(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let kind = p
        .get("kind")
        .and_then(Value::as_str)
        .map(parse_chart_kind)
        .unwrap_or(ChartKind::Column);
    let grouping = p
        .get("grouping")
        .and_then(Value::as_str)
        .and_then(parse_chart_grouping);
    let title = p
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let sheet_name = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| s.name.clone())
        .ok_or_else(|| "Sheet not found.".to_string())?;

    // Infer categories (leftmost column if >1 col) and value series (remaining columns)
    let mut series = Vec::new();
    let has_header = r2 > r1 && {
        let first_val_col = if c2 > c1 { c1 + 1 } else { c1 };
        st.session
            .workbook()
            .sheets
            .get(sidx)
            .and_then(|s| s.cells.get(CellRef::new(r1, first_val_col)))
            .is_some_and(|cell| !matches!(cell.value, misty_sheets_model::CellValue::Number(_)))
    };
    let data_r1 = if has_header { r1 + 1 } else { r1 };

    if c2 > c1 {
        let cat_ref = abs_range_ref(&sheet_name, data_r1, c1, r2, c1);
        for c in (c1 + 1)..=c2 {
            let name = if has_header {
                st.session.cell_display(sidx, CellRef::new(r1, c))
            } else {
                format!("Series {}", c - c1)
            };
            let val_ref = abs_range_ref(&sheet_name, data_r1, c, r2, c);
            series.push(ChartSeries {
                name,
                categories: Some(cat_ref.clone()),
                values: val_ref,
                ..Default::default()
            });
        }
    } else {
        let name = if has_header {
            st.session.cell_display(sidx, CellRef::new(r1, c1))
        } else {
            "Series 1".to_string()
        };
        let val_ref = abs_range_ref(&sheet_name, data_r1, c1, r2, c1);
        series.push(ChartSeries {
            name,
            categories: None,
            values: val_ref,
            ..Default::default()
        });
    }

    let mut meta = capture_meta(st, sidx)?;
    let next_id = meta.charts.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    let anchor_c1 = c2 + 1;
    let anchor = CellRange::new(
        CellRef::new(r1, anchor_c1),
        CellRef::new(r1 + 14, anchor_c1 + 6),
    );
    let mut chart = ChartView::new(anchor, kind);
    chart.id = next_id;
    chart.grouping = grouping;
    chart.title = if title.is_empty() && series.len() == 1 {
        series[0].name.clone()
    } else {
        title
    };
    chart.legend = if series.len() > 1 {
        Some("b".to_string())
    } else {
        None
    };
    chart.series = series;

    meta.charts.push(chart);
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(json!({ "id": next_id }))
}

fn update_chart(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let mut meta = capture_meta(st, sidx)?;
    let chart = meta
        .charts
        .get_mut(index)
        .ok_or_else(|| "Chart not found.".to_string())?;
    if let Some(k) = p.get("kind").and_then(Value::as_str) {
        chart.kind = parse_chart_kind(k);
    }
    if let Some(g) = p.get("grouping").and_then(Value::as_str) {
        chart.grouping = parse_chart_grouping(g);
    }
    if let Some(t) = p.get("title").and_then(Value::as_str) {
        chart.title = t.to_string();
    }
    if let Some(xt) = p.get("xTitle").and_then(Value::as_str) {
        chart.x_title = xt.to_string();
    }
    if let Some(yt) = p.get("yTitle").and_then(Value::as_str) {
        chart.y_title = yt.to_string();
    }
    if let Some(leg) = p.get("legend") {
        chart.legend = leg.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    }
    chart.part = None;
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn move_chart(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let (r1, c1, r2, c2) = range_args(p);
    let mut meta = capture_meta(st, sidx)?;
    let chart = meta
        .charts
        .get_mut(index)
        .ok_or_else(|| "Chart not found.".to_string())?;
    chart.anchor = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2.max(r1 + 4), c2.max(c1 + 2)));
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn delete_chart(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let mut meta = capture_meta(st, sidx)?;
    if index < meta.charts.len() {
        meta.charts.remove(index);
        st.session
            .edit(Operation::set_sheet_metadata(sidx, meta))
            .map_err(|e| e.to_string())?;
    }
    Ok(Value::Null)
}

fn create_pivot(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    if r2 <= r1 {
        return Err("Select a source range with a header row and at least one data row.".to_string());
    }
    let anchor_row = u32_arg(p, "anchorRow", r1);
    let anchor_col = u32_arg(p, "anchorCol", c2 + 2);
    let source_sheet_id = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| s.id)
        .ok_or_else(|| "Sheet not found.".to_string())?;

    let next_id: u32 = st
        .session
        .workbook()
        .sheets
        .iter()
        .flat_map(|s| s.pivots.iter().map(|pv| pv.id))
        .max()
        .unwrap_or(0)
        + 1;
    let name = p
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("PivotTable{next_id}"));

    let mut pivot = PivotTable::new(
        next_id,
        name,
        source_sheet_id,
        CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2)),
        CellRef::new(anchor_row, anchor_col),
    );

    if let Some(rows) = p.get("rows").and_then(Value::as_array) {
        for r in rows {
            if let Some(col_off) = r.as_u64() {
                pivot.rows.push(PivotAxisField {
                    source_column: col_off as u32,
                    sort: PivotSort::Ascending,
                    subtotal: true,
                });
            }
        }
    } else {
        // Default: first column as row field
        pivot.rows.push(PivotAxisField {
            source_column: 0,
            sort: PivotSort::Ascending,
            subtotal: true,
        });
    }

    if let Some(cols) = p.get("cols").and_then(Value::as_array) {
        for c in cols {
            if let Some(col_off) = c.as_u64() {
                pivot.cols.push(PivotAxisField {
                    source_column: col_off as u32,
                    sort: PivotSort::Ascending,
                    subtotal: true,
                });
            }
        }
    }

    if let Some(vals) = p.get("values").and_then(Value::as_array) {
        for v in vals {
            let field = u32_arg(v, "field", 0);
            let agg = v
                .get("aggregate")
                .and_then(Value::as_str)
                .map(PivotAggregate::from_token)
                .unwrap_or(PivotAggregate::Sum);
            let caption = v
                .get("caption")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            pivot.values.push(PivotValueField {
                source_column: field,
                aggregate: agg,
                name: caption,
                number_format: None,
            });
        }
    } else if c2 > c1 {
        // Default: last column as Sum value field
        pivot.values.push(PivotValueField {
            source_column: c2 - c1,
            aggregate: PivotAggregate::Sum,
            name: String::new(),
            number_format: None,
        });
    }

    let mut meta = capture_meta(st, sidx)?;
    let pivot_index = meta.pivots.len();
    meta.pivots.push(pivot);
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;

    // Compute and materialize the pivot output onto the sheet
    misty_sheets_eval::pivot::refresh(st.session.workbook_mut(), sidx, pivot_index)
        .map_err(|e| format!("{e:?}"))?;
    st.session.recalculate();

    Ok(json!({ "id": next_id, "index": pivot_index }))
}

fn update_pivot(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let mut meta = capture_meta(st, sidx)?;
    let pivot = meta
        .pivots
        .get_mut(index)
        .ok_or_else(|| "PivotTable not found.".to_string())?;

    if let Some(rows) = p.get("rows").and_then(Value::as_array) {
        pivot.rows = rows
            .iter()
            .filter_map(Value::as_u64)
            .map(|c| PivotAxisField {
                source_column: c as u32,
                sort: PivotSort::Ascending,
                subtotal: true,
            })
            .collect();
    }
    if let Some(cols) = p.get("cols").and_then(Value::as_array) {
        pivot.cols = cols
            .iter()
            .filter_map(Value::as_u64)
            .map(|c| PivotAxisField {
                source_column: c as u32,
                sort: PivotSort::Ascending,
                subtotal: true,
            })
            .collect();
    }
    if let Some(vals) = p.get("values").and_then(Value::as_array) {
        pivot.values = vals
            .iter()
            .map(|v| PivotValueField {
                source_column: u32_arg(v, "field", 0),
                aggregate: v
                    .get("aggregate")
                    .and_then(Value::as_str)
                    .map(PivotAggregate::from_token)
                    .unwrap_or(PivotAggregate::Sum),
                name: v
                    .get("caption")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                number_format: None,
            })
            .collect();
    }
    if let Some(rgt) = p.get("rowGrandTotals").and_then(Value::as_bool) {
        pivot.row_grand_totals = rgt;
    }
    if let Some(cgt) = p.get("colGrandTotals").and_then(Value::as_bool) {
        pivot.col_grand_totals = cgt;
    }
    pivot.part = None;

    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    misty_sheets_eval::pivot::refresh(st.session.workbook_mut(), sidx, index)
        .map_err(|e| format!("{e:?}"))?;
    st.session.recalculate();
    Ok(Value::Null)
}

fn refresh_pivot(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    misty_sheets_eval::pivot::refresh(st.session.workbook_mut(), sidx, index)
        .map_err(|e| format!("{e:?}"))?;
    st.session.recalculate();
    Ok(Value::Null)
}

fn refresh_all_pivots(st: &mut SheetSession) -> Result<Value, String> {
    let errs = misty_sheets_eval::pivot::refresh_all(st.session.workbook_mut());
    st.session.recalculate();
    Ok(json!({ "errors": errs.len() }))
}

fn delete_pivot(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let index = usize_arg(p, "index", 0);
    let mut meta = capture_meta(st, sidx)?;
    if index >= meta.pivots.len() {
        return Ok(Value::Null);
    }
    let removed = meta.pivots.remove(index);
    let mut ops = Vec::new();
    if let Some(out) = removed.output {
        for r in out.start.row..=out.end.row {
            for c in out.start.col..=out.end.col {
                ops.push(Operation::ClearCell {
                    sheet: sidx,
                    at: CellRef::new(r, c),
                });
            }
        }
    }
    ops.push(Operation::set_sheet_metadata(sidx, meta));
    st.session
        .edit(Operation::Batch(ops))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn set_print_setup(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let mut meta = capture_meta(st, sidx)?;
    if let Some(orient) = p.get("orientation").and_then(Value::as_str) {
        meta.print
            .page
            .insert("orientation".to_string(), orient.to_string());
    }
    if let Some(size) = p.get("paperSize").and_then(Value::as_str) {
        let code = match size.to_ascii_lowercase().as_str() {
            "legal" => "5",
            "a3" => "8",
            "a4" => "9",
            "a5" => "11",
            _ => "1",
        };
        meta.print
            .page
            .insert("paperSize".to_string(), code.to_string());
    }
    if let Some(margins) = p.get("margins").and_then(Value::as_object) {
        for key in ["top", "bottom", "left", "right", "header", "footer"] {
            if let Some(v) = margins.get(key).and_then(Value::as_f64) {
                meta.print
                    .margins
                    .insert(key.to_string(), format!("{v:.2}"));
            }
        }
    }
    if let Some(fw) = p.get("fitToWidth").and_then(Value::as_u64) {
        meta.print
            .page
            .insert("fitToWidth".to_string(), fw.to_string());
        if fw > 0 {
            meta.print
                .setup_pr
                .insert("fitToPage".to_string(), "1".to_string());
        }
    }
    if let Some(fh) = p.get("fitToHeight").and_then(Value::as_u64) {
        meta.print
            .page
            .insert("fitToHeight".to_string(), fh.to_string());
        if fh > 0 {
            meta.print
                .setup_pr
                .insert("fitToPage".to_string(), "1".to_string());
        }
    }
    if let Some(scale) = p.get("scale").and_then(Value::as_u64) {
        let clamped = scale.clamp(10, 400);
        meta.print
            .page
            .insert("scale".to_string(), clamped.to_string());
        if meta.print.page.get("fitToWidth").map(String::as_str) == Some("0")
            && meta.print.page.get("fitToHeight").map(String::as_str) == Some("0")
        {
            meta.print.setup_pr.remove("fitToPage");
        }
    }
    if let Some(pg) = p.get("printGridlines").and_then(Value::as_bool) {
        meta.print
            .options
            .insert("gridLines".to_string(), if pg { "1" } else { "0" }.to_string());
    }
    if let Some(ph) = p.get("printHeadings").and_then(Value::as_bool) {
        meta.print
            .options
            .insert("headings".to_string(), if ph { "1" } else { "0" }.to_string());
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn set_print_area(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let (sheet_id, sheet_name) = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| (s.id, s.name.clone()))
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let ref_str = abs_range_ref(&sheet_name, r1, c1, r2, c2);
    let expr = misty_sheets_formula::parse(&ref_str).map_err(|e| e.to_string())?;
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Area" && dn.sheet == Some(sheet_id)));
    list.push(DefinedName {
        name: "_xlnm.Print_Area".to_string(),
        sheet: Some(sheet_id),
        formula: expr,
        comment: None,
        attributes: Default::default(),
    });
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn clear_print_area(st: &mut SheetSession, sidx: usize) -> Result<Value, String> {
    let sheet_id = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| s.id)
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Area" && dn.sheet == Some(sheet_id)));
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn set_print_titles(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let rows = p.get("rows").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let cols = p.get("cols").and_then(Value::as_str).map(str::trim).unwrap_or("");
    let (sheet_id, sheet_name) = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| (s.id, s.name.clone()))
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let sh = quote_sheet(&sheet_name);
    let mut parts = Vec::new();
    if !rows.is_empty() {
        parts.push(if rows.contains('!') { rows.to_string() } else { format!("{sh}!{rows}") });
    }
    if !cols.is_empty() {
        parts.push(if cols.contains('!') { cols.to_string() } else { format!("{sh}!{cols}") });
    }
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Titles" && dn.sheet == Some(sheet_id)));
    if !parts.is_empty() {
        let joined = parts.join(",");
        let expr = misty_sheets_formula::parse(&joined).map_err(|e| e.to_string())?;
        list.push(DefinedName {
            name: "_xlnm.Print_Titles".to_string(),
            sheet: Some(sheet_id),
            formula: expr,
            comment: None,
            attributes: Default::default(),
        });
    }
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn insert_page_break(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let row = u32_arg(p, "row", 0);
    let col = u32_arg(p, "col", 0);
    let mut meta = capture_meta(st, sidx)?;
    if row > 0 {
        let id = row.to_string();
        if !meta.print.row_breaks.iter().any(|b| b.get("id") == Some(&id)) {
            let mut m = BTreeMap::new();
            m.insert("id".to_string(), id);
            m.insert("man".to_string(), "1".to_string());
            meta.print.row_breaks.push(m);
        }
    }
    if col > 0 {
        let id = col.to_string();
        if !meta.print.col_breaks.iter().any(|b| b.get("id") == Some(&id)) {
            let mut m = BTreeMap::new();
            m.insert("id".to_string(), id);
            m.insert("man".to_string(), "1".to_string());
            meta.print.col_breaks.push(m);
        }
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn remove_page_break(st: &mut SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let row = u32_arg(p, "row", 0);
    let col = u32_arg(p, "col", 0);
    let mut meta = capture_meta(st, sidx)?;
    let rid = row.to_string();
    let cid = col.to_string();
    meta.print.row_breaks.retain(|b| b.get("id") != Some(&rid));
    meta.print.col_breaks.retain(|b| b.get("id") != Some(&cid));
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

fn reset_page_breaks(st: &mut SheetSession, sidx: usize) -> Result<Value, String> {
    let mut meta = capture_meta(st, sidx)?;
    meta.print.row_breaks.clear();
    meta.print.col_breaks.clear();
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}
