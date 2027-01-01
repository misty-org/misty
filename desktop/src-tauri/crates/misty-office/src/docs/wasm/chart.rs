use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::docs::edit::{Operation, Pos, refusal};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Axis, AxisKind, AxisPosition, Chart, ChartGroupKind, ChartId, ChartText, ChartTitle,
    ChartValue, DataRange, Legend, LegendPosition, MAX_CHART_DATA_POINTS, MAX_CHART_NUMBER_BYTES,
    MAX_CHART_SERIES_PER_GROUP, MAX_CHART_TEXT_BYTES, Series,
};
use crate::docs::model::v1::{ChartContainer, ChartXml, chart_child_rank};
use crate::docs::transaction::{Coalesce, Origin};

use crate::docs::wasm::{
    EditResult, WasmDocument, chart_colors_by_point, chart_group_for_kind, damage_of, node_id,
    node_id_msg, to_js, unpainted_chart_refusal,
};

mod format;
#[cfg(test)]
mod format_tests;
use format::{
    COMBINABLE, DASHES, FontsPatch, FontsView, NUMBER_FORMATS, SeriesFormatPatch, SeriesFormatView,
    apply_axis_title, apply_fonts, apply_series, fonts_view, number_format_value, plot_order,
    prune_orphaned_axes, role_axis_index, series_views,
};

pub(crate) const CHART_GALLERY: [&str; 17] = [
    "column",
    "column-stacked",
    "column-percent",
    "line",
    "line-markers",
    "line-stacked",
    "line-percent",
    "pie",
    "doughnut",
    "bar",
    "bar-stacked",
    "bar-percent",
    "area",
    "area-stacked",
    "area-percent",
    "scatter",
    "scatter-smooth",
];

pub(crate) const fn chart_kind_token(group: ChartGroupKind) -> &'static str {
    use crate::docs::model::v1::{BarDirection, BarGrouping, Grouping, ScatterStyle};
    match group {
        ChartGroupKind::Bar {
            direction,
            grouping,
            ..
        } => match (direction, grouping) {
            (BarDirection::Column, BarGrouping::Stacked) => "column-stacked",
            (BarDirection::Column, BarGrouping::PercentStacked) => "column-percent",
            (BarDirection::Column, _) => "column",
            (BarDirection::Bar, BarGrouping::Stacked) => "bar-stacked",
            (BarDirection::Bar, BarGrouping::PercentStacked) => "bar-percent",
            (BarDirection::Bar, _) => "bar",
        },
        ChartGroupKind::Line { grouping, marker } => match grouping {
            Grouping::Stacked => "line-stacked",
            Grouping::PercentStacked => "line-percent",
            Grouping::Standard if marker => "line-markers",
            Grouping::Standard => "line",
        },
        ChartGroupKind::Area { grouping } => match grouping {
            Grouping::Stacked => "area-stacked",
            Grouping::PercentStacked => "area-percent",
            Grouping::Standard => "area",
        },
        ChartGroupKind::Pie { .. } => "pie",
        ChartGroupKind::Doughnut { .. } => "doughnut",
        ChartGroupKind::Scatter { style } => match style {
            ScatterStyle::Smooth | ScatterStyle::SmoothMarker => "scatter-smooth",
            _ => "scatter",
        },
    }
}

fn legend_token(legend: Option<&Legend>) -> &'static str {
    match legend.map(|legend| legend.position) {
        None => "none",
        Some(LegendPosition::Bottom) => "bottom",
        Some(LegendPosition::Left) => "left",
        Some(LegendPosition::Right) => "right",
        Some(LegendPosition::Top) => "top",
        Some(LegendPosition::TopRight) => "topRight",
    }
}

fn legend_position(token: &str) -> Result<Option<LegendPosition>, String> {
    let position = match token {
        "none" => return Ok(None),
        "bottom" => LegendPosition::Bottom,
        "left" => LegendPosition::Left,
        "right" => LegendPosition::Right,
        "top" => LegendPosition::Top,
        "topRight" => LegendPosition::TopRight,
        other => {
            return Err(refusal::marked(
                "chart.legend-unknown",
                &format!(
                    "A chart legend can sit at the bottom, left, right, top or top \
                     right, or be hidden; there is no {other} position."
                ),
            ));
        }
    };
    Ok(Some(position))
}

