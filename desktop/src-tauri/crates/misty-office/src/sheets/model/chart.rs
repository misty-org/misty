use serde::{Deserialize, Serialize};

use crate::sheets::model::store::CellRange;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartKind {
    Bar,
    Column,
    Line,
    Area,
    Pie,
    Doughnut,
    Scatter,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartGrouping {
    Clustered,
    Stacked,
    PercentStacked,
    Standard,
}

impl ChartGrouping {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clustered => "clustered",
            Self::Stacked => "stacked",
            Self::PercentStacked => "percentStacked",
            Self::Standard => "standard",
        }
    }

    #[must_use]
    pub fn from_val(element: &str, val: &str) -> Option<Self> {
        let bar = matches!(element, "barChart" | "bar3DChart");
        match val {
            "clustered" if bar => Some(Self::Clustered),
            "stacked" => Some(Self::Stacked),
            "percentStacked" => Some(Self::PercentStacked),
            "standard" if !bar => Some(Self::Standard),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_stacked(self) -> bool {
        matches!(self, Self::Stacked | Self::PercentStacked)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSeries {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub categories: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub values: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ChartKind>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secondary_axis: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub data_labels: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Emu {
    pub x: i64,
    pub y: i64,
}

impl Emu {
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.x == 0 && self.y == 0
    }
}

fn is_unassigned(id: &u32) -> bool {
    *id == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartView {
    #[serde(default, skip_serializing_if = "is_unassigned")]
    pub id: u32,
    pub anchor: CellRange,
    #[serde(default, skip_serializing_if = "Emu::is_zero")]
    pub from_offset: Emu,
    #[serde(default, skip_serializing_if = "Emu::is_zero")]
    pub to_offset: Emu,
    pub kind: ChartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grouping: Option<ChartGrouping>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub series: Vec<ChartSeries>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

impl ChartView {
    #[must_use]
    pub fn new(anchor: CellRange, kind: ChartKind) -> Self {
        Self {
            id: 0,
            anchor,
            from_offset: Emu::default(),
            to_offset: Emu::default(),
            kind,
            grouping: None,
            title: String::new(),
            series: Vec::new(),
            legend: None,
            x_title: String::new(),
            y_title: String::new(),
            part: None,
        }
    }

    pub fn detach(&mut self) -> Option<String> {
        self.part.take()
    }
}

impl ChartKind {
    #[must_use]
    pub fn from_element(name: &str, bar_dir: Option<&str>) -> Self {
        match name {
            "barChart" | "bar3DChart" => {
                if bar_dir == Some("bar") {
                    Self::Bar
                } else {
                    Self::Column
                }
            }
            "lineChart" | "line3DChart" => Self::Line,
            "areaChart" | "area3DChart" => Self::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" => Self::Pie,
            "doughnutChart" => Self::Doughnut,
            "scatterChart" | "bubbleChart" => Self::Scatter,
            _ => Self::Unsupported,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    pub anchor: CellRange,
    #[serde(default, skip_serializing_if = "Emu::is_zero")]
    pub from_offset: Emu,
    #[serde(default, skip_serializing_if = "Emu::is_zero")]
    pub to_offset: Emu,
    pub part: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<Emu>,
}
