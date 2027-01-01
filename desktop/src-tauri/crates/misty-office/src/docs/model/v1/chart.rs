use serde::{Deserialize, Serialize};

use super::{Color, DashStyle, EmbeddedPart};
use crate::docs::model::NodeId;

pub const MAX_CHART_GROUPS: usize = 16;
pub const MAX_CHART_SERIES_PER_GROUP: usize = 256;
pub const MAX_CHART_DATA_POINTS: usize = 32_768;
pub const MAX_CHART_AXES: usize = 8;
pub const MAX_CHART_NUMBER_BYTES: usize = 64;
pub const MAX_CHART_TEXT_BYTES: usize = 1_024;
pub const MAX_CHART_FORMULA_BYTES: usize = 2_048;
pub const MAX_CHART_RETAINED_BYTES: usize = 1_048_576;
pub const MAX_CHART_TRENDLINES: usize = 8;
pub const MAX_CHART_ERROR_BARS: usize = 2;
pub const MAX_CHART_TYPEFACE_BYTES: usize = 128;
pub const CHART_FONT_SIZE_RANGE: core::ops::RangeInclusive<u32> = 100..=400_000;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartCoverage {
    #[default]
    Complete,
    Partial,
}

impl ChartCoverage {
    #[must_use]
    pub const fn permits_regeneration(self) -> bool {
        matches!(self, Self::Complete)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ChartValue {
    Number(String),
    Text(String),
    Blank,
}

impl ChartValue {
    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(text) => text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite()),
            Self::Text(_) | Self::Blank => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    pub point_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<(u32, ChartValue)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartText {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartXml {
    pub name: String,
    pub xml: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartFont {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typeface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

impl ChartFont {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    #[must_use]
    pub fn over(&self, base: Option<&Self>) -> Self {
        let Some(base) = base else {
            return self.clone();
        };
        Self {
            typeface: self.typeface.clone().or_else(|| base.typeface.clone()),
            size: self.size.or(base.size),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            color: self.color.or(base.color),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChartContainer {
    Space,
    Chart,
    PlotArea,
    Group(ChartGroupKind),
    Series(ChartGroupKind),
    Axis(AxisKind),
    Legend,
    Title,
    Trendline,
    ErrorBars,
}

#[must_use]
pub const fn chart_child_order(container: ChartContainer) -> &'static [&'static str] {
    match container {
        ChartContainer::Space => &[
            "date1904",
            "lang",
            "roundedCorners",
            "AlternateContent",
            "style",
            "clrMapOvr",
            "pivotSource",
            "protection",
            "chart",
            "spPr",
            "txPr",
            "externalData",
            "printSettings",
            "userShapes",
            "extLst",
        ],
        ChartContainer::Chart => &[
            "title",
            "autoTitleDeleted",
            "pivotFmts",
            "view3D",
            "floor",
            "sideWall",
            "backWall",
            "plotArea",
            "legend",
            "plotVisOnly",
            "dispBlanksAs",
            "showDLblsOverMax",
            "extLst",
        ],
        ChartContainer::PlotArea => &["layout", "*groups", "*axes", "dTable", "spPr", "extLst"],
        ChartContainer::Group(kind) => match kind {
            ChartGroupKind::Bar { .. } => &[
                "barDir",
                "grouping",
                "varyColors",
                "ser",
                "dLbls",
                "gapWidth",
                "overlap",
                "serLines",
                "axId",
                "extLst",
            ],
            ChartGroupKind::Line { .. } => &[
                "grouping",
                "varyColors",
                "ser",
                "dLbls",
                "dropLines",
                "hiLowLines",
                "upDownBars",
                "marker",
                "smooth",
                "axId",
                "extLst",
            ],
            ChartGroupKind::Area { .. } => &[
                "grouping",
                "varyColors",
                "ser",
                "dLbls",
                "dropLines",
                "axId",
                "extLst",
            ],
            ChartGroupKind::Pie { .. } => {
                &["varyColors", "ser", "dLbls", "firstSliceAng", "extLst"]
            }
            ChartGroupKind::Doughnut { .. } => &[
                "varyColors",
                "ser",
                "dLbls",
                "firstSliceAng",
                "holeSize",
                "extLst",
            ],
            ChartGroupKind::Scatter { .. } => &[
                "scatterStyle",
                "varyColors",
                "ser",
                "dLbls",
                "axId",
                "extLst",
            ],
        },
        ChartContainer::Series(kind) => match kind {
            ChartGroupKind::Bar { .. } => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "invertIfNegative",
                "pictureOptions",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "shape",
                "extLst",
            ],
            ChartGroupKind::Line { .. } => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "marker",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "smooth",
                "extLst",
            ],
            ChartGroupKind::Area { .. } => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "pictureOptions",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "cat",
                "val",
                "extLst",
            ],
            ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. } => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "explosion",
                "dPt",
                "dLbls",
                "cat",
                "val",
                "extLst",
            ],
            ChartGroupKind::Scatter { .. } => &[
                "idx",
                "order",
                "tx",
                "spPr",
                "marker",
                "dPt",
                "dLbls",
                "trendline",
                "errBars",
                "xVal",
                "yVal",
                "smooth",
                "extLst",
            ],
        },
        ChartContainer::Axis(kind) => match kind {
            AxisKind::Category => &[
                "axId",
                "scaling",
                "delete",
                "axPos",
                "majorGridlines",
                "minorGridlines",
                "title",
                "numFmt",
                "majorTickMark",
                "minorTickMark",
                "tickLblPos",
                "spPr",
                "txPr",
                "crossAx",
                "crosses",
                "crossesAt",
                "auto",
                "lblAlgn",
                "lblOffset",
                "tickLblSkip",
                "tickMarkSkip",
                "noMultiLvlLbl",
                "extLst",
            ],
            AxisKind::Value => &[
                "axId",
                "scaling",
                "delete",
                "axPos",
                "majorGridlines",
                "minorGridlines",
                "title",
                "numFmt",
                "majorTickMark",
                "minorTickMark",
                "tickLblPos",
                "spPr",
                "txPr",
                "crossAx",
                "crosses",
                "crossesAt",
                "crossBetween",
                "majorUnit",
                "minorUnit",
                "dispUnits",
                "extLst",
            ],
            AxisKind::Date => &[
                "axId",
                "scaling",
                "delete",
                "axPos",
                "majorGridlines",
                "minorGridlines",
                "title",
                "numFmt",
                "majorTickMark",
                "minorTickMark",
                "tickLblPos",
                "spPr",
                "txPr",
                "crossAx",
                "crosses",
                "crossesAt",
                "auto",
                "lblOffset",
                "baseTimeUnit",
                "majorUnit",
                "majorTimeUnit",
                "minorUnit",
                "minorTimeUnit",
                "extLst",
            ],
        },
        ChartContainer::Legend => &[
            "legendPos",
            "legendEntry",
            "layout",
            "overlay",
            "spPr",
            "txPr",
            "extLst",
        ],
        ChartContainer::Title => &["tx", "layout", "overlay", "spPr", "txPr", "extLst"],
        ChartContainer::Trendline => &[
            "name",
            "spPr",
            "trendlineType",
            "order",
            "period",
            "forward",
            "backward",
            "intercept",
            "dispRSqr",
            "dispEq",
            "trendlineLbl",
            "extLst",
        ],
        ChartContainer::ErrorBars => &[
            "errDir",
            "errBarType",
            "errValType",
            "noEndCap",
            "plus",
            "minus",
            "val",
            "spPr",
            "extLst",
        ],
    }
}

#[must_use]
pub fn chart_child_rank(container: ChartContainer, name: &str) -> Option<usize> {
    chart_child_order(container)
        .iter()
        .position(|child| *child == name)
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartTitle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ChartText>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub overlay: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ChartFont>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LegendPosition {
    #[default]
    Bottom,
    Left,
    Right,
    Top,
    TopRight,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Legend {
    #[serde(default)]
    pub position: LegendPosition,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub overlay: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ChartFont>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DisplayBlanks {
    #[default]
    Gap,
    Zero,
    Span,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BarDirection {
    #[default]
    Column,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BarGrouping {
    #[default]
    Clustered,
    Stacked,
    PercentStacked,
    Standard,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Grouping {
    #[default]
    Standard,
    Stacked,
    PercentStacked,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ScatterStyle {
    None,
    Line,
    #[default]
    LineMarker,
    Marker,
    Smooth,
    SmoothMarker,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChartGroupKind {
    Bar {
        direction: BarDirection,
        grouping: BarGrouping,
        gap_width: u16,
        overlap: i16,
    },
    Line {
        grouping: Grouping,
        marker: bool,
    },
    Area {
        grouping: Grouping,
    },
    Pie {
        first_slice_angle: u16,
    },
    Doughnut {
        first_slice_angle: u16,
        hole_size: u8,
    },
    Scatter {
        style: ScatterStyle,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_emu: Option<u32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_fill: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<DashStyle>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrendlineKind {
    #[default]
    Linear,
    Exponential,
    Logarithmic,
    Polynomial,
    Power,
    MovingAverage,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trendline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub kind: TrendlineKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backward: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercept: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub display_r_squared: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub display_equation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<ChartLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorBarDirection {
    X,
    #[default]
    Y,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorBarType {
    #[default]
    Both,
    Minus,
    Plus,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorValueType {
    Custom,
    #[default]
    FixedValue,
    Percentage,
    StandardDeviation,
    StandardError,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ErrorBars {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<ErrorBarDirection>,
    #[serde(default)]
    pub bar_type: ErrorBarType,
    #[serde(default)]
    pub value_type: ErrorValueType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub no_end_cap: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plus: Option<DataRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minus: Option<DataRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<ChartLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DataLabelPosition {
    #[default]
    BestFit,
    Bottom,
    Center,
    InsideBase,
    InsideEnd,
    Left,
    OutsideEnd,
    Right,
    Top,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataLabels {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub show_value: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub show_category_name: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub show_series_name: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub show_percent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<DataLabelPosition>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Series {
    pub index: u32,
    pub order: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<ChartText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub categories: Option<DataRange>,
    #[serde(default)]
    pub values: DataRange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_values: Option<DataRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<ChartLine>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub smooth: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_labels: Option<DataLabels>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trendlines: Vec<Trendline>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_bars: Vec<ErrorBars>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChartGroup {
    pub kind: ChartGroupKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<Series>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axis_ids: Vec<u32>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub vary_colors: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisKind {
    #[default]
    Category,
    Value,
    Date,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisPosition {
    #[default]
    Bottom,
    Left,
    Right,
    Top,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AxisOrientation {
    #[default]
    MinMax,
    MaxMin,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TickMark {
    None,
    Inside,
    #[default]
    Outside,
    Cross,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TickLabelPosition {
    #[default]
    NextTo,
    High,
    Low,
    None,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Axis {
    pub id: u32,
    #[serde(default)]
    pub kind: AxisKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<AxisPosition>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub deleted: bool,
    #[serde(default)]
    pub orientation: AxisOrientation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub major_gridlines: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub minor_gridlines: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<ChartTitle>,
    #[serde(default)]
    pub major_tick_mark: TickMark,
    #[serde(default)]
    pub minor_tick_mark: TickMark,
    #[serde(default)]
    pub tick_label_position: TickLabelPosition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ChartFont>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cross_axis_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlotArea {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ChartGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axes: Vec<Axis>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<ChartXml>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Chart {
    pub object: NodeId,
    #[serde(default)]
    pub coverage: ChartCoverage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<ChartTitle>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub auto_title_deleted: bool,
    #[serde(default)]
    pub plot_area: PlotArea,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<Legend>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub plot_visible_only: bool,
    #[serde(default)]
    pub display_blanks_as: DisplayBlanks,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub vary_colors: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_data: Option<EmbeddedPart>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<ChartFont>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub namespaces: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub space_retained: Vec<ChartXml>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chart_retained: Vec<ChartXml>,
}

impl Chart {
    #[must_use]
    pub fn carried_xml_bytes(&self) -> usize {
        let sum = |fragments: &[ChartXml]| fragments.iter().map(|f| f.xml.len()).sum::<usize>();
        sum(&self.space_retained)
            + sum(&self.chart_retained)
            + self.title.as_ref().map_or(0, |title| sum(&title.retained))
            + self
                .legend
                .as_ref()
                .map_or(0, |legend| sum(&legend.retained))
            + sum(&self.plot_area.retained)
            + self
                .plot_area
                .axes
                .iter()
                .map(|axis| {
                    sum(&axis.retained)
                        + axis.title.as_ref().map_or(0, |title| sum(&title.retained))
                })
                .sum::<usize>()
            + self
                .plot_area
                .groups
                .iter()
                .map(|group| {
                    sum(&group.retained)
                        + group
                            .series
                            .iter()
                            .map(|series| {
                                sum(&series.retained)
                                    + series
                                        .trendlines
                                        .iter()
                                        .map(|line| sum(&line.retained))
                                        .sum::<usize>()
                                    + series
                                        .error_bars
                                        .iter()
                                        .map(|bars| sum(&bars.retained))
                                        .sum::<usize>()
                            })
                            .sum::<usize>()
                })
                .sum::<usize>()
    }

    pub fn data_ranges(&self) -> impl Iterator<Item = &DataRange> {
        self.plot_area
            .groups
            .iter()
            .flat_map(|group| group.series.iter())
            .flat_map(|series| {
                [
                    Some(&series.values),
                    series.categories.as_ref(),
                    series.x_values.as_ref(),
                ]
                .into_iter()
                .chain(
                    series
                        .error_bars
                        .iter()
                        .flat_map(|bars| [bars.plus.as_ref(), bars.minus.as_ref()]),
                )
            })
            .flatten()
    }
}
