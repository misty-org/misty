use super::*;

#[wasm_bindgen]
pub fn session_set_font_name(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    name: &str,
) -> Result<(), JsError> {
    let font = (!name.is_empty()).then(|| name.to_owned());
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.font_name = font.clone())
}

#[wasm_bindgen]
pub fn session_set_font_size(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    points: f64,
) -> Result<(), JsError> {
    let hp = (points > 0.0).then(|| (points * 2.0).round() as u32);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.font_size_hp = hp)
}

#[wasm_bindgen]
pub fn session_sheet_protected() -> String {
    with_session(|s| {
        let items: Vec<String> = s
            .workbook()
            .sheets
            .iter()
            .map(|sh| u8::from(sh.protection.as_ref().is_some_and(|p| p.is_enabled())).to_string())
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_col_px(sheet: usize, first: u32, count: u32) -> String {
    axis_px(sheet, first, count, DEFAULT_COL_WIDTH, true)
}

#[wasm_bindgen]
pub fn session_apply_cell_style(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    name: &str,
) -> Result<(), JsError> {
    let index = SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut()?;
        let wb = session.workbook_mut();
        if let Some(i) = wb
            .cell_styles
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(name))
        {
            return Some((i as u32, wb.cell_styles[i].style.clone()));
        }
        let (n, b, style) = builtin_cell_styles()
            .into_iter()
            .find(|(n, _, _)| n.eq_ignore_ascii_case(name))?;
        wb.cell_styles.push(crate::sheets::model::NamedCellStyle {
            name: n.to_owned(),
            builtin_id: Some(b),
            style: style.clone(),
        });
        Some((wb.cell_styles.len() as u32 - 1, style))
    });
    let Some((index, style)) = index else {
        return Ok(());
    };
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        let mut next = style.clone();
        next.number_format = st.number_format.clone();
        next.style_ref = Some(index);
        *st = next;
    })
}

#[wasm_bindgen]
pub fn theme_colors() -> String {
    let items: Vec<String> = with_session(|s| {
        let wb = s.workbook();
        if wb.theme_colors.is_empty() {
            None
        } else {
            Some(wb.theme_colors.iter().map(|c| json_string(c)).collect())
        }
    })
    .flatten()
    .unwrap_or_else(|| {
        crate::sheets::import::stock_theme_slots()
            .iter()
            .map(|c| json_string(c))
            .collect()
    });
    format!("[{}]", items.join(","))
}

