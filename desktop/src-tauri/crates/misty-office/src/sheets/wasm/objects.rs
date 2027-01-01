use super::*;

#[wasm_bindgen]
pub fn session_chart_items(
    sheet: usize,
    index: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Result<String, JsError> {
    with_session(|s| {
        let workbook = s.workbook();
        let Some(chart) = workbook
            .sheets
            .get(sheet)
            .and_then(|sh| sh.charts.get(index))
        else {
            return Ok(String::from(r#"{"items":[]}"#));
        };
        let mut list = crate::sheets::layout::DisplayList::new();
        crate::sheets::layout::chart::push_chart(
            &mut list,
            workbook,
            sheet,
            chart,
            crate::sheets::layout::Rect {
                x: i64::from(x),
                y: i64::from(y),
                w: i64::from(w),
                h: i64::from(h),
            },
        );
        serde_json::to_string(&list).map_err(|why| JsError::new(&format!("chart items: {why}")))
    })
    .unwrap_or_else(|| Ok(String::from(r#"{"items":[]}"#)))
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChartWire {
    #[serde(default)]
    index: usize,
    #[serde(default)]
    id: u32,
    kind: String,
    #[serde(default)]
    title: String,
    anchor: [u32; 4],
    #[serde(default)]
    series: Vec<SeriesWire>,
    #[serde(default)]
    legend: Option<String>,
    #[serde(default)]
    from_offset: [i64; 2],
    #[serde(default)]
    to_offset: [i64; 2],
    #[serde(default)]
    x_title: String,
    #[serde(default)]
    y_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    grouping: Option<String>,
    #[serde(default)]
    imported: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SeriesWire {
    #[serde(default)]
    name: String,
    #[serde(default)]
    categories: Option<String>,
    values: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secondary_axis: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    data_labels: Option<bool>,
}

pub(crate) fn chart_kind_token(kind: ChartKind) -> &'static str {
    match kind {
        ChartKind::Bar => "bar",
        ChartKind::Column => "column",
        ChartKind::Line => "line",
        ChartKind::Area => "area",
        ChartKind::Pie => "pie",
        ChartKind::Doughnut => "doughnut",
        ChartKind::Scatter => "scatter",
        ChartKind::Unsupported => "unsupported",
    }
}

pub(crate) fn chart_kind_from(token: &str) -> ChartKind {
    match token {
        "bar" => ChartKind::Bar,
        "line" => ChartKind::Line,
        "area" => ChartKind::Area,
        "pie" => ChartKind::Pie,
        "doughnut" => ChartKind::Doughnut,
        "scatter" => ChartKind::Scatter,
        _ => ChartKind::Column,
    }
}

fn merged_series(
    wire: Vec<SeriesWire>,
    previous: &[crate::sheets::model::ChartSeries],
) -> Vec<crate::sheets::model::ChartSeries> {
    wire.into_iter()
        .enumerate()
        .map(|(i, s)| {
            let was = previous.get(i);
            crate::sheets::model::ChartSeries {
                name: s.name,
                categories: s.categories.filter(|c| !c.trim().is_empty()),
                values: s.values,
                kind: match s.kind.as_deref() {
                    Some("") => None,
                    Some(token) => Some(chart_kind_from(token)),
                    None => was.and_then(|w| w.kind),
                },
                secondary_axis: s
                    .secondary_axis
                    .unwrap_or_else(|| was.is_some_and(|w| w.secondary_axis)),
                data_labels: s
                    .data_labels
                    .unwrap_or_else(|| was.is_some_and(|w| w.data_labels)),
            }
        })
        .collect()
}

pub(crate) fn chart_grouping_from(token: &str) -> Option<crate::sheets::model::ChartGrouping> {
    use crate::sheets::model::ChartGrouping as G;
    match token {
        "clustered" => Some(G::Clustered),
        "stacked" => Some(G::Stacked),
        "percentStacked" => Some(G::PercentStacked),
        "standard" => Some(G::Standard),
        _ => None,
    }
}

pub(crate) fn chart_to_wire(chart: &ChartView, index: usize) -> ChartWire {
    ChartWire {
        id: chart.id,
        index,
        kind: chart_kind_token(chart.kind).to_owned(),
        title: chart.title.clone(),
        anchor: [
            chart.anchor.start.row,
            chart.anchor.start.col,
            chart.anchor.end.row,
            chart.anchor.end.col,
        ],
        series: chart
            .series
            .iter()
            .map(|s| SeriesWire {
                name: s.name.clone(),
                categories: s.categories.clone(),
                values: s.values.clone(),
                kind: s.kind.map(|k| chart_kind_token(k).to_owned()),
                secondary_axis: Some(s.secondary_axis),
                data_labels: Some(s.data_labels),
            })
            .collect(),
        legend: chart.legend.clone(),
        from_offset: [chart.from_offset.x, chart.from_offset.y],
        to_offset: [chart.to_offset.x, chart.to_offset.y],
        x_title: chart.x_title.clone(),
        y_title: chart.y_title.clone(),
        grouping: chart.grouping.map(|g| g.as_str().to_owned()),
        imported: chart.part.is_some(),
    }
}

#[wasm_bindgen]
pub fn session_reply_comment(
    sheet: usize,
    row: u32,
    col: u32,
    text: &str,
    author: &str,
    created: &str,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if let Some(thread) = data
            .comments
            .iter_mut()
            .find(|c| c.at.row == row && c.at.col == col)
        {
            thread.replies.push(CommentReply {
                text: text.to_owned(),
                author: (!author.is_empty()).then(|| author.to_owned()),
                created: (!created.is_empty()).then(|| created.to_owned()),
            });
        }
    })
}

#[wasm_bindgen]
pub fn session_resolve_comment(
    sheet: usize,
    row: u32,
    col: u32,
    resolved: bool,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        if let Some(thread) = data
            .comments
            .iter_mut()
            .find(|c| c.at.row == row && c.at.col == col)
        {
            thread.resolved = resolved;
        }
    })
}

#[wasm_bindgen]
pub fn session_set_hyperlink(
    sheet: usize,
    row: u32,
    col: u32,
    target: &str,
    location: &str,
    tooltip: &str,
    display: &str,
) -> Result<(), JsError> {
    let target = target.trim().to_owned();
    let location = location.trim().to_owned();
    let tooltip = tooltip.trim().to_owned();
    let display = display.trim().to_owned();
    edit_sheet_metadata(sheet, move |_, data| {
        data.hyperlinks
            .retain(|h| !(h.range.start.row == row && h.range.start.col == col));
        if target.is_empty() && location.is_empty() {
            return;
        }
        data.hyperlinks.push(Hyperlink {
            range: CellRange::new(CellRef::new(row, col), CellRef::new(row, col)),
            target: (!target.is_empty()).then_some(target),
            location: (!location.is_empty()).then_some(location),
            tooltip: (!tooltip.is_empty()).then_some(tooltip),
            display: (!display.is_empty()).then_some(display),
        });
    })
}

#[wasm_bindgen]
pub fn session_hyperlink_at(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let field = |v: Option<&str>| v.map_or("null".to_owned(), json_string);
        let wb = s.workbook();
        let stored = wb.sheets.get(sheet).and_then(|sh| {
            sh.hyperlinks.iter().find(|h| {
                row >= h.range.start.row
                    && row <= h.range.end.row
                    && col >= h.range.start.col
                    && col <= h.range.end.col
            })
        });
        if let Some(link) = stored {
            return format!(
                "{{\"target\":{},\"location\":{},\"tooltip\":{},\"display\":{},\"formula\":false}}",
                field(link.target.as_deref()),
                field(link.location.as_deref()),
                field(link.tooltip.as_deref()),
                field(link.display.as_deref()),
            );
        }
        let mut ev = crate::sheets::eval::Evaluator::new(wb);
        let Some(target) = ev.hyperlink_target(sheet, CellRef::new(row, col)) else {
            return "null".to_owned();
        };
        let target = target.trim();
        let (target, location) = match target.strip_prefix('#') {
            Some(place) => (None, Some(place)),
            None => (Some(target), None),
        };
        format!(
            "{{\"target\":{},\"location\":{},\"tooltip\":null,\"display\":null,\"formula\":true}}",
            field(target),
            field(location),
        )
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_resolve_location(sheet: usize, text: &str) -> String {
    with_session(|s| {
        crate::sheets::eval::links::resolve_location(s.workbook(), sheet, text).map_or_else(
            || "null".to_owned(),
            |p| {
                format!(
                    "{{\"sheet\":{},\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{}}}",
                    p.sheet, p.r0, p.c0, p.r1, p.c1
                )
            },
        )
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_hyperlink_cells(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let mut seen = std::collections::BTreeSet::new();
        for link in &sh.hyperlinks {
            for r in link.range.start.row.max(r0)..=link.range.end.row.min(r1) {
                for c in link.range.start.col.max(c0)..=link.range.end.col.min(c1) {
                    seen.insert((r, c));
                }
            }
        }
        for (at, cell) in sh.cells.row_band(r0, r1) {
            if at.col < c0 || at.col > c1 {
                continue;
            }
            let is_link = cell
                .formula
                .and_then(|h| wb.formula(h))
                .and_then(crate::sheets::eval::links::hyperlink_call)
                .is_some();
            if is_link {
                seen.insert((at.row, at.col));
            }
        }
        let items: Vec<String> = seen
            .into_iter()
            .map(|(r, c)| format!("{{\"r\":{r},\"c\":{c}}}"))
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_block_bounds(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "null".to_owned();
        };
        let filled = |r: u32, c: u32| {
            sh.cells
                .get(CellRef::new(r, c))
                .is_some_and(|cell| !cell.value.is_empty() || cell.formula.is_some())
        };
        if !filled(row, col) {
            return "null".to_owned();
        }
        let (r0, c0, r1, c1) = current_region(filled, row, col);
        format!("{{\"r0\":{r0},\"c0\":{c0},\"r1\":{r1},\"c1\":{c1}}}")
    })
    .unwrap_or_else(|| "null".to_owned())
}

pub(crate) fn current_region(
    filled: impl Fn(u32, u32) -> bool,
    row: u32,
    col: u32,
) -> (u32, u32, u32, u32) {
    const LAST_ROW: u32 = 1_048_575;
    const LAST_COL: u32 = 16_383;
    let (mut r0, mut r1, mut c0, mut c1) = (row, row, col, col);
    let cols = |c0: u32, c1: u32| c0.saturating_sub(1)..=(c1 + 1).min(LAST_COL);
    let rows = |r0: u32, r1: u32| r0.saturating_sub(1)..=(r1 + 1).min(LAST_ROW);
    loop {
        let before = (r0, r1, c0, c1);
        while r0 > 0 && cols(c0, c1).any(|c| filled(r0 - 1, c)) {
            r0 -= 1;
        }
        while r1 < LAST_ROW && cols(c0, c1).any(|c| filled(r1 + 1, c)) {
            r1 += 1;
        }
        while c0 > 0 && rows(r0, r1).any(|r| filled(r, c0 - 1)) {
            c0 -= 1;
        }
        while c1 < LAST_COL && rows(r0, r1).any(|r| filled(r, c1 + 1)) {
            c1 += 1;
        }
        if (r0, r1, c0, c1) == before {
            break;
        }
    }
    (r0, c0, r1, c1)
}

#[wasm_bindgen]
#[must_use]
pub fn sheet_name_quoted(name: &str) -> String {
    quote_sheet(name)
}

pub(crate) fn quote_sheet(name: &str) -> String {
    let probe = crate::sheets::formula::CellReference {
        sheet: Some(name.to_owned()),
        col: 0,
        row: 0,
        col_absolute: false,
        row_absolute: false,
        row_implicit: false,
        col_implicit: false,
    };
    let printed = probe.to_string();
    match printed.rsplit_once('!') {
        Some((sheet, _)) => sheet.to_owned(),
        None => format!("'{}'", name.replace('\'', "''")),
    }
}

pub(crate) fn abs_ref(sheet_name: &str, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    format!(
        "{}!${}${}:${}${}",
        quote_sheet(sheet_name),
        crate::sheets::formula::column_to_letters(c0),
        r0 + 1,
        crate::sheets::formula::column_to_letters(c1),
        r1 + 1
    )
}

#[wasm_bindgen]
pub fn session_create_chart(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    kind: &str,
) -> Result<usize, JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    let kind = chart_kind_from(kind);
    let built = with_session(|s| {
        let sh = s.workbook().sheets.get(sheet)?;
        let name = sh.name.clone();
        let text_at = |r: u32, c: u32| -> Option<String> {
            let cell = sh.cells.get(CellRef::new(r, c))?;
            match cell.value {
                CellValue::SharedString(_) | CellValue::InlineString(_) => {
                    Some(value_text(s.workbook(), &cell.value))
                }
                _ => None,
            }
        };
        let has_headers = rr1 > rr0
            && (cc0..=cc1).any(|c| text_at(rr0, c).is_some())
            && (cc0..=cc1).any(|c| text_at(rr0 + 1, c).is_none());
        let label_col = (cc1 > cc0
            && text_at(if has_headers { rr0 + 1 } else { rr0 }, cc0).is_some())
        .then_some(cc0);

        let first_data_row = if has_headers { rr0 + 1 } else { rr0 };
        let categories = label_col
            .map(|c| abs_ref(&name, first_data_row, c, rr1, c))
            .filter(|_| kind != ChartKind::Scatter || cc1 > cc0);

        let mut series = Vec::new();
        for c in cc0..=cc1 {
            if Some(c) == label_col {
                continue;
            }
            series.push(crate::sheets::model::ChartSeries {
                name: if has_headers {
                    text_at(rr0, c).unwrap_or_default()
                } else {
                    String::new()
                },
                categories: categories.clone(),
                values: abs_ref(&name, first_data_row, c, rr1, c),
                ..crate::sheets::model::ChartSeries::default()
            });
        }
        Some((series, sh.charts.len()))
    })
    .flatten()
    .ok_or_else(|| JsError::new("no such sheet"))?;
    let (series, index) = built;
    if series.is_empty() {
        return Err(JsError::new("select at least one column of values"));
    }

    let anchor = CellRange::new(CellRef::new(rr0, cc1 + 2), CellRef::new(rr0 + 14, cc1 + 9));
    let mut chart = ChartView::new(anchor, kind);
    if series.len() > 1 {
        chart.legend = Some("r".to_owned());
    }
    chart.series = series;
    edit_sheet_metadata(sheet, move |sh, data| {
        chart.id = sh.next_chart_id();
        data.charts.push(chart);
    })?;
    Ok(index)
}

fn retunable_in_place(
    chart: &crate::sheets::model::ChartView,
    kind: crate::sheets::model::ChartKind,
    title: &str,
    legend: Option<&str>,
    x_title: &str,
    y_title: &str,
) -> bool {
    chart.kind == kind
        && chart.title == title
        && chart.legend.as_deref() == legend
        && chart.x_title == x_title
        && chart.y_title == y_title
}

#[wasm_bindgen]
pub fn session_set_chart(sheet: usize, index: usize, json: &str) -> Result<String, JsError> {
    let wire: ChartWire =
        serde_json::from_str(json).map_err(|e| JsError::new(&format!("bad chart: {e}")))?;
    let mut dropped = String::new();
    edit_sheet_metadata(sheet, |_, data| {
        let Some(chart) = data.charts.get_mut(index) else {
            return;
        };
        let kind_now = chart_kind_from(&wire.kind);
        let legend_now = wire.legend.clone().filter(|p| !p.is_empty());
        let retunable_only = retunable_in_place(
            chart,
            kind_now,
            &wire.title,
            legend_now.as_deref(),
            &wire.x_title,
            &wire.y_title,
        );

        chart.kind = kind_now;
        chart.title = wire.title;
        chart.anchor = CellRange::new(
            CellRef::new(wire.anchor[0], wire.anchor[1]),
            CellRef::new(wire.anchor[2], wire.anchor[3]),
        );
        if let Some(stated) = wire.grouping.as_deref() {
            chart.grouping = chart_grouping_from(stated);
        }
        let previous = std::mem::take(&mut chart.series);
        chart.series = merged_series(wire.series, &previous);
        chart.legend = legend_now;
        chart.from_offset = crate::sheets::model::Emu {
            x: wire.from_offset[0],
            y: wire.from_offset[1],
        };
        chart.to_offset = crate::sheets::model::Emu {
            x: wire.to_offset[0],
            y: wire.to_offset[1],
        };
        chart.x_title = wire.x_title;
        chart.y_title = wire.y_title;
        if !retunable_only {
            dropped = chart.detach().unwrap_or_default();
        }
    })?;
    Ok(dropped)
}

#[wasm_bindgen]
pub fn session_delete_chart(sheet: usize, index: usize) -> Result<(), JsError> {
    let mut dropped = String::new();
    edit_sheet_metadata(sheet, |_, data| {
        if index < data.charts.len() {
            dropped = data.charts.remove(index).part.unwrap_or_default();
        }
    })?;
    let _ = dropped;
    Ok(())
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PivotWire {
    #[serde(default)]
    index: usize,
    name: String,
    source_sheet: usize,
    source: [u32; 4],
    anchor: [u32; 2],
    #[serde(default)]
    rows: Vec<AxisWire>,
    #[serde(default)]
    cols: Vec<AxisWire>,
    #[serde(default)]
    filters: Vec<FilterWire>,
    #[serde(default)]
    values: Vec<ValueWire>,
    #[serde(default = "yes")]
    row_grand_totals: bool,
    #[serde(default = "yes")]
    col_grand_totals: bool,
    #[serde(default)]
    style: String,
    #[serde(default)]
    output: Option<[u32; 4]>,
    #[serde(default)]
    imported: bool,
    #[serde(default)]
    fields: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AxisWire {
    field: u32,
    #[serde(default)]
    sort: String,
    #[serde(default = "yes")]
    subtotal: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FilterWire {
    field: u32,
    #[serde(default)]
    selected: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ValueWire {
    field: u32,
    #[serde(default)]
    aggregate: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    number_format: Option<String>,
}

pub(crate) fn yes() -> bool {
    true
}

pub(crate) fn sort_token(sort: PivotSort) -> &'static str {
    match sort {
        PivotSort::Ascending => "ascending",
        PivotSort::Descending => "descending",
        PivotSort::DataSource => "dataSource",
    }
}

pub(crate) fn sort_from(token: &str) -> PivotSort {
    match token {
        "descending" => PivotSort::Descending,
        "dataSource" => PivotSort::DataSource,
        _ => PivotSort::Ascending,
    }
}

pub(crate) fn pivot_to_wire(workbook: &Workbook, pivot: &PivotTable, index: usize) -> PivotWire {
    let rect = |r: CellRange| [r.start.row, r.start.col, r.end.row, r.end.col];
    PivotWire {
        index,
        name: pivot.name.clone(),
        source_sheet: workbook
            .sheets
            .iter()
            .position(|s| s.id == pivot.source_sheet)
            .unwrap_or(0),
        source: rect(pivot.source),
        anchor: [pivot.anchor.row, pivot.anchor.col],
        rows: pivot
            .rows
            .iter()
            .map(|f| AxisWire {
                field: f.source_column,
                sort: sort_token(f.sort).to_owned(),
                subtotal: f.subtotal,
            })
            .collect(),
        cols: pivot
            .cols
            .iter()
            .map(|f| AxisWire {
                field: f.source_column,
                sort: sort_token(f.sort).to_owned(),
                subtotal: f.subtotal,
            })
            .collect(),
        filters: pivot
            .filters
            .iter()
            .map(|f| FilterWire {
                field: f.source_column,
                selected: f.selected.clone(),
            })
            .collect(),
        values: pivot
            .values
            .iter()
            .map(|v| ValueWire {
                field: v.source_column,
                aggregate: v.aggregate.token().to_owned(),
                name: v.name.clone(),
                number_format: v.number_format.clone(),
            })
            .collect(),
        row_grand_totals: pivot.row_grand_totals,
        col_grand_totals: pivot.col_grand_totals,
        style: pivot.style.clone(),
        output: pivot.output.map(rect),
        imported: pivot.part.is_some(),
        fields: pivot_fields(workbook, pivot),
    }
}

#[wasm_bindgen]
pub fn session_pivots(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<PivotWire> = sh
            .pivots
            .iter()
            .enumerate()
            .map(|(i, p)| pivot_to_wire(s.workbook(), p, i))
            .collect();
        serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_owned())
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_pivot_at(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "null".to_owned();
        };
        let found = sh.pivots.iter().enumerate().find(|(_, p)| {
            p.output.is_some_and(|r| {
                row >= r.start.row && row <= r.end.row && col >= r.start.col && col <= r.end.col
            })
        });
        match found {
            Some((i, p)) => serde_json::to_string(&pivot_to_wire(s.workbook(), p, i))
                .unwrap_or_else(|_| "null".to_owned()),
            None => "null".to_owned(),
        }
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_pivot_items(sheet: usize, index: usize, field: u32) -> String {
    with_session(|s| {
        let Some(p) = s
            .workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.pivots.get(index))
        else {
            return "[]".to_owned();
        };
        serde_json::to_string(&crate::sheets::eval::pivot::field_items(
            s.workbook(),
            p,
            field,
        ))
        .unwrap_or_else(|_| "[]".to_owned())
    })
    .unwrap_or_else(|| "[]".to_owned())
}

pub(crate) fn pivot_fields(workbook: &Workbook, pivot: &PivotTable) -> Vec<String> {
    crate::sheets::eval::pivot::field_names(workbook, pivot)
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_create_pivot(
    source_sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    dest: usize,
    row: u32,
    col: u32,
    name: &str,
) -> Result<usize, JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    if rr1 <= rr0 {
        return Err(JsError::new(
            "a pivot needs a header row and at least one row of data under it",
        ));
    }
    let (source_id, taken, next_id) = with_session(|s| {
        let id = s.workbook().sheets.get(source_sheet).map(|sh| sh.id);
        let names: Vec<String> = s
            .workbook()
            .sheets
            .iter()
            .flat_map(|sh| sh.pivots.iter().map(|p| p.name.to_ascii_lowercase()))
            .collect();
        let next = s
            .workbook()
            .sheets
            .iter()
            .flat_map(|sh| sh.pivots.iter().map(|p| p.id))
            .max()
            .unwrap_or(0)
            + 1;
        (id, names, next)
    })
    .ok_or_else(|| JsError::new("no session"))?;
    let source_id = source_id.ok_or_else(|| JsError::new("no such source sheet"))?;

    let base = {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            "PivotTable"
        } else {
            trimmed
        }
    };
    let mut unique = base.to_owned();
    let mut n = 1;
    while taken.contains(&unique.to_ascii_lowercase()) {
        n += 1;
        unique = format!("{base}{n}");
    }

    let pivot = PivotTable::new(
        next_id,
        unique,
        source_id,
        CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
        CellRef::new(row, col),
    );
    let mut index = 0;
    edit_sheet_metadata(dest, |_, data| {
        index = data.pivots.len();
        data.pivots.push(pivot);
    })?;
    Ok(index)
}

#[wasm_bindgen]
pub fn session_set_pivot(sheet: usize, index: usize, json: &str) -> Result<String, JsError> {
    let wire: PivotWire =
        serde_json::from_str(json).map_err(|e| JsError::new(&format!("bad pivot: {e}")))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let source_id = session
            .workbook()
            .sheets
            .get(wire.source_sheet)
            .map(|sh| sh.id)
            .ok_or_else(|| JsError::new("no such source sheet"))?;
        let existing = session
            .workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.pivots.get(index))
            .cloned()
            .ok_or_else(|| JsError::new("no such pivot"))?;

        let updated = PivotTable {
            id: existing.id,
            name: if wire.name.trim().is_empty() {
                existing.name.clone()
            } else {
                wire.name.trim().to_owned()
            },
            source_sheet: source_id,
            source: CellRange::new(
                CellRef::new(wire.source[0], wire.source[1]),
                CellRef::new(wire.source[2], wire.source[3]),
            ),
            anchor: CellRef::new(wire.anchor[0], wire.anchor[1]),
            rows: wire
                .rows
                .iter()
                .map(|f| PivotAxisField {
                    source_column: f.field,
                    sort: sort_from(&f.sort),
                    subtotal: f.subtotal,
                })
                .collect(),
            cols: wire
                .cols
                .iter()
                .map(|f| PivotAxisField {
                    source_column: f.field,
                    sort: sort_from(&f.sort),
                    subtotal: f.subtotal,
                })
                .collect(),
            filters: wire
                .filters
                .iter()
                .map(|f| PivotFilterField {
                    source_column: f.field,
                    selected: f.selected.clone(),
                })
                .collect(),
            values: wire
                .values
                .iter()
                .map(|v| PivotValueField {
                    source_column: v.field,
                    aggregate: PivotAggregate::from_token(&v.aggregate),
                    name: v.name.clone(),
                    number_format: v
                        .number_format
                        .clone()
                        .filter(|code| !code.trim().is_empty()),
                })
                .collect(),
            row_grand_totals: wire.row_grand_totals,
            col_grand_totals: wire.col_grand_totals,
            style: wire.style.clone(),
            output: existing.output,
            part: existing.part.clone(),
        };
        apply_pivot(session, sheet, index, updated)
    })
}

#[wasm_bindgen]
pub fn session_refresh_pivot(sheet: usize, index: usize) -> Result<String, JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let existing = session
            .workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| sh.pivots.get(index))
            .cloned()
            .ok_or_else(|| JsError::new("no such pivot"))?;
        apply_pivot(session, sheet, index, existing)
    })
}