const fn plots_x_values(group: ChartGroupKind) -> bool {
    matches!(group, ChartGroupKind::Scatter { .. })
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChartDataView {
    pub(crate) node: String,
    pub(crate) kind: &'static str,
    pub(crate) kinds: Vec<&'static str>,
    pub(crate) editable: bool,
    pub(crate) reason: String,
    pub(crate) replaces_workbook: bool,
    pub(crate) code: String,
    pub(crate) first_column: &'static str,
    pub(crate) title: String,
    pub(crate) legend: &'static str,
    pub(crate) series: Vec<String>,
    pub(crate) labels: Vec<String>,
    pub(crate) cells: Vec<Vec<String>>,
    pub(crate) max_series: usize,
    pub(crate) max_rows: usize,
    pub(crate) title_limit: usize,
    /// The chart's elements and axes — what a chart's elements menu and
    /// settings show.
    pub(crate) format: ChartFormatView,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AxisView {
    pub(crate) present: bool,
    pub(crate) visible: bool,
    pub(crate) numeric: bool,
    pub(crate) minimum: String,
    pub(crate) maximum: String,
    pub(crate) reverse: bool,
    pub(crate) gridlines: bool,
    pub(crate) title: String,
    pub(crate) number_format: String,
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChartFormatView {
    pub(crate) has_axes: bool,
    pub(crate) title_overlay: bool,
    pub(crate) legend_overlay: bool,
    pub(crate) data_labels: bool,
    pub(crate) label_position: &'static str,
    pub(crate) label_positions: Vec<&'static str>,
    pub(crate) horizontal_axis: AxisView,
    pub(crate) vertical_axis: AxisView,
    pub(crate) palette: &'static str,
    pub(crate) palettes: Vec<&'static str>,
    pub(crate) swatches: Vec<Vec<String>>,
    pub(crate) fonts: FontsView,
    pub(crate) series: Vec<SeriesFormatView>,
    pub(crate) combo: bool,
    pub(crate) combinable: Vec<&'static str>,
    pub(crate) dashes: Vec<&'static str>,
    pub(crate) number_formats: Vec<&'static str>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct ChartDataPatch {
    kind: String,
    title: String,
    legend: String,
    series: Vec<String>,
    labels: Vec<String>,
    cells: Vec<Vec<String>>,
    format: Option<ChartFormatPatch>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct ChartFormatPatch {
    title_overlay: Option<bool>,
    legend_overlay: Option<bool>,
    data_labels: Option<bool>,
    label_position: Option<String>,
    horizontal_axis: Option<AxisPatch>,
    vertical_axis: Option<AxisPatch>,
    palette: Option<String>,
    fonts: Option<FontsPatch>,
    series: Option<Vec<SeriesFormatPatch>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct AxisPatch {
    visible: Option<bool>,
    minimum: Option<String>,
    maximum: Option<String>,
    reverse: Option<bool>,
    gridlines: Option<bool>,
    title: Option<String>,
    number_format: Option<String>,
}

pub(crate) const CHART_PALETTES: [&str; 7] = [
    "colorful", "mono-1", "mono-2", "mono-3", "mono-4", "mono-5", "mono-6",
];

fn palette_fill(
    token: &str,
    index: usize,
) -> Result<Option<crate::docs::model::v1::Color>, String> {
    use crate::docs::model::v1::{Color, ThemeColor, ThemeColorRef};
    if token == "colorful" {
        return Ok(None);
    }
    let slot = match token {
        "mono-1" => ThemeColorRef::Accent1,
        "mono-2" => ThemeColorRef::Accent2,
        "mono-3" => ThemeColorRef::Accent3,
        "mono-4" => ThemeColorRef::Accent4,
        "mono-5" => ThemeColorRef::Accent5,
        "mono-6" => ThemeColorRef::Accent6,
        other => {
            return Err(refusal::marked(
                "chart.palette-unknown",
                &format!("There is no chart colour palette called {other}."),
            ));
        }
    };
    const STEPS: [(Option<u8>, Option<u8>); 6] = [
        (None, None),
        (None, Some(0xBF)),
        (Some(0x99), None),
        (None, Some(0x80)),
        (Some(0x66), None),
        (None, Some(0x4D)),
    ];
    let (theme_tint, theme_shade) = STEPS[index % STEPS.len()];
    Ok(Some(Color::Theme(ThemeColor {
        slot,
        theme_tint,
        theme_shade,
    })))
}

fn palette_swatches(definitions: &crate::docs::model::v1::Definitions) -> Vec<Vec<String>> {
    use crate::docs::model::v1::{Color, ThemeColor, ThemeColorRef};
    let hex = |color: Color| {
        let [r, g, b, _] = crate::docs::layout::flow::chart_color_rgba(definitions, color);
        format!("#{r:02X}{g:02X}{b:02X}")
    };
    const ROTATION: [ThemeColorRef; 4] = [
        ThemeColorRef::Accent1,
        ThemeColorRef::Accent2,
        ThemeColorRef::Accent3,
        ThemeColorRef::Accent4,
    ];
    CHART_PALETTES
        .iter()
        .map(|token| {
            (0..4)
                .map(|index| match palette_fill(token, index) {
                    Ok(Some(color)) => hex(color),
                    _ => hex(Color::Theme(ThemeColor {
                        slot: ROTATION[index],
                        theme_tint: None,
                        theme_shade: None,
                    })),
                })
                .collect()
        })
        .collect()
}

const fn label_positions(kind: ChartGroupKind) -> &'static [&'static str] {
    use crate::docs::model::v1::BarGrouping;
    match kind {
        ChartGroupKind::Bar {
            grouping: BarGrouping::Clustered | BarGrouping::Standard,
            ..
        } => &["outsideEnd", "insideEnd", "center", "insideBase"],
        ChartGroupKind::Bar { .. } => &["insideEnd", "center", "insideBase"],
        ChartGroupKind::Line { .. } | ChartGroupKind::Scatter { .. } => {
            &["top", "bottom", "left", "right", "center"]
        }
        ChartGroupKind::Area { .. }
        | ChartGroupKind::Pie { .. }
        | ChartGroupKind::Doughnut { .. } => &[],
    }
}

fn label_position_value(token: &str) -> Option<crate::docs::model::v1::DataLabelPosition> {
    use crate::docs::model::v1::DataLabelPosition as P;
    Some(match token {
        "outsideEnd" => P::OutsideEnd,
        "insideEnd" => P::InsideEnd,
        "center" => P::Center,
        "insideBase" => P::InsideBase,
        "top" => P::Top,
        "bottom" => P::Bottom,
        "left" => P::Left,
        "right" => P::Right,
        _ => return None,
    })
}

const fn label_position_token(
    position: Option<crate::docs::model::v1::DataLabelPosition>,
) -> &'static str {
    use crate::docs::model::v1::DataLabelPosition as P;
    match position {
        Some(P::OutsideEnd) => "outsideEnd",
        Some(P::InsideEnd) => "insideEnd",
        Some(P::Center) => "center",
        Some(P::InsideBase) => "insideBase",
        Some(P::Top) => "top",
        Some(P::Bottom) => "bottom",
        Some(P::Left) => "left",
        Some(P::Right) => "right",
        Some(P::BestFit) | None => "",
    }
}

fn is_horizontal(axis: &Axis) -> bool {
    match axis.position {
        Some(AxisPosition::Bottom | AxisPosition::Top) => true,
        Some(AxisPosition::Left | AxisPosition::Right) => false,
        None => axis.kind != AxisKind::Value,
    }
}

fn axis_view(chart: &Chart, horizontal: bool) -> AxisView {
    role_axis_index(chart, horizontal)
        .map(|index| &chart.plot_area.axes[index])
        .map_or_else(AxisView::default, |axis| AxisView {
            present: true,
            visible: !axis.deleted,
            numeric: axis.kind == crate::docs::model::v1::AxisKind::Value,
            minimum: axis.minimum.clone().unwrap_or_default(),
            maximum: axis.maximum.clone().unwrap_or_default(),
            reverse: axis.orientation == crate::docs::model::v1::AxisOrientation::MaxMin,
            gridlines: axis.major_gridlines,
            title: axis
                .title
                .as_ref()
                .and_then(|title| title.text.as_ref())
                .map(|text| text.text.clone())
                .unwrap_or_default(),
            number_format: axis.number_format.clone().unwrap_or_default(),
        })
}

fn current_palette(series: &[&Series]) -> &'static str {
    CHART_PALETTES
        .iter()
        .copied()
        .find(|token| {
            series.iter().enumerate().all(|(index, series)| {
                palette_fill(token, index).is_ok_and(|fill| fill == series.fill)
            })
        })
        .unwrap_or("")
}

fn plotted(chart: &Chart) -> Vec<&Series> {
    plot_order(chart)
        .into_iter()
        .map(|(group, index)| &chart.plot_area.groups[group].series[index])
        .collect()
}

fn format_view(
    chart: &Chart,
    definitions: &crate::docs::model::v1::Definitions,
) -> ChartFormatView {
    let group = chart.plot_area.groups.first();
    let series = plotted(chart);
    let first_labels = series.first().and_then(|series| series.data_labels);
    ChartFormatView {
        has_axes: !chart.plot_area.axes.is_empty(),
        title_overlay: chart.title.as_ref().is_some_and(|title| title.overlay),
        legend_overlay: chart.legend.as_ref().is_some_and(|legend| legend.overlay),
        data_labels: first_labels.is_some_and(|labels| labels.show_value || labels.show_percent),
        label_position: label_position_token(first_labels.and_then(|labels| labels.position)),
        label_positions: group.map_or_else(Vec::new, |group| label_positions(group.kind).to_vec()),
        horizontal_axis: axis_view(chart, true),
        vertical_axis: axis_view(chart, false),
        palette: current_palette(&series),
        palettes: CHART_PALETTES.to_vec(),
        swatches: palette_swatches(definitions),
        fonts: fonts_view(chart, definitions),
        series: series_views(chart, definitions),
        combo: chart.plot_area.groups.len() > 1,
        combinable: COMBINABLE.to_vec(),
        dashes: DASHES.to_vec(),
        number_formats: NUMBER_FORMATS.to_vec(),
    }
}

fn apply_axis(axis: &mut Axis, patch: &AxisPatch, role: &str) -> Result<(), String> {
    if let Some(title) = &patch.title {
        apply_axis_title(axis, title, role)?;
    }
    if let Some(format) = &patch.number_format {
        axis.number_format = number_format_value(format, &format!("the {role} axis"))?;
        axis.retained.retain(|fragment| fragment.name != "numFmt");
    }
    if let Some(visible) = patch.visible {
        axis.deleted = !visible;
    }
    if let Some(reverse) = patch.reverse {
        axis.orientation = if reverse {
            crate::docs::model::v1::AxisOrientation::MaxMin
        } else {
            crate::docs::model::v1::AxisOrientation::MinMax
        };
    }
    if let Some(gridlines) = patch.gridlines {
        axis.major_gridlines = gridlines;
    }
    for (value, slot, which) in [
        (&patch.minimum, &mut axis.minimum, "minimum"),
        (&patch.maximum, &mut axis.maximum, "maximum"),
    ] {
        let Some(text) = value else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            *slot = None;
            continue;
        }
        if axis.kind != AxisKind::Value {
            return Err(refusal::marked(
                "chart.axis-not-numeric",
                &format!("The {role} axis shows categories, so it has no {which}."),
            ));
        }
        if trimmed.len() > MAX_CHART_NUMBER_BYTES
            || ChartValue::Number(trimmed.to_owned()).as_f64().is_none()
        {
            return Err(refusal::marked(
                "chart.axis-bound",
                &format!("“{trimmed}” is not a number, so it cannot be the {role} axis {which}."),
            ));
        }
        *slot = Some(trimmed.to_owned());
    }
    let bound = |slot: &Option<String>| {
        slot.as_deref()
            .and_then(|text| ChartValue::Number(text.to_owned()).as_f64())
    };
    if let (Some(minimum), Some(maximum)) = (bound(&axis.minimum), bound(&axis.maximum))
        && minimum >= maximum
    {
        return Err(refusal::marked(
            "chart.axis-range",
            &format!("The {role} axis minimum must be smaller than its maximum."),
        ));
    }
    Ok(())
}

fn apply_format(next: &mut Chart, format: &ChartFormatPatch) -> Result<(), String> {
    if let Some(overlay) = format.title_overlay
        && let Some(title) = next.title.as_mut()
    {
        title.overlay = overlay;
    }
    if let Some(overlay) = format.legend_overlay
        && let Some(legend) = next.legend.as_mut()
    {
        legend.overlay = overlay;
    }
    if let Some(token) = format.palette.as_deref() {
        for (index, (group, at)) in plot_order(next).into_iter().enumerate() {
            let series = &mut next.plot_area.groups[group].series[at];
            series.fill = palette_fill(token, index)?;
            if let Some(line) = series.line.as_mut() {
                line.color = None;
            }
            if series.line == Some(crate::docs::model::v1::ChartLine::default()) {
                series.line = None;
            }
            series.retained.retain(|fragment| fragment.name != "spPr");
        }
    }
    if let Some(patches) = &format.series {
        apply_series(next, patches)?;
    }
    if (format.data_labels.is_some() || format.label_position.is_some())
        && let Some(first) = next.plot_area.groups.first()
    {
        let kind = first.kind;
        let token = match format.label_position.as_deref() {
            None | Some("") => None,
            Some(token) => {
                if !label_positions(kind).contains(&token) {
                    return Err(refusal::marked(
                        "chart.label-position",
                        &format!(
                            "A {} chart cannot place its labels at “{token}”.",
                            chart_kind_token(kind)
                        ),
                    ));
                }
                Some(token)
            }
        };
        let on = format.data_labels.unwrap_or_else(|| {
            plotted(next)
                .first()
                .is_some_and(|series| series.data_labels.is_some())
        });
        for group in &mut next.plot_area.groups {
            let position = token
                .filter(|token| label_positions(group.kind).contains(token))
                .and_then(label_position_value);
            group.retained.retain(|fragment| fragment.name != "dLbls");
            for series in &mut group.series {
                series.retained.retain(|fragment| fragment.name != "dLbls");
                series.data_labels = on.then(|| crate::docs::model::v1::DataLabels {
                    show_value: true,
                    position,
                    ..crate::docs::model::v1::DataLabels::default()
                });
            }
        }
    }
    for (patch, horizontal, role) in [
        (&format.horizontal_axis, true, "horizontal"),
        (&format.vertical_axis, false, "vertical"),
    ] {
        let Some(patch) = patch else {
            continue;
        };
        let index = role_axis_index(next, horizontal).ok_or_else(|| {
            refusal::marked("chart.no-axis", &format!("This chart has no {role} axis."))
        })?;
        apply_axis(&mut next.plot_area.axes[index], patch, role)?;
    }
    if let Some(fonts) = &format.fonts {
        apply_fonts(next, fonts)?;
    }
    Ok(())
}

fn chart_authoring_refusal(chart: &Chart) -> Option<String> {
    if !chart.coverage.permits_regeneration() {
        return Some(refusal::marked(
            "chart.partial-coverage",
            "This chart uses features this build does not model yet, so its data \
             cannot be rewritten without losing them.",
        ));
    }
    let groups = &chart.plot_area.groups;
    if groups.len() > 1 && groups.iter().any(|group| plots_x_values(group.kind)) {
        return Some(refusal::marked(
            "chart.scatter-combo",
            "This chart combines a scatter chart with another chart type, whose x \
             values and category names cannot share one data grid.",
        ));
    }
    None
}

fn dense_cells(range: Option<&DataRange>, rows: usize) -> Vec<String> {
    let mut out = vec![String::new(); rows];
    let Some(range) = range else {
        return out;
    };
    for (index, value) in &range.points {
        let Ok(index) = usize::try_from(*index) else {
            continue;
        };
        if index >= rows {
            continue;
        }
        out[index] = match value {
            ChartValue::Number(text) | ChartValue::Text(text) => text.clone(),
            ChartValue::Blank => String::new(),
        };
    }
    out
}

fn row_count<'a>(series: impl IntoIterator<Item = &'a Series>) -> usize {
    let extent = |range: Option<&DataRange>| {
        range.map_or(0, |range| {
            let declared = usize::try_from(range.point_count).unwrap_or(0);
            let highest = range
                .points
                .iter()
                .filter_map(|(index, _)| usize::try_from(*index).ok())
                .map(|index| index + 1)
                .max()
                .unwrap_or(0);
            declared.max(highest)
        })
    };
    series
        .into_iter()
        .map(|series| {
            extent(Some(&series.values))
                .max(extent(series.categories.as_ref()))
                .max(extent(series.x_values.as_ref()))
        })
        .max()
        .unwrap_or(0)
}

