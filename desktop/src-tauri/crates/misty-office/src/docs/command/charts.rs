// SPDX-License-Identifier: Apache-2.0

#![allow(clippy::cast_possible_truncation)]

use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Axis, AxisKind, AxisPosition, BarDirection, BarGrouping, Chart, ChartCoverage, ChartGroup,
    ChartGroupKind, ChartId, ChartText, ChartValue, DataRange, DisplayBlanks, EmbeddedKind,
    EmbeddedObject, EmbeddedPart, Extent, Grouping, InlineNode, Legend, LegendPosition, PlotArea,
    ScatterStyle, Series,
};

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

pub fn insert_chart(at: Pos, kind: &str, ids: MintId<'_>) -> Result<Vec<Operation>, String> {
    let group = chart_group_for_kind(kind).ok_or_else(|| unpainted_chart_refusal(kind))?;
    let object_id = next(ids)?;
    let chart_id = ChartId::new(next(ids)?);
    let extent = Extent {
        width_emu: 4_572_000,
        height_emu: 2_743_200,
    };
    let object = EmbeddedObject {
        id: object_id,
        kind: EmbeddedKind::Chart,
        part: EmbeddedPart {
            relationship_id: format!("rIdChart{object_id}"),
            relationship_type: EMBEDDED_CHART_RELATIONSHIP.to_owned(),
            part_name: format!("word/charts/chart{object_id}.xml"),
        },
        extra_parts: Vec::new(),
        preview: None,
        extent,
        prog_id: None,
        anchor: None,
        relative_height: None,
    };
    let projection = default_chart_projection(object_id, group);
    Ok(vec![
        Operation::InsertInlineObject {
            at,
            node: Box::new(InlineNode::EmbeddedObject(Box::new(object))),
        },
        Operation::SetChartDefinition {
            id: chart_id,
            chart: Some(Box::new(projection)),
        },
    ])
}

pub const EMBEDDED_CHART_RELATIONSHIP: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";

#[must_use]
pub fn chart_group_for_kind(kind: &str) -> Option<ChartGroupKind> {
    let bar = |direction, grouping| {
        let stacked = !matches!(grouping, BarGrouping::Clustered | BarGrouping::Standard);
        ChartGroupKind::Bar {
            direction,
            grouping,
            gap_width: 150,
            overlap: if stacked { 100 } else { -27 },
        }
    };
    let group = match kind {
        "column" => bar(BarDirection::Column, BarGrouping::Clustered),
        "column-stacked" => bar(BarDirection::Column, BarGrouping::Stacked),
        "column-percent" => bar(BarDirection::Column, BarGrouping::PercentStacked),
        "bar" => bar(BarDirection::Bar, BarGrouping::Clustered),
        "bar-stacked" => bar(BarDirection::Bar, BarGrouping::Stacked),
        "bar-percent" => bar(BarDirection::Bar, BarGrouping::PercentStacked),
        "line" => ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: false,
        },
        "line-markers" => ChartGroupKind::Line {
            grouping: Grouping::Standard,
            marker: true,
        },
        "line-stacked" => ChartGroupKind::Line {
            grouping: Grouping::Stacked,
            marker: false,
        },
        "line-percent" => ChartGroupKind::Line {
            grouping: Grouping::PercentStacked,
            marker: false,
        },
        "area" => ChartGroupKind::Area {
            grouping: Grouping::Standard,
        },
        "area-stacked" => ChartGroupKind::Area {
            grouping: Grouping::Stacked,
        },
        "area-percent" => ChartGroupKind::Area {
            grouping: Grouping::PercentStacked,
        },
        "scatter" => ChartGroupKind::Scatter {
            style: ScatterStyle::LineMarker,
        },
        "scatter-smooth" => ChartGroupKind::Scatter {
            style: ScatterStyle::SmoothMarker,
        },
        "pie" => ChartGroupKind::Pie {
            first_slice_angle: 0,
        },
        "doughnut" => ChartGroupKind::Doughnut {
            first_slice_angle: 0,
            hole_size: 75,
        },
        _ => return None,
    };
    Some(group)
}