pub(crate) fn apply_pivot(
    session: &mut WorkbookSession,
    sheet: usize,
    index: usize,
    updated: PivotTable,
) -> Result<String, JsError> {
    let Some(sh) = session.workbook().sheets.get(sheet).cloned() else {
        return Err(JsError::new("no such sheet"));
    };
    if updated.values.is_empty() {
        let mut data = SheetMetadata::capture(&sh);
        data.pivots[index] = updated;
        session
            .edit(EditOperation::set_sheet_metadata(sheet, data))
            .map_err(js)?;
        return Ok(String::new());
    }

    let previous = std::mem::replace(
        &mut session.workbook_mut().sheets[sheet].pivots[index],
        updated,
    );
    let planned = crate::sheets::eval::pivot::plan(session.workbook_mut(), sheet, index);
    let mut committed = std::mem::replace(
        &mut session.workbook_mut().sheets[sheet].pivots[index],
        previous,
    );
    let plan = match planned {
        Ok(plan) => plan,
        Err(e) => return Err(JsError::new(&e.to_string())),
    };
    committed.output = Some(plan.range);

    let mut data = SheetMetadata::capture(&sh);
    data.pivots[index] = committed;
    for (col, width) in plan.widths {
        data.columns.sizes.insert(col, width);
    }
    let mut ops: Vec<EditOperation> = vec![EditOperation::set_sheet_metadata(sheet, data)];
    for (at, cell) in plan.cells {
        ops.push(EditOperation::SetCell { sheet, at, cell });
    }
    session.edit(EditOperation::Batch(ops)).map_err(js)?;
    let dropped = crate::sheets::eval::pivot::detach(session.workbook_mut(), sheet, index);
    Ok(dropped.join("\n"))
}

