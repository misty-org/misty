use super::*;

#[wasm_bindgen]
pub fn session_row_px(sheet: usize, first: u32, count: u32) -> String {
    axis_px(sheet, first, count, DEFAULT_ROW_HEIGHT, false)
}

pub(crate) fn axis_px(
    sheet: usize,
    first: u32,
    count: u32,
    fallback: i64,
    columns: bool,
) -> String {
    with_session(|s| {
        let sh = s.workbook().sheets.get(sheet);
        let sizing = sh.map(|sh| if columns { &sh.columns } else { &sh.rows });
        let mut out = String::from("[");
        for i in 0..count {
            if i > 0 {
                out.push(',');
            }
            let line = first + i;
            let hidden = sh.is_some_and(|sh| {
                if columns {
                    sh.hidden_cols.contains(&line)
                } else {
                    !s.is_row_visible(sheet, line)
                }
            });
            let twips = if hidden {
                0
            } else {
                sizing.map_or(fallback, |sz| sz.size(line, fallback))
            };
            out.push_str(&(twips * 96 / 1440).to_string());
        }
        out.push(']');
        out
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_row_pinned(sheet: usize, first: u32, count: u32) -> String {
    with_session(|s| {
        let sizes = s.workbook().sheets.get(sheet).map(|sh| &sh.rows.sizes);
        let mut out = String::from("[");
        for i in 0..count {
            if i > 0 {
                out.push(',');
            }
            let pinned = sizes.is_some_and(|m| m.contains_key(&(first + i)));
            out.push(if pinned { '1' } else { '0' });
        }
        out.push(']');
        out
    })
    .unwrap_or_else(|| "[]".to_owned())
}

pub(crate) const MAX_AUTOFIT_CANDIDATES: usize = 20_000;

#[wasm_bindgen]
pub fn session_autofit_candidates(sheet: usize) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return "{\"truncated\":0,\"default\":20,\"cells\":[]}".to_owned();
        };
        let mut cells = Vec::new();
        let mut truncated = false;
        for (at, cell) in sh.cells.iter() {
            if sh.rows.sizes.contains_key(&at.row) || sh.is_row_hidden(at.row) {
                continue;
            }
            let Some(style) = cell.style.and_then(|id| wb.styles.get(id)) else {
                continue;
            };
            let grows = style.wrap || style.rotation != 0 || style.font_size_hp.is_some();
            if !grows {
                continue;
            }
            let text = crate::sheets::layout::display_text(wb, cell);
            if text.is_empty() {
                continue;
            }
            if cells.len() >= MAX_AUTOFIT_CANDIDATES {
                truncated = true;
                break;
            }
            let mut parts = vec![
                format!("\"r\":{}", at.row),
                format!("\"c\":{}", at.col),
                format!("\"t\":{}", json_string(&text)),
            ];
            if style.wrap {
                parts.push("\"w\":1".to_owned());
            }
            if style.rotation != 0 {
                parts.push(format!("\"rot\":{}", style.rotation));
            }
            if let Some(hp) = style.font_size_hp {
                parts.push(format!("\"fs\":{}", hp as f64 / 2.0));
            }
            if style.bold {
                parts.push("\"b\":1".to_owned());
            }
            if style.italic {
                parts.push("\"i\":1".to_owned());
            }
            if let Some(name) = &style.font_name {
                parts.push(format!("\"fn\":{}", json_string(name)));
            }
            cells.push(format!("{{{}}}", parts.join(",")));
        }
        let default_px = sh.rows.default.unwrap_or(DEFAULT_ROW_HEIGHT) * 96 / 1440;
        format!(
            "{{\"truncated\":{},\"default\":{},\"cells\":[{}]}}",
            u8::from(truncated),
            default_px,
            cells.join(",")
        )
    })
    .unwrap_or_else(|| "{\"truncated\":0,\"default\":20,\"cells\":[]}".to_owned())
}

#[wasm_bindgen]
pub fn session_col_offset_px(sheet: usize, col: u32) -> i32 {
    with_session(|s| px_from_twips(geometry_of(s, sheet).columns.offset(col))).unwrap_or(0)
}

fn px_from_twips(twips: i64) -> i32 {
    let px = twips.saturating_mul(96) / 1440;
    px.clamp(0, i32::MAX as i64) as i32
}

#[wasm_bindgen]
pub fn session_spill_owners(sheet: usize, r0: u32, r1: u32, c0: u32, c1: u32) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "{\"left\":null,\"right\":null}".to_owned();
        };
        let (mut left, mut right): (Option<u32>, Option<u32>) = (None, None);
        for (at, cell) in sh.cells.row_band(r0, r1) {
            if cell.value.is_empty() && cell.formula.is_none() {
                continue;
            }
            if at.col < c0 {
                left = Some(left.map_or(at.col, |c: u32| c.min(at.col)));
            } else if at.col > c1 {
                right = Some(right.map_or(at.col, |c: u32| c.max(at.col)));
            }
        }
        let fmt = |v: Option<u32>| v.map_or("null".to_owned(), |c| c.to_string());
        format!("{{\"left\":{},\"right\":{}}}", fmt(left), fmt(right))
    })
    .unwrap_or_else(|| "{\"left\":null,\"right\":null}".to_owned())
}

