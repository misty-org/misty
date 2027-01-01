use super::*;

#[wasm_bindgen]
pub fn session_clear_time_budget() {
    TIME_BUDGET_MS.with(|b| b.set(None));
}

pub(crate) fn budget_token() -> impl crate::sheets::model::Cancel {
    let deadline = TIME_BUDGET_MS
        .with(std::cell::Cell::get)
        .map(|ms| performance_now() + ms);
    move || deadline.is_some_and(|at| performance_now() > at)
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[wasm_bindgen]
pub fn session_read_only() -> bool {
    with_session(|s| s.is_read_only()).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_set_read_only(on: bool) {
    crate::sheets::wasm::HOST_READ_ONLY.with(|c| c.set(on));
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.config_mut().read_only = on;
        }
    });
}

#[wasm_bindgen]
pub fn session_calculation_mode() -> String {
    with_session(|s| s.calculation_mode().token().to_owned()).unwrap_or_else(|| "auto".to_owned())
}

#[wasm_bindgen]
pub fn session_set_calculation_mode(mode: &str) {
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.set_calculation_mode(crate::sheets::sdk::CalculationMode::from_token(mode));
        }
    });
}

#[wasm_bindgen]
pub fn session_needs_recalculation() -> bool {
    with_session(|s| s.needs_recalculation()).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_recalculate() -> String {
    let cancel = budget_token();
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(session) = guard.as_mut() else {
            return "none".to_owned();
        };
        match session.recalculate_cancellable(&cancel) {
            Recalculated::Fully => "full",
            Recalculated::Cancelled => "cancelled",
            Recalculated::OverBudget => "over-budget",
        }
        .to_owned()
    })
}