#[wasm_bindgen]
pub fn font_families() -> String {
    use crate::sheets::layout::SubstituteKind;
    let items: Vec<String> = crate::sheets::layout::PICKER_FAMILIES
        .iter()
        .filter_map(|name| {
            let sub = crate::sheets::layout::substitute(name)?;
            let kind = match sub.kind {
                SubstituteKind::Bundled => "exact",
                SubstituteKind::MetricCompatible => "metric",
                SubstituteKind::Generic => "generic",
            };
            Some(format!(
                "{{\"n\":{},\"f\":{},\"k\":\"{kind}\"}}",
                json_string(name),
                json_string(sub.family.name)
            ))
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[wasm_bindgen]
pub fn formula_ref_spans(text: &str) -> String {
    let items: Vec<String> = crate::sheets::formula::reference_spans(text)
        .into_iter()
        .map(|r| {
            let sheet = r
                .sheet
                .map(|s| format!(",\"sh\":{}", json_string(&s)))
                .unwrap_or_default();
            format!(
                "{{\"s\":{},\"e\":{},\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{}{sheet}}}",
                r.start, r.end, r.row0, r.col0, r.row1, r.col1
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[wasm_bindgen]
pub fn session_range_bold(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> bool {
    with_session(|s| {
        let mut any = false;
        for r in r0..=r1 {
            for c in c0..=c1 {
                let bold = s
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|sh| sh.cells.get(CellRef::new(r, c)))
                    .and_then(|cell| cell.style)
                    .and_then(|id| s.workbook().styles.get(id))
                    .is_some_and(|st| st.bold);
                if !bold {
                    return false;
                }
                any = true;
            }
        }
        any
    })
    .unwrap_or(false)
}

pub(crate) fn range_all(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    pred: impl Fn(&Style) -> bool,
) -> bool {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return false;
        };
        let mut any = false;
        for r in r0..=r1 {
            for c in c0..=c1 {
                any = true;
                let ok = sh
                    .cells
                    .get(CellRef::new(r, c))
                    .and_then(|cell| cell.style)
                    .and_then(|id| wb.styles.get(id))
                    .is_some_and(&pred);
                if !ok {
                    return false;
                }
            }
        }
        any
    })
    .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_toggle_bold(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let target = !range_all(sheet, r0, c0, r1, c1, |st| st.bold);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.bold = target)
}

#[wasm_bindgen]
pub fn session_toggle_italic(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let target = !range_all(sheet, r0, c0, r1, c1, |st| st.italic);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.italic = target)
}

#[wasm_bindgen]
pub fn session_toggle_underline(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let target = !range_all(sheet, r0, c0, r1, c1, |st| st.underline.is_some());
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.underline = target.then_some(Underline::Single)
    })
}

#[wasm_bindgen]
pub fn session_set_text_overflow(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    mode: &str,
) -> Result<(), JsError> {
    let (wrap, clip) = match mode {
        "wrap" => (true, false),
        "clip" => (false, true),
        _ => (false, false),
    };
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.wrap = wrap;
        st.clip = clip;
    })
}

#[wasm_bindgen]
pub fn session_toggle_wrap(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let target = !range_all(sheet, r0, c0, r1, c1, |st| st.wrap);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.wrap = target)
}

