use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::sheets::eval::{Recalculated, recalculate};
use crate::sheets::formula::stored::{ABSOLUTE, Origin, StoredRef};
use crate::sheets::formula::{Expr, parse, restore_at};
use crate::sheets::layout::table_style::table_style_colors;
use crate::sheets::layout::{
    DEFAULT_COL_WIDTH, DEFAULT_ROW_HEIGHT, GridGeometry, Viewport, display_color, display_text,
};
use crate::sheets::model::{
    AutoFilter, BorderEdge, Borders, Cell, CellComment, CellRange, CellRef, CellValue, CfRule,
    ChartKind, ChartView, CommentReply, ConditionalFormat, CustomFilter, DataValidation,
    DefinedName, FilterOp, FilterRule, HAlign, Hyperlink, Id, PivotAggregate, PivotAxisField,
    PivotFilterField, PivotSort, PivotTable, PivotValueField, Sheet, SheetId, SheetVisibility,
    Style, StyleId, Table, ThemeTint, Underline, VAlign, VertAlign, Workbook,
};
use crate::sheets::sdk::{EditOperation, SheetMetadata, WorkbookSession, render_sheet_png};
use wasm_bindgen::prelude::*;

mod axis;
mod calc;
mod cells;
mod clipboard;
mod custom;
mod data;
mod find;
mod fonts;
mod formula;
mod history;
mod io;
mod macros;
mod objects;
mod sheet;
mod snapshot;
mod special;
mod structural;
mod style;
mod transfer;
mod vba;
mod versions;
mod view;

pub use axis::*;
pub use calc::*;
pub use cells::*;
pub use clipboard::*;
pub use data::*;
pub use find::*;
pub use formula::*;
pub use history::*;
pub use io::*;
pub use objects::*;
pub use sheet::*;
pub use snapshot::*;
pub use special::*;
pub use structural::*;
pub use style::*;
pub use transfer::*;
pub use view::*;

pub(crate) struct SessionCell {
    inner: RefCell<Option<WorkbookSession>>,
    generation: core::cell::Cell<u64>,
}

impl SessionCell {
    const fn new() -> Self {
        Self {
            inner: RefCell::new(None),
            generation: core::cell::Cell::new(0),
        }
    }

    pub(crate) fn borrow(&self) -> core::cell::Ref<'_, Option<WorkbookSession>> {
        self.inner.borrow()
    }

    pub(crate) fn borrow_mut(&self) -> core::cell::RefMut<'_, Option<WorkbookSession>> {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.inner.borrow_mut()
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation.get()
    }
}

#[wasm_bindgen]
#[must_use]
pub fn session_generation() -> f64 {
    SESSION.with(SessionCell::generation) as f64
}

thread_local! {
    static SESSION: SessionCell = const { SessionCell::new() };
    static TIME_BUDGET_MS: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
}

#[wasm_bindgen]
pub fn session_set_time_budget_ms(ms: f64) {
    let budget = (ms.is_finite() && ms >= 0.0).then_some(ms);
    TIME_BUDGET_MS.with(|b| b.set(budget));
}

#[wasm_bindgen]
pub fn default_col_px() -> u32 {
    (DEFAULT_COL_WIDTH * 96 / 1440) as u32
}

#[wasm_bindgen]
pub fn default_row_px() -> u32 {
    (DEFAULT_ROW_HEIGHT * 96 / 1440) as u32
}

thread_local! {
    static VOLATILE: core::cell::Cell<(f64, u64)> = const { core::cell::Cell::new((0.0, 0)) };
}

thread_local! {
    pub(crate) static HOST_READ_ONLY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

pub(crate) const EDITOR_UNDO_DEPTH: usize = 100;

pub(crate) fn set_session(session: WorkbookSession) {
    let mut session = session;
    session.set_undo_depth(Some(EDITOR_UNDO_DEPTH));
    let (now, seed) = VOLATILE.with(core::cell::Cell::get);
    if now != 0.0 {
        let environment = crate::sheets::sdk::Environment { now, seed };
        if session.config().environment != environment {
            session.set_environment(environment);
        }
    }
    if HOST_READ_ONLY.with(core::cell::Cell::get) {
        session.config_mut().read_only = true;
    }
    SESSION.with(|cell| *cell.borrow_mut() = Some(session));
}

pub(crate) fn with_session<R>(f: impl FnOnce(&WorkbookSession) -> R) -> Option<R> {
    SESSION.with(|cell| cell.borrow().as_ref().map(f))
}

pub(crate) fn with_session_mut<R>(
    f: impl FnOnce(&mut WorkbookSession) -> Result<R, JsError>,
) -> Result<R, JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        f(session)
    })
}

pub(crate) fn cell_input_text(wb: &Workbook, cell: &Cell, at: CellRef) -> String {
    if let Some(handle) = cell.formula
        && let Some(expr) = wb.formula(handle)
    {
        return format!(
            "={}",
            crate::sheets::formula::print_at(expr, Origin::at(at.row, at.col))
        );
    }
    value_text(wb, &cell.value)
}

pub(crate) fn value_text(workbook: &Workbook, value: &CellValue) -> String {
    match value {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => format!("{n}"),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        CellValue::Error(e) => e.to_string(),
        CellValue::SharedString(id) | CellValue::InlineString(id) => {
            workbook.strings.get(*id).unwrap_or_default().to_owned()
        }
    }
}

pub(crate) fn viewport_px(width_px: u32, height_px: u32, dpi: u32) -> Viewport {
    Viewport {
        x: 0,
        y: 0,
        width: px_to_twips(width_px, dpi),
        height: px_to_twips(height_px, dpi),
    }
}

pub(crate) fn px_to_twips(px: u32, dpi: u32) -> i64 {
    if dpi == 0 {
        return 0;
    }
    px as i64 * 1440 / dpi as i64
}

pub(crate) fn js<E: std::fmt::Display>(err: E) -> JsError {
    JsError::new(&err.to_string())
}

pub(crate) fn border_json(b: &Borders) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut edge = |key: &str, e: &Option<BorderEdge>| {
        if let Some(e) = e {
            let color = e.color.as_deref().unwrap_or("");
            parts.push(format!(
                "\"{key}\":{}",
                json_string(&format!("{}:{color}", e.style))
            ));
        }
    };
    edge("l", &b.left);
    edge("r", &b.right);
    edge("t", &b.top);
    edge("b", &b.bottom);
    edge("d", &b.diagonal);
    if b.diagonal_up {
        parts.push("\"du\":1".to_owned());
    }
    if b.diagonal_down {
        parts.push("\"dd\":1".to_owned());
    }
    format!("{{{}}}", parts.join(","))
}