#[wasm_bindgen]
pub fn session_center_across_runs(sheet: usize, r0: u32, r1: u32, c0: u32, c1: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let mut out: Vec<String> = Vec::new();
        let mut open: Option<(u32, u32, u32)> = None;
        let close = |run: Option<(u32, u32, u32)>, out: &mut Vec<String>| {
            if let Some((r, lc, last)) = run
                && last >= c0
                && lc <= c1
            {
                out.push(format!("{{\"r\":{r},\"c0\":{lc},\"c1\":{last}}}"));
            }
        };
        for (at, cell) in sh.cells.row_band(r0, r1) {
            let cont = cell
                .style
                .and_then(|id| wb.styles.get(id))
                .and_then(|st| st.align)
                .is_some_and(|a| a == HAlign::CenterContinuous);
            let has_text = !(cell.value.is_empty() && cell.formula.is_none());
            if let Some((r, lc, last)) = open
                && cont
                && !has_text
                && at.row == r
                && at.col == last + 1
            {
                open = Some((r, lc, at.col));
                continue;
            }
            close(open.take(), &mut out);
            if cont && has_text {
                open = Some((at.row, at.col, at.col));
            }
        }
        close(open.take(), &mut out);
        format!("[{}]", out.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_row_offset_px(sheet: usize, row: u32) -> i32 {
    with_session(|s| px_from_twips(geometry_of(s, sheet).rows.offset(row))).unwrap_or(0)
}

#[wasm_bindgen]
pub fn session_col_at_px(sheet: usize, px: i32) -> u32 {
    with_session(|s| {
        geometry_of(s, sheet)
            .columns
            .line_at(px.max(0) as i64 * 1440 / 96)
    })
    .unwrap_or(0)
}

#[wasm_bindgen]
pub fn session_row_at_px(sheet: usize, px: i32) -> u32 {
    with_session(|s| {
        geometry_of(s, sheet)
            .rows
            .line_at(px.max(0) as i64 * 1440 / 96)
    })
    .unwrap_or(0)
}

#[wasm_bindgen]
pub fn session_set_col_width(sheet: usize, col: u32, px: u32) -> Result<(), JsError> {
    edit_axis(
        sheet,
        "formatColumns",
        EditOperation::SetColumnWidth {
            sheet,
            col,
            width: Some(resize_px_to_twips(px)),
        },
    )
}

#[wasm_bindgen]
pub fn session_set_row_height(sheet: usize, row: u32, px: u32) -> Result<(), JsError> {
    edit_axis(
        sheet,
        "formatRows",
        EditOperation::SetRowHeight {
            sheet,
            row,
            height: Some(resize_px_to_twips(px)),
        },
    )
}

#[wasm_bindgen]
pub fn session_set_all_col_width(sheet: usize, px: u32) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let columns = &mut data.columns;
            columns.default = Some(resize_px_to_twips(px));
            columns.sizes.clear();
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_all_row_height(sheet: usize, px: u32) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let rows = &mut data.rows;
            rows.default = Some(resize_px_to_twips(px));
            rows.sizes.clear();
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_col_width_range(sheet: usize, c0: u32, c1: u32, px: u32) -> Result<(), JsError> {
    let width = Some(resize_px_to_twips(px));
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let ops = (c0..=c1)
            .map(|col| EditOperation::SetColumnWidth { sheet, col, width })
            .collect();
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_row_height_range(
    sheet: usize,
    r0: u32,
    r1: u32,
    px: u32,
) -> Result<(), JsError> {
    let height = Some(resize_px_to_twips(px));
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let ops = (r0..=r1)
            .map(|row| EditOperation::SetRowHeight { sheet, row, height })
            .collect();
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
#[must_use]
pub fn session_col_width_chars(sheet: usize, col: u32) -> f64 {
    with_session(|s| {
        crate::sheets::model::units::col_chars_for_display(geometry_of(s, sheet).columns.size(col))
    })
    .unwrap_or(0.0)
}

#[wasm_bindgen]
#[must_use]
pub fn session_row_height_points(sheet: usize, row: u32) -> f64 {
    with_session(|s| {
        crate::sheets::model::units::row_points_for_display(geometry_of(s, sheet).rows.size(row))
    })
    .unwrap_or(0.0)
}

#[wasm_bindgen]
pub fn session_set_col_width_chars_range(
    sheet: usize,
    c0: u32,
    c1: u32,
    chars: f64,
) -> Result<(), JsError> {
    use crate::sheets::model::units::{MAX_COL_CHARS, col_width_to_twips};
    if !(chars.is_finite() && chars > 0.0 && chars <= MAX_COL_CHARS) {
        return Err(JsError::new("column width must be between 0 and 255"));
    }
    let width = Some(col_width_to_twips(chars).max(resize_px_to_twips(0)));
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let ops = (c0..=c1)
            .map(|col| EditOperation::SetColumnWidth { sheet, col, width })
            .collect();
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_row_height_points_range(
    sheet: usize,
    r0: u32,
    r1: u32,
    points: f64,
) -> Result<(), JsError> {
    use crate::sheets::model::units::{MAX_ROW_POINTS, row_height_to_twips};
    if !(points.is_finite() && points > 0.0 && points <= MAX_ROW_POINTS) {
        return Err(JsError::new("row height must be between 0 and 409.5"));
    }
    let height = Some(row_height_to_twips(points).max(resize_px_to_twips(0)));
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let ops = (r0..=r1)
            .map(|row| EditOperation::SetRowHeight { sheet, row, height })
            .collect();
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

pub(crate) fn resize_px_to_twips(px: u32) -> i64 {
    (px.max(8) as i64) * 1440 / 96
}

#[wasm_bindgen]
#[must_use]
pub fn session_row_height(sheet: usize, row: u32) -> f64 {
    with_session(|s| {
        let geometry = geometry_of(s, sheet);
        twips_to_px_f64(geometry.rows.size(row))
    })
    .unwrap_or(0.0)
}

#[wasm_bindgen]
#[must_use]
pub fn session_col_width(sheet: usize, col: u32) -> f64 {
    with_session(|s| {
        let geometry = geometry_of(s, sheet);
        twips_to_px_f64(geometry.columns.size(col))
    })
    .unwrap_or(0.0)
}

#[wasm_bindgen]
#[must_use]
pub fn session_col_has_width(sheet: usize, col: u32) -> bool {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .is_some_and(|sh| sh.columns.sizes.contains_key(&col))
    })
    .unwrap_or(false)
}

pub(crate) fn twips_to_px_f64(twips: i64) -> f64 {
    twips as f64 * 96.0 / 1440.0
}

pub(crate) fn geometry_of(s: &WorkbookSession, sheet: usize) -> GridGeometry {
    s.workbook()
        .sheets
        .get(sheet)
        .map(GridGeometry::for_sheet)
        .unwrap_or_default()
}

pub(crate) fn edit_axis(sheet: usize, action: &str, op: EditOperation) -> Result<(), JsError> {
    axis_edit(sheet, action, op).map_err(|why| JsError::new(&why))
}

pub(crate) fn axis_edit(sheet: usize, action: &str, op: EditOperation) -> Result<(), String> {
    if axis_edit_blocked(sheet, action) {
        return Err(
            "this sheet is protected and does not allow resizing — unprotect it, \
                    or allow formatting rows and columns"
                .to_owned(),
        );
    }
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| "no session".to_owned())?;
        session.edit(op).map_err(|e| e.to_string())
    })
}

#[wasm_bindgen]
pub fn session_preview_line_size(
    sheet: usize,
    index: u32,
    px: u32,
    columns: bool,
) -> Result<(), JsError> {
    let action = if columns {
        "formatColumns"
    } else {
        "formatRows"
    };
    if axis_edit_blocked(sheet, action) {
        return Ok(());
    }
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(sheet) = session.workbook_mut().sheets.get_mut(sheet) else {
            return Ok(());
        };
        let sizing = if columns {
            &mut sheet.columns
        } else {
            &mut sheet.rows
        };
        sizing.sizes.insert(index, resize_px_to_twips(px));
        Ok(())
    })
}

