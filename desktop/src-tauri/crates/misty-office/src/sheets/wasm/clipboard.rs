use super::*;

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_fill_mode(
    sheet: usize,
    sr0: u32,
    sc0: u32,
    sr1: u32,
    sc1: u32,
    dr0: u32,
    dc0: u32,
    dr1: u32,
    dc1: u32,
    mode: &str,
) -> Result<(), JsError> {
    guard_protected(
        sheet,
        dr0.min(dr1),
        dc0.min(dc1),
        dr0.max(dr1),
        dc0.max(dc1),
    )?;
    let (src_rows, src_cols) = ((sr1 - sr0 + 1) as i64, (sc1 - sc0 + 1) as i64);
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        struct Pending {
            at: CellRef,
            value: CellValue,
            text: Option<String>,
            style: Option<StyleId>,
            formula: Option<Expr>,
        }
        let mut pending: Vec<Pending> = Vec::new();
        if let Some(sh) = session.workbook().sheets.get(sheet) {
            let wb = session.workbook();
            let num_lit = |r: u32, c: u32| -> Option<f64> {
                sh.cells
                    .get(CellRef::new(r, c))
                    .and_then(|cell| match cell.value {
                        CellValue::Number(n) if cell.formula.is_none() => Some(n),
                        _ => None,
                    })
            };
            let text_lit = |r: u32, c: u32| -> Option<String> {
                sh.cells
                    .get(CellRef::new(r, c))
                    .filter(|cell| cell.formula.is_none())
                    .and_then(|cell| match cell.value {
                        CellValue::SharedString(id) | CellValue::InlineString(id) => {
                            wb.strings.get(id).map(str::to_owned)
                        }
                        _ => None,
                    })
            };
            let date_lit = |r: u32, c: u32| -> bool {
                sh.cells.get(CellRef::new(r, c)).is_some_and(|cell| {
                    matches!(cell.value, CellValue::Number(_))
                        && cell.formula.is_none()
                        && crate::sheets::layout::cell_number_format(wb, cell)
                            .is_some_and(is_day_format)
                })
            };
            let vertical = dc0 == sc0 && dc1 == sc1 && (dr1 > sr1 || dr0 < sr0);
            let horizontal = dr0 == sr0 && dr1 == sr1 && (dc1 > sc1 || dc0 < sc0);
            let growth = mode == "growth";
            let arithmetic = |vals: &[Option<f64>], steps_alone: bool| -> Option<(f64, f64)> {
                if mode == "copy" || mode == "formats" {
                    return None;
                }
                if vals.iter().any(|v| v.is_none()) {
                    return None;
                }
                if vals.is_empty() {
                    return None;
                }
                if growth {
                    let first = vals[0].unwrap();
                    if first == 0.0 {
                        return None;
                    }
                    if vals.len() == 1 {
                        return Some((first, 2.0));
                    }
                    let ratio = vals[1].unwrap() / first;
                    for w in vals.windows(2) {
                        let a = w[0].unwrap();
                        if a == 0.0 || (w[1].unwrap() / a - ratio).abs() > 1e-9 {
                            return None;
                        }
                    }
                    return Some((first, ratio));
                }
                if vals.len() < 2 {
                    return (mode == "series" || steps_alone).then(|| (vals[0].unwrap(), 1.0));
                }
                let step = vals[1].unwrap() - vals[0].unwrap();
                for w in vals.windows(2) {
                    if (w[1].unwrap() - w[0].unwrap() - step).abs() > 1e-9 {
                        return None;
                    }
                }
                Some((vals[0].unwrap(), step))
            };
            let col_series: Vec<Option<(f64, f64)>> = if vertical {
                (sc0..=sc1)
                    .map(|c| {
                        arithmetic(
                            &(sr0..=sr1).map(|r| num_lit(r, c)).collect::<Vec<_>>(),
                            sr0 == sr1 && date_lit(sr0, c),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let row_series: Vec<Option<(f64, f64)>> = if horizontal {
                (sr0..=sr1)
                    .map(|r| {
                        arithmetic(
                            &(sc0..=sc1).map(|c| num_lit(r, c)).collect::<Vec<_>>(),
                            sc0 == sc1 && date_lit(r, sc0),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let text_fill = |vals: &[Option<String>]| -> Option<TextFill> {
                if mode == "copy" || mode == "formats" {
                    return None;
                }
                detect_text_fill(vals)
            };
            let col_text: Vec<Option<TextFill>> = if vertical {
                (sc0..=sc1)
                    .map(|c| text_fill(&(sr0..=sr1).map(|r| text_lit(r, c)).collect::<Vec<_>>()))
                    .collect()
            } else {
                Vec::new()
            };
            let row_text: Vec<Option<TextFill>> = if horizontal {
                (sr0..=sr1)
                    .map(|r| text_fill(&(sc0..=sc1).map(|c| text_lit(r, c)).collect::<Vec<_>>()))
                    .collect()
            } else {
                Vec::new()
            };

            for dr in dr0..=dr1 {
                for dc in dc0..=dc1 {
                    if dr >= sr0 && dr <= sr1 && dc >= sc0 && dc <= sc1 {
                        continue;
                    }
                    let sr = sr0 as i64 + (dr as i64 - sr0 as i64).rem_euclid(src_rows);
                    let sc = sc0 as i64 + (dc as i64 - sc0 as i64).rem_euclid(src_cols);
                    let at = CellRef::new(dr, dc);
                    let project = |v0: f64, step: f64, n: i64| {
                        if growth {
                            v0 * step.powi(n as i32)
                        } else {
                            v0 + step * n as f64
                        }
                    };
                    let series_value = if vertical {
                        col_series[(dc - sc0) as usize]
                            .map(|(v0, step)| project(v0, step, dr as i64 - sr0 as i64))
                    } else if horizontal {
                        row_series[(dr - sr0) as usize]
                            .map(|(v0, step)| project(v0, step, dc as i64 - sc0 as i64))
                    } else {
                        None
                    };
                    if let Some(v) = series_value {
                        let style = sh
                            .cells
                            .get(CellRef::new(sr as u32, sc as u32))
                            .and_then(|c| c.style);
                        pending.push(Pending {
                            at,
                            value: CellValue::Number(v),
                            text: None,
                            style,
                            formula: None,
                        });
                        continue;
                    }
                    let text_series = if vertical {
                        col_text[(dc - sc0) as usize]
                            .as_ref()
                            .and_then(|f| text_fill_at(f, dr as i64 - sr0 as i64))
                    } else if horizontal {
                        row_text[(dr - sr0) as usize]
                            .as_ref()
                            .and_then(|f| text_fill_at(f, dc as i64 - sc0 as i64))
                    } else {
                        None
                    };
                    if let Some(name) = text_series {
                        let style = sh
                            .cells
                            .get(CellRef::new(sr as u32, sc as u32))
                            .and_then(|c| c.style);
                        pending.push(Pending {
                            at,
                            value: CellValue::Empty,
                            text: Some(name),
                            style,
                            formula: None,
                        });
                        continue;
                    }
                    match sh.cells.get(CellRef::new(sr as u32, sc as u32)) {
                        Some(c) => {
                            let formula = c.formula.and_then(|h| wb.formula(h)).cloned();
                            pending.push(Pending {
                                at,
                                value: c.value.clone(),
                                text: None,
                                style: c.style,
                                formula,
                            });
                        }
                        None => pending.push(Pending {
                            at,
                            value: CellValue::Empty,
                            text: None,
                            style: None,
                            formula: None,
                        }),
                    }
                }
            }
        }
        let mut ops = Vec::with_capacity(pending.len());
        for p in pending {
            let mut value = match p.text {
                Some(name) => CellValue::SharedString(session.workbook_mut().intern_string(&name)),
                None => p.value,
            };
            let mut style = p.style;
            let mut formula = p.formula;
            if mode == "formats" {
                value = CellValue::Empty;
                formula = None;
            } else if mode == "values" {
                style = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|sh| sh.cells.get(p.at))
                    .and_then(|c| c.style);
            }
            if mode == "formats"
                && let Some(existing) = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|sh| sh.cells.get(p.at))
            {
                value = existing.value.clone();
                formula = None;
            }
            let cell = if value.is_empty() && style.is_none() && formula.is_none() {
                None
            } else {
                let mut c = Cell::value(value);
                c.style = style;
                if let Some(expr) = formula {
                    c.formula = Some(session.workbook_mut().store_formula(expr));
                }
                Some(c)
            };
            ops.push(EditOperation::SetCell {
                sheet,
                at: p.at,
                cell,
            });
        }
        if ops.is_empty() {
            return Ok(());
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_copy_html(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    with_session(|s| {
        let (rows, cols) = copied_axes(s, sheet, r0, c0, r1, c1);
        html_of(s.workbook(), sheet, &rows, &cols)
    })
    .unwrap_or_default()
}

#[wasm_bindgen]
#[must_use]
pub fn session_copy_html_grid(sheet: usize, rows: Vec<u32>, cols: Vec<u32>) -> String {
    with_session(|s| html_of(s.workbook(), sheet, &sorted(rows), &sorted(cols))).unwrap_or_default()
}

fn html_of(wb: &Workbook, sheet: usize, rows: &[u32], cols: &[u32]) -> String {
    {
        let Some(sh) = wb.sheets.get(sheet) else {
            return String::new();
        };
        let mut out = String::from("<table>");
        for &r in rows {
            out.push_str("<tr>");
            for &c in cols {
                let cell = sh.cells.get(CellRef::new(r, c));
                let text = cell.map(|cl| display_text(wb, cl)).unwrap_or_default();
                let css = cell
                    .and_then(|cl| cl.style)
                    .and_then(|id| wb.styles.get(id))
                    .map(html_cell_css)
                    .unwrap_or_default();
                if css.is_empty() {
                    out.push_str("<td>");
                } else {
                    out.push_str(&format!("<td style=\"{css}\">"));
                }
                push_html_escaped(&mut out, &text);
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
        out
    }
}

pub(crate) fn html_cell_css(style: &Style) -> String {
    let mut css = String::new();
    if style.bold {
        css.push_str("font-weight:bold;");
    }
    if style.italic {
        css.push_str("font-style:italic;");
    }
    let mut deco = String::new();
    if style.underline.is_some() {
        deco.push_str("underline ");
    }
    if style.strike {
        deco.push_str("line-through");
    }
    let deco = deco.trim();
    if !deco.is_empty() {
        css.push_str(&format!("text-decoration:{deco};"));
    }
    let hex = |c: &String| -> Option<String> {
        let ok = matches!(c.len(), 3 | 6 | 8) && c.chars().all(|ch| ch.is_ascii_hexdigit());
        if !ok {
            return None;
        }
        if c.len() == 8 {
            let (alpha, rgb) = c.split_at(2);
            return Some(format!("{rgb}{alpha}"));
        }
        Some(c.clone())
    };
    if let Some(c) = style.font_color.as_ref().and_then(hex) {
        css.push_str(&format!("color:#{c};"));
    }
    if let Some(c) = style.fill_color.as_ref().and_then(hex) {
        css.push_str(&format!("background-color:#{c};"));
    }
    if let Some(a) = style.align {
        let ta = match a {
            HAlign::Justify | HAlign::Distributed => "justify",
            other => match other.base_edge() {
                HAlign::Center => "center",
                HAlign::Right => "right",
                _ => "left",
            },
        };
        css.push_str(&format!("text-align:{ta};"));
    }
    css
}

pub(crate) fn push_html_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
}

#[wasm_bindgen]
pub fn session_paste_tsv(sheet: usize, row: u32, col: u32, tsv: &str) -> Result<(), JsError> {
    let (mut rows, mut cols) = (0u32, 0u32);
    for (dr, line) in tsv.split('\n').enumerate() {
        if line.is_empty() && dr > 0 {
            continue;
        }
        rows = rows.max(dr as u32);
        cols = cols.max(line.split('\t').count().max(1) as u32 - 1);
    }
    guard_protected(
        sheet,
        row,
        col,
        row.saturating_add(rows),
        col.saturating_add(cols),
    )?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        for (dr, line) in tsv.split('\n').enumerate() {
            if line.is_empty() && dr > 0 {
                continue;
            }
            for (dc, field) in line.split('\t').enumerate() {
                let at = CellRef::new(row + dr as u32, col + dc as u32);
                ops.push(session.input_edit(sheet, at, field));
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PastedCell {
    dr: u32,
    dc: u32,
    rs: u32,
    cs: u32,
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    wrap: bool,
    color: Option<String>,
    fill: Option<String>,
    font: Option<String>,
    size_hp: Option<u32>,
    align: Option<String>,
    valign: Option<String>,
    number_format: Option<String>,
    borders: Option<PastedBorders>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PastedBorders {
    top: Option<PastedEdge>,
    right: Option<PastedEdge>,
    bottom: Option<PastedEdge>,
    left: Option<PastedEdge>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct PastedEdge {
    style: String,
    color: Option<String>,
}

impl PastedEdge {
    const STYLES: [&'static str; 14] = [
        "thin",
        "medium",
        "thick",
        "double",
        "dashed",
        "dotted",
        "hair",
        "dashDot",
        "dashDotDot",
        "mediumDashed",
        "mediumDashDot",
        "mediumDashDotDot",
        "slantDashDot",
        "none",
    ];

    fn edge(&self) -> Option<crate::sheets::model::BorderEdge> {
        if !Self::STYLES.contains(&self.style.as_str()) || self.style == "none" {
            return None;
        }
        Some(crate::sheets::model::BorderEdge {
            style: self.style.clone(),
            color: self.color.clone(),
        })
    }
}

#[wasm_bindgen]
pub fn session_paste_html(sheet: usize, row: u32, col: u32, cells: &str) -> Result<(), JsError> {
    let parsed: Vec<PastedCell> =
        serde_json::from_str(cells).map_err(|why| JsError::new(&format!("bad paste: {why}")))?;
    if parsed.is_empty() {
        return Ok(());
    }
    let (mut last_row, mut last_col) = (0u32, 0u32);
    for c in &parsed {
        last_row = last_row.max(c.dr.saturating_add(c.rs.max(1) - 1));
        last_col = last_col.max(c.dc.saturating_add(c.cs.max(1) - 1));
    }
    guard_protected(
        sheet,
        row,
        col,
        row.saturating_add(last_row),
        col.saturating_add(last_col),
    )?;

    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        let mut merges: Vec<(u32, u32, u32, u32)> = Vec::new();

        for c in &parsed {
            let at = CellRef::new(row.saturating_add(c.dr), col.saturating_add(c.dc));
            ops.push(session.input_edit(sheet, at, &c.text));

            let mut style = session
                .workbook()
                .sheets
                .get(sheet)
                .and_then(|s| s.cells.get(at))
                .and_then(|cell| cell.style)
                .and_then(|id| session.workbook().styles.get(id))
                .cloned()
                .unwrap_or_default();
            let mut touched = false;
            if c.bold {
                style.bold = true;
                touched = true;
            }
            if c.italic {
                style.italic = true;
                touched = true;
            }
            if c.underline {
                style.underline = Some(crate::sheets::model::Underline::Single);
                touched = true;
            }
            if c.strike {
                style.strike = true;
                touched = true;
            }
            if c.wrap {
                style.wrap = true;
                touched = true;
            }
            if let Some(hex) = c.color.as_ref() {
                style.font_color = Some(hex.clone());
                touched = true;
            }
            if let Some(hex) = c.fill.as_ref() {
                style.fill_color = Some(hex.clone());
                touched = true;
            }
            if let Some(name) = c.font.as_ref() {
                style.font_name = Some(name.clone());
                touched = true;
            }
            if let Some(hp) = c.size_hp {
                style.font_size_hp = Some(hp);
                touched = true;
            }
            if let Some(a) = c.align.as_deref() {
                style.align = match a {
                    "left" => Some(crate::sheets::model::HAlign::Left),
                    "center" => Some(crate::sheets::model::HAlign::Center),
                    "right" => Some(crate::sheets::model::HAlign::Right),
                    "justify" => Some(crate::sheets::model::HAlign::Justify),
                    _ => style.align,
                };
                touched = true;
            }
            if let Some(a) = c.valign.as_deref() {
                style.valign = match a {
                    "top" => Some(crate::sheets::model::VAlign::Top),
                    "middle" => Some(crate::sheets::model::VAlign::Middle),
                    "bottom" => Some(crate::sheets::model::VAlign::Bottom),
                    _ => style.valign,
                };
                touched = true;
            }
            if let Some(code) = c.number_format.as_ref() {
                style.number_format = Some(code.clone());
                touched = true;
            }
            if let Some(edges) = c.borders.as_ref() {
                let mut border = style.border.clone().unwrap_or_default();
                let mut any = false;
                for (declared, slot) in [
                    (&edges.top, &mut border.top),
                    (&edges.right, &mut border.right),
                    (&edges.bottom, &mut border.bottom),
                    (&edges.left, &mut border.left),
                ] {
                    if let Some(edge) = declared.as_ref().and_then(PastedEdge::edge) {
                        *slot = Some(edge);
                        any = true;
                    }
                }
                if any {
                    style.border = Some(border);
                    touched = true;
                }
            }
            if touched {
                let id = session.workbook_mut().intern_style(style);
                ops.push(EditOperation::SetStyle {
                    sheet,
                    at,
                    style: Some(id),
                });
            }

            if c.rs > 1 || c.cs > 1 {
                merges.push((
                    at.row,
                    at.col,
                    at.row + c.rs.max(1) - 1,
                    at.col + c.cs.max(1) - 1,
                ));
            }
        }

        session.edit(EditOperation::Batch(ops)).map_err(js)?;
        for (r0, c0, r1, c1) in merges {
            merge_discarding(session, sheet, r0, c0, r1, c1)?;
        }
        Ok(())
    })
}

pub(crate) struct ClipCell {
    pub(crate) dr: u32,
    pub(crate) dc: u32,
    pub(crate) sr: u32,
    pub(crate) sc: u32,
    pub(crate) cell: Cell,
    pub(crate) formula: Option<Expr>,
}

pub(crate) struct Clip {
    sheet: usize,
    cut: bool,
    cells: Vec<ClipCell>,
    widths: Vec<(u32, i64)>,
}
thread_local! {
    static CLIP: RefCell<Option<Clip>> = const { RefCell::new(None) };
}

pub(crate) fn clip_capture(
    wb: &Workbook,
    sh: &crate::sheets::model::Sheet,
    rows: &[u32],
    cols: &[u32],
) -> Vec<ClipCell> {
    let mut cells = Vec::new();
    for (dr, &r) in rows.iter().enumerate() {
        for (dc, &c) in cols.iter().enumerate() {
            if let Some(cell) = sh.cells.get(CellRef::new(r, c)) {
                let formula = cell.formula.and_then(|h| wb.formula(h)).cloned();
                cells.push(ClipCell {
                    dr: dr as u32,
                    dc: dc as u32,
                    sr: r,
                    sc: c,
                    cell: cell.clone(),
                    formula,
                });
            }
        }
    }
    cells
}

fn clip_store(s: &WorkbookSession, sheet: usize, rows: &[u32], cols: &[u32], cut: bool) {
    let wb = s.workbook();
    let Some(sh) = wb.sheets.get(sheet) else {
        return;
    };
    let cells = clip_capture(wb, sh, rows, cols);
    let widths = cols
        .iter()
        .enumerate()
        .filter_map(|(offset, c)| {
            sh.columns
                .sizes
                .get(c)
                .map(|w| (u32::try_from(offset).unwrap_or(0), *w))
        })
        .collect();
    CLIP.with(|cl| {
        *cl.borrow_mut() = Some(Clip {
            sheet,
            cut,
            cells,
            widths,
        });
    });
}

#[wasm_bindgen]
pub fn session_clip_copy(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32, cut: bool) {
    let _ = with_session(|s| {
        let (rows, cols) = copied_axes(s, sheet, r0, c0, r1, c1);
        clip_store(s, sheet, &rows, &cols, cut);
    });
}

#[wasm_bindgen]
pub fn session_clip_copy_grid(sheet: usize, rows: Vec<u32>, cols: Vec<u32>) {
    let _ = with_session(|s| clip_store(s, sheet, &sorted(rows), &sorted(cols), false));
}

#[wasm_bindgen]
pub fn session_clip_clear() {
    CLIP.with(|cl| *cl.borrow_mut() = None);
}

#[wasm_bindgen]
pub fn session_clip_has() -> bool {
    CLIP.with(|cl| cl.borrow().is_some())
}

#[wasm_bindgen]
pub fn session_clip_paste(sheet: usize, row: u32, col: u32) -> Result<(), JsError> {
    session_clip_paste_mode(sheet, row, col, "all")
}

#[wasm_bindgen]
pub fn session_clip_paste_mode(
    sheet: usize,
    row: u32,
    col: u32,
    mode: &str,
) -> Result<(), JsError> {
    let transpose = mode == "transpose";
    let span = CLIP.with(|cl| {
        cl.borrow().as_ref().map(|clip| {
            let (mut dr, mut dc) = (0, 0);
            for c in &clip.cells {
                dr = dr.max(c.dr);
                dc = dc.max(c.dc);
            }
            if transpose { (dc, dr) } else { (dr, dc) }
        })
    });
    let (dr, dc) = span.unwrap_or((0, 0));
    guard_protected(
        sheet,
        row,
        col,
        row.saturating_add(dr),
        col.saturating_add(dc),
    )?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let (ops, was_cut, empty) = CLIP.with(|cl| {
            let borrow = cl.borrow();
            let Some(clip) = borrow.as_ref() else {
                return (Vec::new(), false, true);
            };
            let cut = clip.cut && mode == "all";
            let mut ops = Vec::new();

            if mode == "widths" {
                for (offset, twips) in &clip.widths {
                    ops.push(EditOperation::SetColumnWidth {
                        sheet,
                        col: col.saturating_add(*offset),
                        width: Some(*twips),
                    });
                }
                return (ops, false, clip.widths.is_empty());
            }
            let mut move_delta: Option<(i64, i64)> = None;
            if cut {
                for cc in &clip.cells {
                    ops.push(EditOperation::ClearCell {
                        sheet: clip.sheet,
                        at: CellRef::new(cc.sr, cc.sc),
                    });
                }
            }
            for cc in &clip.cells {
                let at = if transpose {
                    CellRef::new(row + cc.dc, col + cc.dr)
                } else {
                    CellRef::new(row + cc.dr, col + cc.dc)
                };
                match mode {
                    "add" | "subtract" | "multiply" | "divide" => {
                        let CellValue::Number(src) = cc.cell.value else {
                            continue;
                        };
                        let target = session
                            .workbook()
                            .sheets
                            .get(sheet)
                            .and_then(|s| s.cells.get(at))
                            .map(|c| c.value.clone())
                            .unwrap_or(CellValue::Empty);
                        let base = match target {
                            CellValue::Number(n) => n,
                            CellValue::Empty => match mode {
                                "multiply" | "divide" => 1.0,
                                _ => 0.0,
                            },
                            _ => continue,
                        };
                        let value = match mode {
                            "add" => base + src,
                            "subtract" => base - src,
                            "multiply" => base * src,
                            _ if src == 0.0 => {
                                ops.push(EditOperation::SetValue {
                                    sheet,
                                    at,
                                    value: CellValue::Error(crate::sheets::model::ErrorValue::Div0),
                                });
                                continue;
                            }
                            _ => base / src,
                        };
                        ops.push(EditOperation::SetValue {
                            sheet,
                            at,
                            value: CellValue::Number(value),
                        });
                    }
                    "values" => ops.push(EditOperation::SetValue {
                        sheet,
                        at,
                        value: cc.cell.value.clone(),
                    }),
                    "formats" => ops.push(EditOperation::SetStyle {
                        sheet,
                        at,
                        style: cc.cell.style,
                    }),
                    "formulas" => {
                        let target_style = session
                            .workbook()
                            .sheets
                            .get(sheet)
                            .and_then(|s| s.cells.get(at))
                            .and_then(|c| c.style);
                        let mut out = cc.cell.clone();
                        out.style = target_style;
                        out.flags
                            .remove(crate::sheets::model::CellFlags::FILE_CACHED);
                        if let Some(expr) = &cc.formula {
                            out.formula = Some(session.workbook_mut().store_formula(expr.clone()));
                        }
                        ops.push(EditOperation::SetCell {
                            sheet,
                            at,
                            cell: Some(out),
                        });
                    }
                    _ => {
                        let mut out = cc.cell.clone();
                        if !cut {
                            out.flags
                                .remove(crate::sheets::model::CellFlags::FILE_CACHED);
                        }
                        if cut && move_delta.is_none() {
                            move_delta =
                                Some((at.row as i64 - cc.sr as i64, at.col as i64 - cc.sc as i64));
                        }
                        if let Some(expr) = &cc.formula {
                            let travelled = if cut {
                                restore_at(
                                    expr,
                                    Origin::at(cc.sr, cc.sc),
                                    Origin::at(at.row, at.col),
                                )
                            } else {
                                expr.clone()
                            };
                            out.formula = Some(session.workbook_mut().store_formula(travelled));
                        }
                        ops.push(EditOperation::SetCell {
                            sheet,
                            at,
                            cell: Some(out),
                        });
                    }
                }
            }
            if let Some((dr, dc)) = move_delta
                && (dr != 0 || dc != 0)
            {
                let sheet_name = session
                    .workbook()
                    .sheets
                    .get(clip.sheet)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                let block = clip.cells.iter().fold(
                    (u32::MAX, u32::MAX, 0u32, 0u32),
                    |(r0, c0, r1, c1), cc| {
                        (r0.min(cc.sr), c0.min(cc.sc), r1.max(cc.sr), c1.max(cc.sc))
                    },
                );
                let repointed = crate::sheets::transaction::repointed_after_move(
                    session.workbook(),
                    &sheet_name,
                    block,
                    (dr, dc),
                );
                let mut front = Vec::new();
                for (sheet, at, expr) in repointed {
                    let inside = sheet == clip.sheet
                        && at.row >= block.0
                        && at.row <= block.2
                        && at.col >= block.1
                        && at.col <= block.3;
                    if inside {
                        continue;
                    }
                    let Some(mut out) = session
                        .workbook()
                        .sheets
                        .get(sheet)
                        .and_then(|s| s.cells.get(at))
                        .cloned()
                    else {
                        continue;
                    };
                    out.formula = Some(session.workbook_mut().store_formula(expr));
                    front.push(EditOperation::SetCell {
                        sheet,
                        at,
                        cell: Some(out),
                    });
                }
                if let Some(names) = crate::sheets::transaction::defined_names_after_move(
                    session.workbook(),
                    &sheet_name,
                    block,
                    (dr, dc),
                ) {
                    front.push(EditOperation::SetDefinedNames(names));
                }
                ops.splice(0..0, front);
            }
            (ops, cut, false)
        });
        if empty {
            return Ok(());
        }
        if was_cut {
            CLIP.with(|cl| *cl.borrow_mut() = None);
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

pub(crate) fn apply_style_range(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    edit: impl Fn(&mut Style),
) -> Result<(), JsError> {
    apply_style_range_pos(sheet, r0, c0, r1, c1, move |_, _, st| edit(st))
}

#[wasm_bindgen]
pub fn session_copy_style(
    sheet: usize,
    src_row: u32,
    src_col: u32,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let source = with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.cells.get(CellRef::new(src_row, src_col)))
            .and_then(|cell| cell.style)
            .and_then(|id| s.workbook().styles.get(id))
            .cloned()
    })
    .flatten();
    let source = source.unwrap_or_default();
    apply_style_range(sheet, r0, c0, r1, c1, move |st| *st = source.clone())
}

#[wasm_bindgen]
pub fn session_remove_duplicates(
    sheet: usize,
    first_row: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<u32, JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut dupes: Vec<u32> = Vec::new();
        if let Some(sh) = session.workbook().sheets.get(sheet) {
            let wb = session.workbook();
            for r in first_row..=r1 {
                if sh.is_row_hidden(r) {
                    continue;
                }
                let mut key = String::new();
                for c in c0..=c1 {
                    if let Some(cell) = sh.cells.get(CellRef::new(r, c)) {
                        key.push_str(&display_text(wb, cell));
                    }
                    key.push('\u{1}');
                }
                if !seen.insert(key) {
                    dupes.push(r);
                }
            }
        } else {
            return Ok(0);
        }
        if dupes.is_empty() {
            return Ok(0);
        }
        let mut ops = Vec::with_capacity(dupes.len());
        for r in dupes.iter().rev() {
            ops.push(EditOperation::DeleteRows {
                sheet,
                at: *r,
                count: 1,
            });
        }
        let removed = dupes.len() as u32;
        session.edit(EditOperation::Batch(ops)).map_err(js)?;
        Ok(removed)
    })
}
