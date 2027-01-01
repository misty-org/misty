use super::*;

#[wasm_bindgen]
pub fn render_xlsx(
    bytes: &[u8],
    width_px: u32,
    height_px: u32,
    dpi: u32,
) -> Result<Vec<u8>, JsError> {
    let outcome = admit(bytes)?;
    let mut workbook = outcome.workbook;
    recalculate(&mut workbook);
    let geometry = workbook
        .sheets
        .first()
        .map(GridGeometry::for_sheet)
        .unwrap_or_default();
    let viewport = viewport_px(width_px, height_px, dpi);
    render_sheet_png(&workbook, 0, &geometry, &viewport, dpi).map_err(js)
}

#[wasm_bindgen]
pub fn function_catalog() -> String {
    let items: Vec<String> = crate::sheets::eval::FUNCTIONS
        .iter()
        .map(|(n, sig)| format!("{{\"n\":{},\"sig\":{}}}", json_string(n), json_string(sig)))
        .collect();
    format!("[{}]", items.join(","))
}

#[wasm_bindgen]
pub fn font_css_stack(name: &str) -> String {
    crate::sheets::layout::css_stack(name)
}

#[wasm_bindgen]
pub fn format_preview(value: f64, code: &str) -> String {
    let date1904 = with_session(|s| s.workbook().date1904).unwrap_or(false);
    if date1904 {
        crate::sheets::layout::format_number_1904(value, code)
    } else {
        crate::sheets::layout::format_number(value, code)
    }
}

#[wasm_bindgen]
pub fn general_fit(value: f64, max_chars: usize) -> String {
    crate::sheets::layout::format_general_fit(value, max_chars).unwrap_or_default()
}

#[wasm_bindgen]
pub fn format_preview_text(text: &str, code: &str) -> String {
    crate::sheets::layout::format_text(text, code).unwrap_or_else(|| text.to_owned())
}

#[wasm_bindgen]
pub fn session_cf_rules(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let mut order: Vec<usize> = (0..sh.conditional_formats.len()).collect();
        order.sort_by_key(|&i| {
            let p = sh.conditional_formats[i].priority;
            (if p == 0 { u32::MAX } else { p }, i)
        });
        let items: Vec<String> = order
            .iter()
            .map(|&i| {
                let cf = &sh.conditional_formats[i];
                format!(
                    "{{\"i\":{i},\"range\":{},\"desc\":{},\"fill\":{},\"font\":{},\"priority\":{},\"stop\":{}}}",
                    json_string(&range_a1(&cf.range)),
                    json_string(&describe_cf_rule(&cf.rule)),
                    json_string(&cf.fill),
                    json_string(cf.font_color.as_deref().unwrap_or("")),
                    cf.priority,
                    u8::from(cf.stop_if_true),
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_cell_input(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sheet) = wb.sheets.get(sheet) else {
            return String::new();
        };
        let Some(cell) = sheet.cells.get(CellRef::new(row, col)) else {
            return String::new();
        };
        if let Some(handle) = cell.formula
            && let Some(expr) = wb.formula(handle)
            && !formula_is_hidden(wb, sheet, CellRef::new(row, col))
        {
            return format!(
                "={}",
                crate::sheets::formula::print_at(expr, Origin::at(row, col))
            );
        }
        let quoted = cell
            .style
            .and_then(|id| wb.styles.get(id))
            .is_some_and(|st| st.quote_prefix);
        if quoted {
            return format!("'{}", value_text(wb, &cell.value));
        }
        if let CellValue::Number(n) = cell.value
            && let Some(code) = cell
                .style
                .and_then(|id| wb.styles.get(id))
                .and_then(|st| st.number_format.as_deref())
            && crate::sheets::io::is_date_format(code)
        {
            return crate::sheets::layout::format_number(n, code);
        }
        value_text(wb, &cell.value)
    })
    .unwrap_or_default()
}

#[wasm_bindgen]
#[must_use]
pub fn session_cell_value_kind(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(cell) = wb
            .sheets
            .get(sheet)
            .and_then(|sh| sh.cells.get(CellRef::new(row, col)))
        else {
            return "";
        };
        match cell.value {
            CellValue::Empty => "",
            CellValue::Number(_) => "number",
            CellValue::Bool(_) => "bool",
            CellValue::Error(_) => "error",
            CellValue::SharedString(_) | CellValue::InlineString(_) => "text",
        }
    })
    .unwrap_or_default()
    .to_owned()
}
