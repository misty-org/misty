use std::collections::BTreeSet;

use crate::sheets::eval::conditional::CfExpressionRules;
use crate::sheets::layout::conditional::{effect_for, priority_order, range_stats};
use crate::sheets::model::{
    BorderEdge, Borders, CellValue, CfRule, HAlign, SheetVisibility, Style, VAlign,
};
use crate::sheets::sdk::CalculationMode;
use serde_json::{Value, json};

use super::SheetSession;

fn border_edge_json(edge: Option<&BorderEdge>) -> Value {
    match edge {
        Some(e) => json!({
            "style": e.style,
            "color": e.color.as_deref().map(|c| format!("#{}", c.trim_start_matches('#'))),
        }),
        None => Value::Null,
    }
}

pub(super) fn style_json(style: &Style) -> Value {
    let borders = style
        .border
        .as_ref()
        .filter(|b| !b.is_empty())
        .map(|b: &Borders| {
            json!({
                "top": border_edge_json(b.top.as_ref()),
                "right": border_edge_json(b.right.as_ref()),
                "bottom": border_edge_json(b.bottom.as_ref()),
                "left": border_edge_json(b.left.as_ref()),
            })
        });
    json!({
        "bold": style.bold,
        "italic": style.italic,
        "underline": style.underline.is_some(),
        "strike": style.strike,
        "fontName": style.font_name,
        "fontSize": style.font_size_hp.map(|hp| hp as f64 / 2.0),
        "fontColor": style.font_color.as_deref().map(|c| format!("#{}", c.trim_start_matches('#'))),
        "fillColor": style.fill_color.as_deref().map(|c| format!("#{}", c.trim_start_matches('#'))),
        "align": style.align.map(|a: HAlign| a.ooxml()),
        "valign": style.valign.map(|v: VAlign| v.ooxml()),
        "wrap": style.wrap,
        "rotation": style.rotation,
        "indent": style.indent,
        "numberFormat": style.number_format,
        "locked": style.locked,
        "formulaHidden": style.formula_hidden,
        "borders": borders,
    })
}

fn cf_rule_summary(rule: &CfRule) -> (&'static str, String) {
    match rule {
        CfRule::GreaterThan(v) => ("greaterThan", format!("Greater than {v}")),
        CfRule::LessThan(v) => ("lessThan", format!("Less than {v}")),
        CfRule::EqualTo(v) => ("equalTo", format!("Equal to {v}")),
        CfRule::Between(a, b) => ("between", format!("Between {a} and {b}")),
        CfRule::GreaterThanOrEqual(v) => ("greaterThanOrEqual", format!("At least {v}")),
        CfRule::LessThanOrEqual(v) => ("lessThanOrEqual", format!("At most {v}")),
        CfRule::NotEqualTo(v) => ("notEqualTo", format!("Not equal to {v}")),
        CfRule::NotBetween(a, b) => ("notBetween", format!("Not between {a} and {b}")),
        CfRule::TextContains(s) => ("textContains", format!("Contains \"{s}\"")),
        CfRule::ColorScale(colors) => ("colorScale", format!("{}-color scale", colors.len())),
        CfRule::DataBar(c) => ("dataBar", format!("Data bar (#{c})")),
        CfRule::Top10 {
            rank,
            bottom,
            percent,
        } => {
            let side = if *bottom { "Bottom" } else { "Top" };
            let unit = if *percent { "%" } else { " items" };
            ("top10", format!("{side} {rank}{unit}"))
        }
        CfRule::AboveAverage { below, equal } => {
            let side = if *below { "Below" } else { "Above" };
            let eq = if *equal { " or equal" } else { "" };
            ("aboveAverage", format!("{side}{eq} average"))
        }
        CfRule::DuplicateValues { unique } => (
            "duplicateValues",
            if *unique {
                "Unique values".to_string()
            } else {
                "Duplicate values".to_string()
            },
        ),
        CfRule::Expression(expr) => ("expression", format!("Formula: ={expr}")),
    }
}

