use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BorderLine {
    pub width: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaintItem {
    CellBackground {
        rect: Rect,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
    },
    GridLine {
        rect: Rect,
    },
    MergedRegion {
        rect: Rect,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<String>,
    },
    DataBar {
        rect: Rect,
        fraction: f64,
        color: String,
    },
    Polyline {
        points: Vec<Point>,
        width: i64,
        color: String,
    },
    Polygon {
        points: Vec<Point>,
        fill: String,
    },
    Wedge {
        center: Point,
        radius: i64,
        inner_radius: i64,
        from: f64,
        sweep: f64,
        fill: String,
    },
    Text {
        rect: Rect,
        content: String,
        align: Align,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        italic: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        font_pt: Option<f32>,
    },
    Image {
        rect: Rect,
        part: String,
    },
    CellBorder {
        rect: Rect,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left: Option<BorderLine>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        right: Option<BorderLine>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        top: Option<BorderLine>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bottom: Option<BorderLine>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisplayList {
    pub items: Vec<PaintItem>,
}

impl DisplayList {
    pub fn new() -> Self {
        Self::default()
    }
}