pub(crate) fn axis_edit_blocked(sheet: usize, action: &str) -> bool {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.protection.as_ref())
            .is_some_and(|p| p.is_enabled() && !p.permits(action))
    })
    .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_cells(
    sheet: usize,
    first_row: u32,
    first_col: u32,
    last_row: u32,
    last_col: u32,
) -> String {
    cells_in_bands(sheet, &[(first_row, last_row)], &[(first_col, last_col)])
}

#[wasm_bindgen]
pub fn session_cells_bands(sheet: usize, rows: &[u32], cols: &[u32]) -> String {
    cells_in_bands(sheet, &bands_from_pairs(rows), &bands_from_pairs(cols))
}

pub(crate) fn bands_from_pairs(flat: &[u32]) -> Vec<(u32, u32)> {
    let mut bands: Vec<(u32, u32)> = flat
        .chunks_exact(2)
        .map(|p| (p[0].min(p[1]), p[0].max(p[1])))
        .collect();
    bands.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(bands.len());
    for (a, b) in bands {
        match merged.last_mut() {
            Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

type SharedStats = std::rc::Rc<Vec<crate::sheets::layout::conditional::RangeStats>>;

thread_local! {
    static CF_STATS: RefCell<Option<(u64, usize, SharedStats)>> = const { RefCell::new(None) };
    static CF_STATS_COMPUTED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

pub(crate) fn cached_cf_stats(wb: &Workbook, sheet_index: usize, sheet: &Sheet) -> SharedStats {
    let generation = SESSION.with(SessionCell::generation);
    if let Some(hit) = CF_STATS.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(g, sh, _)| *g == generation && *sh == sheet_index)
            .map(|(_, _, stats)| std::rc::Rc::clone(stats))
    }) {
        return hit;
    }
    let stats: Vec<crate::sheets::layout::conditional::RangeStats> = sheet
        .conditional_formats
        .iter()
        .map(|cf| crate::sheets::layout::conditional::range_stats(wb, sheet, cf))
        .collect();
    if !stats.is_empty() {
        CF_STATS_COMPUTED.with(|n| n.set(n.get() + 1));
    }
    let stats = std::rc::Rc::new(stats);
    CF_STATS
        .with(|c| *c.borrow_mut() = Some((generation, sheet_index, std::rc::Rc::clone(&stats))));
    stats
}

#[wasm_bindgen]
#[must_use]
pub fn session_cf_stats_computed() -> f64 {
    CF_STATS_COMPUTED.with(core::cell::Cell::get) as f64
}

fn cells_in_bands(sheet: usize, row_bands: &[(u32, u32)], col_bands: &[(u32, u32)]) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let sheet_index = sheet;
        let Some(sheet) = wb.sheets.get(sheet_index) else {
            return "[]".to_owned();
        };
        let in_cols = |col: u32| col_bands.iter().any(|&(a, b)| col >= a && col <= b);
        let cf_stats = cached_cf_stats(wb, sheet_index, sheet);
        let cf_order = crate::sheets::layout::conditional::priority_order(sheet);
        let cf_exprs = crate::sheets::eval::conditional::CfExpressionRules::new(wb, sheet_index);

        let mut items = Vec::new();
        for (at, cell) in row_bands
            .iter()
            .flat_map(|&(first_row, last_row)| sheet.cells.row_band(first_row, last_row))
        {
            if !in_cols(at.col) {
                continue;
            }
            let text = if sheet.view.show_formulas {
                cell_input_text(wb, cell, at)
            } else {
                display_text(wb, cell)
            };
            let text = if sheet.view.hide_zeros
                && matches!(cell.value, CellValue::Number(n) if n == 0.0)
            {
                String::new()
            } else {
                text
            };
            let style = cell.style.and_then(|id| wb.styles.get(id));

            let effect = crate::sheets::layout::conditional::effect_for(
                sheet,
                &cf_stats,
                &cf_order,
                at.row,
                at.col,
                &cell.value,
                &text,
                &cf_exprs,
            );
            let bar = effect.data_bar;
            let cf_font = effect.font_color;
            let cf_bold = effect.bold;
            let cf_fill = effect.fill;
            let fill = cf_fill
                .or_else(|| style.and_then(|s| s.fill_color.clone()))
                .unwrap_or_default();
            let has_border = style.is_some_and(|s| s.border.is_some());
            let center_across = style
                .and_then(|s| s.align)
                .is_some_and(|a| a == HAlign::CenterContinuous);
            if text.is_empty() && fill.is_empty() && !has_border && !center_across {
                continue;
            }
            let align = match style.and_then(|s| s.align) {
                Some(HAlign::Left) => "l",
                Some(HAlign::Center) => "c",
                Some(HAlign::Right) => "r",
                Some(HAlign::Fill) => "fill",
                Some(HAlign::Justify) => "just",
                Some(HAlign::CenterContinuous) => "cont",
                Some(HAlign::Distributed) => "dist",
                None => match cell.value {
                    CellValue::Number(_) | CellValue::Bool(_) | CellValue::Error(_) => "r",
                    _ => "l",
                },
            };
            let mut extra = String::new();
            if matches!(cell.value, CellValue::Number(_)) && !sheet.view.show_formulas {
                extra.push_str(",\"n\":1");
                if let CellValue::Number(v) = cell.value
                    && v.is_finite()
                    && !text.is_empty()
                    && crate::sheets::layout::cell_number_format(wb, cell)
                        .is_none_or(|c| c.trim().is_empty() || c.eq_ignore_ascii_case("General"))
                {
                    extra.push_str(&format!(",\"gv\":{v:?}"));
                }
            }
            if matches!(cell.value, CellValue::Error(_)) {
                extra.push_str(",\"er\":1");
            }
            if cell.formula.is_none()
                && matches!(
                    cell.value,
                    CellValue::SharedString(_) | CellValue::InlineString(_)
                )
            {
                let text = value_text(wb, &cell.value);
                let trimmed = text.trim();
                if !trimmed.is_empty()
                    && trimmed.parse::<f64>().is_ok_and(f64::is_finite)
                    && !trimmed.eq_ignore_ascii_case("nan")
                    && !trimmed.eq_ignore_ascii_case("inf")
                    && !trimmed.eq_ignore_ascii_case("infinity")
                    && !trimmed.eq_ignore_ascii_case("-inf")
                    && !trimmed.eq_ignore_ascii_case("-infinity")
                {
                    extra.push_str(",\"nt\":1");
                }
            }
            if let Some((frac, color)) = &bar {
                extra.push_str(&format!(
                    ",\"bar\":{:.4},\"barc\":{}",
                    frac,
                    json_string(color)
                ));
            }
            if cf_bold || style.is_some_and(|s| s.bold) {
                extra.push_str(",\"b\":1");
            }
            if style.is_some_and(|s| s.italic) {
                extra.push_str(",\"i\":1");
            }
            if let Some(u) = style.and_then(|s| s.underline) {
                extra.push_str(",\"u\":1");
                extra.push_str(&format!(",\"uk\":{}", json_string(u.ooxml())));
            }
            if let Some(v) = style.and_then(|s| s.vert_align) {
                extra.push_str(&format!(",\"sup\":{}", json_string(v.ooxml())));
            }
            if style.is_some_and(|s| s.wrap) {
                extra.push_str(",\"w\":1");
            }
            if style.is_some_and(|s| s.clip) {
                extra.push_str(",\"cl\":1");
            }
            if let Some(ind) = style.map(|s| s.indent).filter(|i| *i > 0) {
                extra.push_str(&format!(",\"in\":{ind}"));
            }
            if let Some(rot) = style.map(|s| s.rotation).filter(|r| *r > 0) {
                extra.push_str(&format!(",\"rot\":{rot}"));
            }
            if style.is_some_and(|s| s.strike) {
                extra.push_str(",\"st\":1");
            }
            if let Some(fname) = style.and_then(|s| s.font_name.as_deref()) {
                extra.push_str(&format!(",\"fn\":{}", json_string(fname)));
            }
            if let Some(hp) = style.and_then(|s| s.font_size_hp) {
                extra.push_str(&format!(",\"fs\":{}", hp as f64 / 2.0));
            }
            if let Some(va) = style.and_then(|s| s.valign) {
                let t = match va {
                    VAlign::Top => "t",
                    VAlign::Middle => "m",
                    VAlign::Bottom => "b",
                    VAlign::Justify => "vj",
                    VAlign::Distributed => "vd",
                };
                extra.push_str(&format!(",\"va\":\"{t}\""));
            }
            let fc = cf_font
                .as_deref()
                .or_else(|| display_color(wb, cell))
                .or_else(|| style.and_then(|s| s.font_color.as_deref()));
            if let Some(fc) = fc {
                extra.push_str(&format!(",\"fc\":{}", json_string(fc)));
            }
            if !fill.is_empty() {
                extra.push_str(&format!(",\"bg\":{}", json_string(&fill)));
            }
            if let Some(bd) = style.and_then(|s| s.border.as_ref()) {
                extra.push_str(&format!(",\"bd\":{}", border_json(bd)));
            }
            if let Some(st) = style {
                if let Some(bg2) = &st.fill_bg_color {
                    extra.push_str(&format!(",\"bg2\":{}", json_string(bg2)));
                }
                if let Some(p) = &st.fill_pattern {
                    extra.push_str(&format!(",\"pat\":{}", json_string(p)));
                }
                if let Some(g) = &st.fill_gradient {
                    let stops: Vec<String> = g
                        .stops
                        .iter()
                        .map(|s| {
                            format!(
                                "{{\"p\":{:.4},\"c\":{}}}",
                                crate::sheets::model::from_micro(s.position_micro),
                                json_string(&s.color)
                            )
                        })
                        .collect();
                    extra.push_str(&format!(
                        ",\"grad\":{{\"deg\":{:.2},\"stops\":[{}]}}",
                        crate::sheets::model::from_micro(g.degree_micro),
                        stops.join(",")
                    ));
                }
                if st.shrink_to_fit {
                    extra.push_str(",\"shrink\":1");
                }
                if st.quote_prefix {
                    extra.push_str(",\"qp\":1");
                }
            }

            if let CellValue::SharedString(id) | CellValue::InlineString(id) = cell.value
                && let Some(runs) = wb.strings.runs(id)
            {
                let parts: Vec<String> = runs
                    .iter()
                    .map(|run| {
                        let mut f = String::new();
                        if let Some(font) = &run.font {
                            if font.bold {
                                f.push_str(",\"b\":1");
                            }
                            if font.italic {
                                f.push_str(",\"i\":1");
                            }
                            if font.strike {
                                f.push_str(",\"st\":1");
                            }
                            if font.underline.is_some() {
                                f.push_str(",\"u\":1");
                            }
                            if let Some(v) = font.vert_align {
                                f.push_str(&format!(",\"va\":\"{}\"", v.ooxml()));
                            }
                            if let Some(c) = &font.color {
                                f.push_str(&format!(",\"fc\":{}", json_string(c)));
                            }
                            if let Some(sz) = font.size_hp {
                                f.push_str(&format!(",\"fs\":{}", sz as f64 / 2.0));
                            }
                            if let Some(name) = &font.name {
                                f.push_str(&format!(",\"fn\":{}", json_string(name)));
                            }
                        }
                        format!("{{\"t\":{}{f}}}", json_string(&run.text))
                    })
                    .collect();
                extra.push_str(&format!(",\"runs\":[{}]", parts.join(",")));
            }
            items.push(format!(
                "{{\"r\":{},\"c\":{},\"t\":{},\"a\":\"{align}\"{extra}}}",
                at.row,
                at.col,
                json_string(&text)
            ));
        }

        let mut painted_empty = Vec::new();
        let rects = row_bands
            .iter()
            .flat_map(|&rows| col_bands.iter().map(move |&cols| (rows, cols)));
        for (cf, ((first_row, last_row), (first_col, last_col))) in sheet
            .conditional_formats
            .iter()
            .flat_map(|cf| rects.clone().map(move |rect| (cf, rect)))
        {
            let r0 = cf.range.start.row.max(first_row);
            let r1 = cf.range.end.row.min(last_row);
            let c0 = cf.range.start.col.max(first_col);
            let c1 = cf.range.end.col.min(last_col);
            for row in r0..=r1 {
                for col in c0..=c1 {
                    if sheet.cells.get(CellRef::new(row, col)).is_some() {
                        continue;
                    }
                    let effect = crate::sheets::layout::conditional::effect_for(
                        sheet,
                        &cf_stats,
                        &cf_order,
                        row,
                        col,
                        &CellValue::Empty,
                        "",
                        &cf_exprs,
                    );
                    let Some(fill) = effect.fill else { continue };
                    if fill.is_empty() {
                        continue;
                    }
                    painted_empty.push(format!(
                        "{{\"r\":{row},\"c\":{col},\"t\":\"\",\"a\":\"l\",\"bg\":{}}}",
                        json_string(&fill)
                    ));
                }
            }
        }
        painted_empty.sort();
        painted_empty.dedup_by(|a, b| {
            let key = |s: &str| s.split(",\"t\"").next().unwrap_or(s).to_owned();
            key(a) == key(b)
        });
        items.extend(painted_empty);

        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_hide_cols(sheet: usize, c0: u32, c1: u32) -> Result<(), JsError> {
    hidden_edit(sheet, c0, c1, true, true)
}
#[wasm_bindgen]
pub fn session_unhide_rows(sheet: usize, r0: u32, r1: u32) -> Result<(), JsError> {
    hidden_edit(sheet, r0, r1, false, false)
}
#[wasm_bindgen]
pub fn session_unhide_cols(sheet: usize, c0: u32, c1: u32) -> Result<(), JsError> {
    hidden_edit(sheet, c0, c1, true, false)
}

pub(crate) fn hidden_edit(
    sheet: usize,
    a: u32,
    b: u32,
    columns: bool,
    hide: bool,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |sh, data| {
        let set = if columns {
            &mut data.hidden_cols
        } else {
            &mut data.hidden_rows
        };
        for i in a..=b {
            if hide {
                set.insert(i);
            } else {
                set.remove(&i);
            }
        }
        if hide {
            return;
        }
        let hidden = if columns {
            &data.hidden_cols
        } else {
            &data.hidden_rows
        };
        let summaries: Vec<u32> = if columns {
            data.collapsed_cols.iter().copied().collect()
        } else {
            data.collapsed_rows.iter().copied().collect()
        };
        let stale: Vec<u32> = summaries
            .into_iter()
            .filter(|&summary| match sh.outline_band(summary, columns) {
                Some((start, end)) => (start..=end).any(|i| !hidden.contains(&i)),
                None => true,
            })
            .collect();
        let collapsed = if columns {
            &mut data.collapsed_cols
        } else {
            &mut data.collapsed_rows
        };
        for summary in stale {
            collapsed.remove(&summary);
        }
    })
}