#[must_use]
pub fn unpainted_chart_refusal(kind: &str) -> String {
    crate::docs::edit::refusal::marked(
        "chart.unpainted-family",
        &format!(
            "This build draws bar, column, line, area, scatter, pie and doughnut \
             charts; there is no {kind} chart to insert yet."
        ),
    )
}

#[must_use]
pub const fn chart_colors_by_point(group: ChartGroupKind) -> bool {
    matches!(
        group,
        ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. }
    )
}

#[must_use]
pub fn chart_range(values: &[&str]) -> DataRange {
    DataRange {
        formula: None,
        point_count: values.len() as u32,
        points: values
            .iter()
            .enumerate()
            .map(|(index, value)| (index as u32, ChartValue::Number((*value).to_owned())))
            .collect(),
        number_format: None,
    }
}

#[must_use]
pub fn default_chart_projection(object: NodeId, group: ChartGroupKind) -> Chart {
    let scatter = matches!(group, ChartGroupKind::Scatter { .. });
    let categories = if chart_colors_by_point(group) {
        chart_range(&["8.2", "3.2", "1.4", "1.2"])
    } else {
        chart_range(&["4.3", "2.5", "3.5", "4.5"])
    };
    let category_labels = if chart_colors_by_point(group) {
        ["1st Qtr", "2nd Qtr", "3rd Qtr", "4th Qtr"]
    } else {
        ["Category 1", "Category 2", "Category 3", "Category 4"]
    };
    let label = |text: &str| ChartText {
        text: text.to_owned(),
        formula: None,
    };
    let category_names = DataRange {
        formula: None,
        point_count: category_labels.len() as u32,
        points: category_labels
            .iter()
            .enumerate()
            .map(|(index, name)| (index as u32, ChartValue::Text((*name).to_owned())))
            .collect(),
        number_format: None,
    };
    let series = if scatter {
        vec![Series {
            index: 0,
            order: 0,
            name: Some(label("Series 1")),
            categories: None,
            values: chart_range(&["2.7", "3.2", "0.8"]),
            x_values: Some(chart_range(&["0.7", "1.8", "2.6"])),
            ..Series::default()
        }]
    } else if chart_colors_by_point(group) {
        vec![Series {
            index: 0,
            order: 0,
            name: Some(label("Series 1")),
            categories: Some(category_names),
            values: categories,
            ..Series::default()
        }]
    } else {
        [
            ("Series 1", ["4.3", "2.5", "3.5", "4.5"]),
            ("Series 2", ["2.4", "4.4", "1.8", "2.8"]),
            ("Series 3", ["2.0", "2.0", "3.0", "5.0"]),
        ]
        .iter()
        .enumerate()
        .map(|(index, (name, values))| Series {
            index: index as u32,
            order: index as u32,
            name: Some(label(name)),
            categories: Some(category_names.clone()),
            values: chart_range(&values.map(|value| value)),
            ..Series::default()
        })
        .collect()
    };
    let (axis_ids, axes) = if chart_colors_by_point(group) {
        (Vec::new(), Vec::new())
    } else {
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
    };
    Chart {
        font: None,
        chart_retained: Vec::new(),
        namespaces: Vec::new(),
        space_retained: Vec::new(),
        object,
        coverage: ChartCoverage::Complete,
        title: None,
        auto_title_deleted: true,
        plot_area: PlotArea {
            retained: Vec::new(),
            groups: vec![ChartGroup {
                retained: Vec::new(),
                kind: group,
                series,
                axis_ids,
                vary_colors: chart_colors_by_point(group),
            }],
            axes,
        },
        legend: Some(Legend {
            font: None,
            retained: Vec::new(),
            position: LegendPosition::Bottom,
            overlay: false,
        }),
        plot_visible_only: true,
        display_blanks_as: DisplayBlanks::Gap,
        vary_colors: chart_colors_by_point(group),
        external_data: None,
        dirty: false,
    }
}