pub(crate) fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::{html_cell_css, push_html_escaped};

    fn ci_replace(haystack: &str, needle: &str, repl: &str) -> String {
        crate::sheets::wasm::find::Pattern::new(needle, false, false)
            .replace(haystack, repl, false)
            .unwrap_or_else(|| haystack.to_owned())
    }
    use crate::sheets::model::{HAlign, Style};

    #[test]
    fn html_escape_covers_markup_chars() {
        let mut out = String::new();
        push_html_escaped(&mut out, r#"a<b>&"c"#);
        assert_eq!(out, "a&lt;b&gt;&amp;&quot;c");
    }

    #[test]
    fn cell_css_maps_style_to_inline_css() {
        let style = Style {
            bold: true,
            italic: true,
            strike: true,
            font_color: Some("FF0000".to_owned()),
            fill_color: Some("FFFF00".to_owned()),
            align: Some(HAlign::Center),
            ..Style::default()
        };
        let css = html_cell_css(&style);
        assert!(css.contains("font-weight:bold;"));
        assert!(css.contains("font-style:italic;"));
        assert!(css.contains("text-decoration:line-through;"));
        assert!(css.contains("color:#FF0000;"));
        assert!(css.contains("background-color:#FFFF00;"));
        assert!(css.contains("text-align:center;"));
    }

    #[test]
    fn an_eight_digit_colour_is_reordered_from_ooxml_to_css() {
        let style = Style {
            font_color: Some("FF000000".to_owned()),
            fill_color: Some("80FF0000".to_owned()),
            ..Style::default()
        };
        let css = html_cell_css(&style);
        assert!(
            css.contains("color:#000000FF;"),
            "opaque black must stay black, not become transparent red: {css}"
        );
        assert!(
            css.contains("background-color:#FF000080;"),
            "the alpha belongs last in CSS: {css}"
        );
    }

    #[test]
    fn a_workbook_colour_cannot_escape_the_style_attribute() {
        let hostile = Style {
            font_color: Some("a\"><img src=x onerror=alert(1)>".to_owned()),
            fill_color: Some("</style><script>alert(1)</script>".to_owned()),
            ..Style::default()
        };
        let css = html_cell_css(&hostile);
        assert!(
            !css.contains('<') && !css.contains('"') && !css.contains('>'),
            "workbook text reached a style attribute: {css:?}"
        );
        assert_eq!(css, "", "a colour that is not a colour is simply dropped");

        for (good, css) in [
            ("FF0000", "FF0000"),
            ("F00", "F00"),
            ("FFFF0000", "FF0000FF"),
        ] {
            let style = Style {
                font_color: Some(good.to_owned()),
                ..Style::default()
            };
            assert_eq!(html_cell_css(&style), format!("color:#{css};"));
        }
    }

    #[test]
    fn case_insensitive_replace_handles_text_that_changes_length_when_lowercased() {
        assert_eq!(ci_replace("Ürün İsmi", "smi", "X"), "Ürün İX");
        assert_eq!(
            ci_replace("300\u{212A} sample", "sample", "X"),
            "300\u{212A} X"
        );
        assert_eq!(ci_replace("Hello World", "world", "there"), "Hello there");
        assert_eq!(ci_replace("aAaA", "a", "-"), "----");
        assert_eq!(ci_replace("nothing", "", "X"), "nothing");
        assert_eq!(ci_replace("no match here", "zzz", "X"), "no match here");
        assert_eq!(ci_replace("İstanbul", "i\u{307}stanbul", "X"), "X");
    }

    #[test]
    fn cell_css_is_empty_for_default_style() {
        assert_eq!(html_cell_css(&Style::default()), "");
    }

    #[test]
    fn clip_capture_compresses_the_rows_it_is_given() {
        use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};
        let wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        for r in 0..4u32 {
            sheet.cells.set(
                CellRef::new(r, 0),
                Cell::value(CellValue::Number((r + 1) as f64)),
            );
        }

        let clip = super::clip_capture(&wb, &sheet, &[0, 2, 3], &[0]);
        assert_eq!(clip.len(), 3);
        assert_eq!((clip[0].sr, clip[0].dr), (0, 0));
        assert_eq!((clip[1].sr, clip[1].dr), (2, 1));
        assert_eq!((clip[2].sr, clip[2].dr), (3, 2));
        assert_eq!(clip[1].cell.value, CellValue::Number(3.0));
    }

    #[test]
    fn typed_dates_and_identifiers_keep_their_meaning() {
        use super::{
            session_cell_format, session_cell_input, session_new, session_set_cell,
            session_set_number_format,
        };
        session_new();
        session_set_cell(0, 0, 0, "2024-03-05").unwrap();
        session_set_cell(0, 1, 0, "13:45").unwrap();
        session_set_cell(0, 2, 0, "007").unwrap();
        session_set_cell(0, 3, 0, "1234.5").unwrap();

        assert_eq!(session_cell_input(0, 0, 0), "2024-03-05");
        assert_eq!(session_cell_input(0, 1, 0), "13:45");
        assert_eq!(session_cell_input(0, 2, 0), "007");
        assert_eq!(session_cell_input(0, 3, 0), "1234.5");
        assert!(session_cell_format(0, 0, 0).contains("\"nf\":\"yyyy-mm-dd\""));

        session_set_cell(0, 5, 0, "'0123").unwrap();
        assert_eq!(session_cell_input(0, 5, 0), "'0123");
        assert!(session_cell_format(0, 5, 0).contains("\"qp\":1"));

        session_set_number_format(0, 4, 0, 4, 0, "dd/mm/yyyy").unwrap();
        session_set_cell(0, 4, 0, "2024-03-05").unwrap();
        assert!(session_cell_format(0, 4, 0).contains("\"nf\":\"dd/mm/yyyy\""));
        assert_eq!(session_cell_input(0, 4, 0), "05/03/2024");
    }

    #[test]
    fn a_cut_moves_a_formula_verbatim_where_a_copy_shifts_it() {
        use super::{
            session_cell_input, session_clip_copy, session_clip_paste_mode, session_new,
            session_set_cell,
        };

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(0, 1, 1, "=A1+1").unwrap();
        session_clip_copy(0, 1, 1, 1, 1, false);
        session_clip_paste_mode(0, 4, 3, "all").unwrap();
        assert_eq!(
            session_cell_input(0, 4, 3),
            "=C4+1",
            "a copy shifts by the delta"
        );

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(0, 1, 1, "=A1+1").unwrap();
        session_clip_copy(0, 1, 1, 1, 1, true);
        session_clip_paste_mode(0, 4, 3, "all").unwrap();
        assert_eq!(
            session_cell_input(0, 4, 3),
            "=A1+1",
            "a cut moves the cell, so the formula still means what it meant"
        );
        assert_eq!(session_cell_input(0, 1, 1), "", "and the source is emptied");
    }

    #[test]
    fn a_cut_repoints_the_formulas_that_referred_to_it() {
        use super::{
            session_cell_input, session_clip_copy, session_clip_paste_mode, session_new,
            session_set_cell, session_undo,
        };

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(0, 0, 2, "=A1*2").unwrap();
        session_set_cell(0, 0, 3, "=$A$1+1").unwrap();
        session_set_cell(0, 0, 4, "=B1+1").unwrap();
        session_set_cell(0, 1, 0, "=SUM(A1:A9)").unwrap();

        session_clip_copy(0, 0, 0, 0, 0, true);
        session_clip_paste_mode(0, 5, 6, "all").unwrap();

        assert_eq!(
            session_cell_input(0, 0, 2),
            "=G6*2",
            "the reference did not follow the cell it names"
        );
        assert_eq!(
            session_cell_input(0, 0, 3),
            "=$G$6+1",
            "an anchored reference names A1 too, and A1 has gone"
        );
        assert_eq!(
            session_cell_input(0, 0, 4),
            "=B1+1",
            "a formula naming a cell outside the block must be left alone"
        );
        assert_eq!(
            session_cell_input(0, 1, 0),
            "=SUM(A1:A9)",
            "a range only partly inside the block has no correct rewrite, so it keeps its shape"
        );

        session_undo().unwrap();
        assert_eq!(session_cell_input(0, 0, 0), "5", "the cut is undone");
        assert_eq!(
            session_cell_input(0, 0, 2),
            "=A1*2",
            "the repoint was a separate undo step"
        );
    }

    #[test]
    fn a_cut_repoints_across_sheets_without_touching_other_sheets_own_cells() {
        use super::{
            session_add_sheet, session_cell_input, session_clip_copy, session_clip_paste_mode,
            session_new, session_set_cell,
        };

        session_new();
        let second = session_add_sheet().unwrap();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(second, 0, 1, "=Sheet1!A1*2").unwrap();
        session_set_cell(second, 0, 2, "=A1*3").unwrap();

        session_clip_copy(0, 0, 0, 0, 0, true);
        session_clip_paste_mode(0, 5, 6, "all").unwrap();

        assert_eq!(
            session_cell_input(second, 0, 1),
            "=Sheet1!G6*2",
            "a qualified reference did not follow the cell across sheets"
        );
        assert_eq!(
            session_cell_input(second, 0, 2),
            "=A1*3",
            "an unqualified reference means this sheet's A1, which never moved"
        );
    }

    #[test]
    fn a_cut_repoints_the_defined_names_that_pointed_at_it() {
        use super::{
            session_cell_input, session_clip_copy, session_clip_paste_mode, session_define_name,
            session_names, session_new, session_set_cell, session_undo,
        };

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(0, 0, 1, "9").unwrap();
        session_define_name("Rate", "Sheet1!$A$1").unwrap();
        session_define_name("Other", "Sheet1!$B$1").unwrap();
        session_set_cell(0, 2, 0, "=Rate*2").unwrap();

        session_clip_copy(0, 0, 0, 0, 0, true);
        session_clip_paste_mode(0, 5, 6, "all").unwrap();

        let names = session_names();
        assert!(
            names.contains("Sheet1!$G$6"),
            "the name did not follow the cell it points at: {names}"
        );
        assert!(
            names.contains("Sheet1!$B$1"),
            "a name pointing outside the block must be left alone: {names}"
        );
        assert_eq!(session_cell_input(0, 2, 0), "=Rate*2");

        session_undo().unwrap();
        let restored = session_names();
        assert!(
            restored.contains("Sheet1!$A$1"),
            "undoing the cut left the name repointed: {restored}"
        );
    }

    #[test]
    fn clearing_the_clipboard_cancels_a_pending_cut() {
        use super::{
            session_cell_input, session_clip_clear, session_clip_copy, session_clip_has,
            session_clip_paste_mode, session_new, session_set_cell,
        };

        session_new();
        session_set_cell(0, 0, 0, "keep me").unwrap();
        session_clip_copy(0, 0, 0, 0, 0, true);
        assert!(session_clip_has(), "the cut is armed");

        session_clip_clear();
        assert!(!session_clip_has(), "and Esc disarms it");

        let _ = session_clip_paste_mode(0, 4, 0, "all");
        assert_eq!(
            session_cell_input(0, 0, 0),
            "keep me",
            "the cancelled cut must not still move the data"
        );
        assert_eq!(session_cell_input(0, 4, 0), "", "and nothing was pasted");
    }

    #[test]
    fn paste_special_transpose_and_formulas() {
        use super::{
            session_cell_format, session_cell_input, session_clip_copy, session_clip_paste_mode,
            session_new, session_set_cell, session_toggle_bold,
        };
        session_new();
        session_set_cell(0, 0, 0, "1").unwrap();
        session_set_cell(0, 0, 1, "2").unwrap();
        session_set_cell(0, 1, 0, "=A1*10").unwrap();

        session_clip_copy(0, 0, 0, 1, 1, false);
        session_clip_paste_mode(0, 4, 0, "transpose").unwrap();
        assert_eq!(session_cell_input(0, 4, 0), "1");
        assert_eq!(session_cell_input(0, 5, 0), "2");
        assert_eq!(session_cell_input(0, 4, 1), "=B4*10");

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_set_cell(0, 1, 0, "=A1+1").unwrap();
        session_set_cell(0, 4, 3, "9").unwrap();
        session_toggle_bold(0, 4, 3, 4, 3).unwrap();
        session_clip_copy(0, 1, 0, 1, 0, false);
        session_clip_paste_mode(0, 4, 3, "formulas").unwrap();
        assert_eq!(session_cell_input(0, 4, 3), "=D4+1");
        assert!(
            session_cell_format(0, 4, 3).contains("\"b\":1"),
            "formulas-only paste dropped the target's bold"
        );
    }
}

