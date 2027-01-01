use std::collections::BTreeSet;

use crate::sheets::model::{Cell, CellRef, CellValue, HAlign};
use crate::sheets::transaction::Operation;
use serde_json::{Value, json};

use super::actions::{check_range_editable, range_args, u32_arg};
use super::{SheetSession, clean_hex, parse_underline};

pub(super) fn dispatch_edit(
    st: &mut SheetSession,
    sidx: usize,
    action: &str,
    p: &Value,
) -> Result<Value, String> {
    match action {
        "getVbaProject" => {
            let Some(res) = st.session.vba_project() else {
                return Ok(json!({ "present": false, "modules": [] }));
            };
            match res {
                Ok(proj) => {
                    let modules: Vec<Value> = proj
                        .modules
                        .iter()
                        .map(|m| {
                            let src = match &m.source {
                                Ok(s) => s.clone(),
                                Err(e) => format!("(unavailable: {e})"),
                            };
                            json!({
                                "name": m.name,
                                "kind": format!("{:?}", m.kind),
                                "source": src,
                            })
                        })
                        .collect();
                    Ok(json!({ "present": true, "modules": modules }))
                }
                Err(e) => Err(format!("Could not read VBA project: {e}")),
            }
        }
        "find" => {
            let query = p.get("query").and_then(Value::as_str).unwrap_or("");
            let match_case = p.get("matchCase").and_then(Value::as_bool).unwrap_or(false);
            let entire = p
                .get("entireCell")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let in_formulas = p
                .get("inFormulas")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let workbook_wide = p
                .get("workbookWide")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if query.is_empty() {
                return Ok(json!({ "matches": [] }));
            }
            let needle = if match_case {
                query.to_string()
            } else {
                query.to_lowercase()
            };
            let mut matches = Vec::new();
            let sheet_indices: Vec<usize> = if workbook_wide {
                (0..st.session.workbook().sheets.len()).collect()
            } else {
                vec![sidx]
            };
            for si in sheet_indices {
                if let Some(sh) = st.session.workbook().sheets.get(si) {
                    let sname = sh.name.clone();
                    for (at, _) in sh.cells.iter() {
                        let hay = if in_formulas {
                            st.session.cell_input(si, at)
                        } else {
                            st.session.cell_display(si, at)
                        };
                        let cmp = if match_case {
                            hay.clone()
                        } else {
                            hay.to_lowercase()
                        };
                        let hit = if entire {
                            cmp == needle
                        } else {
                            cmp.contains(&needle)
                        };
                        if hit {
                            matches.push(json!({
                                "sheet": si,
                                "sheetName": sname,
                                "row": at.row,
                                "col": at.col,
                                "text": hay,
                            }));
                        }
                    }
                }
            }
            Ok(json!({ "matches": matches }))
        }
        "replace" => {
            let query = p
                .get("query")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing or empty `query` for sheets `replace`.".to_string())?;
            let replacement = p
                .get("replacement")
                .and_then(Value::as_str)
                .ok_or_else(|| "Missing `replacement` string for sheets `replace`.".to_string())?;
            let match_case = p.get("matchCase").and_then(Value::as_bool).unwrap_or(false);
            let entire = p
                .get("entireCell")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let replace_all = p
                .get("all")
                .or_else(|| p.get("replaceAll"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let workbook_wide = p
                .get("workbookWide")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let needle = if match_case {
                query.to_string()
            } else {
                query.to_lowercase()
            };
            let sheet_indices: Vec<usize> = if workbook_wide {
                (0..st.session.workbook().sheets.len()).collect()
            } else {
                vec![sidx]
            };
            let mut targets: Vec<(usize, CellRef, String)> = Vec::new();
            'outer: for si in sheet_indices {
                let mut cells: Vec<CellRef> = st
                    .session
                    .workbook()
                    .sheets
                    .get(si)
                    .map(|sh| sh.cells.iter().map(|(at, _)| at).collect())
                    .unwrap_or_default();
                cells.sort_by_key(|c| (c.row, c.col));
                for at in cells {
                    let cur = st.session.cell_input(si, at);
                    let cmp = if match_case {
                        cur.clone()
                    } else {
                        cur.to_lowercase()
                    };
                    let hit = if entire {
                        cmp == needle
                    } else {
                        cmp.contains(&needle)
                    };
                    if hit {
                        check_range_editable(st, si, (at.row, at.col, at.row, at.col))?;
                        let next = if entire {
                            replacement.to_string()
                        } else if match_case {
                            if replace_all {
                                cur.replace(query, replacement)
                            } else {
                                cur.replacen(query, replacement, 1)
                            }
                        } else {
                            replace_case_insensitive(&cur, query, replacement, replace_all)
                        };
                        targets.push((si, at, next));
                        if !replace_all {
                            break 'outer;
                        }
                    }
                }
            }
            let count = targets.len();
            if !targets.is_empty() {
                let ops: Vec<Operation> = targets
                    .into_iter()
                    .map(|(si, at, next)| st.session.input_edit(si, at, &next))
                    .collect();
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(json!({ "replaced": count, "count": count, "changed": count > 0 }))
        }
        "pasteRichCells" => {
            let start_row = u32_arg(p, "startRow", 0);
            let start_col = u32_arg(p, "startCol", 0);
            let items = p
                .get("cells")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing cells array".to_string())?;
            let mut ops = Vec::new();
            for item in items {
                let dr = u32_arg(item, "dRow", 0);
                let dc = u32_arg(item, "dCol", 0);
                let target = CellRef::new(start_row + dr, start_col + dc);
                let text = item.get("text").and_then(Value::as_str).unwrap_or("");
                ops.push(st.session.input_edit(sidx, target, text));
                let mut style = crate::sheets::model::Style::default();
                if item.get("bold").and_then(Value::as_bool) == Some(true) {
                    style.bold = true;
                }
                if item.get("italic").and_then(Value::as_bool) == Some(true) {
                    style.italic = true;
                }
                if item.get("underline").and_then(Value::as_bool) == Some(true) {
                    style.underline = parse_underline(true);
                }
                if item.get("strike").and_then(Value::as_bool) == Some(true) {
                    style.strike = true;
                }
                if let Some(fc) = item
                    .get("fontColor")
                    .and_then(Value::as_str)
                    .and_then(clean_hex)
                {
                    style.set_font_color(Some(fc), None);
                }
                if let Some(bg) = item
                    .get("fillColor")
                    .and_then(Value::as_str)
                    .and_then(clean_hex)
                {
                    style.set_fill_color(Some(bg), None);
                }
                if let Some(al) = item.get("align").and_then(Value::as_str) {
                    style.align = HAlign::from_ooxml(al);
                }
                if !style.is_default() {
                    let sid = st.session.workbook_mut().styles.intern(style);
                    ops.push(Operation::SetStyle {
                        sheet: sidx,
                        at: target,
                        style: Some(sid),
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
        "pasteGrid" => {
            let start_row = u32_arg(p, "startRow", 0);
            let start_col = u32_arg(p, "startCol", 0);
            let rows = p
                .get("rows")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing rows array".to_string())?;
            let mut ops = Vec::new();
            for (dr, row_val) in rows.iter().enumerate() {
                if let Some(cols) = row_val.as_array() {
                    for (dc, cell_val) in cols.iter().enumerate() {
                        let text = cell_val.as_str().unwrap_or("");
                        let (row, col) = (start_row + dr as u32, start_col + dc as u32);
                        check_range_editable(st, sidx, (row, col, row, col))?;
                        ops.push(st.session.input_edit(sidx, CellRef::new(row, col), text));
                    }
                }
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "fillRange" => {
            let sr1 = u32_arg(p, "srcR1", 0);
            let sc1 = u32_arg(p, "srcC1", 0);
            let sr2 = u32_arg(p, "srcR2", sr1);
            let sc2 = u32_arg(p, "srcC2", sc1);
            let dr1 = u32_arg(p, "dstR1", sr1);
            let dc1 = u32_arg(p, "dstC1", sc1);
            let dr2 = u32_arg(p, "dstR2", sr2);
            let dc2 = u32_arg(p, "dstC2", sc2);
            let mode = p.get("mode").and_then(Value::as_str).unwrap_or("auto");
            let src_h = (sr2 - sr1 + 1).max(1);
            let src_w = (sc2 - sc1 + 1).max(1);

            let vertical = dc1 == sc1 && dc2 == sc2 && (dr2 > sr2 || dr1 < sr1);
            let horizontal = dr1 == sr1 && dr2 == sr2 && (dc2 > sc2 || dc1 < sc1);

            // Detect linear or growth numeric series along the fill axis
            let mut ops = Vec::new();
            for r in dr1..=dr2 {
                for c in dc1..=dc2 {
                    if r >= sr1 && r <= sr2 && c >= sc1 && c <= sc2 {
                        continue;
                    }
                    check_range_editable(st, sidx, (r, c, r, c))?;
                    let target = CellRef::new(r, c);
                    let src_r = sr1 + ((r.saturating_sub(sr1)) % src_h);
                    let src_c = sc1 + ((c.saturating_sub(sc1)) % src_w);
                    let src_cell = st
                        .session
                        .workbook()
                        .sheets
                        .get(sidx)
                        .and_then(|sh| sh.cells.get(CellRef::new(src_r, src_c)))
                        .cloned();

                    if mode == "formats" {
                        ops.push(Operation::SetStyle {
                            sheet: sidx,
                            at: target,
                            style: src_cell.as_ref().and_then(|ce| ce.style),
                        });
                        continue;
                    }

                    // Try numeric series extension when mode is "auto" / "series" / "growth"
                    let mut series_val: Option<f64> = None;
                    if mode != "copy" && (vertical || horizontal) {
                        let samples: Vec<Option<f64>> = if vertical {
                            (sr1..=sr2)
                                .map(|rr| {
                                    st.session
                                        .workbook()
                                        .sheets
                                        .get(sidx)
                                        .and_then(|sh| sh.cells.get(CellRef::new(rr, c)))
                                        .and_then(|ce| match ce.value {
                                            CellValue::Number(n) if ce.formula.is_none() => Some(n),
                                            _ => None,
                                        })
                                })
                                .collect()
                        } else {
                            (sc1..=sc2)
                                .map(|cc| {
                                    st.session
                                        .workbook()
                                        .sheets
                                        .get(sidx)
                                        .and_then(|sh| sh.cells.get(CellRef::new(r, cc)))
                                        .and_then(|ce| match ce.value {
                                            CellValue::Number(n) if ce.formula.is_none() => Some(n),
                                            _ => None,
                                        })
                                })
                                .collect()
                        };
                        if !samples.is_empty() && samples.iter().all(Option::is_some) {
                            let nums: Vec<f64> = samples.into_iter().map(Option::unwrap).collect();
                            let step_index = if vertical {
                                r as i64 - sr1 as i64
                            } else {
                                c as i64 - sc1 as i64
                            };
                            if mode == "growth" && nums[0] != 0.0 {
                                let ratio = if nums.len() >= 2 {
                                    nums[1] / nums[0]
                                } else {
                                    2.0
                                };
                                series_val = Some(nums[0] * ratio.powi(step_index as i32));
                            } else if nums.len() >= 2 {
                                let diff = nums[1] - nums[0];
                                let linear =
                                    nums.windows(2).all(|w| ((w[1] - w[0]) - diff).abs() < 1e-9);
                                if linear {
                                    series_val = Some(nums[0] + diff * step_index as f64);
                                }
                            } else if mode == "series" {
                                series_val = Some(nums[0] + step_index as f64);
                            }
                        }
                    }

                    if let Some(n) = series_val {
                        let mut next = Cell {
                            value: CellValue::Number(n),
                            formula: None,
                            style: if mode == "values" {
                                None
                            } else {
                                src_cell.as_ref().and_then(|ce| ce.style)
                            },
                            ..Default::default()
                        };
                        if mode == "values" {
                            next.style = st
                                .session
                                .workbook()
                                .sheets
                                .get(sidx)
                                .and_then(|sh| sh.cells.get(target))
                                .and_then(|ce| ce.style);
                        }
                        ops.push(Operation::SetCell {
                            sheet: sidx,
                            at: target,
                            cell: Some(next),
                        });
                    } else if let Some(mut ce) = src_cell {
                        if mode == "values" {
                            ce.style = st
                                .session
                                .workbook()
                                .sheets
                                .get(sidx)
                                .and_then(|sh| sh.cells.get(target))
                                .and_then(|cur| cur.style);
                        }
                        // Stored relative Expr automatically shifts relative references when placed at `target`!
                        ops.push(Operation::SetCell {
                            sheet: sidx,
                            at: target,
                            cell: Some(ce),
                        });
                    } else {
                        ops.push(Operation::ClearCell {
                            sheet: sidx,
                            at: target,
                        });
                    }
                }
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "removeDuplicates" => {
            let (r1, c1, r2, c2) = range_args(p);
            let mut seen = BTreeSet::new();
            let mut kept: Vec<Vec<Option<Cell>>> = Vec::new();
            let mut removed = 0usize;
            for r in r1..=r2 {
                let mut key_parts = Vec::with_capacity((c2 - c1 + 1) as usize);
                let mut row_cells = Vec::with_capacity((c2 - c1 + 1) as usize);
                for c in c1..=c2 {
                    key_parts.push(st.session.cell_display(sidx, CellRef::new(r, c)));
                    let cell = st
                        .session
                        .workbook()
                        .sheets
                        .get(sidx)
                        .and_then(|sh| sh.cells.get(CellRef::new(r, c)))
                        .cloned();
                    row_cells.push(cell);
                }
                let sig = key_parts.join("\u{1F}");
                if seen.insert(sig) {
                    kept.push(row_cells);
                } else {
                    removed += 1;
                }
            }
            if removed > 0 {
                let mut ops = Vec::new();
                for r in r1..=r2 {
                    let row_idx = (r - r1) as usize;
                    for c in c1..=c2 {
                        let cell = kept
                            .get(row_idx)
                            .and_then(|row| row.get((c - c1) as usize))
                            .cloned()
                            .flatten();
                        ops.push(Operation::SetCell {
                            sheet: sidx,
                            at: CellRef::new(r, c),
                            cell,
                        });
                    }
                }
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(json!({ "removed": removed }))
        }
        other => Err(format!("Unknown sheets action: {other}")),
    }
}

fn replace_case_insensitive(
    haystack: &str,
    needle: &str,
    replacement: &str,
    replace_all: bool,
) -> String {
    let needle_chars: Vec<char> = needle.to_lowercase().chars().collect();
    if needle_chars.is_empty() {
        return haystack.to_string();
    }
    let hay_chars: Vec<(usize, char)> = haystack.char_indices().collect();
    let lower_chars: Vec<char> = hay_chars
        .iter()
        .map(|&(_, c)| c.to_lowercase().next().unwrap_or(c))
        .collect();

    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    let mut last_byte = 0;
    let mut replaced = 0usize;

    while i + needle_chars.len() <= lower_chars.len() {
        if lower_chars[i..i + needle_chars.len()] == needle_chars[..] {
            let start_byte = hay_chars[i].0;
            let end_idx = i + needle_chars.len();
            let end_byte = if end_idx < hay_chars.len() {
                hay_chars[end_idx].0
            } else {
                haystack.len()
            };
            out.push_str(&haystack[last_byte..start_byte]);
            out.push_str(replacement);
            last_byte = end_byte;
            i = end_idx;
            replaced += 1;
            if !replace_all {
                break;
            }
        } else {
            i += 1;
        }
    }
    if replaced == 0 {
        return haystack.to_string();
    }
    out.push_str(&haystack[last_byte..]);
    out
}