#[wasm_bindgen]
pub fn session_refresh_all_pivots() -> String {
    let counts: Vec<usize> = with_session(|s| {
        s.workbook()
            .sheets
            .iter()
            .map(|sh| sh.pivots.len())
            .collect()
    })
    .unwrap_or_default();
    let mut problems: Vec<String> = Vec::new();
    for (sheet, count) in counts.iter().enumerate() {
        for index in 0..*count {
            let name = with_session(|s| {
                s.workbook().sheets[sheet]
                    .pivots
                    .get(index)
                    .map(|p| p.name.clone())
            })
            .flatten()
            .unwrap_or_default();
            if session_refresh_pivot(sheet, index).is_err() {
                problems.push(name);
            }
        }
    }
    problems.join("\n")
}

#[wasm_bindgen]
pub fn session_pivot_blocks(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        s.workbook()
            .sheets
            .get(sheet)
            .and_then(|sh| {
                sh.pivots.iter().find(|p| {
                    p.output.is_some_and(|r| {
                        row >= r.start.row
                            && row <= r.end.row
                            && col >= r.start.col
                            && col <= r.end.col
                    })
                })
            })
            .map(|p| p.name.clone())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_delete_pivot(sheet: usize, index: usize) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(sh) = session.workbook().sheets.get(sheet).cloned() else {
            return Ok(());
        };
        let Some(pivot) = sh.pivots.get(index).cloned() else {
            return Ok(());
        };
        let mut data = SheetMetadata::capture(&sh);
        data.pivots.remove(index);
        let mut ops: Vec<EditOperation> = vec![EditOperation::set_sheet_metadata(sheet, data)];
        if let Some(range) = pivot.output {
            for row in range.start.row..=range.end.row {
                for col in range.start.col..=range.end.col {
                    ops.push(EditOperation::ClearCell {
                        sheet,
                        at: CellRef::new(row, col),
                    });
                }
            }
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_comment_thread(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let Some(thread) = s.workbook().sheets.get(sheet).and_then(|sh| {
            sh.comments
                .iter()
                .find(|c| c.at.row == row && c.at.col == col)
        }) else {
            return "null".to_owned();
        };
        let entry = |text: &str, author: &Option<String>, created: &Option<String>| {
            format!(
                "{{\"text\":{},\"author\":{},\"created\":{}}}",
                json_string(text),
                author.as_deref().map_or("null".to_owned(), json_string),
                created.as_deref().map_or("null".to_owned(), json_string),
            )
        };
        let replies: Vec<String> = thread
            .replies
            .iter()
            .map(|r| entry(&r.text, &r.author, &r.created))
            .collect();
        format!(
            "{{\"text\":{},\"author\":{},\"created\":{},\"resolved\":{},\"replies\":[{}]}}",
            json_string(&thread.text),
            thread
                .author
                .as_deref()
                .map_or("null".to_owned(), json_string),
            thread
                .created
                .as_deref()
                .map_or("null".to_owned(), json_string),
            thread.resolved,
            replies.join(",")
        )
    })
    .unwrap_or_else(|| "null".to_owned())
}