fn chart_view(
    object: NodeId,
    chart: &Chart,
    definitions: &crate::docs::model::v1::Definitions,
) -> ChartDataView {
    let group = chart.plot_area.groups.first();
    let kind = group.map_or("column", |group| chart_kind_token(group.kind));
    let series = plotted(chart);
    let rows = row_count(series.iter().copied());
    let scatter = group.is_some_and(|group| plots_x_values(group.kind));
    let labels = dense_cells(
        series.first().and_then(|first| {
            if scatter {
                first.x_values.as_ref()
            } else {
                first.categories.as_ref()
            }
        }),
        rows,
    );
    let columns: Vec<Vec<String>> = series
        .iter()
        .map(|series| dense_cells(Some(&series.values), rows))
        .collect();
    let refusal = chart_authoring_refusal(chart);
    let (reason, code) = refusal.as_deref().map_or_else(
        || (String::new(), String::new()),
        |marked| {
            let (sentence, code) = refusal::split(marked);
            (
                sentence
                    .strip_prefix(refusal::MARKER)
                    .unwrap_or(sentence)
                    .to_owned(),
                code.unwrap_or_default().to_owned(),
            )
        },
    );
    ChartDataView {
        node: object.to_string(),
        kind,
        kinds: CHART_GALLERY.to_vec(),
        editable: refusal.is_none(),
        reason,
        replaces_workbook: chart.external_data.is_some(),
        code,
        first_column: if scatter { "x" } else { "category" },
        title: chart
            .title
            .as_ref()
            .and_then(|title| title.text.as_ref())
            .map(|text| text.text.clone())
            .unwrap_or_default(),
        legend: legend_token(chart.legend.as_ref()),
        series: series
            .iter()
            .map(|series| {
                series
                    .name
                    .as_ref()
                    .map(|name| name.text.clone())
                    .unwrap_or_default()
            })
            .collect(),
        labels,
        cells: (0..rows)
            .map(|row| {
                columns
                    .iter()
                    .map(|column| column[row].clone())
                    .collect::<Vec<String>>()
            })
            .collect(),
        max_series: MAX_CHART_SERIES_PER_GROUP,
        max_rows: MAX_CHART_DATA_POINTS,
        title_limit: MAX_CHART_TEXT_BYTES,
        format: format_view(chart, definitions),
    }
}

fn standard_axes(scatter: bool) -> (Vec<u32>, Vec<Axis>) {
    (
        vec![1, 2],
        vec![
            Axis {
                id: 1,
                kind: if scatter {
                    AxisKind::Value
                } else {
                    AxisKind::Category
                },
                position: Some(AxisPosition::Bottom),
                cross_axis_id: Some(2),
                ..Axis::default()
            },
            Axis {
                id: 2,
                kind: AxisKind::Value,
                position: Some(AxisPosition::Left),
                major_gridlines: true,
                cross_axis_id: Some(1),
                ..Axis::default()
            },
        ],
    )
}

fn keep_carried(fragments: &[ChartXml], container: ChartContainer, drop: &[&str]) -> Vec<ChartXml> {
    fragments
        .iter()
        .filter(|fragment| chart_child_rank(container, &fragment.name).is_some())
        .filter(|fragment| !drop.contains(&fragment.name.as_str()))
        .cloned()
        .collect()
}

fn check_name(text: &str, what: &str) -> Result<(), String> {
    if text.len() <= MAX_CHART_TEXT_BYTES {
        return Ok(());
    }
    Err(refusal::marked(
        "chart.name-too-long",
        &format!(
            "{what} is {} bytes long; a chart name can hold at most {}.",
            text.len(),
            MAX_CHART_TEXT_BYTES
        ),
    ))
}

fn cell_value(text: &str, row: usize, series: &str) -> Result<ChartValue, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(ChartValue::Blank);
    }
    if trimmed.len() > MAX_CHART_NUMBER_BYTES {
        return Err(refusal::marked(
            "chart.number-too-long",
            &format!(
                "The value in row {} of “{series}” is {} characters long; a chart \
                 number can hold at most {}.",
                row + 1,
                trimmed.len(),
                MAX_CHART_NUMBER_BYTES
            ),
        ));
    }
    let value = ChartValue::Number(trimmed.to_owned());
    if value.as_f64().is_none() {
        return Err(refusal::marked(
            "chart.not-a-number",
            &format!(
                "“{trimmed}” in row {} of “{series}” is not a number. Type a number \
                 like 4.3, or clear the cell to leave a gap.",
                row + 1
            ),
        ));
    }
    Ok(value)
}

fn authored_range(values: Vec<ChartValue>, previous: Option<&DataRange>) -> DataRange {
    DataRange {
        formula: None,
        point_count: u32::try_from(values.len()).unwrap_or(u32::MAX),
        points: values
            .into_iter()
            .enumerate()
            .map(|(index, value)| (u32::try_from(index).unwrap_or(u32::MAX), value))
            .collect(),
        number_format: previous.and_then(|range| range.number_format.clone()),
    }
}