pub(crate) const FILL_LISTS: &[&[&str]] = &[
    &[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    &[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ],
    &[
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ],
    &["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
];

pub(crate) fn find_in_fill_lists(text: &str) -> Option<(usize, usize)> {
    let t = text.trim();
    for (li, list) in FILL_LISTS.iter().enumerate() {
        if let Some(ii) = list.iter().position(|w| w.eq_ignore_ascii_case(t)) {
            return Some((li, ii));
        }
    }
    None
}

pub(crate) fn detect_text_series(vals: &[Option<String>]) -> Option<(usize, i64, i64)> {
    if vals.iter().any(|v| v.is_none()) {
        return None;
    }
    let mut idxs = Vec::with_capacity(vals.len());
    let mut list_id = None;
    for v in vals {
        let (li, ii) = find_in_fill_lists(v.as_ref().unwrap())?;
        match list_id {
            None => list_id = Some(li),
            Some(prev) if prev != li => return None,
            _ => {}
        }
        idxs.push(ii as i64);
    }
    let li = list_id?;
    let len = FILL_LISTS[li].len() as i64;
    if idxs.len() == 1 {
        return Some((li, idxs[0], 1));
    }
    let step = (idxs[1] - idxs[0]).rem_euclid(len);
    for w in idxs.windows(2) {
        if (w[1] - w[0]).rem_euclid(len) != step {
            return None;
        }
    }
    Some((li, idxs[0], step))
}

pub(crate) fn text_series_at(list_id: usize, idx0: i64, step: i64, k: i64) -> String {
    let list = FILL_LISTS[list_id];
    let len = list.len() as i64;
    list[(idx0 + step * k).rem_euclid(len) as usize].to_owned()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SuffixSeries {
    pub prefix: String,
    pub width: usize,
    pub start: i64,
    pub step: i64,
}

fn split_trailing_int(text: &str) -> Option<(&str, &str, i64)> {
    let digit_bytes = text.bytes().rev().take_while(u8::is_ascii_digit).count();
    if digit_bytes == 0 || digit_bytes == text.len() {
        return None;
    }
    let (prefix, digits) = text.split_at(text.len() - digit_bytes);
    let value = digits.parse::<i64>().ok()?;
    Some((prefix, digits, value))
}

pub(crate) fn detect_suffix_series(vals: &[Option<String>]) -> Option<SuffixSeries> {
    if vals.is_empty() || vals.iter().any(|v| v.is_none()) {
        return None;
    }
    let mut parsed = Vec::with_capacity(vals.len());
    for v in vals {
        parsed.push(split_trailing_int(v.as_ref().unwrap())?);
    }
    let (prefix, first_digits, _) = parsed[0];
    if parsed.iter().any(|(p, _, _)| *p != prefix) {
        return None;
    }
    let width = if parsed.iter().all(|(_, d, _)| d.len() == first_digits.len()) {
        first_digits.len()
    } else {
        1
    };
    let step = if parsed.len() == 1 {
        1
    } else {
        let step = parsed[1].2.checked_sub(parsed[0].2)?;
        for w in parsed.windows(2) {
            if w[1].2.checked_sub(w[0].2) != Some(step) {
                return None;
            }
        }
        step
    };
    Some(SuffixSeries {
        prefix: prefix.to_owned(),
        width,
        start: parsed[0].2,
        step,
    })
}

pub(crate) fn suffix_series_at(series: &SuffixSeries, k: i64) -> Option<String> {
    let n = series
        .step
        .checked_mul(k)
        .and_then(|delta| series.start.checked_add(delta))?;
    let width = series.width;
    Some(format!("{}{n:0width$}", series.prefix))
}

pub(crate) enum TextFill {
    List { list: usize, idx0: i64, step: i64 },
    Suffix(SuffixSeries),
}

pub(crate) fn detect_text_fill(vals: &[Option<String>]) -> Option<TextFill> {
    if let Some((list, idx0, step)) = detect_text_series(vals) {
        return Some(TextFill::List { list, idx0, step });
    }
    detect_suffix_series(vals).map(TextFill::Suffix)
}

pub(crate) fn text_fill_at(fill: &TextFill, k: i64) -> Option<String> {
    match fill {
        TextFill::List { list, idx0, step } => Some(text_series_at(*list, *idx0, *step, k)),
        TextFill::Suffix(series) => suffix_series_at(series, k),
    }
}

pub(crate) fn is_day_format(code: &str) -> bool {
    let mut in_literal = false;
    let mut chars = code.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => in_literal = !in_literal,
            '\\' | '*' | '_' => {
                chars.next();
            }
            _ if in_literal => {}
            'y' | 'd' | 'Y' | 'D' => return true,
            _ => {}
        }
    }
    false
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_fill(
    sheet: usize,
    sr0: u32,
    sc0: u32,
    sr1: u32,
    sc1: u32,
    dr0: u32,
    dc0: u32,
    dr1: u32,
    dc1: u32,
) -> Result<(), JsError> {
    session_fill_mode(sheet, sr0, sc0, sr1, sc1, dr0, dc0, dr1, dc1, "auto")
}

#[wasm_bindgen]
pub fn session_toggle_strike(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    let target = !range_all(sheet, r0, c0, r1, c1, |st| st.strike);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.strike = target)
}

#[wasm_bindgen]
pub fn session_toggle_vert_align(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    which: &str,
) -> Result<(), JsError> {
    let want = VertAlign::from_ooxml(which);
    let already = want.is_some() && range_all(sheet, r0, c0, r1, c1, |st| st.vert_align == want);
    let target = if already { None } else { want };
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.vert_align = target)
}

#[wasm_bindgen]
pub fn session_hide_rows(sheet: usize, r0: u32, r1: u32) -> Result<(), JsError> {
    hidden_edit(sheet, r0, r1, false, true)
}
pub(crate) fn theme_link(slot: i32, tint: f64) -> Option<ThemeTint> {
    (slot >= 0).then(|| ThemeTint::from_tint(slot as u32, tint))
}