#[wasm_bindgen]
pub fn session_comments(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = sh
            .comments
            .iter()
            .filter(|c| c.at.row >= r0 && c.at.row <= r1 && c.at.col >= c0 && c.at.col <= c1)
            .map(|c| format!("{{\"r\":{},\"c\":{}}}", c.at.row, c.at.col))
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

pub(crate) const INVALID_NAME: &str = "The name that you entered is not valid.\n\n\
Reasons for this can include:\n\
- The name does not begin with a letter or an underscore\n\
- The name contains a space or other invalid characters\n\
- The name conflicts with an Excel built-in name or the name of another object in the workbook";

pub(crate) const DUPLICATE_NAME: &str =
    "The name that you entered already exists. Enter a unique name.";

pub(crate) fn name_is_valid(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if name.chars().count() > 255 {
        return false;
    }
    if !(first.is_alphabetic() || first == '_' || first == '\\') {
        return false;
    }
    if !chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')) {
        return false;
    }
    if crate::sheets::formula::parse_a1(name).is_some() {
        return false;
    }
    let up = name.to_ascii_uppercase();
    let (has_r, rest) = match up.strip_prefix('R') {
        Some(rest) => (true, rest),
        None => (false, up.as_str()),
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let rest = &rest[digits..];
    let r1c1 = match rest.strip_prefix('C') {
        Some(tail) => (has_r || digits == 0) && tail.chars().all(|c| c.is_ascii_digit()),
        None => has_r && rest.is_empty(),
    };
    !r1c1
}

fn scope_id(wb: &Workbook, sheet: i32) -> Option<SheetId> {
    usize::try_from(sheet)
        .ok()
        .and_then(|i| wb.sheets.get(i))
        .map(|s| s.id)
}

pub(crate) type NamePlan = (Vec<DefinedName>, Vec<(usize, CellRef, Expr)>);

pub(crate) fn plan_set_name(
    wb: &Workbook,
    editing: Option<(&str, Option<SheetId>)>,
    name: &str,
    scope: Option<SheetId>,
    formula: Expr,
    comment: Option<String>,
) -> Result<NamePlan, &'static str> {
    let name = name.trim();
    if !name_is_valid(name) {
        return Err(INVALID_NAME);
    }
    let scope = editing.map_or(scope, |(_, s)| s);
    let same = |d: &DefinedName, n: &str, s: Option<SheetId>| {
        d.sheet == s && d.name.eq_ignore_ascii_case(n)
    };
    let clash = wb
        .defined_names
        .iter()
        .any(|d| same(d, name, scope) && !editing.is_some_and(|(old, s)| same(d, old, s)));
    if clash {
        return Err(DUPLICATE_NAME);
    }
    let attributes = editing
        .and_then(|(old, s)| wb.defined_names.iter().find(|d| same(d, old, s)))
        .map(|d| d.attributes.clone())
        .unwrap_or_default();
    let entry = DefinedName {
        name: name.to_owned(),
        sheet: scope,
        formula,
        comment: comment.filter(|c| !c.trim().is_empty()),
        attributes,
    };
    let mut names = wb.defined_names.clone();
    let mut rewrites = Vec::new();
    let at = editing.and_then(|(old, s)| names.iter().position(|d| same(d, old, s)));
    let (Some(at), Some((old, _))) = (at, editing) else {
        names.push(entry);
        return Ok((names, rewrites));
    };
    names[at] = entry;
    if old != name {
        let shadowed = |id: SheetId| {
            wb.defined_names
                .iter()
                .any(|d| d.sheet == Some(id) && d.name.eq_ignore_ascii_case(old))
        };
        let reaches = |id: &SheetId| match scope {
            Some(own) => own == *id,
            None => !shadowed(*id),
        };
        for (idx, sheet) in wb.sheets.iter().enumerate() {
            if !reaches(&sheet.id) {
                continue;
            }
            for (addr, cell) in sheet.cells.iter() {
                if let Some(expr) = cell.formula.and_then(|h| wb.formula(h)) {
                    let mut e = expr.clone();
                    if crate::sheets::formula::rename_name_references(&mut e, old, name) {
                        rewrites.push((idx, addr, e));
                    }
                }
            }
        }
        for (i, d) in names.iter_mut().enumerate() {
            if i != at && d.sheet.as_ref().is_none_or(reaches) {
                crate::sheets::formula::rename_name_references(&mut d.formula, old, name);
            }
        }
    }
    Ok((names, rewrites))
}

#[wasm_bindgen]
pub fn session_set_name(
    old_name: &str,
    old_sheet: i32,
    name: &str,
    sheet: i32,
    refers_to: &str,
    comment: &str,
) -> Result<(), JsError> {
    let expr = parse(refers_to.trim().trim_start_matches('='))
        .map_err(|e| JsError::new(&e.to_string()))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let wb = session.workbook();
        let editing = (!old_name.is_empty()).then(|| (old_name, scope_id(wb, old_sheet)));
        let scope = scope_id(wb, sheet);
        let comment = (!comment.is_empty()).then(|| comment.to_owned());
        let (names, rewrites) =
            plan_set_name(wb, editing, name, scope, expr, comment).map_err(JsError::new)?;
        let mut ops = Vec::with_capacity(rewrites.len() + 1);
        for (sheet, at, expr) in rewrites {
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
            ops.push(EditOperation::SetCell {
                sheet,
                at,
                cell: Some(out),
            });
        }
        ops.push(EditOperation::SetDefinedNames(names));
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_define_name(name: &str, refers_to: &str) -> Result<(), JsError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(JsError::new("name cannot be empty"));
    }
    if crate::sheets::formula::parse_a1(name).is_some() {
        return Err(JsError::new("that name looks like a cell reference"));
    }
    let expr = parse(refers_to.trim().trim_start_matches('='))
        .map_err(|e| JsError::new(&e.to_string()))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut names = session.workbook().defined_names.clone();
        let mine = |d: &DefinedName| d.sheet.is_none() && d.name.eq_ignore_ascii_case(name);
        let (comment, attributes) = names
            .iter()
            .find(|d| mine(d))
            .map(|d| (d.comment.clone(), d.attributes.clone()))
            .unwrap_or_default();
        names.retain(|d| !mine(d));
        names.push(DefinedName {
            name: name.to_owned(),
            sheet: None,
            formula: expr,
            comment,
            attributes,
        });
        session
            .edit(EditOperation::SetDefinedNames(names))
            .map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_delete_name_in(name: &str, sheet: i32) -> Result<(), JsError> {
    let scope = with_session(|s| scope_id(s.workbook(), sheet)).flatten();
    delete_names(|d| d.sheet == scope && d.name.eq_ignore_ascii_case(name))
}