pub(crate) const MAX_OUTLINE_LEVEL: u8 = 7;

pub(crate) fn edit_sheet_metadata(
    sheet: usize,
    edit: impl FnOnce(&Sheet, &mut SheetMetadata),
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(sh) = session.workbook().sheets.get(sheet).cloned() else {
            return Ok(());
        };
        let mut data = SheetMetadata::capture(&sh);
        edit(&sh, &mut data);
        session
            .edit(EditOperation::set_sheet_metadata(sheet, data))
            .map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_group(sheet: usize, a: u32, b: u32, columns: bool) -> Result<(), JsError> {
    let (lo, hi) = (a.min(b), a.max(b));
    edit_sheet_metadata(sheet, move |_, data| {
        let levels = if columns {
            &mut data.col_outline_levels
        } else {
            &mut data.row_outline_levels
        };
        for i in lo..=hi {
            let next = levels.get(&i).copied().unwrap_or(0).saturating_add(1);
            levels.insert(i, next.min(MAX_OUTLINE_LEVEL));
        }
    })
}

#[wasm_bindgen]
pub fn session_ungroup(sheet: usize, a: u32, b: u32, columns: bool) -> Result<(), JsError> {
    let (lo, hi) = (a.min(b), a.max(b));
    edit_sheet_metadata(sheet, move |_, data| {
        let (levels, collapsed, hidden) = if columns {
            (
                &mut data.col_outline_levels,
                &mut data.collapsed_cols,
                &mut data.hidden_cols,
            )
        } else {
            (
                &mut data.row_outline_levels,
                &mut data.collapsed_rows,
                &mut data.hidden_rows,
            )
        };
        for i in lo..=hi {
            match levels.get(&i).copied().unwrap_or(0) {
                0 | 1 => {
                    levels.remove(&i);
                    collapsed.remove(&i);
                    hidden.remove(&i);
                }
                n => {
                    levels.insert(i, n - 1);
                }
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_toggle_outline(sheet: usize, index: u32, columns: bool) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |sh, data| {
        let Some((start, end)) = sh.outline_band(index, columns) else {
            return;
        };
        let (collapsed, hidden) = if columns {
            (&mut data.collapsed_cols, &mut data.hidden_cols)
        } else {
            (&mut data.collapsed_rows, &mut data.hidden_rows)
        };
        if collapsed.remove(&index) {
            for i in start..=end {
                hidden.remove(&i);
            }
        } else {
            collapsed.insert(index);
            for i in start..=end {
                hidden.insert(i);
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_show_outline_level(sheet: usize, level: u8, columns: bool) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |sh, data| {
        let levels: Vec<(u32, u8)> = if columns {
            sh.col_outline_levels
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect()
        } else {
            sh.row_outline_levels
                .iter()
                .map(|(&k, &v)| (k, v))
                .collect()
        };
        let (collapsed, hidden) = if columns {
            (&mut data.collapsed_cols, &mut data.hidden_cols)
        } else {
            (&mut data.collapsed_rows, &mut data.hidden_rows)
        };
        for (i, l) in &levels {
            if *l > level {
                hidden.insert(*i);
            } else {
                hidden.remove(i);
            }
        }
        collapsed.clear();
        for (i, l) in &levels {
            if *l <= level
                && let Some((start, _)) = sh.outline_band(*i, columns)
                && levels.iter().any(|(j, jl)| *j == start && *jl > level)
            {
                collapsed.insert(*i);
            }
        }
    })
}

#[wasm_bindgen]
pub fn session_outline(sheet: usize, first: u32, count: u32, columns: bool) -> String {
    const NONE: &str = "{\"max\":0,\"lines\":[]}";
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return NONE.to_owned();
        };
        let (levels, collapsed) = if columns {
            (&sh.col_outline_levels, &sh.collapsed_cols)
        } else {
            (&sh.row_outline_levels, &sh.collapsed_rows)
        };
        let max = levels.values().copied().max().unwrap_or(0);
        if max == 0 {
            return NONE.to_owned();
        }
        let lines: Vec<String> = (first..first.saturating_add(count))
            .map(|i| {
                let l = levels.get(&i).copied().unwrap_or(0);
                let c = u8::from(collapsed.contains(&i));
                let b = u8::from(sh.outline_band(i, columns).is_some());
                format!("{{\"l\":{l},\"c\":{c},\"b\":{b}}}")
            })
            .collect();
        format!("{{\"max\":{max},\"lines\":[{}]}}", lines.join(","))
    })
    .unwrap_or_else(|| NONE.to_owned())
}

pub(crate) const MAX_FILTER_VALUES: usize = 10_000;

pub(crate) use crate::sheets::sdk::autofilter::{filter_operands, row_passes};

pub(crate) fn sheet_filters(sheet: &Sheet) -> impl Iterator<Item = (FilterSite, &AutoFilter)> {
    sheet
        .auto_filter
        .iter()
        .map(|f| (FilterSite::Sheet, f))
        .chain(
            sheet
                .tables
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.auto_filter.as_ref().map(|f| (FilterSite::Table(i), f))),
        )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FilterSite {
    Sheet,
    Table(usize),
}

pub(crate) fn filter_at_col(sheet: &Sheet, col: u32) -> Option<(FilterSite, &AutoFilter)> {
    sheet_filters(sheet).find(|(_, f)| col >= f.range.start.col && col <= f.range.end.col)
}

pub(crate) fn recompute_filter_hidden(wb: &Workbook, sheet: &Sheet) -> BTreeSet<u32> {
    crate::sheets::sdk::autofilter::filter_hidden_rows(wb, sheet)
}

pub(crate) fn commit_filter(
    sheet: usize,
    site: FilterSite,
    filter: Option<AutoFilter>,
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        let wb = session.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return Ok(());
        };
        let mut probe = sh.clone();
        match site {
            FilterSite::Sheet => probe.auto_filter = filter.clone(),
            FilterSite::Table(i) => match probe.tables.get_mut(i) {
                Some(t) => t.auto_filter = filter.clone(),
                None => return Ok(()),
            },
        }
        let hidden = recompute_filter_hidden(wb, &probe);
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            match site {
                FilterSite::Sheet => data.auto_filter = filter,
                FilterSite::Table(i) => {
                    if let Some(t) = data.tables.get_mut(i) {
                        t.auto_filter = filter;
                    }
                }
            }
            data.filter_hidden = hidden;
        }
        session.edit(op).map_err(js)
    })
}