#[cfg(test)]
mod fill_series_tests {
    use super::{
        SuffixSeries, detect_suffix_series, detect_text_series, is_day_format, session_cell_input,
        session_fill, session_new, session_set_cell, suffix_series_at, text_series_at,
    };

    fn series(prefix: &str, width: usize, start: i64, step: i64) -> Option<SuffixSeries> {
        Some(SuffixSeries {
            prefix: prefix.to_owned(),
            width,
            start,
            step,
        })
    }

    #[test]
    fn suffix_series_detection_and_its_edges() {
        assert_eq!(
            detect_suffix_series(&[Some("Item 1".into())]),
            series("Item ", 1, 1, 1)
        );
        assert_eq!(
            detect_suffix_series(&[Some("Q01".into())]),
            series("Q", 2, 1, 1)
        );
        assert_eq!(
            detect_suffix_series(&[Some("Q1".into()), Some("Q3".into())]),
            series("Q", 1, 1, 2)
        );
        assert_eq!(
            detect_suffix_series(&[Some("Item 1".into()), Some("Thing 2".into())]),
            None
        );
        assert_eq!(
            detect_suffix_series(&[Some("Item 9".into()), Some("Item 10".into())]),
            series("Item ", 1, 9, 1)
        );
        assert_eq!(detect_suffix_series(&[Some("Widget".into())]), None);
        assert_eq!(detect_suffix_series(&[Some("42".into())]), None);
        assert_eq!(detect_suffix_series(&[None]), None);
        assert_eq!(detect_suffix_series(&[]), None);
        assert_eq!(
            detect_suffix_series(&[Some("X99999999999999999999".into())]),
            None
        );

        let q = detect_suffix_series(&[Some("Q01".into())]).unwrap();
        assert_eq!(suffix_series_at(&q, 1).as_deref(), Some("Q02"));
        assert_eq!(suffix_series_at(&q, 98).as_deref(), Some("Q99"));
        assert_eq!(suffix_series_at(&q, 99).as_deref(), Some("Q100"));
        assert_eq!(suffix_series_at(&q, -2).as_deref(), Some("Q-1"));
        let huge = SuffixSeries {
            prefix: "N".into(),
            width: 1,
            start: i64::MAX,
            step: i64::MAX,
        };
        assert_eq!(suffix_series_at(&huge, 2), None);
        assert_eq!(suffix_series_at(&huge, 1), None);
    }

    #[test]
    fn only_calendar_formats_count_as_a_day() {
        assert!(is_day_format("yyyy-mm-dd"));
        assert!(is_day_format("d/m/yy"));
        assert!(is_day_format("[$-409]dddd"));
        assert!(!is_day_format("hh:mm"));
        assert!(!is_day_format("[h]:mm:ss"));
        assert!(!is_day_format("0.00"));
        assert!(!is_day_format("General"));
        assert!(!is_day_format("0\" days\""));
        assert!(!is_day_format("0\\d"));
    }

    #[test]
    fn text_series_detection() {
        assert_eq!(detect_text_series(&[Some("Jan".into())]), Some((1, 0, 1)));
        assert_eq!(
            detect_text_series(&[Some("Jan".into()), Some("Feb".into())]),
            Some((1, 0, 1))
        );
        assert_eq!(
            detect_text_series(&[Some("Dec".into()), Some("Nov".into())]),
            Some((1, 11, 11))
        );
        assert_eq!(
            detect_text_series(&[Some("Jan".into()), Some("Mon".into())]),
            None
        );
        assert_eq!(detect_text_series(&[Some("hello".into())]), None);
        assert_eq!(text_series_at(1, 10, 1, 2), "Jan");
        assert_eq!(text_series_at(1, 11, 1, 1), "Jan");
    }

    #[test]
    fn fill_extends_month_names() {
        session_new();
        session_set_cell(0, 0, 0, "Jan").unwrap();
        session_set_cell(0, 1, 0, "Feb").unwrap();
        session_fill(0, 0, 0, 1, 0, 0, 0, 4, 0).unwrap();
        assert_eq!(session_cell_input(0, 2, 0), "Mar");
        assert_eq!(session_cell_input(0, 3, 0), "Apr");
        assert_eq!(session_cell_input(0, 4, 0), "May");

        session_new();
        session_set_cell(0, 0, 0, "Fri").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Sat");
        assert_eq!(session_cell_input(0, 2, 0), "Sun");
    }

    #[test]
    fn a_lone_date_fills_as_consecutive_days() {
        session_new();
        session_set_cell(0, 0, 0, "2024-01-01").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 3, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "2024-01-02");
        assert_eq!(session_cell_input(0, 2, 0), "2024-01-03");
        assert_eq!(session_cell_input(0, 3, 0), "2024-01-04");

