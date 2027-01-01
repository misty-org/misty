use super::*;

#[wasm_bindgen]
pub fn session_clear_personal_view(sheet: usize) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.clear_personal_view(sheet);
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_clear_all_personal_views() -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.clear_all_personal_views();
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_has_personal_view(sheet: usize) -> bool {
    with_session(|s| s.views().has_view(sheet)).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_add_sheet() -> Result<usize, JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let n = session.workbook().sheets.len();
        let id = SheetId(Id::from_parts(0x5348, 1000 + n as u64));
        let sheet = Sheet::new(id, format!("Sheet{}", n + 1));
        session
            .edit(EditOperation::InsertSheet {
                index: n,
                sheet: Box::new(sheet),
            })
            .map_err(js)?;
        Ok(n)
    })
}

#[wasm_bindgen]
pub fn session_gridlines_hidden(sheet: usize) -> bool {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .is_some_and(|sh| sh.view.hide_gridlines)
    })
    .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_set_gridlines_hidden(sheet: usize, hidden: bool) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let view = &mut data.view;
            view.hide_gridlines = hidden;
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_view_options(sheet: usize) -> String {
    with_session(|s| {
        let v = &s.workbook().sheets.get(sheet)?.view;
        Some(format!(
            "{{\"formulas\":{},\"zeros\":{}}}",
            v.show_formulas, !v.hide_zeros
        ))
    })
    .flatten()
    .unwrap_or_else(|| "{\"formulas\":false,\"zeros\":true}".to_owned())
}

#[wasm_bindgen]
pub fn session_set_view_option(sheet: usize, which: &str, on: bool) -> Result<(), JsError> {
    let which = which.to_owned();
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            match which.as_str() {
                "formulas" => data.view.show_formulas = on,
                "zeros" => data.view.hide_zeros = !on,
                _ => return Ok(()),
            }
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_headers_hidden(sheet: usize) -> bool {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .is_some_and(|sh| sh.view.hide_headers)
    })
    .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_set_headers_hidden(sheet: usize, hidden: bool) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let view = &mut data.view;
            view.hide_headers = hidden;
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_freeze(sheet: usize, rows: u32, cols: u32) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let view = &mut data.view;
            view.frozen_rows = rows;
            view.frozen_cols = cols;
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_tab_color(sheet: usize) -> String {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.tab_color.clone())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_set_page_setup(
    sheet: usize,
    keys: Vec<String>,
    values: Vec<String>,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        for (key, value) in keys.iter().zip(values.iter()) {
            let Some((group, attr)) = key.split_once('.') else {
                continue;
            };
            let map = match group {
                "page" => &mut data.print.page,
                "margins" => &mut data.print.margins,
                "options" => &mut data.print.options,
                "setupPr" => &mut data.print.setup_pr,
                "hf" => &mut data.print.header_footer_text,
                _ => continue,
            };
            if value.is_empty() {
                map.remove(attr);
            } else {
                map.insert(attr.to_owned(), value.clone());
            }
        }
    })
}

pub(crate) fn set_sheet_name(
    sheet: usize,
    name: &str,
    refers_to: Option<String>,
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(id) = session.workbook().sheets.get(sheet).map(|sh| sh.id) else {
            return Ok(());
        };
        let mut names = session.workbook().defined_names.clone();
        names.retain(|d| !(d.sheet == Some(id) && d.name == name));
        if let Some(text) = refers_to {
            let expr = parse(&text).unwrap_or_else(|_| Expr::Raw(text.clone()));
            names.push(DefinedName {
                name: name.to_owned(),
                sheet: Some(id),
                formula: expr,
                comment: None,
                attributes: Default::default(),
            });
        }
        session
            .edit(EditOperation::SetDefinedNames(names))
            .map_err(js)
    })
}

pub(crate) fn sheet_prefix(name: &str) -> String {
    format!("'{}'", name.replace('\'', "''"))
}

#[wasm_bindgen]
pub fn session_set_print_area(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let Some(name) =
        with_session(|s| s.workbook().sheets.get(sheet).map(|sh| sh.name.clone())).flatten()
    else {
        return Ok(());
    };
    let a1 = |r: u32, c: u32| {
        format!(
            "${}${}",
            crate::sheets::formula::column_to_letters(c),
            r + 1
        )
    };
    let refers = format!(
        "{}!{}:{}",
        sheet_prefix(&name),
        a1(r0.min(r1), c0.min(c1)),
        a1(r0.max(r1), c0.max(c1))
    );
    set_sheet_name(sheet, "Print_Area", Some(refers))
}

