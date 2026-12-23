//! What Buddy draws on the screen, and what people draw back.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AnnotationKind {
    Label,
    Box,
    Highlight,
    Circle,
    Ellipse,
    Line,
    Arrow,
    Step,
    Card,
    /// Inline or display LaTeX equation rendered via KaTeX (`trust: false`).
    Math,
    /// Strictly sanitized inline vector SVG (zero scripts, zero external refs, zero handlers).
    Svg,
}

impl AnnotationKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "label" | "point" => Some(Self::Label),
            "box" | "rect" | "rectangle" => Some(Self::Box),
            "highlight" | "marker" => Some(Self::Highlight),
            "circle" => Some(Self::Circle),
            "ellipse" | "oval" => Some(Self::Ellipse),
            "line" => Some(Self::Line),
            "arrow" => Some(Self::Arrow),
            "step" | "badge" => Some(Self::Step),
            "card" | "callout" | "answer" => Some(Self::Card),
            "math" | "latex" | "equation" => Some(Self::Math),
            "svg" | "vector" | "sketch" => Some(Self::Svg),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenAnnotation {
    pub id: u64,
    pub kind: AnnotationKind,
    #[serde(default)]
    pub display_id: u32,
    /// Display-local logical X coordinate (CSS pixels inside that monitor's overlay window).
    pub x: f64,
    /// Display-local logical Y coordinate (CSS pixels inside that monitor's overlay window).
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip_rect: Option<ClipRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_window_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_tier: Option<u8>,
    #[serde(default)]
    pub sketchy: bool,
    #[serde(default)]
    pub keep: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GlowState {
    pub active: bool,
    pub waiting: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StrokePoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserStroke {
    pub id: String,
    pub points: Vec<StrokePoint>,
    #[serde(default = "default_stroke_color")]
    pub color: String,
    #[serde(default = "default_stroke_width")]
    pub width: f64,
}

fn default_stroke_color() -> String {
    "amber".into()
}
fn default_stroke_width() -> f64 {
    3.5
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StrokeRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub display_width: f64,
    pub display_height: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationsSnapshot {
    pub items: Vec<ScreenAnnotation>,
    pub glow: GlowState,
    pub draw_mode: bool,
    pub user_strokes: Vec<UserStroke>,
}