        session_new();
        session_set_cell(0, 0, 0, "2024-02-28").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "2024-02-29");
        assert_eq!(session_cell_input(0, 2, 0), "2024-03-01");

        session_new();
        session_set_cell(0, 4, 0, "2024-03-05").unwrap();
        session_fill(0, 4, 0, 4, 0, 2, 0, 4, 0).unwrap();
        assert_eq!(session_cell_input(0, 3, 0), "2024-03-04");
        assert_eq!(session_cell_input(0, 2, 0), "2024-03-03");

        session_new();
        session_set_cell(0, 0, 0, "2024-01-31").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 0, 2).unwrap();
        assert_eq!(session_cell_input(0, 0, 1), "2024-02-01");
        assert_eq!(session_cell_input(0, 0, 2), "2024-02-02");

        session_new();
        session_set_cell(0, 0, 0, "2024-01-01").unwrap();
        super::session_fill_mode(0, 0, 0, 0, 0, 0, 0, 2, 0, "copy").unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "2024-01-01");

        session_new();
        session_set_cell(0, 0, 0, "13:45").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "13:45");
        session_set_cell(0, 0, 1, "=A3-A1").unwrap();
        assert_eq!(
            super::session_copy_tsv(0, 0, 1, 0, 1).trim(),
            "0",
            "a copied time is the same instant, not two days on"
        );
    }

    #[test]
    fn a_lone_plain_number_still_copies() {
        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 3, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "5");
        assert_eq!(session_cell_input(0, 2, 0), "5");
        assert_eq!(session_cell_input(0, 3, 0), "5");

        session_new();
        session_set_cell(0, 0, 0, "1").unwrap();
        session_set_cell(0, 1, 0, "3").unwrap();
        session_fill(0, 0, 0, 1, 0, 0, 0, 3, 0).unwrap();
        assert_eq!(session_cell_input(0, 2, 0), "5");
        assert_eq!(session_cell_input(0, 3, 0), "7");

        session_new();
        session_set_cell(0, 0, 0, "5").unwrap();
        super::session_fill_mode(0, 0, 0, 0, 0, 0, 0, 2, 0, "series").unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "6");
        assert_eq!(session_cell_input(0, 2, 0), "7");
    }

    #[test]
    fn trailing_integers_in_text_continue() {
        session_new();
        session_set_cell(0, 0, 0, "Item 1").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Item 2");
        assert_eq!(session_cell_input(0, 2, 0), "Item 3");

        session_new();
        session_set_cell(0, 0, 0, "Q01").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Q02");
        assert_eq!(session_cell_input(0, 2, 0), "Q03");

        session_new();
        session_set_cell(0, 0, 0, "Item 9").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 1, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Item 10");

        session_new();
        session_set_cell(0, 0, 0, "Widget").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 2, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Widget");
        assert_eq!(session_cell_input(0, 2, 0), "Widget");

        session_new();
        session_set_cell(0, 0, 0, "Q1").unwrap();
        session_set_cell(0, 1, 0, "Q3").unwrap();
        session_fill(0, 0, 0, 1, 0, 0, 0, 3, 0).unwrap();
        assert_eq!(session_cell_input(0, 2, 0), "Q5");
        assert_eq!(session_cell_input(0, 3, 0), "Q7");

        session_new();
        session_set_cell(0, 0, 0, "Item 1").unwrap();
        session_set_cell(0, 1, 0, "Thing 2").unwrap();
        session_fill(0, 0, 0, 1, 0, 0, 0, 3, 0).unwrap();
        assert_eq!(
            session_cell_input(0, 2, 0),
            "Item 1",
            "different prefixes tile"
        );
        assert_eq!(session_cell_input(0, 3, 0), "Thing 2");

        session_new();
        session_set_cell(0, 4, 0, "Item 5").unwrap();
        session_fill(0, 4, 0, 4, 0, 2, 0, 4, 0).unwrap();
        assert_eq!(session_cell_input(0, 3, 0), "Item 4");
        assert_eq!(session_cell_input(0, 2, 0), "Item 3");

        session_new();
        session_set_cell(0, 0, 0, "Item 1").unwrap();
        super::session_fill_mode(0, 0, 0, 0, 0, 0, 0, 2, 0, "copy").unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "Item 1");
        assert_eq!(session_cell_input(0, 2, 0), "Item 1");

        session_new();
        session_set_cell(0, 0, 0, "'X99999999999999999999").unwrap();
        session_fill(0, 0, 0, 0, 0, 0, 0, 1, 0).unwrap();
        assert_eq!(session_cell_input(0, 1, 0), "'X99999999999999999999");
    }
}

#[cfg(test)]
mod range_list_tests {
    use super::{
        session_add_sheet, session_new, session_set_cell, session_set_list_validation,
        session_set_list_validation_range, session_validation_at, session_validation_error,
    };

    #[test]
    fn a_list_backed_by_a_range_offers_and_enforces_its_values() {
        session_new();
        for (i, name) in ["North", "South", "East"].iter().enumerate() {
            session_set_cell(0, i as u32, 5, name).unwrap();
        }
        session_set_list_validation_range(0, 0, 0, 4, 0, "$F$1:$F$3").unwrap();

        assert_eq!(
            session_validation_at(0, 0, 0),
            r#"["North","South","East"]"#,
            "the dropdown lists what the range holds"
        );
        assert_eq!(session_validation_error(0, 0, 0, "South"), "");
        assert!(
            session_validation_error(0, 0, 0, "Westeros").contains("must be one of"),
            "and the rule is enforced, not merely offered"
        );
        assert_eq!(session_validation_error(0, 0, 0, "north"), "");
    }