#[wasm_bindgen]
pub fn session_set_align(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    align: &str,
) -> Result<(), JsError> {
    let value = HAlign::from_ooxml(align);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.align = value)
}

#[wasm_bindgen]
pub fn session_set_number_format(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    code: &str,
) -> Result<(), JsError> {
    let format = (!code.is_empty()).then(|| code.to_owned());
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.number_format = format.clone()
    })
}

#[wasm_bindgen]
pub fn session_adjust_decimals(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    delta: i32,
) -> Result<(), JsError> {
    if delta == 0 {
        return Ok(());
    }
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        let current_fmt = st.number_format.as_deref().unwrap_or("General");
        st.number_format = Some(crate::sheets::layout::adjust_format_decimals(
            current_fmt,
            delta,
        ));
    })
}

#[wasm_bindgen]
pub fn session_cell_format(sheet: usize, row: u32, col: u32) -> String {
    const DEFAULT_FONT_NAME: &str = "Calibri";
    const DEFAULT_FONT_PT: f64 = 11.0;
    with_session(|s| {
        let wb = s.workbook();
        let style = wb
            .sheets
            .get(sheet)
            .and_then(|sh| sh.cells.get(CellRef::new(row, col)))
            .and_then(|cell| cell.style)
            .and_then(|id| wb.styles.get(id));
        let mut parts: Vec<String> = Vec::new();
        let font_name = style
            .and_then(|st| st.font_name.clone())
            .or_else(|| wb.default_font_name.clone())
            .unwrap_or_else(|| DEFAULT_FONT_NAME.to_owned());
        let font_pt = style
            .and_then(|st| st.font_size_hp)
            .or(wb.default_font_size_hp)
            .map(|hp| hp as f64 / 2.0)
            .unwrap_or(DEFAULT_FONT_PT);
        parts.push(format!("\"fn\":{}", json_string(&font_name)));
        parts.push(format!("\"fs\":{font_pt}"));
        if let Some(st) = style {
            if st.bold {
                parts.push("\"b\":1".to_owned());
            }
            if st.italic {
                parts.push("\"i\":1".to_owned());
            }
            if st.underline.is_some() {
                parts.push("\"u\":1".to_owned());
            }
            if st.strike {
                parts.push("\"st\":1".to_owned());
            }
            if let Some(v) = st.vert_align {
                parts.push(format!("\"vt\":{}", json_string(v.ooxml())));
            }
            if st.wrap {
                parts.push("\"w\":1".to_owned());
            }
            if st.clip {
                parts.push("\"cl\":1".to_owned());
            }
            if st.indent > 0 {
                parts.push(format!("\"in\":{}", st.indent));
            }
            if st.rotation > 0 {
                parts.push(format!("\"rot\":{}", st.rotation));
            }
            if st.quote_prefix {
                parts.push("\"qp\":1".to_owned());
            }
            if let Some(nf) = st.number_format.as_deref() {
                parts.push(format!("\"nf\":{}", json_string(nf)));
            }
            if let Some(al) = st.align {
                parts.push(format!("\"al\":\"{}\"", al.ooxml()));
            }
            if let Some(va) = st.valign {
                let t = match va {
                    VAlign::Top => "t",
                    VAlign::Middle => "m",
                    VAlign::Bottom => "b",
                    VAlign::Justify => "vj",
                    VAlign::Distributed => "vd",
                };
                parts.push(format!("\"va\":\"{t}\""));
            }
            if let Some(fc) = &st.font_color {
                parts.push(format!("\"fc\":{}", json_string(fc)));
            }
            if let Some(bg) = &st.fill_color {
                parts.push(format!("\"bg\":{}", json_string(bg)));
            }
            if let Some(border) = &st.border {
                let edges: Vec<String> = [
                    ("t", &border.top),
                    ("r", &border.right),
                    ("b", &border.bottom),
                    ("l", &border.left),
                ]
                .iter()
                .filter_map(|(name, edge)| {
                    edge.as_ref()
                        .map(|e| format!("{}:{}", json_string(name), json_string(&e.style)))
                })
                .collect();
                if !edges.is_empty() {
                    parts.push(format!("\"bd\":{{{}}}", edges.join(",")));
                }
            }
        }
        format!("{{{}}}", parts.join(","))
    })
    .unwrap_or_else(|| "{}".to_owned())
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_border(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    kind: &str,
    style: &str,
    color: &str,
) -> Result<(), JsError> {
    let kind = kind.to_owned();
    let style = if style.is_empty() { "thin" } else { style }.to_owned();
    let color = (!color.is_empty()).then(|| color.trim_start_matches('#').to_ascii_uppercase());
    apply_style_range_pos(sheet, r0, c0, r1, c1, move |r, c, st| {
        if kind == "none" {
            st.border = None;
            return;
        }
        let (top, bottom, left, right) = border_edges(&kind, r, c, r0, c0, r1, c1);
        let mut borders = st.border.clone().unwrap_or_default();
        let edge = || {
            Some(BorderEdge {
                style: style.clone(),
                color: color.clone(),
            })
        };
        if top {
            borders.top = edge();
        }
        if bottom {
            borders.bottom = edge();
        }
        if left {
            borders.left = edge();
        }
        if right {
            borders.right = edge();
        }
        match kind.as_str() {
            "diagdown" | "diagup" | "diagboth" => {
                borders.diagonal = edge();
                borders.diagonal_down |= kind != "diagup";
                borders.diagonal_up |= kind != "diagdown";
            }
            "nodiag" => {
                borders.diagonal = None;
                borders.diagonal_up = false;
                borders.diagonal_down = false;
            }
            _ => {}
        }
        st.border = (!borders.is_empty()).then_some(borders);
    })
}

pub(crate) fn border_edges(
    kind: &str,
    r: u32,
    c: u32,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> (bool, bool, bool, bool) {
    match kind {
        "all" => (true, true, true, true),
        "outer" => (r == r0, r == r1, c == c0, c == c1),
        "top" => (r == r0, false, false, false),
        "bottom" => (false, r == r1, false, false),
        "left" => (false, false, c == c0, false),
        "right" => (false, false, false, c == c1),
        "bottomdouble" | "bottomthick" => (false, r == r1, false, false),
        "topandbottom" => (r == r0, r == r1, false, false),
        "diagdown" | "diagup" | "diagboth" | "nodiag" => (false, false, false, false),
        "inner" => (r > r0, r < r1, c > c0, c < c1),
        "horizontal" => (r > r0, r < r1, false, false),
        "vertical" => (false, false, c > c0, c < c1),
        _ => (false, false, false, false),
    }
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_fill(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    hex: &str,
    theme_slot: i32,
    theme_tint: f64,
) -> Result<(), JsError> {
    let fill = (!hex.is_empty()).then(|| hex.to_owned());
    let theme = theme_link(theme_slot, theme_tint);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.set_fill_color(fill.clone(), theme)
    })
}

#[wasm_bindgen]
pub fn session_clear_range(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    guard_protected(sheet, r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                ops.push(EditOperation::ClearCell {
                    sheet,
                    at: CellRef::new(r, c),
                });
            }
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_adjust_indent(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    delta: i32,
) -> Result<(), JsError> {
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.indent = (i32::from(st.indent) + delta).clamp(0, 250) as u8;
    })
}

pub(crate) fn apply_style_range_pos(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    edit: impl Fn(u32, u32, &mut Style),
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let at = CellRef::new(r, c);
                let mut style = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|sh| sh.cells.get(at))
                    .and_then(|cell| cell.style)
                    .and_then(|id| session.workbook().styles.get(id))
                    .cloned()
                    .unwrap_or_default();
                edit(r, c, &mut style);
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
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_undo_label() -> String {
    with_session(|s| s.undo_label().unwrap_or_default().to_owned()).unwrap_or_default()
}