pub(crate) fn sheet_filter(sheet: usize) -> Option<AutoFilter> {
    with_session(|s| s.workbook().sheets.get(sheet)?.auto_filter.clone()).flatten()
}

pub(crate) fn filter_for_col(sheet: usize, col: u32) -> Option<(FilterSite, AutoFilter)> {
    with_session(|s| {
        let sh = s.workbook().sheets.get(sheet)?;
        filter_at_col(sh, col).map(|(site, f)| (site, f.clone()))
    })
    .flatten()
}

#[wasm_bindgen]
pub fn session_filter_info(sheet: usize) -> String {
    with_session(|s| {
        let sh = s.workbook().sheets.get(sheet)?;
        let f = sh.auto_filter.as_ref()?;
        let cols: Vec<String> = f
            .rules
            .keys()
            .map(|off| (f.range.start.col.saturating_add(*off)).to_string())
            .collect();
        Some(format!(
            "{{\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{},\"cols\":[{}],\"hidden\":{}}}",
            f.range.start.row,
            f.range.start.col,
            f.range.end.row,
            f.range.end.col,
            cols.join(","),
            sh.filter_hidden.len()
        ))
    })
    .flatten()
    .unwrap_or_else(|| "null".to_owned())
}

#[cfg(test)]
mod offset_overflow_tests {
    use super::{px_from_twips, session_new, session_row_offset_px, session_set_row_height};