#[wasm_bindgen]
pub fn session_clear_print_area(sheet: usize) -> Result<(), JsError> {
    set_sheet_name(sheet, "Print_Area", None)
}

#[wasm_bindgen]
pub fn session_set_print_title_rows(sheet: usize, r0: u32, r1: u32) -> Result<(), JsError> {
    let Some(name) =
        with_session(|s| s.workbook().sheets.get(sheet).map(|sh| sh.name.clone())).flatten()
    else {
        return Ok(());
    };
    if r1 < r0 {
        return set_sheet_name(sheet, "Print_Titles", None);
    }
    let refers = format!("{}!${}:${}", sheet_prefix(&name), r0 + 1, r1 + 1);
    set_sheet_name(sheet, "Print_Titles", Some(refers))
}

#[wasm_bindgen]
pub fn session_print_scope(sheet: usize) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let id = wb.sheets.get(sheet)?.id;
        let find = |n: &str| {
            wb.defined_names
                .iter()
                .find(|d| d.sheet == Some(id) && d.name == n)
                .map(|d| d.formula.to_string())
        };
        Some(format!(
            "{{\"area\":{},\"titles\":{}}}",
            json_string(&find("Print_Area").unwrap_or_default()),
            json_string(&find("Print_Titles").unwrap_or_default()),
        ))
    })
    .flatten()
    .unwrap_or_else(|| "{\"area\":\"\",\"titles\":\"\"}".to_owned())
}

#[wasm_bindgen]
pub fn session_page_breaks(sheet: usize) -> String {
    with_session(|s| {
        let p = &s.workbook().sheets.get(sheet)?.print;
        let ids = |breaks: &[std::collections::BTreeMap<String, String>]| {
            let mut out: Vec<u32> = breaks
                .iter()
                .filter_map(|b| b.get("id")?.parse::<u32>().ok())
                .filter_map(|id| id.checked_sub(1))
                .collect();
            out.sort_unstable();
            out.dedup();
            out
        };
        let fmt = |v: Vec<u32>| v.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        Some(format!(
            "{{\"rows\":[{}],\"cols\":[{}]}}",
            fmt(ids(&p.row_breaks)),
            fmt(ids(&p.col_breaks))
        ))
    })
    .flatten()
    .unwrap_or_else(|| "{\"rows\":[],\"cols\":[]}".to_owned())
}

#[wasm_bindgen]
pub fn session_toggle_page_break(sheet: usize, row: u32, col: u32) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        let toggle = |breaks: &mut Vec<std::collections::BTreeMap<String, String>>, at: u32| {
            if at == u32::MAX || at == 0 {
                return;
            }
            let id = (at + 1).to_string();
            if let Some(i) = breaks.iter().position(|b| b.get("id") == Some(&id)) {
                breaks.remove(i);
                return;
            }
            let mut brk: std::collections::BTreeMap<String, String> = Default::default();
            brk.insert("id".to_owned(), id);
            brk.insert("man".to_owned(), "1".to_owned());
            breaks.push(brk);
            breaks.sort_by_key(|b| b.get("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0));
        };
        toggle(&mut data.print.row_breaks, row);
        toggle(&mut data.print.col_breaks, col);
    })
}