fn apply_chart_patch(chart: &Chart, patch: &ChartDataPatch) -> Result<Chart, String> {
    let previous = chart
        .plot_area
        .groups
        .first()
        .ok_or_else(|| {
            refusal::marked(
                "chart.no-plot-area",
                "This chart has no plot area to put data in.",
            )
        })?
        .clone();
    let family_changed = chart_kind_token(previous.kind) != patch.kind;
    let kind = if family_changed {
        chart_group_for_kind(&patch.kind).ok_or_else(|| unpainted_chart_refusal(&patch.kind))?
    } else {
        previous.kind
    };

    let rows = patch.labels.len();
    let columns = patch.series.len();
    if rows == 0 || columns == 0 {
        return Err(refusal::marked(
            "chart.empty-data",
            "A chart needs at least one row of data and at least one series.",
        ));
    }
    if rows > MAX_CHART_DATA_POINTS {
        return Err(refusal::marked(
            "chart.too-many-rows",
            &format!(
                "A chart series can hold at most {MAX_CHART_DATA_POINTS} values; \
                 this would need {rows}."
            ),
        ));
    }
    if columns > MAX_CHART_SERIES_PER_GROUP {
        return Err(refusal::marked(
            "chart.too-many-series",
            &format!(
                "A chart can hold at most {MAX_CHART_SERIES_PER_GROUP} series; this \
                 would need {columns}."
            ),
        ));
    }
    check_name(&patch.title, "The chart title")?;
    for name in &patch.series {
        check_name(name, &format!("The series name “{name}”"))?;
    }

    let scatter = plots_x_values(kind);
    let first_column: Vec<ChartValue> = if scatter {
        patch
            .labels
            .iter()
            .enumerate()
            .map(|(row, text)| cell_value(text, row, "X values"))
            .collect::<Result<_, _>>()?
    } else {
        patch
            .labels
            .iter()
            .map(|text| -> Result<ChartValue, String> {
                check_name(text, &format!("The row name “{text}”"))?;
                Ok(if text.is_empty() {
                    ChartValue::Blank
                } else {
                    ChartValue::Text(text.clone())
                })
            })
            .collect::<Result<_, _>>()?
    };

    let order = plot_order(chart);
    let groups_before = &chart.plot_area.groups;
    let home = |column: usize| -> usize {
        if family_changed {
            0
        } else {
            order
                .get(column)
                .or_else(|| order.last())
                .map_or(0, |&(group, _)| group)
        }
    };
    let mut buckets: Vec<Vec<Series>> = vec![
        Vec::new();
        if family_changed {
            1
        } else {
            groups_before.len()
        }
    ];
    for (column, name) in patch.series.iter().enumerate() {
        let old = order
            .get(column)
            .map(|&(group, index)| &groups_before[group].series[index]);
        let group = home(column);
        let kind = if family_changed {
            kind
        } else {
            groups_before[group].kind
        };
        let series = &mut buckets[group];
        let values: Vec<ChartValue> = (0..rows)
            .map(|row| {
                let text = patch
                    .cells
                    .get(row)
                    .and_then(|cells| cells.get(column))
                    .map_or("", String::as_str);
                cell_value(text, row, name)
            })
            .collect::<Result<_, _>>()?;
        let labels = authored_range(
            first_column.clone(),
            old.and_then(|old| {
                if scatter {
                    old.x_values.as_ref()
                } else {
                    old.categories.as_ref()
                }
            }),
        );
        let admits = |name| chart_child_rank(ChartContainer::Series(kind), name).is_some();
        series.push(Series {
            trendlines: if admits("trendline") {
                old.map_or_else(Vec::new, |old| old.trendlines.clone())
            } else {
                Vec::new()
            },
            error_bars: if admits("errBars") {
                old.map_or_else(Vec::new, |old| old.error_bars.clone())
            } else {
                Vec::new()
            },
            retained: old.map_or_else(Vec::new, |old| {
                keep_carried(&old.retained, ChartContainer::Series(kind), &[])
            }),
            index: u32::try_from(column).unwrap_or(u32::MAX),
            order: u32::try_from(column).unwrap_or(u32::MAX),
            name: (!name.is_empty()).then(|| ChartText {
                text: name.clone(),
                formula: None,
            }),
            categories: (!scatter).then(|| labels.clone()),
            values: authored_range(values, old.map(|old| &old.values)),
            x_values: scatter.then_some(labels),
            fill: old.and_then(|old| old.fill),
            line: old.and_then(|old| old.line),
            smooth: old.is_some_and(|old| old.smooth),
            data_labels: old.and_then(|old| old.data_labels),
        });
    }

    let by_point = chart_colors_by_point(kind);
    let (axis_ids, axes) = if by_point {
        (Vec::new(), Vec::new())
    } else if chart.plot_area.axes.is_empty() {
        standard_axes(scatter)
    } else {
        let mut axes = chart.plot_area.axes.clone();
        if family_changed
            && let Some(bottom) = axes
                .iter_mut()
                .find(|axis| axis.position == Some(AxisPosition::Bottom))
        {
            bottom.kind = if scatter {
                AxisKind::Value
            } else {
                AxisKind::Category
            };
            bottom.retained =
                keep_carried(&bottom.retained, ChartContainer::Axis(bottom.kind), &[]);
        }
        let ids = if previous.axis_ids.is_empty() {
            axes.iter().map(|axis| axis.id).collect()
        } else {
            previous.axis_ids.clone()
        };
        (ids, axes)
    };

    let mut next = chart.clone();
    next.title = if patch.title.trim().is_empty() {
        None
    } else {
        let previous_title = chart.title.as_ref();
        let same_text = previous_title
            .and_then(|title| title.text.as_ref())
            .is_some_and(|text| text.text == patch.title && text.formula.is_none());
        Some(ChartTitle {
            font: previous_title.and_then(|title| title.font.clone()),
            retained: previous_title.map_or_else(Vec::new, |title| {
                keep_carried(
                    &title.retained,
                    ChartContainer::Title,
                    if same_text { &[] } else { &["tx"] },
                )
            }),
            text: Some(ChartText {
                text: patch.title.clone(),
                formula: None,
            }),
            overlay: previous_title.is_some_and(|title| title.overlay),
        })
    };
    next.auto_title_deleted = next.title.is_none();
    next.legend = legend_position(&patch.legend)?.map(|position| Legend {
        font: chart.legend.as_ref().and_then(|legend| legend.font.clone()),
        retained: chart.legend.as_ref().map_or_else(Vec::new, |legend| {
            keep_carried(&legend.retained, ChartContainer::Legend, &[])
        }),
        position,
        overlay: chart.legend.as_ref().is_some_and(|legend| legend.overlay),
    });
    next.vary_colors = by_point;
    next.plot_area.axes = axes;
    next.plot_area.groups = if family_changed {
        let series = buckets.into_iter().flatten().collect();
        vec![crate::docs::model::v1::ChartGroup {
            retained: keep_carried(&previous.retained, ChartContainer::Group(kind), &[]),
            kind,
            series,
            axis_ids,
            vary_colors: by_point,
        }]
    } else {
        groups_before
            .iter()
            .zip(buckets)
            .enumerate()
            .filter(|(_, (_, series))| !series.is_empty())
            .map(|(at, (group, series))| crate::docs::model::v1::ChartGroup {
                retained: keep_carried(&group.retained, ChartContainer::Group(group.kind), &[]),
                kind: group.kind,
                series,
                axis_ids: if at == 0 {
                    axis_ids.clone()
                } else {
                    group.axis_ids.clone()
                },
                vary_colors: if at == 0 { by_point } else { group.vary_colors },
            })
            .collect()
    };
    prune_orphaned_axes(chart, &mut next);
    if let Some(format) = &patch.format {
        apply_format(&mut next, format)?;
    }
    Ok(next)
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = chartData)]
    #[must_use]
    pub fn chart_data(&self, node: &str) -> String {
        let Ok(object) = node_id_msg(node) else {
            return String::new();
        };
        let Some((_, chart)) = self
            .document
            .definitions()
            .charts
            .iter()
            .find(|(_, chart)| chart.object == object)
        else {
            return String::new();
        };
        let view = chart_view(object, chart, self.document.definitions());
        serde_json::to_string(&view).unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setChartData)]
    pub fn set_chart_data(&mut self, node: &str, patch: &str) -> Result<EditResult, JsValue> {
        let object = node_id(node)?;
        let patch: ChartDataPatch = serde_json::from_str(patch).map_err(|err| {
            to_js(refusal::marked(
                "chart.payload-unreadable",
                &format!("The chart editor sent data this build could not read: {err}"),
            ))
        })?;
        let (id, chart) = self
            .document
            .definitions()
            .charts
            .iter()
            .find(|(_, chart)| chart.object == object)
            .map(|(id, chart)| (*id, chart.clone()))
            .ok_or_else(|| {
                to_js(refusal::marked(
                    "chart.not-a-chart",
                    "That object is not a chart, so it has no data to edit.",
                ))
            })?;
        if let Some(refused) = chart_authoring_refusal(&chart) {
            return Err(to_js(refused));
        }
        let next = apply_chart_patch(&chart, &patch).map_err(to_js)?;
        if next == chart {
            return Err(to_js(refusal::marked(
                "chart.unchanged",
                "That chart already holds exactly this data.",
            )));
        }
        let mut next = next;
        next.dirty = true;
        self.write_chart_definition(object, id, next).map_err(to_js)
    }
}