    #[test]
    fn editing_the_source_range_changes_the_dropdown() {
        session_new();
        session_set_cell(0, 0, 5, "Draft").unwrap();
        session_set_list_validation_range(0, 0, 0, 0, 0, "$F$1:$F$2").unwrap();
        assert_eq!(session_validation_at(0, 0, 0), r#"["Draft"]"#);

        session_set_cell(0, 1, 5, "Final").unwrap();
        assert_eq!(
            session_validation_at(0, 0, 0),
            r#"["Draft","Final"]"#,
            "adding a row to the source adds an option, as in Excel"
        );
        assert_eq!(session_validation_error(0, 0, 0, "Final"), "");
    }

    #[test]
    fn the_source_range_may_name_another_sheet() {
        session_new();
        session_add_sheet().unwrap();
        session_set_cell(1, 0, 0, "Red").unwrap();
        session_set_cell(1, 1, 0, "Blue").unwrap();
        let names: Vec<String> = serde_json::from_str(&super::session_sheet_names()).unwrap();
        let source = format!("{}!$A$1:$A$2", names[1]);
        session_set_list_validation_range(0, 0, 0, 0, 0, &source).unwrap();
        assert_eq!(session_validation_at(0, 0, 0), r#"["Red","Blue"]"#);
    }

    #[test]
    fn blanks_are_skipped_and_an_unreadable_source_blocks_nothing() {
        session_new();
        session_set_cell(0, 0, 5, "One").unwrap();
        session_set_cell(0, 2, 5, "Three").unwrap();
        session_set_list_validation_range(0, 0, 0, 0, 0, "$F$1:$F$3").unwrap();
        assert_eq!(session_validation_at(0, 0, 0), r#"["One","Three"]"#);

        session_set_list_validation_range(0, 1, 0, 1, 0, "Nowhere!$A$1:$A$2").unwrap();
        assert_eq!(
            session_validation_at(0, 1, 0),
            "null",
            "no list, so no chevron"
        );
        assert_eq!(
            session_validation_error(0, 1, 0, "anything"),
            "",
            "an unreadable source is not a reason to refuse what somebody typed"
        );
    }

    #[test]
    fn an_inline_list_is_unchanged() {
        session_new();
        session_set_list_validation(0, 0, 0, 0, 0, vec!["Yes".to_owned(), "No".to_owned()])
            .unwrap();
        assert_eq!(session_validation_at(0, 0, 0), r#"["Yes","No"]"#);
        assert!(session_validation_error(0, 0, 0, "Maybe").contains("must be one of"));
    }
}

#[cfg(test)]
mod protection_tests {
    use super::{
        EditOperation, axis_edit, axis_edit_blocked, protection_blocks, session_cell_input,
        session_new, session_set_cell, session_set_cell_protection, session_set_col_width,
        session_set_sheet_protected,
    };

    #[test]
    fn a_protected_sheet_refuses_a_locked_cell_and_allows_an_unlocked_one() {
        session_new();
        session_set_cell(0, 0, 0, "before").unwrap();
        session_set_sheet_protected(0, true).unwrap();

        assert!(
            protection_blocks(0, 0, 0, 0, 0),
            "an unmarked cell defaults to locked"
        );

        session_set_cell_protection(0, 0, 0, 0, 0, "locked", false).unwrap();
        assert!(!protection_blocks(0, 0, 0, 0, 0));
        session_set_cell(0, 0, 0, "after").unwrap();
        assert_eq!(session_cell_input(0, 0, 0), "after");

        assert!(protection_blocks(0, 0, 0, 1, 1), "B2 is still locked");

        session_set_sheet_protected(0, false).unwrap();
        assert!(!protection_blocks(0, 0, 0, 5, 5));
    }

    fn width_px(sheet: usize, col: u32) -> i64 {
        serde_json::from_str::<Vec<i64>>(&super::session_col_px(sheet, col, 1))
            .expect("widths are json")[0]
    }

    #[test]
    fn resizing_obeys_sheet_protection() {
        session_new();
        assert!(!axis_edit_blocked(0, "formatColumns"));
        session_set_col_width(0, 0, 120).expect("an unprotected sheet resizes");
        let before = width_px(0, 0);

        session_set_sheet_protected(0, true).unwrap();
        assert!(
            axis_edit_blocked(0, "formatColumns"),
            "a protected sheet that never granted formatColumns allowed a resize"
        );
        assert!(axis_edit_blocked(0, "formatRows"));
        assert!(
            axis_edit(
                0,
                "formatColumns",
                EditOperation::SetColumnWidth {
                    sheet: 0,
                    col: 0,
                    width: Some(4000),
                },
            )
            .is_err(),
            "the guard exists and the edit path does not consult it"
        );
        assert_eq!(
            width_px(0, 0),
            before,
            "the refused resize changed the column anyway"
        );

        session_set_sheet_protected(0, false).unwrap();
        assert!(!axis_edit_blocked(0, "formatColumns"));
        session_set_col_width(0, 0, 200).expect("unprotected again");
    }

    #[test]
    fn a_hidden_formula_is_withheld_only_while_the_sheet_is_protected() {
        session_new();
        session_set_cell(0, 0, 0, "=1+1").unwrap();
        session_set_cell_protection(0, 0, 0, 0, 0, "hidden", true).unwrap();
        let shown = session_cell_input(0, 0, 0);
        assert!(
            shown.starts_with('='),
            "the flag alone hides nothing: {shown}"
        );

        session_set_sheet_protected(0, true).unwrap();
        assert!(
            !session_cell_input(0, 0, 0).starts_with('='),
            "carrying the flag through every save while still showing the \
             formula defeats the only thing it does"
        );
    }
}

#[cfg(test)]
mod page_setup_tests {
    use super::{
        session_new, session_page_setup, session_print_html, session_set_cell,
        session_set_page_setup,
    };
    use crate::sheets::wasm::view::{HfContext, HfPart, hf_sections};

    #[test]
    fn page_setup_round_trips_through_the_flattened_keys() {
        session_new();
        session_set_page_setup(
            0,
            vec![
                "page.orientation".to_owned(),
                "margins.top".to_owned(),
                "options.gridLines".to_owned(),
            ],
            vec!["landscape".to_owned(), "1.25".to_owned(), "1".to_owned()],
        )
        .unwrap();
        let json = session_page_setup(0);
        assert!(
            json.contains("\"page.orientation\":\"landscape\""),
            "{json}"
        );
        assert!(json.contains("\"margins.top\":\"1.25\""), "{json}");

        session_set_page_setup(0, vec!["page.orientation".to_owned()], vec![String::new()])
            .unwrap();
        assert!(
            !session_page_setup(0).contains("page.orientation"),
            "an empty value must remove the attribute"
        );
    }

    #[test]
    fn the_printable_page_honours_orientation_margins_and_headings() {
        session_new();
        session_set_cell(0, 0, 0, "Widget").unwrap();
        session_set_page_setup(
            0,
            vec![
                "page.orientation".to_owned(),
                "page.paperSize".to_owned(),
                "margins.left".to_owned(),
                "options.headings".to_owned(),
            ],
            vec![
                "landscape".to_owned(),
                "9".to_owned(),
                "1.5".to_owned(),
                "1".to_owned(),
            ],
        )
        .unwrap();
        let html = session_print_html(0);
        assert!(html.contains("size:A4 landscape"), "{html}");
        assert!(html.contains("1.5in"), "{html}");
        assert!(html.contains("<th>A</th>"), "{html}");
        assert!(html.contains("Widget"), "{html}");
    }

    #[test]
    fn header_field_codes_are_substituted_into_their_three_sections() {
        let ctx = HfContext {
            sheet: "Q3",
            file: "",
            now: None,
        };
        let [left, centre, right] = hf_sections("&LSales&RPage &P of &N", &ctx);
        assert_eq!(left, vec![HfPart::Text("Sales".to_owned())]);
        assert!(centre.is_empty(), "{centre:?}");
        assert_eq!(
            right,
            vec![
                HfPart::Text("Page ".to_owned()),
                HfPart::PageNumber,
                HfPart::Text(" of ".to_owned()),
                HfPart::PageCount,
            ]
        );

        let [_, centre, _] = hf_sections("&\"Arial,Bold\"&14Report", &ctx);
        assert_eq!(centre, vec![HfPart::Text("Report".to_owned())]);

        let [_, centre, _] = hf_sections("Profit && Loss - &A", &ctx);
        assert_eq!(centre, vec![HfPart::Text("Profit & Loss - Q3".to_owned())]);

        assert!(hf_sections("", &ctx).iter().all(Vec::is_empty));
    }

    #[test]
    fn the_page_number_is_emitted_as_a_page_counter() {
        session_new();
        session_set_cell(0, 0, 0, "Widget").unwrap();
        session_set_page_setup(
            0,
            vec!["hf.oddFooter".to_owned()],
            vec!["&CPage &P of &N".to_owned()],
        )
        .unwrap();
        let html = session_print_html(0);
        assert!(
            html.contains("@bottom-center{content:\"Page \" counter(page) \" of \" counter(pages)"),
            "{html}"
        );
    }
}

#[cfg(test)]
mod print_fidelity_tests {
    use super::{
        session_hide_cols, session_merge_cells, session_new, session_print_html,
        session_set_border, session_set_cell, session_set_col_width, session_set_page_setup,
        session_set_print_area, session_set_row_height,
    };

    #[test]
    fn column_widths_and_row_heights_reach_the_printed_table() {
        session_new();
        session_set_cell(0, 0, 0, "wide").unwrap();
        session_set_cell(0, 0, 1, "narrow").unwrap();
        session_set_col_width(0, 0, 200).unwrap();
        session_set_col_width(0, 1, 40).unwrap();
        session_set_row_height(0, 0, 33).unwrap();
        let html = session_print_html(0);
        assert!(
            html.contains(
                "<colgroup><col style=\"width:200px\"><col style=\"width:40px\"></colgroup>"
            ),
            "{html}"
        );
        assert!(html.contains("height:33px"), "{html}");
    }

    #[test]
    fn merges_print_as_colspan_and_rowspan() {
        session_new();
        session_set_cell(0, 0, 0, "Title").unwrap();
        session_set_cell(0, 2, 0, "below").unwrap();
        session_merge_cells(0, 0, 0, 1, 2).unwrap();
        let html = session_print_html(0);
        assert!(html.contains("colspan=\"3\""), "{html}");
        assert!(html.contains("rowspan=\"2\""), "{html}");
        assert_eq!(html.matches("<td").count(), 4, "{html}");
    }

    #[test]
    fn a_span_counts_printed_lines_not_model_lines() {
        session_new();
        session_set_cell(0, 0, 0, "Banner").unwrap();
        session_set_cell(0, 1, 0, "a").unwrap();
        session_set_cell(0, 1, 1, "b").unwrap();
        session_set_cell(0, 1, 2, "c").unwrap();
        session_merge_cells(0, 0, 0, 0, 2).unwrap();
        session_hide_cols(0, 1, 1).unwrap();
        let html = session_print_html(0);
        assert!(
            html.contains("colspan=\"2\""),
            "a hidden column narrows the span: {html}"
        );
        assert_eq!(html.matches("<col ").count(), 2, "{html}");
        assert_eq!(html.matches("<td").count(), 3, "{html}");

        session_new();
        session_set_cell(0, 0, 0, "Banner").unwrap();
        session_set_cell(0, 1, 1, "b").unwrap();
        session_set_cell(0, 1, 2, "c").unwrap();
        session_merge_cells(0, 0, 0, 0, 2).unwrap();
        session_set_print_area(0, 0, 1, 1, 2).unwrap();
        let html = session_print_html(0);
        assert!(html.contains("colspan=\"2\""), "{html}");
        assert_eq!(html.matches("<col ").count(), 2, "{html}");
        assert_eq!(html.matches("<td").count(), 3, "{html}");
    }

    #[test]
    fn cell_borders_are_carried_into_the_printed_cell() {
        session_new();
        session_set_cell(0, 0, 0, "boxed").unwrap();
        session_set_border(0, 0, 0, 0, 0, "all", "medium", "FF0000").unwrap();
        let html = session_print_html(0);
        assert!(html.contains("border-top:2px solid #FF0000;"), "{html}");
        assert!(html.contains("border-bottom:2px solid #FF0000;"), "{html}");
        assert!(html.contains("border-left:2px solid #FF0000;"), "{html}");
        assert!(html.contains("border-right:2px solid #FF0000;"), "{html}");
    }

    #[test]
    fn the_scale_percent_is_applied_to_the_printed_table() {
        session_new();
        session_set_cell(0, 0, 0, "x").unwrap();
        session_set_page_setup(0, vec!["page.scale".to_owned()], vec!["70".to_owned()]).unwrap();
        let html = session_print_html(0);
        assert!(html.contains("table{zoom:0.7}"), "{html}");
    }

    #[test]
    fn fit_to_one_page_wide_shrinks_the_table_to_the_printable_width() {
        session_new();
        for c in 0..20u32 {
            session_set_cell(0, 0, c, "x").unwrap();
            session_set_col_width(0, c, 200).unwrap();
        }
        session_set_page_setup(
            0,
            vec![
                "setupPr.fitToPage".to_owned(),
                "page.fitToWidth".to_owned(),
                "page.fitToHeight".to_owned(),
            ],
            vec!["1".to_owned(), "1".to_owned(), "0".to_owned()],
        )
        .unwrap();
        let html = session_print_html(0);
        assert!(html.contains("table{zoom:0.17}"), "{html}");

        session_new();
        session_set_cell(0, 0, 0, "x").unwrap();
        session_set_page_setup(
            0,
            vec![
                "setupPr.fitToPage".to_owned(),
                "page.fitToWidth".to_owned(),
                "page.fitToHeight".to_owned(),
            ],
            vec!["1".to_owned(), "1".to_owned(), "0".to_owned()],
        )
        .unwrap();
        assert!(
            !session_print_html(0).contains("zoom:"),
            "fit-to-page enlarged a sheet that fits"
        );
    }

    #[test]
    fn a_header_cannot_close_the_style_element() {
        session_new();
        session_set_cell(0, 0, 0, "x").unwrap();
        session_set_page_setup(
            0,
            vec!["hf.oddHeader".to_owned()],
            vec!["&C</style><img src=x onerror=alert(1)>".to_owned()],
        )
        .unwrap();
        let html = session_print_html(0);
        let style = html.split("<style>").nth(1).unwrap_or_default();
        let style = style.split("</style>").next().unwrap_or_default();
        assert!(style.contains("@top-center{content:"), "{html}");
        assert!(
            !style.contains('<'),
            "a raw `<` survived into the stylesheet: {style}"
        );
        assert!(!html.contains("onerror=alert(1)>"), "{html}");
    }
}

#[cfg(test)]
mod print_scope_tests {
    use super::{
        session_clear_print_area, session_new, session_print_html, session_print_scope,
        session_set_cell, session_set_print_area, session_set_print_title_rows,
    };

    fn grid() {
        session_new();
        for r in 0..6u32 {
            for c in 0..4u32 {
                session_set_cell(0, r, c, &format!("r{r}c{c}")).unwrap();
            }
        }
    }

    #[test]
    fn a_print_area_narrows_what_prints_and_clearing_it_restores_the_rest() {
        grid();
        session_set_print_area(0, 1, 1, 2, 2).unwrap();
        let scope = session_print_scope(0);
        assert!(scope.contains("$B$2:$C$3"), "{scope}");

        let html = session_print_html(0);
        assert!(html.contains("r1c1"), "inside the area: {html}");
        assert!(!html.contains("r0c0"), "outside it, above-left: {html}");
        assert!(!html.contains("r5c3"), "outside it, below-right: {html}");

        session_clear_print_area(0).unwrap();
        let all = session_print_html(0);
        assert!(all.contains("r0c0") && all.contains("r5c3"), "{all}");
    }

    #[test]
    fn title_rows_are_a_thead_and_are_not_repeated_in_the_body() {
        grid();
        session_set_print_title_rows(0, 0, 0).unwrap();
        let html = session_print_html(0);
        let head = html.find("<thead>").expect("a thead");
        let head_end = html.find("</thead>").expect("a closed thead");
        assert!(html[head..head_end].contains("r0c0"), "{html}");
        assert_eq!(
            html.matches("r0c0").count(),
            1,
            "the title row must not also be in the body: {html}"
        );

        session_set_print_title_rows(0, 1, 0).unwrap();
        assert!(!session_print_html(0).contains("<thead>"));
    }
}

#[cfg(test)]
mod page_break_tests {
    use super::{
        session_new, session_page_breaks, session_print_html, session_set_cell,
        session_toggle_page_break,
    };

    #[test]
    fn a_break_toggles_and_reports_zero_based() {
        session_new();
        session_toggle_page_break(0, 4, 2).unwrap();
        assert_eq!(session_page_breaks(0), r#"{"rows":[4],"cols":[2]}"#);

        session_toggle_page_break(0, 4, 2).unwrap();
        assert_eq!(session_page_breaks(0), r#"{"rows":[],"cols":[]}"#);

        session_toggle_page_break(0, 0, 0).unwrap();
        assert_eq!(session_page_breaks(0), r#"{"rows":[],"cols":[]}"#);

        session_toggle_page_break(0, 3, u32::MAX).unwrap();
        assert_eq!(session_page_breaks(0), r#"{"rows":[3],"cols":[]}"#);
    }

    #[test]
    fn a_row_break_starts_a_new_printed_page() {
        session_new();
        for r in 0..4u32 {
            session_set_cell(0, r, 0, &format!("r{r}")).unwrap();
        }
        session_toggle_page_break(0, 2, u32::MAX).unwrap();
        let html = session_print_html(0);
        assert_eq!(
            html.matches("break-before:page").count(),
            1,
            "exactly the one break: {html}"
        );
        let at = html.find("break-before:page").expect("a break");
        assert!(html[at..].contains("r2"), "{html}");
    }
}

#[cfg(test)]
mod base64_tests {
    use super::base64_encode;

    #[test]
    fn base64_pads_every_remainder() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(&[0xff, 0xfe, 0xfd]), "//79");
        assert_eq!(base64_encode(&[0x00, 0x00, 0x00]), "AAAA");
    }
}

#[cfg(test)]
mod snapshot_boundary_tests {

    use super::*;

    #[test]
    fn a_snapshot_written_the_way_the_server_writes_one_loads_here() {
        session_new();
        session_set_cell(0, 0, 0, "before").unwrap();

        let bytes = session_snapshot().expect("captured");

        session_new();
        session_set_cell(0, 0, 0, "something else").unwrap();
        session_load_snapshot(&bytes).expect("the server's snapshot must load");
        assert!(session_cells(0, 0, 0, 0, 0).contains("before"));
    }
}

#[cfg(test)]
mod retained_part_tests {
    use super::{SESSION, WorkbookSession, session_delete_chart, session_undo, set_session};
    use crate::sheets::model::{
        CellRange, CellRef, ChartKind, ChartView, Emu, Id, RetainedPart, Sheet, SheetId, Workbook,
    };

    const PART: &str = "xl/charts/chart1.xml";

    fn with_an_imported_chart() -> Workbook {
        let mut workbook = Workbook::new(Id::from_parts(0x5742, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(0x5348, 1)), "Sheet1");
        sheet.charts.push(ChartView {
            id: 1,
            anchor: CellRange::new(CellRef::new(0, 0), CellRef::new(9, 5)),
            from_offset: Emu { x: 0, y: 0 },
            to_offset: Emu { x: 0, y: 0 },
            grouping: None,
            kind: ChartKind::Bar,
            title: "Revenue".to_owned(),
            series: Vec::new(),
            legend: None,
            x_title: String::new(),
            y_title: String::new(),
            part: Some(PART.to_owned()),
        });
        workbook.sheets.push(sheet);
        workbook.retained_parts.push(RetainedPart {
            path: PART.to_owned(),
            bytes: b"<chartSpace/>".to_vec(),
            content_type: None,
        });
        workbook
    }

    fn retains(workbook: &Workbook) -> bool {
        workbook.retained_parts.iter().any(|p| p.path == PART)
    }

    #[test]
    fn undoing_a_chart_deletion_restores_its_retained_bytes() {
        let session = WorkbookSession::from_workbook(with_an_imported_chart());
        set_session(session);

        session_delete_chart(0, 0).expect("deleted");
        let after_delete = SESSION.with(|cell| {
            cell.borrow()
                .as_ref()
                .expect("a session")
                .workbook()
                .clone()
        });
        assert!(!retains(&after_delete), "the delete did not drop the part");
        assert!(after_delete.sheets[0].charts.is_empty());

        session_undo().expect("undone");

        let after_undo = SESSION.with(|cell| {
            cell.borrow()
                .as_ref()
                .expect("a session")
                .workbook()
                .clone()
        });
        assert_eq!(
            after_undo.sheets[0].charts.len(),
            1,
            "the chart did not come back"
        );
        assert!(
            retains(&after_undo),
            "the chart came back without the bytes that are the chart"
        );
        assert_eq!(
            after_undo.retained_parts[0].bytes,
            b"<chartSpace/>".to_vec(),
            "restored, but not the same bytes"
        );
    }
}

#[cfg(test)]
mod paste_widths_tests {
    use super::{
        session_clip_copy, session_clip_paste_mode, session_col_width, session_new,
        session_set_cell, session_set_col_width,
    };

    #[test]
    fn a_widths_paste_carries_the_source_columns_and_leaves_the_cells_alone() {
        session_new();
        session_set_cell(0, 0, 0, "wide").unwrap();
        session_set_col_width(0, 0, 300).unwrap();
        let source = session_col_width(0, 0);
        assert!(source > 0.0, "the source column has an explicit width");

        session_set_cell(0, 0, 4, "keep me").unwrap();
        let before = session_col_width(0, 4);
        assert_ne!(
            before, source,
            "the destination starts at a different width"
        );

        session_clip_copy(0, 0, 0, 0, 0, false);
        session_clip_paste_mode(0, 0, 4, "widths").unwrap();

        assert_eq!(
            session_col_width(0, 4),
            source,
            "the column width did not travel"
        );
        assert_eq!(
            super::session_cell_input(0, 0, 4),
            "keep me",
            "a widths paste overwrote the destination's contents"
        );
    }

    #[test]
    fn an_ordinary_paste_does_not_reshape_the_sheet_it_lands_in() {
        session_new();
        session_set_cell(0, 0, 0, "wide").unwrap();
        session_set_col_width(0, 0, 300).unwrap();
        let before = session_col_width(0, 4);

        session_clip_copy(0, 0, 0, 0, 0, false);
        session_clip_paste_mode(0, 0, 4, "all").unwrap();

        assert_eq!(
            session_col_width(0, 4),
            before,
            "a plain paste moved a column the person did not ask it to"
        );
    }

    #[test]
    fn a_source_column_with_no_explicit_width_carries_nothing() {
        session_new();
        session_set_cell(0, 0, 0, "plain").unwrap();
        session_set_col_width(0, 4, 300).unwrap();
        let destination = session_col_width(0, 4);

        session_clip_copy(0, 0, 0, 0, 0, false);
        session_clip_paste_mode(0, 0, 4, "widths").unwrap();

        assert_eq!(
            session_col_width(0, 4),
            destination,
            "a default-width source overwrote a destination that had been set"
        );
    }
}

pub(crate) fn guard_protected(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    if protection_blocks(sheet, r0, c0, r1, c1) {
        return Err(JsError::new(
            "this sheet is protected — unprotect it to change locked cells",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod column_stats_tests {
    use super::{
        StatsLimits, column_stats, session_column_stats, session_new, session_set_cell,
        with_session,
    };
    use serde_json::Value;

    fn stats(r0: u32, c0: u32, r1: u32, c1: u32) -> Value {
        let json = session_column_stats(0, r0, c0, r1, c1);
        serde_json::from_str(&json).unwrap_or_else(|why| panic!("not JSON ({why}): {json}"))
    }

    fn set(row: u32, input: &str) {
        session_set_cell(0, row, 0, input).unwrap();
    }

    #[test]
    fn the_json_shape_is_what_the_host_reads() {
        session_new();
        set(0, "10");
        set(1, "'007");
        set(3, "20");
        assert_eq!(
            session_column_stats(0, 0, 0, 3, 0),
            concat!(
                r#"{"rows":4,"cols":1,"cells":4,"count":3,"empty":1,"unique":3,"#,
                r#""uniqueExact":true,"truncated":false,"#,
                r#""types":{"number":2,"date":0,"text":1,"numberAsText":1,"#,
                r#""boolean":0,"error":0,"formula":0},"errors":{},"#,
                r#""numeric":{"count":2,"sum":30.0,"avg":15.0,"median":15.0,"#,
                r#""min":10.0,"max":20.0,"stdev":7.0710678118654755,"stdevp":5.0},"#,
                r#""frequency":[{"value":"10","type":"number","count":1},"#,
                r#"{"value":"20","type":"number","count":1},"#,
                r#"{"value":"007","type":"text","count":1}],"#,
                r#""frequencyOther":{"values":0,"count":0}}"#,
            )
        );
    }

    #[test]
    fn blanks_are_counted_apart_and_never_average_as_zero() {
        session_new();
        set(0, "10");
        set(2, "20");

        let v = stats(0, 0, 4, 0);
        assert_eq!(v["rows"], 5);
        assert_eq!(v["cells"], 5);
        assert_eq!(v["count"], 2, "non-empty cells");
        assert_eq!(v["empty"], 3);
        assert_eq!(v["unique"], 2);
        assert_eq!(v["numeric"]["count"], 2);
        assert_eq!(v["numeric"]["sum"], 30.0);
        assert_eq!(
            v["numeric"]["avg"], 15.0,
            "three blanks would drag this to 6"
        );
        assert_eq!(v["numeric"]["median"], 15.0);
    }

    #[test]
    fn a_number_stored_as_text_is_text_and_stays_out_of_the_average() {
        session_new();
        set(0, "10");
        set(1, "'007");
        set(2, "20");

        let v = stats(0, 0, 2, 0);
        assert_eq!(v["count"], 3);
        assert_eq!(v["types"]["number"], 2);
        assert_eq!(v["types"]["text"], 1);
        assert_eq!(
            v["types"]["numberAsText"], 1,
            "the text that looks numeric is named, not silently coerced"
        );
        assert_eq!(v["numeric"]["count"], 2);
        assert_eq!(v["numeric"]["sum"], 30.0, "coercion would make this 37");
        assert_eq!(v["numeric"]["avg"], 15.0);
    }

    #[test]
    fn errors_are_counted_and_are_not_numbers() {
        session_new();
        set(0, "10");
        set(1, "=1/0");
        set(2, "20");

        let v = stats(0, 0, 2, 0);
        assert_eq!(v["count"], 3, "the error cell is not empty");
        assert_eq!(v["types"]["error"], 1);
        assert_eq!(v["errors"]["#DIV/0!"], 1, "broken down by token");
        assert_eq!(v["types"]["formula"], 1);
        assert_eq!(v["numeric"]["count"], 2, "an error is not a number");
        assert_eq!(v["numeric"]["avg"], 15.0);
    }

    #[test]
    fn dates_and_booleans_are_split_out_of_the_type_distribution() {
        session_new();
        set(0, "2024-01-15");
        set(1, "2024-01-16");
        set(2, "=1>0");
        set(3, "5");

        let v = stats(0, 0, 3, 0);
        assert_eq!(v["types"]["date"], 2);
        assert_eq!(v["types"]["boolean"], 1);
        assert_eq!(v["types"]["number"], 1);
        assert_eq!(
            v["numeric"]["count"], 3,
            "dates are numbers to the aggregate"
        );
        let rows = v["frequency"].as_array().expect("frequency rows");
        assert!(
            rows.iter()
                .any(|e| e["value"] == "2024-01-15" && e["type"] == "date"),
            "frequency shows the date, not its serial: {rows:?}"
        );
        assert!(
            rows.iter()
                .any(|e| e["value"] == "TRUE" && e["type"] == "boolean"),
            "{rows:?}"
        );
    }

    #[test]
    fn the_frequency_table_is_bounded_ordered_and_deterministic() {
        session_new();
        let counts = [12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 3, 1];
        let mut row = 0u32;
        for (i, n) in counts.iter().enumerate() {
            for _ in 0..*n {
                set(row, &format!("v{i:02}"));
                row += 1;
            }
        }
        let total: u32 = counts.iter().sum();
        assert_eq!(row, total);

        let json = session_column_stats(0, 0, 0, total - 1, 0);
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["count"], u64::from(total));
        assert_eq!(v["unique"], 12);
        assert_eq!(v["uniqueExact"], true);

        let rows = v["frequency"].as_array().expect("frequency rows");
        assert_eq!(rows.len(), 10, "top N, not every distinct value");
        assert_eq!(rows[0]["value"], "v00");
        assert_eq!(rows[0]["count"], 12);
        assert_eq!(rows[0]["type"], "text");
        assert_eq!(
            rows[9]["value"], "v09",
            "ties break by value, so the panel cannot flicker: {rows:?}"
        );
        assert_eq!(
            v["frequencyOther"]["values"], 2,
            "and what is not listed is still accounted for"
        );
        assert_eq!(v["frequencyOther"]["count"], 4);

        assert_eq!(
            json,
            session_column_stats(0, 0, 0, total - 1, 0),
            "two runs over the same data must agree byte for byte"
        );
    }

    #[test]
    fn median_min_max_and_deviation() {
        session_new();
        for (i, n) in [9, 5, 4, 4, 2, 7, 4, 5].iter().enumerate() {
            set(i as u32, &n.to_string());
        }

        let v = stats(0, 0, 7, 0);
        assert_eq!(v["numeric"]["count"], 8);
        assert_eq!(v["numeric"]["avg"], 5.0);
        assert_eq!(v["numeric"]["median"], 4.5, "sorted: 2 4 4 4 | 5 5 7 9");
        assert_eq!(v["numeric"]["min"], 2.0);
        assert_eq!(v["numeric"]["max"], 9.0);
        assert_eq!(v["numeric"]["stdevp"], 2.0);
        let sample = v["numeric"]["stdev"].as_f64().expect("sample stdev");
        assert!(
            (sample - (32.0f64 / 7.0).sqrt()).abs() < 1e-12,
            "sample (n-1) deviation, as Excel's STDEV.S: {sample}"
        );
    }

    #[test]
    fn the_scan_and_the_distinct_set_are_both_bounded() {
        session_new();
        for i in 0..20u32 {
            set(i, &format!("id{i:02}"));
        }
        let tiny = StatsLimits {
            scan: 5,
            distinct: 3,
            key_bytes: 1 << 20,
            top: 2,
        };
        let s = with_session(|w| column_stats(w.workbook(), 0, 0, 0, 19, 0, tiny)).unwrap();

        assert!(
            s.truncated,
            "the scan budget stops the pass and is reported"
        );
        assert_eq!(s.count, 5, "only the budgeted cells are counted");
        assert_eq!(s.frequency.len(), 2, "top-N rows, not one per value");
        assert!(!s.unique_exact, "20 ids cannot be tracked in three slots");
        assert_eq!(s.unique, 3);
        assert_eq!(
            s.frequency_other.count, 3,
            "one tracked-but-unlisted value plus the two never tracked"
        );
    }

    #[test]
    fn only_the_selected_columns_are_counted() {
        session_new();
        set(0, "10");
        set(1, "20");
        for row in 0..2u32 {
            session_set_cell(0, row, 1, "999").unwrap();
        }

        let v = stats(0, 0, 1, 0);
        assert_eq!(v["cols"], 1);
        assert_eq!(v["count"], 2, "column B is not in the selection");
        assert_eq!(v["numeric"]["sum"], 30.0);
        assert_eq!(v["numeric"]["max"], 20.0);

        let both = stats(0, 0, 1, 1);
        assert_eq!(both["cols"], 2);
        assert_eq!(both["cells"], 4);
        assert_eq!(both["count"], 4);
        assert_eq!(both["numeric"]["sum"], 2028.0);
    }

    #[test]
    fn a_non_finite_value_does_not_produce_unparseable_json() {
        use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet
            .cells
            .set(CellRef::new(0, 0), Cell::value(CellValue::Number(1.0)));
        sheet
            .cells
            .set(CellRef::new(1, 0), Cell::value(CellValue::Number(f64::NAN)));
        wb.sheets.push(sheet);

        let s = column_stats(&wb, 0, 0, 0, 1, 0, StatsLimits::default());
        let json = serde_json::to_string(&s).expect("serialises");
        let v: Value = serde_json::from_str(&json).expect("host can parse it");
        assert!(
            !json.contains(":NaN") && !json.contains(":inf"),
            "a bare non-finite token reached the wire: {json}"
        );
        assert_eq!(v["count"], 2, "the cell is still a value");
        assert_eq!(v["numeric"]["count"], 2);
        assert_eq!(
            v["numeric"]["sum"],
            Value::Null,
            "no answer, said in the only way JSON can say it"
        );
    }

    #[test]
    fn a_whole_column_selection_walks_the_data_not_the_address_space() {
        session_new();
        set(0, "1");
        set(9, "2");
        set(999, "3");

        let started = std::time::Instant::now();
        let v = stats(0, 0, crate::sheets::model::GRID_MAX_ROW, 0);
        let elapsed = started.elapsed();

        assert_eq!(v["rows"], 1_048_576);
        assert_eq!(v["count"], 3);
        assert_eq!(v["empty"], 1_048_573);
        assert_eq!(v["truncated"], false);
        assert_eq!(v["numeric"]["sum"], 6.0);
        assert!(
            elapsed < std::time::Duration::from_millis(250),
            "A:A took {elapsed:?} — that is a rectangle scan, not a data scan"
        );
    }
}

#[cfg(test)]
mod typed_validation_tests {
    use super::{session_new, session_set_validation, session_validation_error};

    fn rule(kind: &str, op: &str, f1: &str, f2: &str) {
        session_new();
        session_set_validation(0, 0, 0, 9, 0, kind, op, f1, f2, true, "").unwrap();
    }

    fn accepted(input: &str) -> bool {
        session_validation_error(0, 0, 0, input).is_empty()
    }

    #[test]
    fn a_percent_is_judged_as_the_fraction_it_stores() {
        rule("decimal", "between", "0", "1");
        assert!(accepted("50%"), "50% is 0.5, inside 0..1");
        assert!(accepted("0.5"));
        assert!(!accepted("150%"), "150% is 1.5, outside it");
        assert!(!accepted("abc"), "text is still not a number");
    }

    #[test]
    fn currency_and_thousands_separators_are_judged_as_numbers() {
        rule("whole", "between", "1000", "5000");
        assert!(accepted("1,200"));
        assert!(accepted("$1,200"));
        assert!(!accepted("(1,200)"), "(1,200) is -1200, below the bound");
        assert!(
            !accepted("$1,200.50"),
            "a whole-number rule refuses a fraction"
        );
    }

    #[test]
    fn a_date_is_judged_against_a_date_rule() {
        rule("date", "between", "1/1/2026", "12/31/2026");
        assert!(accepted("3/15/2026"));
        assert!(accepted("2026-06-30"), "an ISO date is a date too");
        assert!(!accepted("3/15/2027"), "outside the year");
        assert!(!accepted("someday"));
    }
}

#[cfg(test)]
mod dialog_unit_tests {
    use super::{
        session_col_width_chars, session_new, session_range_protection, session_row_height_points,
        session_set_cell, session_set_cell_protection, session_set_col_width_chars_range,
        session_set_row_height_points_range,
    };

    #[test]
    fn the_size_dialogs_read_and_write_excels_units() {
        session_new();
        assert_eq!(session_col_width_chars(0, 0), 8.43);
        assert_eq!(session_row_height_points(0, 0), 15.0);
        session_set_col_width_chars_range(0, 0, 1, 20.0).unwrap();
        assert_eq!(session_col_width_chars(0, 1), 20.0);
        session_set_col_width_chars_range(0, 0, 0, 8.43).unwrap();
        assert_eq!(session_col_width_chars(0, 0), 8.43);
        session_set_row_height_points_range(0, 2, 2, 30.0).unwrap();
        assert_eq!(session_row_height_points(0, 2), 30.0);
    }

    #[test]
    fn range_protection_reports_a_mixed_selection_as_null() {
        session_new();
        assert_eq!(
            session_range_protection(0, 0, 0, 9, 9),
            r#"{"locked":true,"hidden":false}"#
        );
        session_set_cell(0, 0, 0, "x").unwrap();
        session_set_cell_protection(0, 0, 0, 0, 0, "locked", false).unwrap();
        assert_eq!(
            session_range_protection(0, 0, 0, 0, 0),
            r#"{"locked":false,"hidden":false}"#
        );
        assert_eq!(
            session_range_protection(0, 0, 0, 1, 0),
            r#"{"locked":null,"hidden":false}"#
        );
        session_set_cell_protection(0, 0, 0, 1, 0, "hidden", true).unwrap();
        assert_eq!(
            session_range_protection(0, 0, 0, 1, 0),
            r#"{"locked":null,"hidden":true}"#
        );
    }
}