    #[test]
    fn the_last_row_excel_has_still_has_an_offset() {
        session_new();
        let px = session_row_offset_px(0, 1_048_575);
        assert_eq!(
            px, 20_971_500,
            "the deepest row Excel can address must resolve"
        );
    }

    #[test]
    fn the_row_that_used_to_trap_is_one_pixel_step_past_the_one_before_it() {
        session_new();
        assert_eq!(session_row_offset_px(0, 74_565), 1_491_300);
        assert_eq!(session_row_offset_px(0, 74_566), 1_491_320);
    }

    #[test]
    fn a_taller_row_reaches_the_old_boundary_sooner_and_still_resolves() {
        session_new();
        session_set_row_height(0, 0, 40).unwrap();
        assert_eq!(px_from_twips(22_369_800), 1_491_320);
        assert_eq!(px_from_twips(44_739_600), 2_982_640);
    }

    #[test]
    fn an_offset_past_what_the_boundary_can_carry_saturates_instead_of_trapping() {
        assert_eq!(px_from_twips(i64::MAX), i32::MAX);
        assert_eq!(px_from_twips(-1), 0);
    }
}

#[cfg(test)]
mod show_formulas_tests {
    use crate::sheets::wasm::{
        session_cells, session_new, session_set_cell, session_set_view_option,
    };