fn delete_names(doomed: impl Fn(&DefinedName) -> bool) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut names = session.workbook().defined_names.clone();
        names.retain(|d| !doomed(d));
        session
            .edit(EditOperation::SetDefinedNames(names))
            .map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_names() -> String {
    with_session(|s| {
        let wb = s.workbook();
        let items: Vec<String> = wb
            .defined_names
            .iter()
            .map(|d| {
                let at = d
                    .sheet
                    .and_then(|id| wb.sheets.iter().position(|sh| sh.id == id));
                let scope = at.map_or("Workbook", |i| wb.sheets[i].name.as_str());
                format!(
                    "{{\"name\":{},\"refersTo\":{},\"sheet\":{},\"scope\":{},\"comment\":{},\"hidden\":{}}}",
                    json_string(&d.name),
                    json_string(&d.formula.to_string()),
                    at.map_or(-1, |i| i as i64),
                    json_string(scope),
                    json_string(d.comment.as_deref().unwrap_or("")),
                    d.hidden(),
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_evaluate(sheet: usize, text: &str) -> String {
    let body = text.trim().trim_start_matches('=').trim();
    if body.is_empty() {
        return String::new();
    }
    let Ok(expr) = parse(body) else {
        return String::new();
    };
    let expr = clipped_for_display(expr);
    with_session(|s| {
        let wb = s.workbook();
        if sheet >= wb.sheets.len() {
            return String::new();
        }
        let mut ev = crate::sheets::eval::Evaluator::new(wb);
        shown_value(&ev.eval_expr_array(sheet, &expr))
    })
    .unwrap_or_default()
}

fn clipped_for_display(expr: Expr) -> Expr {
    const SHOWN: i64 = 49;
    const ROWS: i64 = 1_048_576;
    const COLS: i64 = 16_384;
    let Expr::Range(mut a, mut b) = expr else {
        return expr;
    };
    if a.row_implicit || b.row_implicit {
        (a.row, b.row) = (0, ROWS - 1);
        (a.row_implicit, b.row_implicit) = (false, false);
    }
    if a.col_implicit || b.col_implicit {
        (a.col, b.col) = (0, COLS - 1);
        (a.col_implicit, b.col_implicit) = (false, false);
    }
    let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
    let (c0, c1) = (a.col.min(b.col), a.col.max(b.col));
    let cols = (c1 - c0 + 1).min(SHOWN);
    let rows = (r1 - r0 + 1).min((SHOWN + cols - 1) / cols);
    (a.row, b.row, a.col, b.col) = (r0, r0 + rows - 1, c0, c0 + cols - 1);
    Expr::Range(a, b)
}

pub(crate) fn shown_value(v: &crate::sheets::eval::Value) -> String {
    use crate::sheets::eval::Value;
    const MAX: usize = 48;
    match v {
        Value::Empty => "0".to_owned(),
        Value::Number(n) => crate::sheets::eval::number_to_text(*n),
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Value::Text(t) => format!("\"{t}\""),
        Value::Error(e) => e.to_string(),
        Value::Lambda(_) => String::new(),
        Value::Array { rows, cols, cells } => {
            let mut out = String::from("{");
            'grid: for r in 0..*rows {
                if r > 0 {
                    out.push(';');
                }
                for c in 0..*cols {
                    if r * cols + c >= MAX {
                        out.push('…');
                        break 'grid;
                    }
                    if c > 0 {
                        out.push(',');
                    }
                    out.push_str(&shown_value(
                        cells.get(r * cols + c).unwrap_or(&Value::Empty),
                    ));
                }
            }
            out.push('}');
            out
        }
    }
}

#[wasm_bindgen]
pub fn session_merges(sheet: usize) -> String {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "[]".to_owned();
        };
        let items: Vec<String> = sh
            .merges
            .iter()
            .map(|m| {
                format!(
                    "{{\"r0\":{},\"c0\":{},\"r1\":{},\"c1\":{}}}",
                    m.start.row, m.start.col, m.end.row, m.end.col
                )
            })
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_image_data(part: &str) -> String {
    with_session(|s| {
        let found = s
            .workbook()
            .retained_parts
            .iter()
            .find(|p| p.path == part)?;
        let mime = found.content_type.clone().unwrap_or_else(|| {
            match part.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
                Some(e) if e == "png" => "image/png",
                Some(e) if e == "jpg" || e == "jpeg" => "image/jpeg",
                Some(e) if e == "gif" => "image/gif",
                Some(e) if e == "bmp" => "image/bmp",
                Some(e) if e == "svg" => "image/svg+xml",
                Some(e) if e == "webp" => "image/webp",
                _ => "application/octet-stream",
            }
            .to_owned()
        });
        Some(format!(
            "data:{mime};base64,{}",
            base64_encode(&found.bytes)
        ))
    })
    .flatten()
    .unwrap_or_default()
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

thread_local! {
    static HOST_CLOCK: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn host_clock() -> Option<f64> {
    HOST_CLOCK.with(std::cell::Cell::get)
}

#[wasm_bindgen]
pub fn session_set_clock(now_serial: f64, seed: f64) {
    HOST_CLOCK.with(|c| c.set(now_serial.is_finite().then_some(now_serial)));
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.set_environment(crate::sheets::sdk::Environment {
                now: now_serial,
                seed: seed as u64,
            });
        }
    });
}

#[wasm_bindgen]
pub fn session_adopt_clock(now_serial: f64, seed: f64) {
    HOST_CLOCK.with(|c| c.set(now_serial.is_finite().then_some(now_serial)));
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.adopt_environment(crate::sheets::sdk::Environment {
                now: now_serial,
                seed: seed as u64,
            });
        }
    });
}

fn twips_to_css_px(twips: i64) -> f64 {
    twips as f64 / 15.0
}

fn css_num(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    let mut s = format!("{rounded:.3}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

fn css_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            '<' | '>' | '&' => out.push_str(&format!("\\{:x} ", ch as u32)),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\{:x} ", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn hf_content(parts: &[crate::sheets::wasm::view::HfPart]) -> Option<String> {
    use crate::sheets::wasm::view::HfPart;
    if parts.is_empty() {
        return None;
    }
    let terms: Vec<String> = parts
        .iter()
        .map(|p| match p {
            HfPart::Text(t) => css_quoted(t),
            HfPart::PageNumber => "counter(page)".to_owned(),
            HfPart::PageCount => "counter(pages)".to_owned(),
        })
        .collect();
    Some(terms.join(" "))
}

fn css_border_style(token: &str) -> &'static str {
    match token {
        "dashed" | "mediumDashed" | "dashDot" | "dashDotDot" | "mediumDashDot"
        | "mediumDashDotDot" | "slantDashDot" => "dashed",
        "dotted" | "hair" => "dotted",
        "double" => "double",
        _ => "solid",
    }
}

fn css_hex_color(raw: &str) -> Option<String> {
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        3 | 6 => Some(format!("#{hex}")),
        8 => Some(format!("#{}", &hex[2..])),
        _ => None,
    }
}

fn print_border_css(borders: &crate::sheets::model::Borders) -> String {
    let mut css = String::new();
    let mut edge = |side: &str, e: &Option<crate::sheets::model::BorderEdge>| {
        let Some(e) = e else { return };
        if e.style == "none" {
            return;
        }
        let colour = e
            .color
            .as_deref()
            .and_then(css_hex_color)
            .unwrap_or_else(|| "#000".to_owned());
        css.push_str(&format!(
            "border-{side}:{}px {} {colour};",
            crate::sheets::layout::border_width(&e.style),
            css_border_style(&e.style),
        ));
    };
    edge("top", &borders.top);
    edge("right", &borders.right);
    edge("bottom", &borders.bottom);
    edge("left", &borders.left);
    css
}

enum Cover {
    Plain,
    Anchor(usize, usize),
    Hidden,
}