#[wasm_bindgen]
pub fn session_images(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = sh
            .images
            .iter()
            .map(|im| {
                format!(
                    "{{\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{},\
                     \"fx\":{},\"fy\":{},\"tx\":{},\"ty\":{},\"part\":{}}}",
                    im.anchor.start.row,
                    im.anchor.start.col,
                    im.anchor.end.row,
                    im.anchor.end.col,
                    im.from_offset.x,
                    im.from_offset.y,
                    im.to_offset.x,
                    im.to_offset.y,
                    json_string(&im.part)
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HfPart {
    Text(String),
    PageNumber,
    PageCount,
}

pub(crate) struct HfContext<'a> {
    pub sheet: &'a str,
    pub file: &'a str,
    pub now: Option<f64>,
}

pub(crate) fn hf_sections(raw: &str, ctx: &HfContext) -> [Vec<HfPart>; 3] {
    let mut sections: [Vec<HfPart>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut current = 1usize;
    let mut buf = String::new();

    macro_rules! flush {
        ($sections:expr, $current:expr, $buf:expr) => {
            if !$buf.is_empty() {
                $sections[$current].push(HfPart::Text(std::mem::take(&mut $buf)));
            }
        };
    }

    let stamp = |code: &str| {
        ctx.now
            .map(|serial| crate::sheets::layout::format_number(serial, code))
            .unwrap_or_default()
    };

    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            buf.push(ch);
            continue;
        }
        let Some(code) = chars.next() else {
            buf.push('&');
            break;
        };
        match code {
            '"' => {
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                }
            }
            '&' => buf.push('&'),
            d if d.is_ascii_digit() => {
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                }
            }
            'L' | 'C' | 'R' => {
                flush!(sections, current, buf);
                current = match code {
                    'L' => 0,
                    'C' => 1,
                    _ => 2,
                };
            }
            'P' => {
                flush!(sections, current, buf);
                sections[current].push(HfPart::PageNumber);
            }
            'N' => {
                flush!(sections, current, buf);
                sections[current].push(HfPart::PageCount);
            }
            'A' => buf.push_str(ctx.sheet),
            'F' | 'Z' => buf.push_str(ctx.file),
            'D' => buf.push_str(&stamp("yyyy-mm-dd")),
            'T' => buf.push_str(&stamp("hh:mm:ss")),
            'K' => {
                for _ in 0..6 {
                    if chars.peek().is_some_and(char::is_ascii_hexdigit) {
                        chars.next();
                    }
                }
            }
            _ => {}
        }
    }
    flush!(sections, current, buf);

    for section in &mut sections {
        trim_edges(section);
    }
    sections
}

fn trim_edges(parts: &mut Vec<HfPart>) {
    if let Some(HfPart::Text(first)) = parts.first_mut() {
        let trimmed = first.trim_start().to_owned();
        *first = trimmed;
    }
    if let Some(HfPart::Text(last)) = parts.last_mut() {
        let trimmed = last.trim_end().to_owned();
        *last = trimmed;
    }
    parts.retain(|p| !matches!(p, HfPart::Text(t) if t.is_empty()));
}

pub(crate) fn protection_blocks(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> bool {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return false;
        };
        if !sh.protection.as_ref().is_some_and(|p| p.is_enabled()) {
            return false;
        }
        let locked = |row: u32, col: u32| {
            sh.cells
                .get(CellRef::new(row, col))
                .and_then(|c| c.style)
                .and_then(|id| wb.styles.get(id))
                .and_then(|st| st.locked)
                .unwrap_or(true)
        };
        (r0..=r1).any(|r| (c0..=c1).any(|c| locked(r, c)))
    })
    .unwrap_or(false)
}