pub(super) fn snapshot_of(st: &SheetSession) -> Value {
    let wb = st.session.workbook();
    let sheet_count = wb.sheets.len();
    let active = if sheet_count == 0 {
        0
    } else {
        st.active_sheet.min(sheet_count - 1)
    };

    let sheets_meta: Vec<Value> = wb
        .sheets
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            let max_row = s.cells.last_row().map(|r| r + 1).unwrap_or(0);
            let max_col = if max_row > 0 {
                s.cells
                    .last_col_in_rows(0, max_row - 1)
                    .map(|c| c + 1)
                    .unwrap_or(0)
            } else {
                0
            };
            json!({
                "index": idx,
                "name": s.name,
                "tabColor": s.tab_color.as_deref().map(|c| format!("#{}", c.trim_start_matches('#'))),
                "hidden": s.visibility != SheetVisibility::Visible,
                "rowCount": max_row,
                "colCount": max_col,
            })
        })
        .collect();

    let mut cells_map = serde_json::Map::new();
    let mut merges_arr = Vec::new();
    let mut col_widths = serde_json::Map::new();
    let mut row_heights = serde_json::Map::new();
    let mut hidden_rows: Vec<u32> = Vec::new();
    let mut hidden_cols: Vec<u32> = Vec::new();
    let mut filter_hidden_rows: Vec<u32> = Vec::new();
    let mut row_outline_levels = serde_json::Map::new();
    let mut col_outline_levels = serde_json::Map::new();
    let mut collapsed_rows: Vec<u32> = Vec::new();
    let mut collapsed_cols: Vec<u32> = Vec::new();
    let mut comments_arr = Vec::new();
    let mut hyperlinks_arr = Vec::new();
    let mut charts_arr = Vec::new();
    let mut pivots_arr = Vec::new();
    let mut tables_arr = Vec::new();
    let mut cf_arr = Vec::new();
    let mut validations_arr = Vec::new();
    let mut auto_filter_json = Value::Null;
    let mut view_json = json!({
        "frozenRows": 0,
        "frozenCols": 0,
        "hideGridlines": false,
        "hideHeaders": false,
        "showFormulas": false,
        "zoom": 100,
    });
    let mut print_setup_json = json!({
        "orientation": "portrait",
        "paperSize": "letter",
        "margins": { "top": 0.75, "bottom": 0.75, "left": 0.7, "right": 0.7 },
        "fitToWidth": 0,
        "fitToHeight": 0,
        "scale": 100,
        "printGridlines": false,
        "printHeadings": false,
        "printArea": null,
        "printTitlesRows": null,
        "printTitlesCols": null,
        "rowBreaks": [],
        "colBreaks": [],
    });
    let mut is_protected = false;
    let mut protection_json = Value::Null;
    let mut max_row: u32 = 0;
    let mut max_col: u32 = 0;

    let personal_hidden: Vec<u32> = st
        .session
        .views()
        .hidden_rows(active)
        .map(|set| set.iter().copied().collect())
        .unwrap_or_default();
    let has_personal_view = st.session.views().has_view(active);

    if let Some(sheet) = wb.sheets.get(active) {
        let cf_order = priority_order(sheet);
        let cf_stats: Vec<_> = sheet
            .conditional_formats
            .iter()
            .map(|cf| range_stats(wb, sheet, cf))
            .collect();
        let cf_exprs = CfExpressionRules::new(wb, active);

        let is_sheet_protected = sheet.protection.as_ref().is_some_and(|p| p.is_enabled());
        is_protected = is_sheet_protected;

        if let Some(prot) = &sheet.protection {
            if prot.is_enabled() {
                let known_actions = [
                    "selectLockedCells",
                    "selectUnlockedCells",
                    "formatCells",
                    "formatColumns",
                    "formatRows",
                    "insertColumns",
                    "insertRows",
                    "insertHyperlinks",
                    "deleteColumns",
                    "deleteRows",
                    "sort",
                    "autoFilter",
                    "pivotTables",
                ];
                let allowed: Vec<&str> = known_actions
                    .iter()
                    .copied()
                    .filter(|a| prot.permits(a))
                    .collect();
                protection_json = json!({
                    "hasPassword": prot.attrs.contains_key("password") || prot.attrs.contains_key("hashValue"),
                    "allowed": allowed,
                });
            }
        }

        for (at, cell) in sheet.cells.iter() {
            if at.row + 1 > max_row {
                max_row = at.row + 1;
            }
            if at.col + 1 > max_col {
                max_col = at.col + 1;
            }
            let display = st.session.cell_display(active, at);
            let cell_style_ref = cell.style.and_then(|sid| wb.styles.get(sid));
            let hide_formula =
                is_sheet_protected && cell_style_ref.and_then(|s| s.formula_hidden) == Some(true);
            let input = if hide_formula && cell.formula.is_some() {
                String::new()
            } else {
                st.session.cell_input(active, at)
            };
            let (raw_type, num_value) = match &cell.value {
                CellValue::Empty => ("empty", Value::Null),
                CellValue::Number(n) => ("number", json!(n)),
                CellValue::Bool(_) => ("bool", Value::Null),
                CellValue::SharedString(_) | CellValue::InlineString(_) => ("string", Value::Null),
                CellValue::Error(_) => ("error", Value::Null),
            };
            let style = cell_style_ref.map(style_json).unwrap_or(Value::Null);

            let cf_effect = if !sheet.conditional_formats.is_empty() {
                let eff = effect_for(
                    sheet,
                    &cf_stats,
                    &cf_order,
                    at.row,
                    at.col,
                    &cell.value,
                    &display,
                    &cf_exprs,
                );
                if eff.is_empty() {
                    Value::Null
                } else {
                    json!({
                        "fill": eff.fill.map(|c| format!("#{}", c.trim_start_matches('#'))),
                        "fontColor": eff.font_color.map(|c| format!("#{}", c.trim_start_matches('#'))),
                        "bold": eff.bold,
                        "dataBar": eff.data_bar.map(|(frac, color)| json!({
                            "color": format!("#{}", color.trim_start_matches('#')),
                            "fraction": frac,
                        })),
                    })
                }
            } else {
                Value::Null
            };

            let key = format!("{}:{}", at.row, at.col);
            cells_map.insert(
                key,
                json!({
                    "row": at.row,
                    "col": at.col,
                    "display": display,
                    "input": input,
                    "rawType": raw_type,
                    "numValue": num_value,
                    "isFormula": cell.formula.is_some(),
                    "style": style,
                    "cf": cf_effect,
                }),
            );
        }

        for m in &sheet.merges {
            merges_arr.push(json!({
                "r1": m.start.row,
                "c1": m.start.col,
                "r2": m.end.row,
                "c2": m.end.col,
            }));
        }

        for (col, twips) in &sheet.columns.sizes {
            col_widths.insert(col.to_string(), json!((*twips as f64 / 15.0).round()));
        }
        for (row, twips) in &sheet.rows.sizes {
            row_heights.insert(row.to_string(), json!((*twips as f64 / 15.0).round()));
        }
        hidden_rows = sheet.hidden_rows.iter().copied().collect();
        hidden_cols = sheet.hidden_cols.iter().copied().collect();
        filter_hidden_rows = sheet.filter_hidden.iter().copied().collect();

        for (row, level) in &sheet.row_outline_levels {
            if *level > 0 {
                row_outline_levels.insert(row.to_string(), json!(level));
            }
        }
        for (col, level) in &sheet.col_outline_levels {
            if *level > 0 {
                col_outline_levels.insert(col.to_string(), json!(level));
            }
        }
        collapsed_rows = sheet.collapsed_rows.iter().copied().collect();
        collapsed_cols = sheet.collapsed_cols.iter().copied().collect();

        for c in &sheet.comments {
            let replies: Vec<Value> = c
                .replies
                .iter()
                .map(|r| {
                    json!({
                        "author": r.author,
                        "text": r.text,
                        "created": r.created,
                    })
                })
                .collect();
            comments_arr.push(json!({
                "row": c.at.row,
                "col": c.at.col,
                "author": c.author,
                "text": c.text,
                "created": c.created,
                "resolved": c.resolved,
                "isNote": !c.is_threaded(),
                "replies": replies,
            }));
        }

        for h in &sheet.hyperlinks {
            hyperlinks_arr.push(json!({
                "r1": h.range.start.row,
                "c1": h.range.start.col,
                "r2": h.range.end.row,
                "c2": h.range.end.col,
                "target": h.target,
                "location": h.location,
                "tooltip": h.tooltip,
            }));
        }

        for (idx, ch) in sheet.charts.iter().enumerate() {
            let series: Vec<Value> = ch
                .series
                .iter()
                .map(|s| {
                    let cats = s
                        .categories
                        .as_deref()
                        .map(|r| crate::sheets::layout::chart_data::ref_text(wb, active, r))
                        .unwrap_or_default();
                    let vals =
                        crate::sheets::layout::chart_data::ref_numbers(wb, active, &s.values);
                    let x_vals = s
                        .categories
                        .as_deref()
                        .map(|r| crate::sheets::layout::chart_data::ref_numbers(wb, active, r))
                        .unwrap_or_default();
                    json!({
                        "name": s.name,
                        "catRef": s.categories,
                        "valRef": s.values,
                        "categories": cats,
                        "values": vals,
                        "xValues": x_vals,
                    })
                })
                .collect();
            charts_arr.push(json!({
                "id": ch.id,
                "index": idx,
                "r1": ch.anchor.start.row,
                "c1": ch.anchor.start.col,
                "r2": ch.anchor.end.row,
                "c2": ch.anchor.end.col,
                "title": ch.title,
                "kind": format!("{:?}", ch.kind).to_lowercase(),
                "grouping": ch.grouping.map(|g| format!("{:?}", g).to_lowercase()),
                "legend": ch.legend,
                "xTitle": ch.x_title,
                "yTitle": ch.y_title,
                "series": series,
            }));
        }

        for (idx, pv) in sheet.pivots.iter().enumerate() {
            let fields = crate::sheets::eval::pivot::field_names(wb, pv);
            let source_sheet_idx = wb
                .sheets
                .iter()
                .position(|s| s.id == pv.source_sheet)
                .unwrap_or(active);
            pivots_arr.push(json!({
                "id": pv.id,
                "index": idx,
                "name": pv.name,
                "sourceSheet": source_sheet_idx,
                "sourceR1": pv.source.start.row,
                "sourceC1": pv.source.start.col,
                "sourceR2": pv.source.end.row,
                "sourceC2": pv.source.end.col,
                "anchorRow": pv.anchor.row,
                "anchorCol": pv.anchor.col,
                "output": pv.output.map(|o| json!({
                    "r1": o.start.row,
                    "c1": o.start.col,
                    "r2": o.end.row,
                    "c2": o.end.col,
                })),
                "rowGrandTotals": pv.row_grand_totals,
                "colGrandTotals": pv.col_grand_totals,
                "fields": fields,
                "rows": pv.rows.iter().map(|r| r.source_column).collect::<Vec<_>>(),
                "cols": pv.cols.iter().map(|c| c.source_column).collect::<Vec<_>>(),
                "values": pv.values.iter().map(|v| json!({
                    "field": v.source_column,
                    "aggregate": v.aggregate.token(),
                    "caption": v.name,
                })).collect::<Vec<_>>(),
            }));
        }

        for tbl in &sheet.tables {
            let tbl_filtered_cols: Vec<u32> = tbl
                .auto_filter
                .as_ref()
                .map(|af| {
                    af.rules
                        .keys()
                        .map(|off| af.range.start.col.saturating_add(*off))
                        .collect()
                })
                .unwrap_or_default();
            tables_arr.push(json!({
                "id": tbl.id,
                "name": tbl.name,
                "r1": tbl.range.start.row,
                "c1": tbl.range.start.col,
                "r2": tbl.range.end.row,
                "c2": tbl.range.end.col,
                "headerRowCount": tbl.header_row_count,
                "totalsRowCount": tbl.totals_row_count,
                "style": tbl.style,
                "columns": tbl.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                "filteredCols": tbl_filtered_cols,
            }));
        }

        for &idx in &cf_order {
            if let Some(cf) = sheet.conditional_formats.get(idx) {
                let (rule_type, summary) = cf_rule_summary(&cf.rule);
                cf_arr.push(json!({
                    "index": idx,
                    "r1": cf.range.start.row,
                    "c1": cf.range.start.col,
                    "r2": cf.range.end.row,
                    "c2": cf.range.end.col,
                    "ruleType": rule_type,
                    "summary": summary,
                    "fill": if cf.fill.is_empty() { Value::Null } else { json!(format!("#{}", cf.fill.trim_start_matches('#'))) },
                    "fontColor": cf.font_color.as_deref().map(|c| format!("#{}", c.trim_start_matches('#'))),
                    "bold": cf.bold,
                    "priority": cf.priority,
                    "stopIfTrue": cf.stop_if_true,
                }));
            }
        }

        for dv in &sheet.validations {
            let resolved_values = if dv.kind == crate::sheets::model::DvKind::List
                && dv.values.is_empty()
                && !dv.formula1.is_empty()
            {
                let trimmed = dv.formula1.trim().trim_start_matches('=');
                if trimmed.starts_with('"') && trimmed.ends_with('"') {
                    trimmed[1..trimmed.len() - 1]
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .collect()
                } else {
                    crate::sheets::layout::chart_data::ref_text(wb, active, trimmed)
                }
            } else {
                dv.values.clone()
            };
            validations_arr.push(json!({
                "r1": dv.range.start.row,
                "c1": dv.range.start.col,
                "r2": dv.range.end.row,
                "c2": dv.range.end.col,
                "kind": dv.kind.ooxml(),
                "operator": format!("{:?}", dv.operator).to_lowercase(),
                "formula1": dv.formula1,
                "formula2": dv.formula2,
                "values": resolved_values,
                "allowBlank": dv.allow_blank,
                "errorStyle": dv.error_style.as_deref().unwrap_or("stop"),
                "hideDropdown": dv.hide_dropdown,
                "errorTitle": dv.error_title,
                "errorText": dv.error_text,
                "promptTitle": dv.prompt_title,
                "promptText": dv.prompt_text,
            }));
        }

        if let Some(af) = &sheet.auto_filter {
            let filtered_cols: Vec<u32> = af
                .rules
                .keys()
                .map(|off| af.range.start.col.saturating_add(*off))
                .collect();
            auto_filter_json = json!({
                "r1": af.range.start.row,
                "c1": af.range.start.col,
                "r2": af.range.end.row,
                "c2": af.range.end.col,
                "filteredCols": filtered_cols,
            });
        }

        view_json = json!({
            "frozenRows": sheet.view.frozen_rows,
            "frozenCols": sheet.view.frozen_cols,
            "hideGridlines": sheet.view.hide_gridlines,
            "hideHeaders": sheet.view.hide_headers,
            "showFormulas": sheet.view.show_formulas,
            "zoom": if sheet.view.zoom == 0 { 100 } else { sheet.view.zoom },
        });

        let ps = &sheet.print;
        let orientation = ps
            .page
            .get("orientation")
            .cloned()
            .unwrap_or_else(|| "portrait".to_string());
        let paper_size = match ps.page.get("paperSize").map(String::as_str) {
            Some("5") => "legal",
            Some("8") => "a3",
            Some("9") => "a4",
            Some("11") => "a5",
            _ => "letter",
        };
        let fit_w = ps
            .page
            .get("fitToWidth")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let fit_h = ps
            .page
            .get("fitToHeight")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0);
        let scale = ps
            .page
            .get("scale")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(100);
        let print_gridlines = ps
            .options
            .get("gridLines")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let print_headings = ps
            .options
            .get("headings")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let parse_margin = |k: &str, default: f64| -> f64 {
            ps.margins
                .get(k)
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(default)
        };
        let row_breaks: Vec<u32> = ps
            .row_breaks
            .iter()
            .filter_map(|b| b.get("id").and_then(|v| v.parse::<u32>().ok()))
            .collect();
        let col_breaks: Vec<u32> = ps
            .col_breaks
            .iter()
            .filter_map(|b| b.get("id").and_then(|v| v.parse::<u32>().ok()))
            .collect();
        let active_sheet_id = sheet.id;
        let print_area = wb
            .defined_names
            .iter()
            .find(|dn| dn.name == "_xlnm.Print_Area" && dn.sheet == Some(active_sheet_id))
            .map(|dn| {
                crate::sheets::formula::print_at(
                    &dn.formula,
                    crate::sheets::formula::stored::Origin { row: 0, col: 0 },
                )
            });
        let print_titles = wb
            .defined_names
            .iter()
            .find(|dn| dn.name == "_xlnm.Print_Titles" && dn.sheet == Some(active_sheet_id))
            .map(|dn| {
                crate::sheets::formula::print_at(
                    &dn.formula,
                    crate::sheets::formula::stored::Origin { row: 0, col: 0 },
                )
            });

        print_setup_json = json!({
            "orientation": orientation,
            "paperSize": paper_size,
            "margins": {
                "top": parse_margin("top", 0.75),
                "bottom": parse_margin("bottom", 0.75),
                "left": parse_margin("left", 0.7),
                "right": parse_margin("right", 0.7),
            },
            "fitToWidth": fit_w,
            "fitToHeight": fit_h,
            "scale": scale,
            "printGridlines": print_gridlines,
            "printHeadings": print_headings,
            "printArea": print_area,
            "printTitles": print_titles,
            "rowBreaks": row_breaks,
            "colBreaks": col_breaks,
        });
    }

    let defined_names: Vec<Value> = wb
        .defined_names
        .iter()
        .filter(|dn| !dn.name.starts_with("_xlnm."))
        .map(|dn| {
            json!({
                "name": dn.name,
                "sheet": dn.sheet,
                "formula": crate::sheets::formula::print_at(
                    &dn.formula,
                    crate::sheets::formula::stored::Origin { row: 0, col: 0 },
                ),
                "comment": dn.comment,
            })
        })
        .collect();

    let calc_mode = match st.session.calculation_mode() {
        CalculationMode::Automatic => "automatic",
        CalculationMode::Manual => "manual",
    };

    let all_hidden_rows: Vec<u32> = {
        let mut set: BTreeSet<u32> = hidden_rows.iter().copied().collect();
        set.extend(filter_hidden_rows.iter().copied());
        set.extend(personal_hidden.iter().copied());
        set.into_iter().collect()
    };

    let has_vba = st.session.vba_project().is_some();

    let mut root = serde_json::Map::new();
    root.insert("activeSheet".into(), json!(active));
    root.insert("sheets".into(), json!(sheets_meta));
    root.insert("cells".into(), Value::Object(cells_map));
    root.insert("merges".into(), json!(merges_arr));
    root.insert("colWidths".into(), Value::Object(col_widths));
    root.insert("rowHeights".into(), Value::Object(row_heights));
    root.insert("hiddenRows".into(), json!(hidden_rows));
    root.insert("hiddenCols".into(), json!(hidden_cols));
    root.insert("filterHiddenRows".into(), json!(filter_hidden_rows));
    root.insert("personalHiddenRows".into(), json!(personal_hidden));
    root.insert("allHiddenRows".into(), json!(all_hidden_rows));
    root.insert("hasPersonalView".into(), json!(has_personal_view));
    root.insert("rowOutlineLevels".into(), Value::Object(row_outline_levels));
    root.insert("colOutlineLevels".into(), Value::Object(col_outline_levels));
    root.insert("collapsedRows".into(), json!(collapsed_rows));
    root.insert("collapsedCols".into(), json!(collapsed_cols));
    root.insert("view".into(), view_json);
    root.insert("comments".into(), json!(comments_arr));
    root.insert("hyperlinks".into(), json!(hyperlinks_arr));
    root.insert("definedNames".into(), json!(defined_names));
    root.insert("autoFilter".into(), auto_filter_json);
    root.insert("tables".into(), json!(tables_arr));
    root.insert("conditionalFormats".into(), json!(cf_arr));
    root.insert("validations".into(), json!(validations_arr));
    root.insert("charts".into(), json!(charts_arr));
    root.insert("pivots".into(), json!(pivots_arr));
    root.insert("printSetup".into(), print_setup_json);
    root.insert("protected".into(), json!(is_protected));
    root.insert("protection".into(), protection_json);
    root.insert("hasClipboard".into(), json!(st.clipboard.is_some()));
    root.insert(
        "clipboardCut".into(),
        json!(
            st.clipboard
                .as_ref()
                .is_some_and(|c| c.cut_at == Some(st.session.edits_applied()))
        ),
    );
    root.insert("hasVba".into(), json!(has_vba));
    root.insert("maxRow".into(), json!(max_row));
    root.insert("maxCol".into(), json!(max_col));
    root.insert("calcMode".into(), json!(calc_mode));
    root.insert("canUndo".into(), json!(st.session.can_undo()));
    root.insert("canRedo".into(), json!(st.session.can_redo()));
    root.insert("undoLabel".into(), json!(st.session.undo_label()));
    root.insert("redoLabel".into(), json!(st.session.redo_label()));
    root.insert("revision".into(), json!(st.revision));
    root.insert(
        "properties".into(),
        json!({
            "title": wb.properties.title,
            "author": wb.properties.creator,
            "subject": wb.properties.subject,
            "keywords": wb.properties.keywords,
            "description": wb.properties.description,
        }),
    );
    Value::Object(root)
}