    #[test]
    fn show_formulas_prints_relative_references_at_their_cell() {
        session_new();
        for (r, v) in [(1, "3"), (2, "5"), (3, "2")] {
            session_set_cell(0, r, 1, v).unwrap();
        }
        session_set_cell(0, 4, 1, "=SUM(B2:B4)").unwrap();
        session_set_cell(0, 4, 2, "=B5*2").unwrap();
        session_set_view_option(0, "formulas", true).unwrap();
        let json = session_cells(0, 4, 1, 4, 2);
        assert!(
            json.contains("\"=SUM(B2:B4)\""),
            "Show Formulas printed {json}"
        );
        assert!(json.contains("\"=B5*2\""), "Show Formulas printed {json}");
        assert!(!json.contains("#REF!"), "Show Formulas printed {json}");
    }
}

#[cfg(test)]
mod center_across_tests {
    use super::{session_center_across_runs, session_new, session_set_align, session_set_cell};

    #[test]
    fn a_run_is_reported_whole_from_any_window_that_touches_it() {
        session_new();
        session_set_cell(0, 3, 1, "Title").unwrap();
        session_set_align(0, 3, 1, 3, 11, "centerContinuous").unwrap();
        let whole = "[{\"r\":3,\"c0\":1,\"c1\":11}]";
        assert_eq!(session_center_across_runs(0, 0, 10, 0, 3), whole);
        assert_eq!(session_center_across_runs(0, 0, 10, 9, 20), whole);
        assert_eq!(session_center_across_runs(0, 3, 3, 6, 6), whole);
        assert_eq!(session_center_across_runs(0, 0, 10, 12, 20), "[]");
    }

    #[test]
    fn a_second_label_ends_the_first_run() {
        session_new();
        session_set_align(0, 0, 0, 0, 7, "centerContinuous").unwrap();
        session_set_cell(0, 0, 0, "one").unwrap();
        session_set_cell(0, 0, 4, "two").unwrap();
        assert_eq!(
            session_center_across_runs(0, 0, 0, 0, 7),
            "[{\"r\":0,\"c0\":0,\"c1\":3},{\"r\":0,\"c0\":4,\"c1\":7}]"
        );
    }
}

#[cfg(test)]
mod frame_fetch_tests {
    use super::{bands_from_pairs, session_cells, session_cells_bands, session_cf_stats_computed};
    use crate::sheets::wasm::{
        session_add_cf, session_generation, session_new, session_recalculate,
        session_set_calculation_mode, session_set_cell, session_undo,
    };