#[wasm_bindgen]
pub fn session_print_html(sheet: usize) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return String::new();
        };
        let p = &sh.print;
        let attr = |m: &std::collections::BTreeMap<String, String>, k: &str| {
            m.get(k).cloned().unwrap_or_default()
        };
        let on = |m: &std::collections::BTreeMap<String, String>, k: &str| {
            matches!(m.get(k).map(String::as_str), Some("1") | Some("true"))
        };
        let inches = |k: &str, fallback: f64| {
            p.margins
                .get(k)
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(fallback)
        };

        let paper = crate::sheets::layout::print::paper(&attr(&p.page, "paperSize"));
        let landscape = attr(&p.page, "orientation") == "landscape";
        let grid = on(&p.options, "gridLines");
        let headings = on(&p.options, "headings");
        let centre_h = on(&p.options, "horizontalCentered");

        let (mut last_row, mut last_col) = (0u32, 0u32);
        for (at, _) in sh.cells.iter() {
            last_row = last_row.max(at.row);
            last_col = last_col.max(at.col);
        }
        if sh.cells.iter().next().is_none() {
            return String::new();
        }
        for m in &sh.merges {
            last_row = last_row.max(m.start.row.max(m.end.row));
            last_col = last_col.max(m.start.col.max(m.end.col));
        }
        let (mut first_row, mut first_col) = (0u32, 0u32);
        let named = |n: &str| {
            wb.defined_names
                .iter()
                .find(|d| d.sheet == Some(sh.id) && d.name == n)
                .map(|d| d.formula.to_string())
        };
        if let Some(area) = named("Print_Area")
            && let Some((a, b)) = area.rsplit('!').next().and_then(|r| r.split_once(':'))
            && let (Some(start), Some(end)) = (
                crate::sheets::formula::parse_a1(a.trim()),
                crate::sheets::formula::parse_a1(b.trim()),
            )
        {
            first_row = start.row.min(end.row);
            first_col = start.col.min(end.col);
            last_row = start.row.max(end.row);
            last_col = start.col.max(end.col);
        }
        let title_rows: Option<(u32, u32)> = named("Print_Titles").and_then(|t| {
            let rows = t.rsplit('!').next()?.replace('$', "");
            let (a, b) = rows.split_once(':')?;
            Some((
                a.trim().parse::<u32>().ok()?.saturating_sub(1),
                b.trim().parse::<u32>().ok()?.saturating_sub(1),
            ))
        });

        let geometry = crate::sheets::layout::GridGeometry::for_sheet(sh);

        const HEADING_COL_TWIPS: i64 = 600;
        let (mut content_w, content_h) = crate::sheets::layout::print::content_extent(
            &geometry,
            (first_row, last_row),
            (first_col, last_col),
        );
        if headings {
            content_w += HEADING_COL_TWIPS;
        }
        let page_box = crate::sheets::layout::print::PageBox::new(
            paper,
            landscape,
            [
                inches("top", 0.75),
                inches("right", 0.7),
                inches("bottom", 0.75),
                inches("left", 0.7),
            ],
        );
        let scaling = crate::sheets::layout::print::Scaling::from_print(sh);
        let scale = crate::sheets::layout::print::effective_scale(
            scaling,
            (content_w, content_h),
            page_box,
        );

        let mut out = String::new();
        out.push_str("<!doctype html><meta charset=\"utf-8\"><title>");
        push_html_escaped(&mut out, &sh.name);
        out.push_str("</title><style>");

        let clock = host_clock();
        let ctx = crate::sheets::wasm::view::HfContext {
            sheet: &sh.name,
            file: "",
            now: clock,
        };
        let hf = |key: &str| p.header_footer_text.get(key).cloned().unwrap_or_default();
        let mut margin_boxes = String::new();
        for (raw, edge) in [(hf("oddHeader"), "top"), (hf("oddFooter"), "bottom")] {
            if raw.is_empty() {
                continue;
            }
            let sections = crate::sheets::wasm::view::hf_sections(&raw, &ctx);
            for (parts, side) in sections.iter().zip(["left", "center", "right"]) {
                if let Some(content) = hf_content(parts) {
                    margin_boxes.push_str(&format!(
                        "@{edge}-{side}{{content:{content};font:9pt Calibri,Arial,sans-serif;\
                         color:#444;}}"
                    ));
                }
            }
        }
        out.push_str(&format!(
            "@page{{size:{}{};margin:{}in {}in {}in {}in;{margin_boxes}}}",
            paper.css,
            if landscape { " landscape" } else { "" },
            inches("top", 0.75),
            inches("right", 0.7),
            inches("bottom", 0.75),
            inches("left", 0.7),
        ));
        let row_breaks: std::collections::BTreeSet<u32> = p
            .row_breaks
            .iter()
            .filter_map(|b| b.get("id")?.parse::<u32>().ok())
            .filter_map(|id| id.checked_sub(1))
            .collect();
        out.push_str(
            "body{margin:0;font:11pt Calibri,Arial,sans-serif;color:#000;background:#fff}\
             table{border-collapse:collapse;table-layout:fixed}\
             td,th{padding:1px 4px;white-space:pre;overflow:hidden;vertical-align:bottom}\
             th{font-weight:600;background:#f0f0f0;text-align:center}",
        );
        if grid || headings {
            out.push_str("td,th{border:1px solid #b0b0b0}");
        }
        if centre_h {
            out.push_str("table{margin-left:auto;margin-right:auto}");
        }
        if (scale - 1.0).abs() > f64::EPSILON {
            out.push_str(&format!("table{{zoom:{}}}", css_num(scale)));
        }
        out.push_str("</style>");

        let vis_cols: Vec<u32> = (first_col..=last_col)
            .filter(|c| !sh.hidden_cols.contains(c))
            .collect();

        let row_prints = |r: u32, thead: bool| {
            !sh.is_row_hidden(r) && title_rows.is_some_and(|(a, b)| r >= a && r <= b) == thead
        };

        let cover = |r: u32, c: u32, thead: bool| -> Cover {
            let Some(m) = sh.merges.iter().find(|m| {
                let (r0, r1) = (m.start.row.min(m.end.row), m.start.row.max(m.end.row));
                let (c0, c1) = (m.start.col.min(m.end.col), m.start.col.max(m.end.col));
                (r0..=r1).contains(&r) && (c0..=c1).contains(&c)
            }) else {
                return Cover::Plain;
            };
            let (r0, r1) = (m.start.row.min(m.end.row), m.start.row.max(m.end.row));
            let (c0, c1) = (m.start.col.min(m.end.col), m.start.col.max(m.end.col));
            let rows: Vec<u32> = (r0.max(first_row)..=r1.min(last_row))
                .filter(|&x| row_prints(x, thead))
                .collect();
            let cols: Vec<u32> = (c0.max(first_col)..=c1.min(last_col))
                .filter(|x| !sh.hidden_cols.contains(x))
                .collect();
            match (rows.first(), cols.first()) {
                (Some(&ar), Some(&ac)) if (ar, ac) == (r, c) => {
                    Cover::Anchor(cols.len(), rows.len())
                }
                (Some(_), Some(_)) => Cover::Hidden,
                _ => Cover::Plain,
            }
        };

        let push_cell = |out: &mut String, r: u32, c: u32, thead: bool| {
            let spans = match cover(r, c, thead) {
                Cover::Hidden => return,
                Cover::Plain => String::new(),
                Cover::Anchor(cols, rows) => {
                    let mut s = String::new();
                    if cols > 1 {
                        s.push_str(&format!(" colspan=\"{cols}\""));
                    }
                    if rows > 1 {
                        s.push_str(&format!(" rowspan=\"{rows}\""));
                    }
                    s
                }
            };
            let cell = sh.cells.get(CellRef::new(r, c));
            let text = cell.map(|cl| display_text(wb, cl)).unwrap_or_default();
            let style = cell
                .and_then(|cl| cl.style)
                .and_then(|id| wb.styles.get(id));
            let mut css = style.map(html_cell_css).unwrap_or_default();
            if let Some(borders) = style.and_then(|st| st.border.as_ref())
                && !borders.is_empty()
            {
                css.push_str(&print_border_css(borders));
            }
            if css.is_empty() {
                out.push_str(&format!("<td{spans}>"));
            } else {
                out.push_str(&format!("<td{spans} style=\"{css}\">"));
            }
            push_html_escaped(out, &text);
            out.push_str("</td>");
        };

        out.push_str("<table>");
        out.push_str("<colgroup>");
        if headings {
            out.push_str(&format!(
                "<col style=\"width:{}px\">",
                css_num(twips_to_css_px(HEADING_COL_TWIPS))
            ));
        }
        for &c in &vis_cols {
            out.push_str(&format!(
                "<col style=\"width:{}px\">",
                css_num(twips_to_css_px(geometry.columns.size(c)))
            ));
        }
        out.push_str("</colgroup>");

        let row_open = |r: u32, broken: bool| {
            let height = css_num(twips_to_css_px(geometry.rows.size(r)));
            let brk = if broken { "break-before:page;" } else { "" };
            format!("<tr style=\"{brk}height:{height}px\">")
        };

        if headings {
            out.push_str("<tr><th></th>");
            for &c in &vis_cols {
                out.push_str("<th>");
                push_html_escaped(&mut out, &crate::sheets::formula::column_to_letters(c));
                out.push_str("</th>");
            }
            out.push_str("</tr>");
        }
        if let Some((tr0, tr1)) = title_rows {
            out.push_str("<thead>");
            for r in tr0..=tr1.min(last_row) {
                if !row_prints(r, true) {
                    continue;
                }
                out.push_str(&row_open(r, false));
                if headings {
                    out.push_str(&format!("<th>{}</th>", r + 1));
                }
                for &c in &vis_cols {
                    push_cell(&mut out, r, c, true);
                }
                out.push_str("</tr>");
            }
            out.push_str("</thead>");
        }
        for r in first_row..=last_row {
            if !row_prints(r, false) {
                continue;
            }
            out.push_str(&row_open(r, row_breaks.contains(&r)));
            if headings {
                out.push_str(&format!("<th>{}</th>", r + 1));
            }
            for &c in &vis_cols {
                push_cell(&mut out, r, c, false);
            }
            out.push_str("</tr>");
        }
        out.push_str("</table>");
        out
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod chart_wire_tests {
    use super::{ChartWire, SeriesWire, merged_series};
    use crate::sheets::model::{ChartGrouping, ChartKind, ChartSeries};

    fn stacked_combo() -> Vec<ChartSeries> {
        vec![
            ChartSeries {
                name: "Rev".to_owned(),
                values: "S!$B$2:$B$4".to_owned(),
                data_labels: true,
                ..ChartSeries::default()
            },
            ChartSeries {
                name: "Margin".to_owned(),
                values: "S!$D$2:$D$4".to_owned(),
                kind: Some(ChartKind::Line),
                secondary_axis: true,
                ..ChartSeries::default()
            },
        ]
    }

    #[test]
    fn a_field_the_host_did_not_state_is_not_a_field_the_host_cleared() {
        let json = r#"{"index":0,"kind":"column","anchor":[0,0,9,5],
            "series":[{"name":"Rev","values":"S!$B$2:$B$4"},
                      {"name":"Margin","values":"S!$D$2:$D$4"}]}"#;
        let wire: ChartWire = serde_json::from_str(json).expect("an old panel's payload parses");
        assert_eq!(wire.grouping, None, "the field was not stated");

        let merged = merged_series(wire.series, &stacked_combo());
        assert!(merged[0].data_labels, "labels were silently turned off");
        assert_eq!(
            merged[1].kind,
            Some(ChartKind::Line),
            "the combination was silently flattened"
        );
        assert!(
            merged[1].secondary_axis,
            "the secondary axis was silently dropped"
        );
    }

    #[test]
    fn a_field_the_host_did_state_is_taken_at_its_word() {
        let json = r#"{"index":0,"kind":"column","anchor":[0,0,9,5],"grouping":"stacked",
            "series":[{"name":"Rev","values":"S!$B$2:$B$4","dataLabels":false},
                      {"name":"Margin","values":"S!$D$2:$D$4","kind":"","secondaryAxis":false}]}"#;
        let wire: ChartWire = serde_json::from_str(json).expect("parses");
        assert_eq!(wire.grouping.as_deref(), Some("stacked"));
        assert_eq!(
            super::chart_grouping_from("stacked"),
            Some(ChartGrouping::Stacked)
        );

        let merged = merged_series(wire.series, &stacked_combo());
        assert!(!merged[0].data_labels);
        assert_eq!(merged[1].kind, None, "an empty kind is the chart's own");
        assert!(!merged[1].secondary_axis);
    }

    #[test]
    fn a_new_series_does_not_inherit_from_a_shorter_list() {
        let wire = vec![
            SeriesWire {
                name: "Rev".to_owned(),
                categories: None,
                values: "S!$B$2:$B$4".to_owned(),
                kind: None,
                secondary_axis: None,
                data_labels: None,
            },
            SeriesWire {
                name: "New".to_owned(),
                categories: None,
                values: "S!$C$2:$C$4".to_owned(),
                kind: None,
                secondary_axis: None,
                data_labels: None,
            },
        ];
        let merged = merged_series(wire, &stacked_combo()[..1]);
        assert!(merged[0].data_labels);
        assert_eq!(merged[1].kind, None);
        assert!(!merged[1].secondary_axis);
        assert!(!merged[1].data_labels);
    }

    #[test]
    fn an_unknown_grouping_token_is_not_a_clearing() {
        assert_eq!(super::chart_grouping_from("diagonal"), None);
    }
}