#[wasm_bindgen]
pub fn session_chart_frames(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = sh
            .charts
            .iter()
            .map(|ch| {
                format!(
                    "{{\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{},\
                     \"fx\":{},\"fy\":{},\"tx\":{},\"ty\":{}}}",
                    ch.anchor.start.row,
                    ch.anchor.start.col,
                    ch.anchor.end.row,
                    ch.anchor.end.col,
                    ch.from_offset.x,
                    ch.from_offset.y,
                    ch.to_offset.x,
                    ch.to_offset.y,
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[cfg(test)]
mod chart_frame_payload {
    use super::*;
    use crate::sheets::model::{
        Cell, CellRange, CellRef, CellValue, ChartKind, ChartSeries, ChartView, Emu, Id, Sheet,
        SheetId, Workbook,
    };

    fn book(rows: u32, series: u32) -> Workbook {
        let mut workbook = Workbook::new(Id::from_parts(0x5742, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(0x5348, 1)), "Sheet1");
        for r in 0..rows {
            let label = workbook.strings.intern(&format!("Label {r}"));
            sheet.cells.set(
                CellRef::new(r, 0),
                Cell::value(CellValue::SharedString(label)),
            );
            for c in 0..series {
                sheet.cells.set(
                    CellRef::new(r, c + 1),
                    Cell::value(CellValue::Number(f64::from(r) + f64::from(c) / 8.0)),
                );
            }
        }
        let col = |c: u32| char::from(b'B' + u8::try_from(c).unwrap());
        sheet.charts.push(ChartView {
            id: 1,
            anchor: CellRange::new(CellRef::new(0, 8), CellRef::new(20, 16)),
            from_offset: Emu { x: 0, y: 0 },
            to_offset: Emu { x: 0, y: 0 },
            grouping: None,
            kind: ChartKind::Line,
            title: "Revenue".to_owned(),
            series: (0..series)
                .map(|c| ChartSeries {
                    name: format!("S{c}"),
                    categories: Some(format!("Sheet1!$A$1:$A${rows}")),
                    values: format!("Sheet1!${0}$1:${0}${rows}", col(c)),
                    ..ChartSeries::default()
                })
                .collect(),
            legend: Some("r".to_owned()),
            x_title: String::new(),
            y_title: String::new(),
            part: None,
        });
        workbook.sheets.push(sheet);
        workbook
    }

    fn empty_book_naming_whole_columns(series: u32) -> Workbook {
        let mut workbook = Workbook::new(Id::from_parts(0x5742, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(0x5348, 1)), "Sheet1");
        let col = |c: u32| char::from(b'B' + u8::try_from(c).unwrap());
        sheet.charts.push(ChartView {
            id: 1,
            anchor: CellRange::new(CellRef::new(0, 8), CellRef::new(20, 16)),
            from_offset: Emu { x: 0, y: 0 },
            to_offset: Emu { x: 0, y: 0 },
            grouping: None,
            kind: ChartKind::Line,
            title: "Revenue".to_owned(),
            series: (0..series)
                .map(|c| ChartSeries {
                    name: format!("S{c}"),
                    categories: Some("Sheet1!$A$1:$A$1048576".to_owned()),
                    values: format!("Sheet1!${0}$1:${0}$1048576", col(c)),
                    ..ChartSeries::default()
                })
                .collect(),
            legend: Some("r".to_owned()),
            x_title: String::new(),
            y_title: String::new(),
            part: None,
        });
        workbook.sheets.push(sheet);
        workbook
    }

    #[test]
    fn a_frame_pays_for_the_anchor_not_for_the_data() {
        set_session(WorkbookSession::from_workbook(book(10_000, 6)));
        let with_data = session_chart_frames(0);

        set_session(WorkbookSession::from_workbook(
            empty_book_naming_whole_columns(6),
        ));
        let naming_the_grid = session_chart_frames(0);

        assert_eq!(
            with_data,
            naming_the_grid,
            "the frame payload changed with the data the series name, so the host is \
             paying per point for a rectangle: {} bytes against {} bytes",
            with_data.len(),
            naming_the_grid.len(),
        );
    }

    #[test]
    fn the_frame_payload_is_the_anchor_and_the_offsets() {
        set_session(WorkbookSession::from_workbook(book(10_000, 6)));
        assert_eq!(
            session_chart_frames(0),
            r#"[{"r0":0,"c0":8,"r1":20,"c1":16,"fx":0,"fy":0,"tx":0,"ty":0}]"#,
        );
    }

    #[test]
    fn no_charts_is_an_empty_list() {
        set_session(WorkbookSession::from_workbook(book(4, 1)));
        assert_eq!(session_chart_frames(7), "[]");
    }
}

#[wasm_bindgen]
pub fn session_set_volatile(now: f64, seed: f64) {
    if now.is_finite() && seed.is_finite() && seed >= 0.0 {
        crate::sheets::wasm::VOLATILE.with(|v| v.set((now, seed as u64)));
    }
    let _ = with_session_mut(|s| {
        let current = s.config().environment;
        let now = if now.is_finite() { now } else { current.now };
        let seed = if seed.is_finite() && seed >= 0.0 {
            seed as u64
        } else {
            current.seed
        };
        s.stage_environment(crate::sheets::sdk::Environment { now, seed });
        Ok(())
    });
}

#[wasm_bindgen]
pub fn session_goal_seek(
    sheet: usize,
    set_row: u32,
    set_col: u32,
    target: f64,
    change_row: u32,
    change_col: u32,
) -> Result<String, JsError> {
    if !target.is_finite() {
        return Err(JsError::new("Invalid value."));
    }
    with_session(|s| {
        let set_at = CellRef::new(set_row, set_col);
        let r = s
            .goal_seek(
                sheet,
                set_at,
                target,
                CellRef::new(change_row, change_col),
                crate::sheets::sdk::GoalSeekOptions::default(),
            )
            .map_err(|e| JsError::new(&e.to_string()))?;
        let wb = s.workbook();
        let style = wb
            .sheets
            .get(sheet)
            .and_then(|sh| sh.cells.get(set_at))
            .and_then(|c| c.style);
        let display = if r.value.is_finite() {
            display_text(
                wb,
                &Cell {
                    value: CellValue::Number(r.value),
                    style,
                    ..Cell::default()
                },
            )
        } else {
            String::new()
        };
        let num = |x: f64| {
            if x.is_finite() {
                format!("{x}")
            } else {
                "null".to_owned()
            }
        };
        Ok(format!(
            "{{\"found\":{},\"input\":{},\"inputText\":{},\"value\":{},\"display\":{},\"iterations\":{}}}",
            r.found,
            num(r.input),
            json_string(&format!("{}", r.input)),
            num(r.value),
            json_string(&display),
            r.iterations
        ))
    })
    .unwrap_or_else(|| Err(JsError::new("no session")))
}

#[cfg(test)]
mod read_only_is_the_hosts {
    use super::*;

    #[test]
    fn a_new_session_keeps_the_hosts_read_only() {
        crate::sheets::wasm::io::session_new();
        session_set_read_only(true);
        assert!(session_read_only());
        crate::sheets::wasm::io::session_new();
        assert!(session_read_only(), "a new session came up editable");
        session_set_read_only(false);
        crate::sheets::wasm::io::session_new();
        assert!(!session_read_only(), "releasing read-only must also carry");
    }
}