impl WasmDocument {
    fn write_chart_definition(
        &mut self,
        object: NodeId,
        id: ChartId,
        chart: Chart,
    ) -> Result<EditResult, String> {
        let ops = vec![Operation::SetChartDefinition {
            id,
            chart: Some(Box::new(chart)),
        }];
        self.typing_history = None;
        self.apply_group(&ops, "Chart data", Coalesce::New, Origin::Edit)?;
        Ok(self.finish_edit_with(Pos::new(object, 0), &damage_of(&ops)))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CHART_GALLERY, ChartDataPatch, apply_chart_patch, chart_authoring_refusal,
        chart_kind_token, chart_view, standard_axes,
    };
    use crate::docs::edit::Operation;
    use crate::docs::layout::block::BlockFragment;
    use crate::docs::layout::text::ChartPrimitive;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BarDirection, BarGrouping, BlockNode, Chart, ChartCoverage, ChartGroupKind, Color,
        Definitions, Document, EmbeddedKind, EmbeddedObject, EmbeddedPart, Extent, InlineNode,
        LegendPosition, Paragraph, ParagraphProperties, RgbColor,
    };
    use crate::docs::wasm::{
        WasmDocument, chart_group_for_kind, default_chart_projection, tests::wasm_document,
    };

    pub(super) fn empty_body_document(seed: u64) -> (Document, NodeId) {
        let paragraph = NodeId::from_parts(seed, 2).expect("a paragraph id");
        let document = Document::new(
            NodeId::from_parts(seed, 1).expect("a document id"),
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            })],
            Definitions::default(),
        )
        .expect("a valid one-paragraph document");
        (document, paragraph)
    }

    pub(super) fn document_with_a_chart(seed: u64, kind: &str) -> (WasmDocument, NodeId) {
        let (document, paragraph) = empty_body_document(seed);
        let mut d = wasm_document(document);
        d.insert_chart(&paragraph.to_string(), 0, kind)
            .unwrap_or_else(|err| panic!("inserting a {kind} chart: {err:?}"));
        let object = d
            .document
            .definitions()
            .charts
            .iter()
            .map(|(_, chart)| chart.object)
            .next()
            .expect("the inserted chart's projection");
        (d, object)
    }

    fn painted_bars(d: &WasmDocument) -> Vec<(i32, i32)> {
        d.painted_layout()
            .pages
            .iter()
            .flat_map(|page| &page.placed)
            .filter_map(|placed| match &placed.fragment {
                BlockFragment::Paragraph { lines, .. } => Some(lines),
                _ => None,
            })
            .flat_map(|lines| &lines.lines)
            .flat_map(|line| &line.charts)
            .flat_map(|chart| &chart.primitives)
            .filter_map(|primitive| match primitive {
                ChartPrimitive::Rect {
                    rect,
                    fill: Some(_),
                    ..
                } => Some((rect.origin.x.raw(), rect.size.height.raw())),
                _ => None,
            })
            .collect()
    }

    fn patch_of_chart(chart: &Chart, object: NodeId) -> ChartDataPatch {
        let view = chart_view(object, chart, &Definitions::default());
        ChartDataPatch {
            kind: view.kind.to_owned(),
            title: view.title,
            legend: view.legend.to_owned(),
            series: view.series,
            labels: view.labels,
            cells: view.cells,
            format: None,
        }
    }

    pub(super) fn patch_of(d: &WasmDocument, object: NodeId) -> ChartDataPatch {
        let json = d.chart_data(&object.to_string());
        assert!(!json.is_empty(), "the chart has no authoring view");
        let view: serde_json::Value = serde_json::from_str(&json).expect("the view parses");
        let strings = |key: &str| -> Vec<String> {
            view[key]
                .as_array()
                .unwrap_or_else(|| panic!("the view has no {key}"))
                .iter()
                .map(|value| value.as_str().unwrap_or_default().to_owned())
                .collect()
        };
        ChartDataPatch {
            kind: view["kind"].as_str().expect("a kind").to_owned(),
            title: view["title"].as_str().expect("a title").to_owned(),
            legend: view["legend"].as_str().expect("a legend").to_owned(),
            series: strings("series"),
            labels: strings("labels"),
            cells: view["cells"]
                .as_array()
                .expect("cells")
                .iter()
                .map(|row| {
                    row.as_array()
                        .expect("a row")
                        .iter()
                        .map(|cell| cell.as_str().unwrap_or_default().to_owned())
                        .collect()
                })
                .collect(),
            format: None,
        }
    }

    pub(super) fn write(
        d: &mut WasmDocument,
        object: NodeId,
        patch: &ChartDataPatch,
    ) -> Result<(), String> {
        let (id, chart) = d
            .document
            .definitions()
            .charts
            .iter()
            .find(|(_, chart)| chart.object == object)
            .map(|(id, chart)| (*id, chart.clone()))
            .ok_or_else(|| "not a chart".to_owned())?;
        if let Some(refused) = chart_authoring_refusal(&chart) {
            return Err(refused);
        }
        let mut next = apply_chart_patch(&chart, patch)?;
        next.dirty = true;
        d.write_chart_definition(object, id, next).map(|_| ())
    }

    pub(super) fn projection(d: &WasmDocument) -> Chart {
        d.document
            .definitions()
            .charts
            .iter()
            .map(|(_, chart)| chart.clone())
            .next()
            .expect("a projection")
    }

    #[test]
    fn typing_a_value_changes_the_model_and_the_painted_bar() {
        let (mut d, object) = document_with_a_chart(9_100, "column");
        let before = painted_bars(&d);
        assert!(!before.is_empty(), "the inserted chart painted no bars");

        let mut patch = patch_of(&d, object);
        patch.cells[0][0] = "400".to_owned();
        write(&mut d, object, &patch).expect("the data edit applies");

        let stored = projection(&d).plot_area.groups[0].series[0].values.clone();
        assert_eq!(
            stored
                .points
                .iter()
                .find(|(index, _)| *index == 0)
                .map(|(_, value)| value.clone()),
            Some(crate::docs::model::v1::ChartValue::Number("400".to_owned())),
            "the authored value never reached the projection: {stored:?}"
        );
        assert_eq!(
            patch_of(&d, object).cells[0][0],
            "400",
            "the grid does not read back the value it wrote"
        );

        let after = painted_bars(&d);
        assert_ne!(before, after, "the chart did not repaint after a data edit");
        let tallest = after
            .iter()
            .max_by_key(|(_, height)| *height)
            .expect("a tallest bar");
        let leftmost = after
            .iter()
            .filter(|(_, height)| *height > 0)
            .min_by_key(|(x, _)| *x)
            .expect("a leftmost bar");
        assert_eq!(
            tallest.0, leftmost.0,
            "row 1 now holds 400, the largest value in the chart, so the tallest \
             bar must be the leftmost one. Painted (x, height) pairs: {after:?}"
        );
    }

    #[test]
    fn rows_and_series_can_be_added_and_removed() {
        let (mut d, object) = document_with_a_chart(9_101, "column");
        let start = patch_of(&d, object);
        assert_eq!(start.labels.len(), 4, "Word's sample data is four rows");
        assert_eq!(start.series.len(), 3, "…and three series");

        let mut grown = start.clone();
        grown.labels.push("Category 5".to_owned());
        grown.series.push("Series 4".to_owned());
        grown.cells = (0..5)
            .map(|row| {
                (0..4)
                    .map(|column| (row * 4 + column + 1).to_string())
                    .collect()
            })
            .collect();
        write(&mut d, object, &grown).expect("a grown grid applies");
        let view = patch_of(&d, object);
        assert_eq!(view.labels.len(), 5, "the added row is not in the model");
        assert_eq!(view.series.len(), 4, "the added series is not in the model");
        assert_eq!(view.series[3], "Series 4", "the series name was not kept");
        assert_eq!(view.cells[4][3], "20", "the new cell's value was not kept");

        let mut shrunk = view.clone();
        shrunk.labels.truncate(2);
        shrunk.series.truncate(1);
        shrunk.cells.truncate(2);
        for row in &mut shrunk.cells {
            row.truncate(1);
        }
        write(&mut d, object, &shrunk).expect("a shrunk grid applies");
        let view = patch_of(&d, object);
        assert_eq!(
            (view.labels.len(), view.series.len()),
            (2, 1),
            "removing rows and series left them in the model: {view:?}"
        );
    }

    #[test]
    fn an_empty_cell_stays_empty_rather_than_becoming_a_zero() {
        let (mut d, object) = document_with_a_chart(9_102, "line");
        let mut patch = patch_of(&d, object);
        patch.cells[1][0] = String::new();
        write(&mut d, object, &patch).expect("a cleared cell applies");
        let values = projection(&d).plot_area.groups[0].series[0].values.clone();
        assert_eq!(
            values.points.iter().find(|(index, _)| *index == 1),
            Some(&(1, crate::docs::model::v1::ChartValue::Blank)),
            "a cleared cell did not become a blank cache entry: {values:?}"
        );
        assert_eq!(
            patch_of(&d, object).cells[1][0],
            "",
            "a blank cache entry reads back as something other than an empty cell"
        );
    }

    #[test]
    fn a_cell_that_is_not_a_number_names_the_cell_and_the_series() {
        let (mut d, object) = document_with_a_chart(9_103, "column");
        let mut patch = patch_of(&d, object);
        patch.cells[2][1] = "about nine".to_owned();
        let refused = write(&mut d, object, &patch).expect_err("a word is not a value");
        assert!(
            refused.contains("chart.not-a-number"),
            "the refusal carries no routing code: {refused}"
        );
        for part in ["about nine", "row 3", "Series 2", "4.3"] {
            assert!(
                refused.contains(part),
                "the refusal does not mention {part:?}, so the reader cannot find \
                 the cell or tell what to type: {refused}"
            );
        }
        assert_eq!(
            patch_of(&d, object).cells[2][1],
            "1.8",
            "a refused edit changed the chart anyway"
        );
    }

    #[test]
    fn an_imported_chart_is_editable_and_its_edit_marks_it_dirty() {
        let (document, paragraph) = empty_body_document(9_104);
        let mut d = wasm_document(document);
        d.insert_chart(&paragraph.to_string(), 0, "column")
            .expect("a column chart");
        let (id, mut chart) = d
            .document
            .definitions()
            .charts
            .iter()
            .map(|(id, chart)| (*id, chart.clone()))
            .next()
            .expect("the chart");
        chart.external_data = Some(EmbeddedPart {
            relationship_id: "rId1".to_owned(),
            relationship_type: "http://example.invalid/package".to_owned(),
            part_name: "word/embeddings/book.xlsx".to_owned(),
        });
        let object = chart.object;
        d.apply_group(
            &[Operation::SetChartDefinition {
                id,
                chart: Some(Box::new(chart.clone())),
            }],
            "seed",
            crate::docs::transaction::Coalesce::New,
            crate::docs::transaction::Origin::Edit,
        )
        .expect("seeding the imported shape");
        assert!(!projection(&d).dirty, "the seed must start clean");

        let view = chart_view(object, &projection(&d), d.document.definitions());
        assert!(
            view.editable,
            "an imported chart must be editable: {}",
            view.reason
        );
        assert!(
            view.replaces_workbook,
            "the reader is not told the embedded workbook will be replaced"
        );

        let mut patch = patch_of(&d, object);
        patch.cells[0][0] = "9".to_owned();
        let json = serde_json::to_string(&serde_json::json!({
            "kind": patch.kind, "title": patch.title, "legend": patch.legend,
            "series": patch.series, "labels": patch.labels, "cells": patch.cells,
        }))
        .expect("a payload");
        d.set_chart_data(&object.to_string(), &json)
            .unwrap_or_else(|_| panic!("the facade write refused an imported chart"));
        let after = projection(&d);
        assert!(
            after.dirty,
            "an edited chart was left clean, so the save would discard it"
        );
        assert_eq!(
            after.external_data, chart.external_data,
            "the workbook pointer is what the exporter replaces in place; dropping it \
             would orphan the old workbook in the file"
        );
    }

    #[test]
    fn a_partial_or_scatter_combo_chart_refuses_with_its_own_reason() {
        let space = crate::docs::model::IdSpace::new(9_105);
        let object = NodeId::from_parts(crate::docs::model::IdSpace::local(space).get(), 5)
            .expect("an edit id");
        let base = {
            let mut chart = default_chart_projection(
                object,
                chart_group_for_kind("column").expect("a column family"),
            );
            chart.object = object;
            chart
        };

        let mut partial = base.clone();
        partial.coverage = ChartCoverage::Partial;
        let mut combo = base.clone();
        combo
            .plot_area
            .groups
            .push(base.plot_area.groups[0].clone());
        let mut scatter_combo = combo.clone();
        scatter_combo.plot_area.groups[1].kind =
            chart_group_for_kind("scatter").expect("a scatter family");
        let mut workbook = base.clone();
        workbook.external_data = Some(EmbeddedPart {
            relationship_id: "rId9".to_owned(),
            relationship_type: "http://example.invalid/package".to_owned(),
            part_name: "word/embeddings/book.xlsx".to_owned(),
        });

        for (chart, code, phrase) in [
            (&partial, "chart.partial-coverage", "does not model yet"),
            (
                &scatter_combo,
                "chart.scatter-combo",
                "cannot share one data grid",
            ),
        ] {
            let refused =
                chart_authoring_refusal(chart).unwrap_or_else(|| panic!("{code} must refuse"));
            assert!(refused.contains(code), "no routing code: {refused}");
            assert!(
                refused.contains(phrase),
                "the sentence for {code} does not explain itself: {refused}"
            );
        }
        assert_eq!(
            chart_authoring_refusal(&workbook),
            None,
            "a workbook-backed chart is editable: the save replaces the workbook"
        );
        assert_eq!(chart_authoring_refusal(&base), None);
        assert_eq!(
            chart_authoring_refusal(&combo),
            None,
            "a column+column combination chart is editable"
        );
    }

    #[test]
    fn a_data_edit_keeps_the_formatting_the_grid_does_not_show() {
        let (mut d, object) = document_with_a_chart(9_106, "column");
        let (id, mut dressed) = d
            .document
            .definitions()
            .charts
            .iter()
            .map(|(id, chart)| (*id, chart.clone()))
            .next()
            .expect("the projection");
        let orange = Color::Rgb(RgbColor {
            r: 0xff,
            g: 0x88,
            b: 0x00,
        });
        dressed.plot_area.groups[0].series[1].fill = Some(orange);
        dressed.plot_area.groups[0].series[1].smooth = true;
        dressed.plot_area.axes[1].maximum = Some("12.5".to_owned());
        d.apply(Operation::SetChartDefinition {
            id,
            chart: Some(Box::new(dressed)),
        })
        .expect("dressing the chart");

        let mut patch = patch_of(&d, object);
        patch.cells[0][0] = "7.25".to_owned();
        write(&mut d, object, &patch).expect("the data edit applies");

        let after = projection(&d);
        assert_eq!(
            after.plot_area.groups[0].series[1].fill,
            Some(orange),
            "the series fill was reset by a data edit"
        );
        assert!(
            after.plot_area.groups[0].series[1].smooth,
            "the series' smoothing was reset by a data edit"
        );
        assert_eq!(
            after.plot_area.axes[1].maximum.as_deref(),
            Some("12.5"),
            "the axis bound was reset by a data edit"
        );
    }

    #[test]
    fn changing_the_family_keeps_the_data_and_moves_the_axes() {
        let (mut d, object) = document_with_a_chart(9_107, "column");
        let data = patch_of(&d, object).cells.clone();

        let mut to_pie = patch_of(&d, object);
        to_pie.kind = "pie".to_owned();
        write(&mut d, object, &to_pie).expect("switching to a pie applies");
        let pie = projection(&d);
        assert!(
            pie.plot_area.axes.is_empty() && pie.plot_area.groups[0].axis_ids.is_empty(),
            "a pie kept axes: {:?}",
            pie.plot_area
        );
        assert!(
            pie.vary_colors && pie.plot_area.groups[0].vary_colors,
            "a pie must colour by point"
        );
        assert_eq!(
            patch_of(&d, object).cells,
            data,
            "switching family lost the data the reader typed"
        );
        assert!(
            d.document.validate().is_ok(),
            "the pie is not a valid model"
        );

        let mut back = patch_of(&d, object);
        back.kind = "line".to_owned();
        write(&mut d, object, &back).expect("switching back applies");
        let line = projection(&d);
        assert_eq!(
            (
                line.plot_area.axes.len(),
                line.plot_area.groups[0].axis_ids.len()
            ),
            (2, 2),
            "switching away from a pie did not restore the axis pair: {:?}",
            line.plot_area
        );
        assert!(
            !line.vary_colors,
            "a line chart must colour by series, not by point"
        );
        assert_eq!(
            patch_of(&d, object).cells,
            data,
            "switching family twice lost the data"
        );
        assert!(d.document.validate().is_ok(), "the line chart is invalid");
    }

    #[test]
    fn the_title_and_the_legend_are_authorable() {
        let (mut d, object) = document_with_a_chart(9_108, "column");
        assert_eq!(patch_of(&d, object).title, "", "a new chart has no title");

        let mut patch = patch_of(&d, object);
        patch.title = "Quarterly revenue".to_owned();
        patch.legend = "right".to_owned();
        write(&mut d, object, &patch).expect("a title and legend apply");
        let chart = projection(&d);
        assert_eq!(
            chart
                .title
                .as_ref()
                .and_then(|title| title.text.as_ref())
                .map(|text| text.text.as_str()),
            Some("Quarterly revenue")
        );
        assert!(
            !chart.auto_title_deleted,
            "a chart with a title must not also say its title was deleted"
        );
        assert_eq!(
            chart.legend.map(|legend| legend.position),
            Some(LegendPosition::Right)
        );
        assert_eq!(patch_of(&d, object).title, "Quarterly revenue");

        let mut cleared = patch_of(&d, object);
        cleared.title = String::new();
        cleared.legend = "none".to_owned();
        write(&mut d, object, &cleared).expect("clearing applies");
        let chart = projection(&d);
        assert!(chart.title.is_none() && chart.auto_title_deleted);
        assert!(chart.legend.is_none(), "the legend was not removed");
        assert_eq!(patch_of(&d, object).legend, "none");
    }

    #[test]
    fn one_data_edit_is_one_undo_step_named_chart_data() {
        let (mut d, object) = document_with_a_chart(9_109, "column");
        let before = patch_of(&d, object).cells.clone();
        let mut patch = patch_of(&d, object);
        patch.cells[0][0] = "99".to_owned();
        patch.title = "Sales".to_owned();
        patch.legend = "top".to_owned();
        write(&mut d, object, &patch).expect("the edit applies");
        assert_eq!(
            d.undo_label(),
            "Chart data",
            "the undo entry does not name a chart data edit"
        );
        d.undo_inner().expect("one undo takes the whole edit back");
        let view = patch_of(&d, object);
        assert_eq!(view.cells, before, "one undo did not restore the data");
        assert_eq!(view.title, "", "one undo did not restore the title");
        assert_eq!(view.legend, "bottom", "one undo did not restore the legend");
    }

    #[test]
    fn an_unchanged_patch_changes_nothing() {
        let (d, object) = document_with_a_chart(9_110, "column");
        let patch = patch_of(&d, object);
        let chart = projection(&d);
        let next = apply_chart_patch(&chart, &patch).expect("the identity patch builds");
        assert_eq!(
            next, chart,
            "re-applying the view the engine just produced changed the projection, \
             so every blur would stack an undo entry"
        );
    }

    #[test]
    fn the_grid_is_rows_of_categories_and_columns_of_series() {
        let (d, object) = document_with_a_chart(9_111, "column");
        let view = patch_of(&d, object);
        assert_eq!(view.cells.len(), 4, "four rows, one per category");
        assert!(
            view.cells.iter().all(|row| row.len() == 3),
            "three columns, one per series: {:?}",
            view.cells
        );
        assert_eq!(view.cells[0], vec!["4.3", "2.4", "2.0"]);
        assert_eq!(view.cells[3], vec!["4.5", "2.8", "5.0"]);
        assert_eq!(view.labels[0], "Category 1");
        assert_eq!(view.series, vec!["Series 1", "Series 2", "Series 3"]);
    }

    #[test]
    fn a_scatter_charts_first_column_is_its_x_values() {
        let (mut d, object) = document_with_a_chart(9_112, "scatter");
        let json = d.chart_data(&object.to_string());
        let view: serde_json::Value = serde_json::from_str(&json).expect("the view parses");
        assert_eq!(view["firstColumn"], "x", "a scatter chart's column A is x");
        let mut patch = patch_of(&d, object);
        patch.labels[0] = "1.5".to_owned();
        write(&mut d, object, &patch).expect("an x value applies");
        let series = projection(&d).plot_area.groups[0].series[0].clone();
        assert_eq!(
            series
                .x_values
                .as_ref()
                .and_then(|range| range.points.first())
                .map(|(_, value)| value.clone()),
            Some(crate::docs::model::v1::ChartValue::Number("1.5".to_owned())),
            "the x value did not reach `c:xVal`: {series:?}"
        );
        assert!(
            series.categories.is_none(),
            "a scatter series must not also carry category labels"
        );

        let mut bad = patch_of(&d, object);
        bad.labels[1] = "second".to_owned();
        let refused = write(&mut d, object, &bad).expect_err("a word is not an x value");
        assert!(
            refused.contains("chart.not-a-number") && refused.contains("X values"),
            "an x-column refusal must name the column: {refused}"
        );
    }

    #[test]
    fn every_gallery_token_is_an_insertable_family() {
        for token in CHART_GALLERY {
            let group = chart_group_for_kind(token)
                .unwrap_or_else(|| panic!("the gallery offers {token}, which cannot be inserted"));
            assert_eq!(
                chart_kind_token(group),
                token,
                "{token} does not round-trip through the family table"
            );
        }
        assert_eq!(
            CHART_GALLERY.len(),
            17,
            "the gallery lost or gained a family without this guard being revisited"
        );
        assert_eq!(
            chart_kind_token(ChartGroupKind::Bar {
                direction: BarDirection::Bar,
                grouping: BarGrouping::Clustered,
                gap_width: 150,
                overlap: -27,
            }),
            "bar",
            "a horizontal bar group must not read as a column chart"
        );
    }

    #[test]
    fn the_axis_pair_matches_the_one_an_insert_installs() {
        for (scatter, kind) in [(false, "column"), (true, "scatter")] {
            let inserted = default_chart_projection(
                NodeId::from_parts(1, 1).expect("an id"),
                chart_group_for_kind(kind).expect("a family"),
            );
            let (ids, axes) = standard_axes(scatter);
            assert_eq!(
                axes, inserted.plot_area.axes,
                "the {kind} axis pair a family change installs differs from the one \
                 an insert installs"
            );
            assert_eq!(ids, inserted.plot_area.groups[0].axis_ids);
        }
    }

    #[test]
    fn an_empty_or_oversized_grid_is_refused_with_the_limit() {
        let object = NodeId::from_parts(
            crate::docs::model::IdSpace::local(crate::docs::model::IdSpace::new(9_113)).get(),
            3,
        )
        .expect("an edit id");
        let chart = {
            let mut chart = default_chart_projection(
                object,
                chart_group_for_kind("column").expect("a column family"),
            );
            chart.object = object;
            chart
        };

        let empty = ChartDataPatch {
            kind: "column".to_owned(),
            legend: "bottom".to_owned(),
            ..ChartDataPatch::default()
        };
        let refused = apply_chart_patch(&chart, &empty).expect_err("an empty grid is no chart");
        assert!(
            refused.contains("chart.empty-data") && refused.contains("at least one"),
            "{refused}"
        );

        let wide = ChartDataPatch {
            kind: "column".to_owned(),
            legend: "bottom".to_owned(),
            labels: vec!["1".to_owned()],
            series: (0..300).map(|index| format!("S{index}")).collect(),
            cells: vec![vec!["1".to_owned(); 300]],
            ..ChartDataPatch::default()
        };
        let refused = apply_chart_patch(&chart, &wide).expect_err("300 series is too many");
        assert!(
            refused.contains("chart.too-many-series") && refused.contains("256"),
            "the refusal must name the limit: {refused}"
        );
    }

    #[test]
    fn an_unpainted_family_is_refused_with_the_families_that_work() {
        let object = NodeId::from_parts(
            crate::docs::model::IdSpace::local(crate::docs::model::IdSpace::new(9_114)).get(),
            3,
        )
        .expect("an edit id");
        let mut chart = default_chart_projection(
            object,
            chart_group_for_kind("column").expect("a column family"),
        );
        chart.object = object;
        let patch = ChartDataPatch {
            kind: "radar".to_owned(),
            legend: "bottom".to_owned(),
            labels: vec!["a".to_owned()],
            series: vec!["S".to_owned()],
            cells: vec![vec!["1".to_owned()]],
            ..ChartDataPatch::default()
        };
        let refused = apply_chart_patch(&chart, &patch).expect_err("no radar family");
        assert!(
            refused.contains("chart.unpainted-family") && refused.contains("doughnut"),
            "{refused}"
        );
    }

    #[test]
    fn a_non_chart_object_has_no_authoring_view() {
        let (document, paragraph) = empty_body_document(9_115);
        let mut d = wasm_document(document);
        let embedding = NodeId::from_parts(
            crate::docs::model::IdSpace::local(crate::docs::model::IdSpace::new(9_115)).get(),
            8,
        )
        .expect("an edit id");
        d.apply(Operation::InsertInlineObject {
            at: crate::docs::edit::Pos::new(paragraph, 0),
            node: Box::new(InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
                id: embedding,
                kind: EmbeddedKind::OleObject,
                part: EmbeddedPart {
                    relationship_id: "rId4".to_owned(),
                    relationship_type: "http://example.invalid/oleObject".to_owned(),
                    part_name: "word/embeddings/thing.bin".to_owned(),
                },
                extra_parts: Vec::new(),
                preview: None,
                extent: Extent {
                    width_emu: 914_400,
                    height_emu: 914_400,
                },
                prog_id: None,
                anchor: None,
                relative_height: None,
            }))),
        })
        .expect("an embedded object that is not a chart");
        assert_eq!(d.chart_data(&embedding.to_string()), "");
        assert_eq!(d.chart_data("not-a-node-id"), "");
    }

    #[test]
    fn the_view_publishes_the_models_ceilings() {
        let (d, object) = document_with_a_chart(9_116, "column");
        let chart = projection(&d);
        let view = chart_view(object, &chart, d.document.definitions());
        assert_eq!(view.max_series, 256);
        assert_eq!(view.max_rows, 32_768);
        assert_eq!(view.title_limit, 1_024);
        assert!(view.editable && view.reason.is_empty() && view.code.is_empty());
        assert_eq!(view.kinds.len(), 17, "the gallery is published to the host");
    }

    #[test]
    fn an_edit_keeps_carried_formatting_and_filters_it_by_family() {
        use crate::docs::model::v1::{ChartText, ChartTitle, ChartXml};
        let fragment = |name: &str, xml: &str| ChartXml {
            name: name.to_owned(),
            xml: xml.to_owned(),
        };
        let (d, object) = document_with_a_chart(9_120, "column");
        let mut chart = projection(&d);
        chart.plot_area.groups[0].series[0].retained = vec![
            fragment("invertIfNegative", r#"<c:invertIfNegative val="1"/>"#),
            fragment(
                "trendline",
                "<c:trendline><c:trendlineType val=\"linear\"/></c:trendline>",
            ),
        ];
        chart.plot_area.groups[0].retained = vec![fragment("serLines", "<c:serLines/>")];
        chart.plot_area.axes[0].retained = vec![fragment("lblAlgn", r#"<c:lblAlgn val="ctr"/>"#)];
        chart.legend.as_mut().expect("a legend").retained =
            vec![fragment("txPr", "<c:txPr><a:bodyPr/></c:txPr>")];
        chart.title = Some(ChartTitle {
            font: None,
            text: Some(ChartText {
                text: "Old".to_owned(),
                formula: None,
            }),
            overlay: false,
            retained: vec![
                fragment(
                    "tx",
                    "<c:tx><c:rich><a:p><a:r><a:rPr sz=\"2000\"/><a:t>Old</a:t></a:r></a:p></c:rich></c:tx>",
                ),
                fragment("spPr", "<c:spPr/>"),
            ],
        });

        let mut patch = patch_of_chart(&chart, object);
        patch.title = "Old".to_owned();
        patch.cells[0][0] = "7".to_owned();
        let edited = apply_chart_patch(&chart, &patch).expect("a data edit");
        let names =
            |fragments: &[ChartXml]| fragments.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(&edited.plot_area.groups[0].series[0].retained),
            ["invertIfNegative", "trendline"]
        );
        assert_eq!(names(&edited.plot_area.groups[0].retained), ["serLines"]);
        assert_eq!(names(&edited.plot_area.axes[0].retained), ["lblAlgn"]);
        assert_eq!(names(&edited.legend.expect("legend").retained), ["txPr"]);
        assert_eq!(
            names(&edited.title.as_ref().expect("title").retained),
            ["tx", "spPr"],
            "an unchanged title keeps its verbatim (formatted) text"
        );

        let mut retitled = patch.clone();
        retitled.title = "New".to_owned();
        let after = apply_chart_patch(&chart, &retitled).expect("a retitle");
        assert_eq!(names(&after.title.expect("title").retained), ["spPr"]);

        let mut to_line = patch.clone();
        to_line.kind = "line".to_owned();
        let line = apply_chart_patch(&chart, &to_line).expect("a family change");
        assert_eq!(
            names(&line.plot_area.groups[0].series[0].retained),
            ["trendline"]
        );
        assert!(line.plot_area.groups[0].retained.is_empty());

        let mut to_scatter = patch;
        to_scatter.kind = "scatter".to_owned();
        to_scatter.labels = vec!["1".to_owned(); to_scatter.labels.len()];
        let scatter = apply_chart_patch(&chart, &to_scatter).expect("to scatter");
        assert!(scatter.plot_area.axes[0].retained.is_empty());
    }

    pub(super) fn painted(d: &WasmDocument) -> Vec<ChartPrimitive> {
        d.painted_layout()
            .pages
            .iter()
            .flat_map(|page| &page.placed)
            .filter_map(|placed| match &placed.fragment {
                BlockFragment::Paragraph { lines, .. } => Some(lines),
                _ => None,
            })
            .flat_map(|lines| &lines.lines)
            .flat_map(|line| &line.charts)
            .flat_map(|chart| chart.primitives.clone())
            .collect()
    }

    pub(super) fn format_edit(
        d: &mut WasmDocument,
        object: NodeId,
        format: &str,
    ) -> Result<(), String> {
        let mut patch = patch_of(d, object);
        patch.format = Some(serde_json::from_str(format).map_err(|err| err.to_string())?);
        write(d, object, &patch)
    }

    #[test]
    fn vertical_gridlines_are_painted_at_every_category_edge() {
        let (mut d, object) = document_with_a_chart(9_130, "column");
        let vertical_lines = |d: &WasmDocument| {
            painted(d)
                .iter()
                .filter(|primitive| {
                    matches!(primitive, ChartPrimitive::Line { from, to, .. }
                        if from.x == to.x && (to.y.raw() - from.y.raw()).abs() > 200)
                })
                .count()
        };
        let before = vertical_lines(&d);
        format_edit(&mut d, object, r#"{"horizontalAxis":{"gridlines":true}}"#)
            .expect("gridlines on");
        let categories = patch_of(&d, object).labels.len();
        assert_eq!(
            vertical_lines(&d) - before,
            categories + 1,
            "one gridline per category edge, both outer edges included"
        );
        let view: serde_json::Value =
            serde_json::from_str(&d.chart_data(&object.to_string())).expect("view");
        assert_eq!(view["format"]["horizontalAxis"]["gridlines"], true);
    }

    #[test]
    fn a_label_position_moves_the_painted_label() {
        let (mut d, object) = document_with_a_chart(9_131, "column");
        let label_tops = |d: &WasmDocument| {
            painted(d)
                .iter()
                .filter_map(|primitive| match primitive {
                    ChartPrimitive::Text { run } => Some(run.origin.y.raw()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let plain = label_tops(&d).len();
        format_edit(
            &mut d,
            object,
            r#"{"dataLabels":true,"labelPosition":"outsideEnd"}"#,
        )
        .expect("labels on");
        let outside = label_tops(&d);
        assert!(outside.len() > plain, "turning labels on painted no labels");
        format_edit(&mut d, object, r#"{"labelPosition":"insideBase"}"#).expect("moved");
        let inside = label_tops(&d);
        assert_eq!(inside.len(), outside.len());
        let moved_down = outside
            .iter()
            .zip(&inside)
            .filter(|(before, after)| after > before)
            .count();
        assert!(
            moved_down >= patch_of(&d, object).labels.len(),
            "inside-base labels must sit lower than outside-end ones"
        );
        let refused = format_edit(&mut d, object, r#"{"labelPosition":"left"}"#)
            .expect_err("a column label cannot sit left");
        assert!(refused.contains("chart.label-position"), "{refused}");
    }

    #[test]
    fn axis_options_write_the_model_and_refuse_nonsense() {
        let (mut d, object) = document_with_a_chart(9_132, "column");
        format_edit(
            &mut d,
            object,
            r#"{"verticalAxis":{"minimum":"0","maximum":"10","reverse":true},"horizontalAxis":{"visible":false}}"#,
        )
        .expect("axis options");
        let chart = projection(&d);
        let value = chart
            .plot_area
            .axes
            .iter()
            .find(|axis| axis.kind == crate::docs::model::v1::AxisKind::Value)
            .expect("a value axis");
        assert_eq!(value.minimum.as_deref(), Some("0"));
        assert_eq!(value.maximum.as_deref(), Some("10"));
        assert_eq!(
            value.orientation,
            crate::docs::model::v1::AxisOrientation::MaxMin
        );
        assert!(
            chart.plot_area.axes.iter().any(|axis| axis.kind
                == crate::docs::model::v1::AxisKind::Category
                && axis.deleted)
        );
        for (bad, code) in [
            (r#"{"verticalAxis":{"minimum":"lots"}}"#, "chart.axis-bound"),
            (r#"{"verticalAxis":{"minimum":"20"}}"#, "chart.axis-range"),
            (
                r#"{"horizontalAxis":{"maximum":"5"}}"#,
                "chart.axis-not-numeric",
            ),
        ] {
            let refused = format_edit(&mut d, object, bad).expect_err(bad);
            assert!(refused.contains(code), "{bad}: {refused}");
        }
        format_edit(
            &mut d,
            object,
            r#"{"verticalAxis":{"minimum":"","maximum":""}}"#,
        )
        .expect("auto bounds");
        let value = projection(&d)
            .plot_area
            .axes
            .into_iter()
            .find(|axis| axis.kind == crate::docs::model::v1::AxisKind::Value)
            .expect("a value axis");
        assert_eq!((value.minimum, value.maximum), (None, None));
    }

    #[test]
    fn a_palette_colours_the_series_and_replaces_carried_fills() {
        use crate::docs::model::v1::ChartXml;
        let (mut d, object) = document_with_a_chart(9_133, "column");
        let mut patch = patch_of(&d, object);
        patch.series.push("B".to_owned());
        patch.series.push("C".to_owned());
        for row in &mut patch.cells {
            row.push("1".to_owned());
            row.push("2".to_owned());
        }
        write(&mut d, object, &patch).expect("three series");
        let (id, mut chart) = d
            .document
            .definitions()
            .charts
            .iter()
            .map(|(id, chart)| (*id, chart.clone()))
            .next()
            .expect("chart");
        chart.plot_area.groups[0].series[0].retained = vec![ChartXml {
            name: "spPr".to_owned(),
            xml: "<c:spPr/>".to_owned(),
        }];
        d.apply_group(
            &[Operation::SetChartDefinition {
                id,
                chart: Some(Box::new(chart)),
            }],
            "seed",
            crate::docs::transaction::Coalesce::New,
            crate::docs::transaction::Origin::Edit,
        )
        .expect("seed");

        format_edit(&mut d, object, r#"{"palette":"mono-2"}"#).expect("a palette");
        let series = &projection(&d).plot_area.groups[0].series;
        let fills: Vec<_> = series.iter().map(|series| series.fill).collect();
        assert!(
            fills.iter().all(Option::is_some),
            "every series is coloured"
        );
        assert_ne!(fills[0], fills[1], "adjacent series are distinguishable");
        assert!(
            series[0].retained.is_empty(),
            "the carried fill survived the palette"
        );
        let painted_fills: Vec<[u8; 4]> = painted(&d)
            .iter()
            .filter_map(|primitive| match primitive {
                ChartPrimitive::Rect {
                    fill: Some(fill),
                    rect,
                    ..
                } if rect.size.width.raw() < 2000 => Some(*fill),
                _ => None,
            })
            .collect();
        assert!(!painted_fills.is_empty(), "no bars were painted");
        assert!(
            painted_fills.iter().all(|fill| *fill != [0, 0, 0, 255]),
            "a palette bar painted black in a document with no theme: {painted_fills:?}"
        );
        let swatch_view: serde_json::Value =
            serde_json::from_str(&d.chart_data(&object.to_string())).expect("view");
        assert_eq!(
            swatch_view["format"]["swatches"][0][0], "#4472C4",
            "the colourful swatch shows Office accent 1"
        );
        let view: serde_json::Value =
            serde_json::from_str(&d.chart_data(&object.to_string())).expect("view");
        assert_eq!(view["format"]["palette"], "mono-2");
        format_edit(&mut d, object, r#"{"palette":"colorful"}"#).expect("back");
        assert!(
            projection(&d).plot_area.groups[0]
                .series
                .iter()
                .all(|s| s.fill.is_none())
        );
        let refused = format_edit(&mut d, object, r#"{"palette":"neon"}"#).expect_err("unknown");
        assert!(refused.contains("chart.palette-unknown"), "{refused}");
    }

    #[test]
    fn a_stacked_subtype_stacks() {
        let (mut d, object) = document_with_a_chart(9_134, "column");
        let clustered_lefts: std::collections::BTreeSet<i32> =
            painted_bars(&d).iter().map(|(x, _)| *x).collect();
        let mut patch = patch_of(&d, object);
        patch.kind = "column-stacked".to_owned();
        write(&mut d, object, &patch).expect("stacked");
        let view: serde_json::Value =
            serde_json::from_str(&d.chart_data(&object.to_string())).expect("view");
        assert_eq!(view["kind"], "column-stacked");
        let stacked_lefts: std::collections::BTreeSet<i32> =
            painted_bars(&d).iter().map(|(x, _)| *x).collect();
        assert!(
            stacked_lefts.len() < clustered_lefts.len(),
            "stacked series share a column: {stacked_lefts:?} vs {clustered_lefts:?}"
        );
    }
}