#[cfg(test)]
mod retunable_tests {
    use super::retunable_in_place;
    use crate::sheets::model::{CellRange, CellRef, ChartKind, ChartView};

    fn chart() -> ChartView {
        let mut c = ChartView::new(
            CellRange::new(CellRef::new(0, 0), CellRef::new(9, 5)),
            ChartKind::Column,
        );
        c.title = "Revenue".to_owned();
        c.legend = Some("r".to_owned());
        c.x_title = "Month".to_owned();
        c.y_title = "GBP".to_owned();
        c
    }

    #[test]
    fn a_grouping_change_alone_does_not_detach() {
        let c = chart();
        assert!(retunable_in_place(
            &c,
            ChartKind::Column,
            "Revenue",
            Some("r"),
            "Month",
            "GBP"
        ));
    }

    #[test]
    fn anything_the_part_states_and_we_cannot_rewrite_still_detaches() {
        let c = chart();
        for (what, kind, title, legend, x, y) in [
            ("kind", ChartKind::Pie, "Revenue", Some("r"), "Month", "GBP"),
            (
                "title",
                ChartKind::Column,
                "Costs",
                Some("r"),
                "Month",
                "GBP",
            ),
            (
                "legend",
                ChartKind::Column,
                "Revenue",
                Some("b"),
                "Month",
                "GBP",
            ),
            (
                "legend removed",
                ChartKind::Column,
                "Revenue",
                None,
                "Month",
                "GBP",
            ),
            (
                "x title",
                ChartKind::Column,
                "Revenue",
                Some("r"),
                "Quarter",
                "GBP",
            ),
            (
                "y title",
                ChartKind::Column,
                "Revenue",
                Some("r"),
                "Month",
                "USD",
            ),
        ] {
            assert!(
                !retunable_in_place(&c, kind, title, legend, x, y),
                "a changed {what} must still detach: the retained part states it \
                 and nothing here can rewrite it"
            );
        }
    }
}

#[cfg(test)]
mod defined_name_tests {
    use super::*;

    #[test]
    fn excel_refuses_what_it_would_read_as_something_else() {
        for ok in [
            "Rate", "_tax", "\\back", "Q1.Total", "Net_2024", "TaxRate", "RCX", "Ra",
        ] {
            assert!(name_is_valid(ok), "{ok} is a name Excel accepts");
        }
        for bad in [
            "",
            "1st",
            "my name",
            "A1",
            "xfd1048576",
            "R",
            "C",
            "r",
            "RC",
            "R1C1",
            "R2C",
            "RC3",
            "C12",
            "R7",
            "Sales-Tax",
            "a$b",
        ] {
            assert!(!name_is_valid(bad), "{bad:?} is a name Excel refuses");
        }
    }

    #[test]
    fn a_name_must_be_unique_in_its_scope_only() {
        crate::sheets::wasm::session_new();
        crate::sheets::wasm::session_add_sheet().unwrap();
        session_set_name("", -1, "Rate", -1, "Sheet1!$A$1", "").unwrap();
        with_session(|s| {
            let wb = s.workbook();
            let sheet2 = Some(wb.sheets[1].id);
            let f = || parse("1").unwrap();
            assert_eq!(
                plan_set_name(wb, None, "rate", None, f(), None).err(),
                Some(DUPLICATE_NAME),
                "a second workbook Rate, in any case, is a duplicate"
            );
            assert!(
                plan_set_name(wb, None, "Rate", sheet2, f(), None).is_ok(),
                "the same spelling scoped to a sheet is a different name"
            );
            assert_eq!(
                plan_set_name(wb, None, "B2", None, f(), None).err(),
                Some(INVALID_NAME)
            );
            assert!(
                plan_set_name(wb, None, "Total", None, f(), None).is_ok(),
                "a function's spelling is still a name — `Rate` is the textbook one"
            );
        })
        .unwrap();
    }

    #[test]
    fn scope_and_comment_are_kept_and_a_rename_carries_its_formulas() {
        crate::sheets::wasm::session_new();
        crate::sheets::wasm::session_add_sheet().unwrap();
        crate::sheets::wasm::session_set_cell(0, 0, 0, "4").unwrap();
        session_set_name("", -1, "Rate", 1, "Sheet1!$A$1", "VAT, 2024").unwrap();
        crate::sheets::wasm::session_set_cell(1, 0, 1, "=Rate*2").unwrap();
        crate::sheets::wasm::session_set_cell(0, 0, 1, "=Rate*2").unwrap();
        let names = session_names();
        assert!(names.contains("\"scope\":\"Sheet2\""), "{names}");
        assert!(names.contains("\"comment\":\"VAT, 2024\""), "{names}");

        session_set_name("Rate", 1, "Vat", -1, "Sheet1!$A$1", "VAT, 2024").unwrap();
        assert_eq!(crate::sheets::wasm::session_cell_input(1, 0, 1), "=Vat*2");
        assert_eq!(crate::sheets::wasm::session_cell_input(0, 0, 1), "=Rate*2");
        assert!(
            session_names().contains("\"scope\":\"Sheet2\""),
            "Edit Name keeps the scope"
        );
        assert_eq!(session_evaluate(1, "Vat*2"), "8");
        assert_eq!(session_evaluate(0, "Vat"), "#NAME?");

        crate::sheets::wasm::session_undo().unwrap();
        assert_eq!(crate::sheets::wasm::session_cell_input(1, 0, 1), "=Rate*2");

        session_delete_name_in("rate", 1).unwrap();
        assert_eq!(session_names(), "[]");
    }