pub(crate) fn formula_is_hidden(wb: &Workbook, sheet: &Sheet, at: CellRef) -> bool {
    sheet.protection.as_ref().is_some_and(|p| p.is_enabled())
        && sheet
            .cells
            .get(at)
            .and_then(|c| c.style)
            .and_then(|id| wb.styles.get(id))
            .and_then(|st| st.formula_hidden)
            .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_set_sheet_protected(index: usize, on: bool) -> Result<(), JsError> {
    edit_sheet_metadata(index, move |_, data| {
        data.protection = on.then(crate::sheets::model::SheetProtection::enabled);
    })
}

pub(crate) const WRONG_PASSWORD: &str = "The password you supplied is not correct. Verify that \
the CAPS LOCK key is off and be sure to use the correct capitalization.";

#[wasm_bindgen]
pub fn session_sheet_protection(index: usize) -> String {
    with_session(|s| {
        let prot = s
            .workbook()
            .sheets
            .get(index)
            .and_then(|sh| sh.protection.clone())
            .filter(crate::sheets::model::SheetProtection::is_enabled);
        let on = prot.is_some();
        let prot = prot.unwrap_or_else(|| {
            crate::sheets::model::SheetProtection::protect(
                "",
                &["selectLockedCells", "selectUnlockedCells"],
            )
        });
        let allow: Vec<String> = crate::sheets::model::ALLOW_OPTIONS
            .iter()
            .map(|(k, _)| format!("\"{k}\":{}", prot.allows(k)))
            .collect();
        format!(
            "{{\"on\":{on},\"password\":{},\"allow\":{{{}}}}}",
            on && prot.has_password(),
            allow.join(",")
        )
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_protect_sheet(index: usize, password: &str, allowed: &str) -> Result<(), JsError> {
    let allowed: Vec<&str> = allowed
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect();
    let prot = crate::sheets::model::SheetProtection::protect(password, &allowed);
    edit_sheet_metadata(index, move |_, data| data.protection = Some(prot))
}

#[wasm_bindgen]
pub fn session_unprotect_sheet(index: usize, password: &str) -> Result<(), JsError> {
    if !unprotect_allowed(index, password) {
        return Err(JsError::new(WRONG_PASSWORD));
    }
    edit_sheet_metadata(index, |_, data| data.protection = None)
}

pub(crate) fn unprotect_allowed(index: usize, password: &str) -> bool {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(index)
            .and_then(|sh| sh.protection.as_ref())
            .is_none_or(|p| !p.is_enabled() || p.verify_password(password))
    })
    .unwrap_or(true)
}

#[cfg(test)]
mod protect_sheet_tests {
    use super::*;

    #[test]
    fn protect_reports_and_unprotect_checks_the_password() {
        crate::sheets::wasm::session_new();
        let fresh = session_sheet_protection(0);
        assert!(
            fresh.starts_with("{\"on\":false,\"password\":false"),
            "{fresh}"
        );
        assert!(fresh.contains("\"selectLockedCells\":true"), "{fresh}");
        assert!(fresh.contains("\"formatCells\":false"), "{fresh}");

        session_protect_sheet(0, "abc", "selectUnlockedCells,formatColumns,deleteRows").unwrap();
        let on = session_sheet_protection(0);
        assert!(on.starts_with("{\"on\":true,\"password\":true"), "{on}");
        assert!(on.contains("\"selectLockedCells\":false"), "{on}");
        assert!(on.contains("\"formatColumns\":true"), "{on}");
        assert!(on.contains("\"deleteRows\":true"), "{on}");
        assert!(crate::sheets::wasm::axis::axis_edit_blocked(
            0,
            "formatRows"
        ));
        assert!(!crate::sheets::wasm::axis::axis_edit_blocked(
            0,
            "formatColumns"
        ));

        assert!(!unprotect_allowed(0, "ABC"));
        assert!(!unprotect_allowed(0, ""));
        assert!(unprotect_allowed(0, "abc"));
        session_unprotect_sheet(0, "abc").unwrap();
        assert!(session_sheet_protection(0).starts_with("{\"on\":false"));

        session_protect_sheet(0, "", "").unwrap();
        assert!(unprotect_allowed(0, ""), "no password, nothing to ask");
    }
}

#[cfg(test)]
mod field_code_agreement {
    use super::*;

    fn visible_text(parts: &[HfPart]) -> String {
        parts
            .iter()
            .map(|p| match p {
                HfPart::Text(t) => t.clone(),
                HfPart::PageNumber => "\u{1}P".to_owned(),
                HfPart::PageCount => "\u{1}N".to_owned(),
            })
            .collect()
    }

    fn layout_text(raw: &str, sheet: &str) -> [String; 3] {
        use crate::sheets::layout::print::{HeaderField, PrintContext, parse_header_footer};
        let mut refused = std::collections::BTreeMap::new();
        let hf = parse_header_footer(raw, sheet, &PrintContext::default(), &mut refused);
        std::array::from_fn(|i| {
            hf.sections[i]
                .iter()
                .map(|piece| match &piece.field {
                    HeaderField::Text(t) => t.clone(),
                    HeaderField::PageNumber(_) => "\u{1}P".to_owned(),
                    HeaderField::PageCount => "\u{1}N".to_owned(),
                    HeaderField::LineBreak => "\n".to_owned(),
                })
                .collect()
        })
    }

    #[test]
    fn both_paths_read_the_same_header_the_same_way() {
        let raw = "&LSales&C&BQ3 Summary&B page &P of &N&R&I&A";
        let ctx = HfContext {
            file: "",
            now: None,
            sheet: "Sheet1",
        };
        let here = hf_sections(raw, &ctx);
        let there = layout_text(raw, "Sheet1");

        for (i, name) in ["left", "centre", "right"].iter().enumerate() {
            assert_eq!(
                visible_text(&here[i]),
                there[i],
                "the {name} section reads differently in the browser and in the PDF, \
                 from the same bytes — which is one document with two headers"
            );
        }
    }
}