    fn a5_fill() -> String {
        let json = session_cells(0, 4, 0, 4, 0);
        let at = json.find("\"bg\":\"").expect("A5 is painted");
        json[at + 6..at + 12].to_owned()
    }

    fn seeded() {
        session_new();
        for r in 0..10u32 {
            session_set_cell(0, r, 0, &r.to_string()).unwrap();
        }
        session_add_cf(0, 0, 0, 19, 0, "colorscale", 0.0, 0.0, "FF0000,00FF00", "").unwrap();
    }

    #[test]
    fn unchanged_sheet_reuses_its_statistics() {
        seeded();
        let first = a5_fill();
        let runs = session_cf_stats_computed();
        for _ in 0..5 {
            assert_eq!(a5_fill(), first);
        }
        assert_eq!(
            session_cf_stats_computed(),
            runs,
            "asking for the same cells of an unchanged sheet recomputed its statistics"
        );
    }

    #[test]
    fn statistics_follow_edits_undo_recalculation_and_a_new_document() {
        seeded();
        let start = a5_fill();
        session_set_cell(0, 10, 0, "1000").unwrap();
        let widened = a5_fill();
        assert_ne!(widened, start, "a new maximum must recolour A5");
        session_undo().unwrap();
        assert_eq!(a5_fill(), start, "undo must restore A5's colour");

        session_set_cell(0, 11, 0, "=A2*1000").unwrap();
        session_set_calculation_mode("manual");
        session_set_cell(0, 1, 0, "0").unwrap();
        let stale = a5_fill();
        session_recalculate();
        assert_ne!(
            a5_fill(),
            stale,
            "a recalculation that moves the maximum must recolour A5"
        );
        session_set_calculation_mode("auto");

        session_new();
        for r in 0..10u32 {
            session_set_cell(0, r, 0, &(9 - r).to_string()).unwrap();
        }
        session_add_cf(0, 0, 0, 19, 0, "colorscale", 0.0, 0.0, "FF0000,00FF00", "").unwrap();
        assert_ne!(
            a5_fill(),
            start,
            "a new document must not be given the last one's statistics"
        );
    }

    #[test]
    fn generation_moves_on_recalculation_and_not_on_reads() {
        seeded();
        let g = session_generation();
        let _ = session_cells(0, 0, 0, 30, 3);
        assert_eq!(session_generation(), g, "a read moved the generation");
        session_recalculate();
        assert_ne!(session_generation(), g, "F9 must move the generation");
    }

    #[test]
    fn bands_are_sorted_merged_and_inclusive() {
        assert_eq!(bands_from_pairs(&[20, 30, 0, 0]), vec![(0, 0), (20, 30)]);
        assert_eq!(bands_from_pairs(&[0, 4, 5, 9]), vec![(0, 9)]);
        assert_eq!(bands_from_pairs(&[0, 6, 3, 9, 7]), vec![(0, 9)]);
        assert_eq!(bands_from_pairs(&[9, 3]), vec![(3, 9)]);
        assert!(bands_from_pairs(&[]).is_empty());
    }

    #[test]
    fn frozen_panes_fetch_their_own_cells_and_nothing_between() {
        session_new();
        for r in 0..60u32 {
            for c in 0..12u32 {
                session_set_cell(0, r, c, &format!("{r}:{c}")).unwrap();
            }
        }
        let rows = [(0u32, 1u32), (40, 50)];
        let cols = [(0u32, 0u32), (7, 10)];
        let bands = session_cells_bands(0, &[40, 50, 0, 1], &[7, 10, 0, 0]);
        let whole = session_cells(0, 0, 0, 50, 10);
        let pick = |json: &str| -> Vec<(u32, u32)> {
            json.split("{\"r\":")
                .skip(1)
                .map(|item| {
                    let mut it = item
                        .split(|ch: char| !ch.is_ascii_digit())
                        .filter(|s| !s.is_empty());
                    (
                        it.next().unwrap().parse().unwrap(),
                        it.next().unwrap().parse().unwrap(),
                    )
                })
                .collect()
        };
        let inside = |&(r, c): &(u32, u32)| {
            rows.iter().any(|&(a, b)| r >= a && r <= b)
                && cols.iter().any(|&(a, b)| c >= a && c <= b)
        };
        let expected: Vec<(u32, u32)> = pick(&whole).into_iter().filter(inside).collect();
        let got = pick(&bands);
        assert_eq!(
            got.len(),
            2 * 5 + 11 * 5,
            "two frozen rows and eleven body rows, five columns each"
        );
        assert_eq!(
            got, expected,
            "the bands must be the bounding box's cells in them, in its order"
        );
    }
}

#[cfg(test)]
mod general_fit_payload_tests {
    use super::session_cells;
    use crate::sheets::wasm::{session_new, session_set_cell, session_set_number_format};

    #[test]
    fn only_a_general_number_carries_its_raw_value() {
        session_new();
        session_set_cell(0, 0, 0, "3.14159265").unwrap();
        session_set_cell(0, 1, 0, "3.14159265").unwrap();
        session_set_number_format(0, 1, 0, 1, 0, "0.000000").unwrap();
        session_set_cell(0, 2, 0, "words").unwrap();
        session_set_cell(0, 3, 0, "=10^300").unwrap();
        let general = session_cells(0, 0, 0, 0, 0);
        assert!(general.contains("\"gv\":3.14159265"), "{general}");
        let fixed = session_cells(0, 1, 0, 1, 0);
        assert!(!fixed.contains("\"gv\""), "{fixed}");
        let text = session_cells(0, 2, 0, 2, 0);
        assert!(!text.contains("\"gv\""), "{text}");
        let huge = session_cells(0, 3, 0, 3, 0);
        assert!(huge.contains("\"gv\":1e300"), "{huge}");
    }
}