    #[test]
    fn a_hidden_name_is_reported_hidden_and_stays_hidden_through_an_edit() {
        crate::sheets::wasm::session_new();
        crate::sheets::wasm::session_set_cell(0, 0, 0, "4").unwrap();
        session_set_name("", -1, "Plumbing", -1, "Sheet1!$A$1", "").unwrap();
        session_set_name("", -1, "Shown", -1, "Sheet1!$A$1", "").unwrap();
        SESSION.with(|cell| {
            let mut guard = cell.borrow_mut();
            let session = guard.as_mut().unwrap();
            let mut names = session.workbook().defined_names.clone();
            names[0].attributes.hidden = true;
            names[0].attributes.function = true;
            session.edit(EditOperation::SetDefinedNames(names)).unwrap();
        });
        let listed: Vec<serde_json::Value> = serde_json::from_str(&session_names()).unwrap();
        let hidden = |n: &str| {
            listed
                .iter()
                .find(|v| v["name"] == n)
                .map(|v| v["hidden"].clone())
        };
        assert_eq!(hidden("Plumbing"), Some(serde_json::Value::Bool(true)));
        assert_eq!(hidden("Shown"), Some(serde_json::Value::Bool(false)));

        session_set_name("Plumbing", -1, "Plumbing", -1, "Sheet1!$A$2", "note").unwrap();
        session_define_name("Plumbing", "Sheet1!$A$3").unwrap();
        with_session(|s| {
            let d = &s.workbook().defined_names;
            let p = d.iter().find(|d| d.name == "Plumbing").unwrap();
            assert!(p.attributes.hidden && p.attributes.function, "{p:?}");
            assert_eq!(p.comment.as_deref(), Some("note"));
        })
        .unwrap();
    }

    #[test]
    fn evaluate_writes_values_the_way_the_dialogs_show_them() {
        crate::sheets::wasm::session_new();
        crate::sheets::wasm::session_set_cell(0, 0, 0, "1").unwrap();
        crate::sheets::wasm::session_set_cell(0, 1, 0, "2").unwrap();
        crate::sheets::wasm::session_set_cell(0, 2, 0, "hi").unwrap();
        assert_eq!(session_evaluate(0, "A1:A3"), "{1;2;\"hi\"}");
        assert_eq!(session_evaluate(0, "=SUM(A1:A2)"), "3");
        assert_eq!(session_evaluate(0, "1/0"), "#DIV/0!");
        assert_eq!(session_evaluate(0, "SUM(("), "");
        let col = session_evaluate(0, "A:A");
        assert!(col.starts_with("{1;2;\"hi\";0;"), "{col}");
        assert!(col.ends_with("…}"), "{col}");
        assert_eq!(
            session_evaluate(0, "SUM(A:A)"),
            "3",
            "inside a function the range is whole"
        );
    }
}

#[cfg(test)]
mod hyperlink_tests {
    use super::*;
    use crate::sheets::wasm::{session_add_sheet, session_new, session_set_cell};

    fn at(sheet: usize, row: u32, col: u32) -> serde_json::Value {
        serde_json::from_str(&session_hyperlink_at(sheet, row, col)).expect("json")
    }

    #[test]
    fn a_hyperlink_formula_reports_its_evaluated_target() {
        session_new();
        session_add_sheet().unwrap();
        session_set_cell(0, 0, 0, "Sheet2!B4").unwrap();
        session_set_cell(0, 1, 1, r##"=HYPERLINK("#"&A1,"Go")"##).unwrap();
        session_set_cell(0, 2, 1, r#"=HYPERLINK("https://example.com","site")"#).unwrap();
        session_set_cell(0, 3, 1, "=1+1").unwrap();

        let link = at(0, 1, 1);
        assert_eq!(link["location"], "Sheet2!B4");
        assert_eq!(link["target"], serde_json::Value::Null);
        assert_eq!(link["formula"], true);
        assert_eq!(at(0, 2, 1)["target"], "https://example.com");
        assert_eq!(at(0, 3, 1), serde_json::Value::Null);

        let cells: Vec<serde_json::Value> =
            serde_json::from_str(&session_hyperlink_cells(0, 0, 0, 9, 9)).unwrap();
        assert_eq!(
            cells.len(),
            2,
            "the two HYPERLINK cells, not =1+1: {cells:?}"
        );

        session_set_hyperlink(0, 1, 1, "", "Sheet1!Z9", "", "").unwrap();
        assert_eq!(at(0, 1, 1)["location"], "Sheet1!Z9");
        assert_eq!(at(0, 1, 1)["formula"], false);
    }

    #[test]
    fn a_huge_stored_link_is_clamped_to_the_window() {
        session_new();
        session_set_hyperlink(0, 0, 0, "https://example.com", "", "", "").unwrap();
        edit_sheet_metadata(0, |_, data| {
            data.hyperlinks[0].range =
                CellRange::new(CellRef::new(0, 0), CellRef::new(1_048_575, 0));
        })
        .unwrap();
        let cells: Vec<serde_json::Value> =
            serde_json::from_str(&session_hyperlink_cells(0, 10, 0, 12, 3)).unwrap();
        assert_eq!(cells.len(), 3);
    }
}

#[cfg(test)]
mod sheet_quoting_tests {
    use super::sheet_name_quoted;

    #[test]
    fn a_sheet_named_like_a_reference_is_quoted() {
        for (name, want) in [
            ("Sheet1", "Sheet1"),
            ("Data_2", "Data_2"),
            ("A1", "'A1'"),
            ("R1C1", "'R1C1'"),
            ("XFD1048576", "'XFD1048576'"),
            ("R", "'R'"),
            ("C", "'C'"),
            ("2024", "'2024'"),
            ("My Sheet", "'My Sheet'"),
            ("Bob's", "'Bob''s'"),
            ("a!b", "'a!b'"),
        ] {
            assert_eq!(sheet_name_quoted(name), want, "{name}");
        }
    }
}

#[cfg(test)]
mod current_region {
    use super::session_block_bounds;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};
    use crate::sheets::wasm::{WorkbookSession, set_session};

    fn sheet_with(cells: &[(u32, u32)]) {
        let mut workbook = Workbook::new(Id::from_parts(0x5742, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(0x5348, 1)), "Sheet1");
        for &(r, c) in cells {
            sheet.cells.set(
                CellRef::new(r, c),
                Cell::value(CellValue::Number(f64::from(r * 10 + c))),
            );
        }
        workbook.sheets.push(sheet);
        set_session(WorkbookSession::from_workbook(workbook));
    }

    #[test]
    fn a_diagonal_neighbour_is_part_of_the_region() {
        sheet_with(&[(0, 0), (1, 1)]);
        assert_eq!(
            session_block_bounds(0, 0, 0),
            r#"{"r0":0,"c0":0,"r1":1,"c1":1}"#
        );
    }

    #[test]
    fn the_region_grows_until_every_edge_is_blank() {
        sheet_with(&[(0, 0), (1, 0), (2, 0), (2, 1), (3, 1)]);
        assert_eq!(
            session_block_bounds(0, 0, 0),
            r#"{"r0":0,"c0":0,"r1":3,"c1":1}"#
        );
    }

    #[test]
    fn a_blank_column_ends_the_region() {
        sheet_with(&[(0, 0), (0, 1), (1, 0), (1, 1), (0, 3), (1, 3), (2, 3)]);
        assert_eq!(
            session_block_bounds(0, 1, 1),
            r#"{"r0":0,"c0":0,"r1":1,"c1":1}"#
        );
        assert_eq!(
            session_block_bounds(0, 2, 3),
            r#"{"r0":0,"c0":3,"r1":2,"c1":3}"#
        );
    }

    #[test]
    fn a_tall_table_is_measured_in_linear_lookups() {
        use std::cell::Cell as Counter;
        const H: u32 = 16_000;
        const W: u32 = 10;
        for (h, w) in [(H, W), (W, H)] {
            for (sr, sc) in [(0, 0), (h - 1, w - 1)] {
                let lookups = Counter::new(0u64);
                let filled = |r: u32, c: u32| {
                    lookups.set(lookups.get() + 1);
                    r < h && c < w
                };
                assert_eq!(super::current_region(filled, sr, sc), (0, 0, h - 1, w - 1));
                let budget = 10 * u64::from(h + w);
                assert!(
                    lookups.get() <= budget,
                    "{} lookups for a {h} x {w} table from ({sr},{sc}), budget {budget}",
                    lookups.get()
                );
            }
        }
    }
}
