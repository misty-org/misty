use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::import::vml_path::{PathInputs, evaluate_path};
pub use crate::docs::import::vml_path::{VmlGeometry, VmlPathCommand, VmlSubpath};

const TWIPS_PER_POINT: f64 = 20.0;
const TWIPS_PER_INCH: f64 = 1440.0;
const TWIPS_PER_CM: f64 = 1440.0 / 2.54;
const TWIPS_PER_MM: f64 = 1440.0 / 25.4;
const TWIPS_PER_PIXEL: f64 = 1440.0 / 96.0;
const TWIPS_PER_PICA: f64 = 240.0;
const EMU_PER_TWIP: f64 = 635.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Len {
    value: f64,
    unit: Unit,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    Point,
    Inch,
    Cm,
    Mm,
    Pixel,
    Pica,
    Emu,
    Twip,
    Bare,
}

impl Len {
    fn to_twips(self) -> i64 {
        let twips = match self.unit {
            Unit::Point => self.value * TWIPS_PER_POINT,
            Unit::Inch => self.value * TWIPS_PER_INCH,
            Unit::Cm => self.value * TWIPS_PER_CM,
            Unit::Mm => self.value * TWIPS_PER_MM,
            Unit::Pixel | Unit::Bare => self.value * TWIPS_PER_PIXEL,
            Unit::Pica => self.value * TWIPS_PER_PICA,
            Unit::Emu => self.value / EMU_PER_TWIP,
            Unit::Twip => self.value,
        };
        round_twips(twips)
    }
}

fn round_twips(value: f64) -> i64 {
    if value.is_finite() {
        value.round() as i64
    } else {
        0
    }
}

fn parse_len(token: &str) -> Option<Len> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    let split = token
        .char_indices()
        .find(|(_, c)| !matches!(c, '0'..='9' | '.' | '-' | '+'))
        .map(|(idx, _)| idx)
        .unwrap_or(token.len());
    let (number, suffix) = token.split_at(split);
    let value: f64 = number.parse().ok()?;
    let unit = match suffix.trim() {
        "" => Unit::Bare,
        "pt" => Unit::Point,
        "in" => Unit::Inch,
        "cm" => Unit::Cm,
        "mm" => Unit::Mm,
        "px" => Unit::Pixel,
        "pc" => Unit::Pica,
        "emu" => Unit::Emu,
        "twip" | "twips" => Unit::Twip,
        _ => return None,
    };
    Some(Len { value, unit })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmlColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlRelFrame {
    Margin,
    Page,
    Text,
    Char,
    Line,
    Column,
    Paragraph,
    LeftMargin,
    RightMargin,
    TopMargin,
    BottomMargin,
    InsideMargin,
    OutsideMargin,
    Other,
}

impl VmlRelFrame {
    fn parse(token: &str) -> Self {
        match token.trim() {
            "margin" => Self::Margin,
            "page" => Self::Page,
            "text" => Self::Text,
            "char" => Self::Char,
            "line" => Self::Line,
            "column" => Self::Column,
            "paragraph" => Self::Paragraph,
            "left-margin" => Self::LeftMargin,
            "right-margin" => Self::RightMargin,
            "top-margin" => Self::TopMargin,
            "bottom-margin" => Self::BottomMargin,
            "inner-margin-area" => Self::InsideMargin,
            "outer-margin-area" => Self::OutsideMargin,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlHorizontalAlign {
    Left,
    Center,
    Right,
    Inside,
    Outside,
}

impl VmlHorizontalAlign {
    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            "inside" => Some(Self::Inside),
            "outside" => Some(Self::Outside),
            "absolute" => None,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlVerticalAlign {
    Top,
    Center,
    Bottom,
    Inside,
    Outside,
}

impl VmlVerticalAlign {
    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "top" => Some(Self::Top),
            "center" => Some(Self::Center),
            "bottom" => Some(Self::Bottom),
            "inside" => Some(Self::Inside),
            "outside" => Some(Self::Outside),
            "absolute" => None,
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmlPosition {
    pub left: Option<i64>,
    pub top: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub z_index: Option<i32>,
    pub h_relative: Option<VmlRelFrame>,
    pub v_relative: Option<VmlRelFrame>,
    pub h_align: Option<VmlHorizontalAlign>,
    pub v_align: Option<VmlVerticalAlign>,
}

impl VmlPosition {
    pub fn behind_doc(&self) -> bool {
        matches!(self.z_index, Some(z) if z < 0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlWrapMode {
    Square,
    Tight,
    Through,
    TopAndBottom,
    None,
}

impl VmlWrapMode {
    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "square" => Some(Self::Square),
            "tight" => Some(Self::Tight),
            "through" => Some(Self::Through),
            "topandbottom" | "top-and-bottom" => Some(Self::TopAndBottom),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmlWrap {
    pub mode: Option<VmlWrapMode>,
    pub distances_twips: [Option<i64>; 4],
    pub side: Option<VmlWrapSide>,
    pub anchor_x: Option<VmlRelFrame>,
    pub anchor_y: Option<VmlRelFrame>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlWrapSide {
    Both,
    Left,
    Right,
    Largest,
}

impl VmlWrapSide {
    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "both" => Some(Self::Both),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "largest" => Some(Self::Largest),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmlFill {
    pub on: bool,
    pub color: Option<VmlColor>,
    pub gradient: Option<VmlGradient>,
    pub opacity: Option<u8>,
    pub image_rid: Option<String>,
    pub pattern: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmlGradient {
    pub stops: Vec<VmlGradientStop>,
    pub kind: VmlGradientKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmlGradientStop {
    pub position: i32,
    pub color: VmlColor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlGradientKind {
    Linear { angle: i32 },
    Radial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmlStroke {
    pub on: bool,
    pub color: Option<VmlColor>,
    pub weight_twips: Option<i64>,
    pub dash: Option<VmlDash>,
    pub start_arrow: Option<VmlArrow>,
    pub end_arrow: Option<VmlArrow>,
    pub approximated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlDash {
    ShortDash,
    ShortDot,
    ShortDashDot,
    ShortDashDotDot,
    Dot,
    Dash,
    LongDash,
    DashDot,
    LongDashDot,
    LongDashDotDot,
}

impl VmlDash {
    fn parse(token: &str) -> Result<Option<Self>, ()> {
        Ok(Some(match token.trim().to_ascii_lowercase().as_str() {
            "solid" => return Ok(None),
            "shortdash" => Self::ShortDash,
            "shortdot" => Self::ShortDot,
            "shortdashdot" => Self::ShortDashDot,
            "shortdashdotdot" => Self::ShortDashDotDot,
            "dot" => Self::Dot,
            "dash" => Self::Dash,
            "longdash" => Self::LongDash,
            "dashdot" => Self::DashDot,
            "longdashdot" => Self::LongDashDot,
            "longdashdotdot" => Self::LongDashDotDot,
            _ => return Err(()),
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlArrow {
    Block,
    Classic,
    Open,
    Oval,
    Diamond,
}

impl VmlArrow {
    fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "block" => Some(Self::Block),
            "classic" => Some(Self::Classic),
            "open" => Some(Self::Open),
            "oval" => Some(Self::Oval),
            "diamond" => Some(Self::Diamond),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmlTextbox {
    pub inset_twips: [Option<i64>; 4],
    pub vertical_anchor: Option<VmlTextAnchor>,
    pub fit_shape_to_text: bool,
    pub content_xml: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmlTextAnchor {
    Top,
    Middle,
    Bottom,
}

impl VmlTextAnchor {
    fn parse(token: &str) -> Option<Self> {
        let token = token.trim().to_ascii_lowercase();
        if token.starts_with("top") {
            Some(Self::Top)
        } else if token.starts_with("middle") {
            Some(Self::Middle)
        } else if token.starts_with("bottom") {
            Some(Self::Bottom)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VmlShapeKind {
    Rect,
    RoundRect {
        corner_radius_twips: Option<i64>,
    },
    Line {
        from: Option<(i64, i64)>,
        to: Option<(i64, i64)>,
    },
    Oval,
    Shape {
        path: Option<String>,
        coordsize: Option<(i64, i64)>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VmlHrAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VmlHr {
    pub align: VmlHrAlign,
    pub pct_permille: Option<u16>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VmlTextPath {
    pub string: Option<String>,
    pub font_family: Option<String>,
    pub font_size_points: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub on: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VmlImageEffects {
    pub gain: Option<f64>,
    pub blacklevel: Option<f64>,
}

impl VmlImageEffects {
    #[must_use]
    pub fn washed_out(&self) -> bool {
        self.gain.is_some() || self.blacklevel.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VmlDrawing {
    pub id: Option<String>,
    pub shape_type: Option<String>,
    pub kind: VmlShapeKind,
    pub position: VmlPosition,
    pub rotation_degrees: Option<f64>,
    pub fill: VmlFill,
    pub stroke: VmlStroke,
    pub wrap: VmlWrap,
    pub image_rid: Option<String>,
    pub image_effects: VmlImageEffects,
    pub textpath: Option<VmlTextPath>,
    pub textbox: Option<VmlTextbox>,
    pub hr: Option<VmlHr>,
    pub geometry: Option<VmlGeometry>,
    pub preset: Option<&'static str>,
    pub flip_h: bool,
    pub flip_v: bool,
    pub group: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VmlGroupBox {
    pub id: Option<String>,
    pub position: VmlPosition,
    pub wrap: VmlWrap,
    pub rotation_degrees: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VmlPict {
    pub drawings: Vec<VmlDrawing>,
    pub groups: Vec<VmlGroupBox>,
}

#[derive(Clone, Debug, Default)]
pub struct VmlShapetypes {
    types: std::collections::BTreeMap<String, Shapetype>,
}

#[derive(Clone, Debug, Default)]
struct Shapetype {
    path: Option<String>,
    coordsize: Option<(i64, i64)>,
    coordorigin: Option<(i64, i64)>,
    adj: Vec<Option<i64>>,
    formulas: Vec<String>,
    spt: Option<u32>,
    filled: Option<bool>,
    stroked: Option<bool>,
}

impl VmlShapetypes {
    fn get(&self, reference: &str) -> Option<&Shapetype> {
        self.types.get(reference.trim().trim_start_matches('#'))
    }
}

fn spt_preset(spt: u32) -> Option<&'static str> {
    Some(match spt {
        1 | 75 | 202 => "rect",
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        15 => "homePlate",
        16 => "cube",
        20 => "line",
        22 => "can",
        23 => "donut",
        32 => "straightConnector1",
        55 => "chevron",
        56 => "pentagon",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        74 => "heart",
        96 => "smileyFace",
        183 => "sun",
        184 => "moon",
        187 => "star4",
        _ => return None,
    })
}

struct StyleProps {
    entries: Vec<(String, String)>,
}

impl StyleProps {
    fn parse(style: &str) -> Self {
        let mut entries = Vec::new();
        for decl in style.split(';') {
            let decl = decl.trim();
            if decl.is_empty() {
                continue;
            }
            if let Some((key, value)) = decl.split_once(':') {
                entries.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
            }
        }
        Self { entries }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn len(&self, key: &str) -> Option<Len> {
        self.get(key).and_then(parse_len)
    }
}

impl VmlWrap {
    fn from_style(style: &StyleProps) -> Self {
        Self {
            mode: style.get("mso-wrap-mode").and_then(VmlWrapMode::parse),
            distances_twips: [
                style.len("mso-wrap-distance-top").map(Len::to_twips),
                style.len("mso-wrap-distance-bottom").map(Len::to_twips),
                style.len("mso-wrap-distance-left").map(Len::to_twips),
                style.len("mso-wrap-distance-right").map(Len::to_twips),
            ],
            side: None,
            anchor_x: None,
            anchor_y: None,
        }
    }

    fn inherit(mut self, parent: Option<Self>) -> Self {
        let Some(parent) = parent else {
            return self;
        };
        if self.mode.is_none() {
            self.mode = parent.mode;
        }
        for (distance, inherited) in self.distances_twips.iter_mut().zip(parent.distances_twips) {
            if distance.is_none() {
                *distance = inherited;
            }
        }
        self.side = self.side.or(parent.side);
        self.anchor_x = self.anchor_x.or(parent.anchor_x);
        self.anchor_y = self.anchor_y.or(parent.anchor_y);
        self
    }

    fn apply_element(&mut self, element: &BytesStart<'_>) {
        if let Some(mode) = attr(element, b"type")
            .as_deref()
            .and_then(VmlWrapMode::parse)
        {
            self.mode = Some(mode);
        }
        if let Some(side) = attr(element, b"side")
            .as_deref()
            .and_then(VmlWrapSide::parse)
        {
            self.side = Some(side);
        }
        if let Some(frame) = attr(element, b"anchorx") {
            self.anchor_x = Some(VmlRelFrame::parse(&frame));
        }
        if let Some(frame) = attr(element, b"anchory") {
            self.anchor_y = Some(VmlRelFrame::parse(&frame));
        }
    }
}

fn attr(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    for attribute in element.attributes() {
        let attribute = attribute.ok()?;
        if attribute.key.local_name().as_ref() == name {
            let raw = std::str::from_utf8(attribute.value.as_ref()).ok()?;
            return quick_xml::escape::unescape(raw)
                .ok()
                .map(|value| value.into_owned());
        }
    }
    None
}

fn parse_bool(value: &str) -> bool {
    !matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "f" | "false" | "0" | "off" | "no"
    )
}

fn parse_color(value: &str) -> Option<VmlColor> {
    let value = value.trim();
    let token = value.split_whitespace().next()?;
    if let Some(hex) = token.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    named_color(&token.to_ascii_lowercase())
}

fn parse_hex_color(hex: &str) -> Option<VmlColor> {
    let expand = |s: &str| -> Option<[u8; 3]> {
        match s.len() {
            6 => Some([
                u8::from_str_radix(&s[0..2], 16).ok()?,
                u8::from_str_radix(&s[2..4], 16).ok()?,
                u8::from_str_radix(&s[4..6], 16).ok()?,
            ]),
            3 => {
                let dup = |c: &str| u8::from_str_radix(&format!("{c}{c}"), 16).ok();
                Some([dup(&hex[0..1])?, dup(&hex[1..2])?, dup(&hex[2..3])?])
            }
            _ => None,
        }
    };
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [r, g, b] = expand(hex)?;
    Some(VmlColor { r, g, b, a: 255 })
}

fn named_color(name: &str) -> Option<VmlColor> {
    let rgb = match name {
        "black" => (0x00, 0x00, 0x00),
        "white" => (0xff, 0xff, 0xff),
        "red" => (0xff, 0x00, 0x00),
        "green" => (0x00, 0x80, 0x00),
        "lime" => (0x00, 0xff, 0x00),
        "blue" => (0x00, 0x00, 0xff),
        "yellow" => (0xff, 0xff, 0x00),
        "gray" | "grey" => (0x80, 0x80, 0x80),
        "silver" => (0xc0, 0xc0, 0xc0),
        "maroon" => (0x80, 0x00, 0x00),
        "navy" => (0x00, 0x00, 0x80),
        "olive" => (0x80, 0x80, 0x00),
        "purple" => (0x80, 0x00, 0x80),
        "teal" => (0x00, 0x80, 0x80),
        "aqua" | "cyan" => (0x00, 0xff, 0xff),
        "fuchsia" | "magenta" => (0xff, 0x00, 0xff),
        _ => return None,
    };
    Some(VmlColor {
        r: rgb.0,
        g: rgb.1,
        b: rgb.2,
        a: 255,
    })
}

fn parse_opacity(value: &str) -> Option<u8> {
    let value = value.trim();
    let fraction = if let Some(num) = value.strip_suffix('f') {
        num.parse::<f64>().ok()? / 65536.0
    } else if let Some(num) = value.strip_suffix('%') {
        num.parse::<f64>().ok()? / 100.0
    } else {
        value.parse::<f64>().ok()?
    };
    Some((fraction.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn parse_fixed_point(value: &str) -> Option<f64> {
    let value = value.trim();
    let parsed = match value.strip_suffix('f') {
        Some(fixed) => fixed.parse::<f64>().ok()? / 65_536.0,
        None => value.parse::<f64>().ok()?,
    };
    parsed.is_finite().then_some(parsed)
}

fn parse_css_font_family(value: &str) -> Option<String> {
    let first = value.split(',').next()?.trim();
    let unquoted = first
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            first
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(first)
        .trim();
    (!unquoted.is_empty()).then(|| unquoted.to_owned())
}

fn parse_textpath(element: &BytesStart<'_>) -> VmlTextPath {
    let style = StyleProps::parse(&attr(element, b"style").unwrap_or_default());
    VmlTextPath {
        string: attr(element, b"string"),
        font_family: style.get("font-family").and_then(parse_css_font_family),
        font_size_points: style
            .len("font-size")
            .map(|len| len.to_twips() as f64 / TWIPS_PER_POINT),
        bold: style.get("font-weight").is_some_and(|weight| {
            let weight = weight.trim().to_ascii_lowercase();
            weight == "bold"
                || weight == "bolder"
                || weight.parse::<f64>().is_ok_and(|value| value >= 600.0)
        }),
        italic: style.get("font-style").is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "italic" | "oblique"
            )
        }),
        on: attr(element, b"on")
            .as_deref()
            .map(parse_bool)
            .unwrap_or(true),
    }
}

fn parse_pair_i64(value: &str) -> Option<(i64, i64)> {
    let (x, y) = value.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn vml_fill_angle_to_model(vml_degrees: f64) -> i32 {
    let degrees = if vml_degrees.is_finite() {
        (180.0 + vml_degrees).rem_euclid(360.0)
    } else {
        180.0
    };
    (degrees * 60_000.0).round() as i32
}

fn parse_gradient_colors(list: &str) -> Vec<(i32, VmlColor)> {
    let mut out = Vec::new();
    for entry in list.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let mut parts = entry.split_whitespace();
        let Some(position) = parts.next().and_then(parse_gradient_position) else {
            continue;
        };
        let Some(color) = parts.next().and_then(parse_color) else {
            continue;
        };
        out.push((position, color));
    }
    out
}

fn parse_gradient_position(token: &str) -> Option<i32> {
    let token = token.trim();
    let fraction = if let Some(pct) = token.strip_suffix('%') {
        pct.parse::<f64>().ok()? / 100.0
    } else if let Some(f) = token.strip_suffix('f') {
        f.parse::<f64>().ok()? / 65536.0
    } else {
        token.parse::<f64>().ok()?
    };
    Some((fraction.clamp(0.0, 1.0) * 100_000.0).round() as i32)
}

#[derive(Clone, Copy)]
struct GroupCtx {
    top: usize,
    off_x: Option<f64>,
    scale_x: f64,
    off_y: Option<f64>,
    scale_y: f64,
    z_index: Option<i32>,
    h_relative: Option<VmlRelFrame>,
    v_relative: Option<VmlRelFrame>,
    h_align: Option<VmlHorizontalAlign>,
    v_align: Option<VmlVerticalAlign>,
    wrap: VmlWrap,
}

impl GroupCtx {
    fn map_x(&self, local: f64) -> Option<f64> {
        self.off_x.map(|off| off + local * self.scale_x)
    }

    fn map_y(&self, local: f64) -> Option<f64> {
        self.off_y.map(|off| off + local * self.scale_y)
    }
}

fn build_group_ctx(
    element: &BytesStart<'_>,
    style: &StyleProps,
    parent: Option<&GroupCtx>,
    top: usize,
) -> GroupCtx {
    let (abs_left, abs_top, width_twips, height_twips) = match parent {
        None => (
            abs_left_twips(style).map(|v| v as f64),
            abs_top_twips(style).map(|v| v as f64),
            style.len("width").map(|l| l.to_twips() as f64),
            style.len("height").map(|l| l.to_twips() as f64),
        ),
        Some(p) => {
            let raw = |k: &str| style.len(k).map(|l| l.value);
            (
                raw("left").and_then(|v| p.map_x(v)),
                raw("top").and_then(|v| p.map_y(v)),
                raw("width").map(|v| v * p.scale_x),
                raw("height").map(|v| v * p.scale_y),
            )
        }
    };

    let (origin_x, origin_y) = attr(element, b"coordorigin")
        .as_deref()
        .and_then(parse_pair_i64)
        .unwrap_or((0, 0));
    let (coord_w, coord_h) = attr(element, b"coordsize")
        .as_deref()
        .and_then(parse_pair_i64)
        .unwrap_or((1000, 1000));

    let scale_x = match width_twips {
        Some(w) if coord_w != 0 => w / coord_w as f64,
        _ => 1.0,
    };
    let scale_y = match height_twips {
        Some(h) if coord_h != 0 => h / coord_h as f64,
        _ => 1.0,
    };

    GroupCtx {
        top: parent.map_or(top, |p| p.top),
        off_x: abs_left.map(|l| l - origin_x as f64 * scale_x),
        scale_x,
        off_y: abs_top.map(|t| t - origin_y as f64 * scale_y),
        scale_y,
        z_index: style
            .get("z-index")
            .and_then(|z| z.trim().parse::<i32>().ok())
            .or_else(|| parent.and_then(|p| p.z_index)),
        h_relative: style
            .get("mso-position-horizontal-relative")
            .map(VmlRelFrame::parse)
            .or_else(|| parent.and_then(|p| p.h_relative)),
        v_relative: style
            .get("mso-position-vertical-relative")
            .map(VmlRelFrame::parse)
            .or_else(|| parent.and_then(|p| p.v_relative)),
        h_align: style
            .get("mso-position-horizontal")
            .and_then(VmlHorizontalAlign::parse)
            .or_else(|| parent.and_then(|p| p.h_align)),
        v_align: style
            .get("mso-position-vertical")
            .and_then(VmlVerticalAlign::parse)
            .or_else(|| parent.and_then(|p| p.v_align)),
        wrap: VmlWrap::from_style(style).inherit(parent.map(|p| p.wrap)),
    }
}

fn abs_left_twips(style: &StyleProps) -> Option<i64> {
    style
        .len("margin-left")
        .or_else(|| style.len("left"))
        .map(Len::to_twips)
}

fn abs_top_twips(style: &StyleProps) -> Option<i64> {
    style
        .len("margin-top")
        .or_else(|| style.len("top"))
        .map(Len::to_twips)
}

#[derive(Clone, Copy)]
enum ShapeLocal {
    Rect,
    RoundRect,
    Line,
    Oval,
    Shape,
}

struct ShapeBuilder {
    local: ShapeLocal,
    id: Option<String>,
    shape_type: Option<String>,
    style: StyleProps,
    filled_attr: Option<bool>,
    fill_color: Option<VmlColor>,
    fill_opacity: Option<u8>,
    fill_type: Option<String>,
    fill_color2: Option<VmlColor>,
    fill_opacity2: Option<u8>,
    fill_angle: Option<f64>,
    fill_colors: Option<String>,
    stroked_attr: Option<bool>,
    stroke_color: Option<VmlColor>,
    stroke_weight: Option<Len>,
    stroke_child_on: Option<bool>,
    image_rid: Option<String>,
    image_effects: VmlImageEffects,
    textpath: Option<VmlTextPath>,
    path_attr: Option<String>,
    coordsize_attr: Option<(i64, i64)>,
    arcsize: Option<f64>,
    from: Option<String>,
    to: Option<String>,
    textbox: Option<VmlTextbox>,
    hr: Option<VmlHr>,
    wrap: VmlWrap,
    coordorigin_attr: Option<(i64, i64)>,
    adj_attr: Option<String>,
    path_child: Option<String>,
    formulas: Vec<String>,
    fill_image_rid: Option<String>,
    fill_pattern: bool,
    stroke_dash: Option<VmlDash>,
    stroke_start_arrow: Option<VmlArrow>,
    stroke_end_arrow: Option<VmlArrow>,
    stroke_approximated: bool,
}

impl ShapeBuilder {
    fn new(local: ShapeLocal, element: &BytesStart<'_>) -> Self {
        let style = StyleProps::parse(&attr(element, b"style").unwrap_or_default());
        Self {
            local,
            id: attr(element, b"id"),
            shape_type: attr(element, b"type"),
            filled_attr: attr(element, b"filled").as_deref().map(parse_bool),
            fill_color: attr(element, b"fillcolor").as_deref().and_then(parse_color),
            fill_opacity: None,
            fill_type: None,
            fill_color2: None,
            fill_opacity2: None,
            fill_angle: None,
            fill_colors: None,
            stroked_attr: attr(element, b"stroked").as_deref().map(parse_bool),
            stroke_color: attr(element, b"strokecolor")
                .as_deref()
                .and_then(parse_color),
            stroke_weight: attr(element, b"strokeweight")
                .as_deref()
                .and_then(parse_len),
            stroke_child_on: None,
            image_rid: None,
            image_effects: VmlImageEffects::default(),
            textpath: None,
            path_attr: attr(element, b"path"),
            coordsize_attr: attr(element, b"coordsize")
                .as_deref()
                .and_then(parse_pair_i64),
            arcsize: attr(element, b"arcsize")
                .as_deref()
                .and_then(parse_fixed_point),
            from: attr(element, b"from"),
            to: attr(element, b"to"),
            textbox: None,
            hr: parse_hr(element),
            wrap: VmlWrap::from_style(&style),
            style,
            coordorigin_attr: attr(element, b"coordorigin")
                .as_deref()
                .and_then(parse_pair_i64),
            adj_attr: attr(element, b"adj"),
            path_child: None,
            formulas: Vec::new(),
            fill_image_rid: None,
            fill_pattern: false,
            stroke_dash: None,
            stroke_start_arrow: None,
            stroke_end_arrow: None,
            stroke_approximated: false,
        }
    }

    fn apply_fill(&mut self, element: &BytesStart<'_>) {
        if self.fill_color.is_none() {
            self.fill_color = attr(element, b"color").as_deref().and_then(parse_color);
        }
        if let Some(op) = attr(element, b"opacity").as_deref().and_then(parse_opacity) {
            self.fill_opacity = Some(op);
        }
        if self.fill_type.is_none() {
            self.fill_type = attr(element, b"type").map(|t| t.trim().to_ascii_lowercase());
        }
        if self.fill_color2.is_none() {
            self.fill_color2 = attr(element, b"color2").as_deref().and_then(parse_color);
        }
        if let Some(op) = attr(element, b"opacity2")
            .as_deref()
            .and_then(parse_opacity)
        {
            self.fill_opacity2 = Some(op);
        }
        if self.fill_angle.is_none() {
            self.fill_angle = attr(element, b"angle")
                .as_deref()
                .and_then(|token| token.trim().parse::<f64>().ok());
        }
        if self.fill_colors.is_none() {
            self.fill_colors = attr(element, b"colors");
        }
        match self.fill_type.as_deref() {
            Some("frame" | "tile") if self.fill_image_rid.is_none() => {
                self.fill_image_rid = attr(element, b"id");
            }
            Some("pattern") => self.fill_pattern = true,
            _ => {}
        }
    }

    fn apply_stroke(&mut self, element: &BytesStart<'_>) {
        if self.stroke_color.is_none() {
            self.stroke_color = attr(element, b"color").as_deref().and_then(parse_color);
        }
        if self.stroke_weight.is_none() {
            self.stroke_weight = attr(element, b"weight").as_deref().and_then(parse_len);
        }
        if let Some(on) = attr(element, b"on").as_deref().map(parse_bool) {
            self.stroke_child_on = Some(on);
        }
        if let Some(dash) = attr(element, b"dashstyle") {
            match VmlDash::parse(&dash) {
                Ok(dash) => self.stroke_dash = dash,
                Err(()) => self.stroke_approximated = true,
            }
        }
        if let Some(arrow) = attr(element, b"startarrow") {
            self.stroke_start_arrow = VmlArrow::parse(&arrow);
        }
        if let Some(arrow) = attr(element, b"endarrow") {
            self.stroke_end_arrow = VmlArrow::parse(&arrow);
        }
        let compound = attr(element, b"linestyle")
            .is_some_and(|style| !style.trim().eq_ignore_ascii_case("single"));
        let textured = attr(element, b"filltype")
            .is_some_and(|kind| !kind.trim().eq_ignore_ascii_case("solid"));
        if compound || textured {
            self.stroke_approximated = true;
        }
    }

    fn apply_wrap(&mut self, element: &BytesStart<'_>) {
        self.wrap.apply_element(element);
    }

    fn build_gradient(&self, primary: Option<VmlColor>) -> Option<VmlGradient> {
        let kind = match self.fill_type.as_deref() {
            Some("gradient") => VmlGradientKind::Linear {
                angle: vml_fill_angle_to_model(self.fill_angle.unwrap_or(0.0)),
            },
            Some("gradientradial") => VmlGradientKind::Radial,
            _ => return None,
        };
        let mut stops: Vec<VmlGradientStop> = Vec::new();
        if let Some(color) = primary {
            stops.push(VmlGradientStop { position: 0, color });
        }
        if let Some(mut color) = self.fill_color2 {
            if let Some(a) = self.fill_opacity2 {
                color.a = a;
            }
            stops.push(VmlGradientStop {
                position: 100_000,
                color,
            });
        }
        if let Some(list) = self.fill_colors.as_deref() {
            for (position, color) in parse_gradient_colors(list) {
                stops.push(VmlGradientStop { position, color });
            }
        }
        stops.sort_by_key(|stop| stop.position);
        stops.dedup_by_key(|stop| stop.position);
        if stops.len() < 2 {
            return None;
        }
        Some(VmlGradient { stops, kind })
    }

    fn finalize(self, group: Option<&GroupCtx>, shapetypes: &VmlShapetypes) -> VmlDrawing {
        let template = self
            .shape_type
            .as_deref()
            .and_then(|reference| shapetypes.get(reference));
        let mut position = self.resolve_position(group);
        let wrap = self.wrap.inherit(group.map(|ctx| ctx.wrap));
        if position.h_relative.is_none() {
            position.h_relative = wrap.anchor_x;
        }
        if position.v_relative.is_none() {
            position.v_relative = wrap.anchor_y;
        }
        let filled = self
            .filled_attr
            .or_else(|| template.and_then(|t| t.filled))
            .unwrap_or(true);
        let stroked = self
            .stroked_attr
            .or_else(|| template.and_then(|t| t.stroked))
            .unwrap_or(true);
        let (geometry, preset) = match self.local {
            ShapeLocal::Shape => self.resolve_geometry(template, &position, filled, stroked),
            _ => (None, None),
        };
        let flip = self
            .style
            .get("flip")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let color = self.fill_color.map(|mut c| {
            if let Some(a) = self.fill_opacity {
                c.a = a;
            }
            c
        });
        let fill = VmlFill {
            on: filled,
            gradient: self.build_gradient(color),
            color,
            opacity: self.fill_opacity,
            image_rid: self.fill_image_rid.clone(),
            pattern: self.fill_pattern,
        };
        let stroke_on = self.stroke_child_on.unwrap_or(true) && stroked;
        let stroke = VmlStroke {
            on: stroke_on,
            color: self.stroke_color,
            weight_twips: self.stroke_weight.map(Len::to_twips),
            dash: self.stroke_dash,
            start_arrow: self.stroke_start_arrow,
            end_arrow: self.stroke_end_arrow,
            approximated: self.stroke_approximated,
        };
        let kind = self.resolve_kind(&position, group);
        let rotation_degrees = self.style.get("rotation").and_then(parse_fixed_point);
        VmlDrawing {
            id: self.id,
            shape_type: self.shape_type,
            kind,
            position,
            rotation_degrees,
            fill,
            stroke,
            wrap,
            image_rid: self.image_rid,
            image_effects: self.image_effects,
            textpath: self.textpath,
            textbox: self.textbox,
            hr: self.hr,
            geometry,
            preset,
            flip_h: flip.contains('x'),
            flip_v: flip.contains('y'),
            group: group.map(|ctx| ctx.top),
        }
    }

    fn resolve_geometry(
        &self,
        template: Option<&Shapetype>,
        position: &VmlPosition,
        filled: bool,
        stroked: bool,
    ) -> (Option<VmlGeometry>, Option<&'static str>) {
        let own_path = self.path_attr.as_deref().or(self.path_child.as_deref());
        let path = own_path.or_else(|| template.and_then(|t| t.path.as_deref()));
        let size = self
            .coordsize_attr
            .or_else(|| template.and_then(|t| t.coordsize))
            .unwrap_or((1000, 1000));
        let origin = self
            .coordorigin_attr
            .or_else(|| template.and_then(|t| t.coordorigin))
            .unwrap_or((0, 0));
        let formulas: &[String] = if self.formulas.is_empty() {
            template.map_or(&[], |t| t.formulas.as_slice())
        } else {
            &self.formulas
        };
        let defaults = template.map_or(&[][..], |t| t.adj.as_slice());
        let own_adj = self.adj_attr.as_deref().map(parse_adj).unwrap_or_default();
        let count = own_adj.len().max(defaults.len());
        let adjust: Vec<i64> = (0..count)
            .map(|i| {
                own_adj
                    .get(i)
                    .copied()
                    .flatten()
                    .or_else(|| defaults.get(i).copied().flatten())
                    .unwrap_or(0)
            })
            .collect();
        let emu = |twips: Option<i64>| twips.unwrap_or(0).saturating_mul(EMU_PER_TWIP as i64);
        let geometry = path.and_then(|path| {
            evaluate_path(
                path,
                &PathInputs {
                    origin,
                    size,
                    formulas,
                    adjust: &adjust,
                    box_emu: (emu(position.width), emu(position.height)),
                    filled,
                    stroked,
                },
            )
        });
        let preset = if geometry.is_none() {
            template.and_then(|t| t.spt).and_then(spt_preset)
        } else {
            None
        };
        (geometry, preset)
    }

    fn resolve_position(&self, group: Option<&GroupCtx>) -> VmlPosition {
        let (left, top, width, height) = match group {
            None => (
                abs_left_twips(&self.style),
                abs_top_twips(&self.style),
                self.style.len("width").map(Len::to_twips),
                self.style.len("height").map(Len::to_twips),
            ),
            Some(ctx) => {
                let raw = |k: &str| self.style.len(k).map(|l| l.value);
                (
                    raw("left").and_then(|v| ctx.map_x(v)).map(round_twips),
                    raw("top").and_then(|v| ctx.map_y(v)).map(round_twips),
                    raw("width").map(|v| round_twips(v * ctx.scale_x)),
                    raw("height").map(|v| round_twips(v * ctx.scale_y)),
                )
            }
        };
        VmlPosition {
            left,
            top,
            width,
            height,
            z_index: self
                .style
                .get("z-index")
                .and_then(|z| z.trim().parse::<i32>().ok())
                .or_else(|| group.and_then(|g| g.z_index)),
            h_relative: self
                .style
                .get("mso-position-horizontal-relative")
                .map(VmlRelFrame::parse)
                .or_else(|| group.and_then(|g| g.h_relative)),
            v_relative: self
                .style
                .get("mso-position-vertical-relative")
                .map(VmlRelFrame::parse)
                .or_else(|| group.and_then(|g| g.v_relative)),
            h_align: self
                .style
                .get("mso-position-horizontal")
                .and_then(VmlHorizontalAlign::parse)
                .or_else(|| group.and_then(|g| g.h_align)),
            v_align: self
                .style
                .get("mso-position-vertical")
                .and_then(VmlVerticalAlign::parse)
                .or_else(|| group.and_then(|g| g.v_align)),
        }
    }

    fn resolve_kind(&self, position: &VmlPosition, group: Option<&GroupCtx>) -> VmlShapeKind {
        match self.local {
            ShapeLocal::Rect => VmlShapeKind::Rect,
            ShapeLocal::Oval => VmlShapeKind::Oval,
            ShapeLocal::RoundRect => VmlShapeKind::RoundRect {
                corner_radius_twips: corner_radius(self.arcsize, position),
            },
            ShapeLocal::Line => VmlShapeKind::Line {
                from: self.resolve_endpoint(self.from.as_deref(), position, group, false),
                to: self.resolve_endpoint(self.to.as_deref(), position, group, true),
            },
            ShapeLocal::Shape => VmlShapeKind::Shape {
                path: self.path_attr.clone(),
                coordsize: self.coordsize_attr,
            },
        }
    }

    fn resolve_endpoint(
        &self,
        token: Option<&str>,
        position: &VmlPosition,
        group: Option<&GroupCtx>,
        far: bool,
    ) -> Option<(i64, i64)> {
        match token {
            Some(pair) => {
                let (xs, ys) = pair.split_once(',')?;
                let x = parse_len(xs)?;
                let y = parse_len(ys)?;
                let map = |len: Len, axis_x: bool| -> i64 {
                    match (group, len.unit) {
                        (Some(ctx), Unit::Bare) => {
                            let mapped = if axis_x {
                                ctx.map_x(len.value)
                            } else {
                                ctx.map_y(len.value)
                            };
                            mapped.map(round_twips).unwrap_or_else(|| len.to_twips())
                        }
                        _ => len.to_twips(),
                    }
                };
                Some((map(x, true), map(y, false)))
            }
            None => {
                let left = position.left?;
                let top = position.top?;
                if far {
                    Some((
                        left + position.width.unwrap_or(0),
                        top + position.height.unwrap_or(0),
                    ))
                } else {
                    Some((left, top))
                }
            }
        }
    }
}

fn parse_hr(element: &BytesStart<'_>) -> Option<VmlHr> {
    if !attr(element, b"hr")
        .as_deref()
        .map(parse_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let align = match attr(element, b"hralign").as_deref().map(str::trim) {
        Some("center") => VmlHrAlign::Center,
        Some("right") => VmlHrAlign::Right,
        _ => VmlHrAlign::Left,
    };
    let pct_permille = attr(element, b"hrpct")
        .as_deref()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|pct| *pct > 0.0)
        .map(|pct| pct.round().clamp(1.0, u16::MAX as f64) as u16);
    Some(VmlHr {
        align,
        pct_permille,
    })
}

fn corner_radius(arcsize: Option<f64>, position: &VmlPosition) -> Option<i64> {
    let fraction = arcsize?;
    let w = position.width?;
    let h = position.height?;
    Some(round_twips(fraction * w.min(h) as f64))
}

fn parse_adj(value: &str) -> Vec<Option<i64>> {
    value
        .split(',')
        .map(|token| token.trim().parse::<i64>().ok())
        .collect()
}

fn parse_inset(value: &str) -> [Option<i64>; 4] {
    let mut out = [None; 4];
    for (slot, token) in out.iter_mut().zip(value.split(',')) {
        *slot = parse_len(token).map(Len::to_twips);
    }
    out
}

pub fn parse_vml_pict(fragment: &str) -> Vec<VmlDrawing> {
    parse_vml(fragment, &mut VmlShapetypes::default()).drawings
}

pub fn parse_vml(fragment: &str, shapetypes: &mut VmlShapetypes) -> VmlPict {
    let bytes = fragment.as_bytes();
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_end_names = false;
    let mut buffer = Vec::new();
    let mut pict = VmlPict::default();
    let mut groups: Vec<GroupCtx> = Vec::new();
    let mut shape: Option<ShapeBuilder> = None;
    let mut shapetype: Option<(String, Shapetype, usize)> = None;

    while let Ok(event) = reader.read_event_into(&mut buffer) {
        match event {
            Event::Eof => break,
            Event::Start(element) => {
                let local = element.local_name();
                let name = local.as_ref();
                if let Some((_, definition, depth)) = shapetype.as_mut() {
                    *depth += 1;
                    definition.apply_child(name, &element);
                } else if name == b"shapetype" {
                    let (id, definition) = Shapetype::begin(&element);
                    shapetype = Some((id, definition, 1));
                } else {
                    on_open(name, &element, &mut groups, &mut shape, &mut pict, true);
                    if name == b"txbxContent" {
                        capture_txbx(&mut reader, &mut buffer, bytes, &mut shape);
                    }
                }
            }
            Event::Empty(element) => {
                let local = element.local_name();
                let name = local.as_ref();
                if let Some((_, definition, _)) = shapetype.as_mut() {
                    definition.apply_child(name, &element);
                } else if name == b"shapetype" {
                    let (id, definition) = Shapetype::begin(&element);
                    shapetypes.register(id, definition);
                } else {
                    on_open(name, &element, &mut groups, &mut shape, &mut pict, false);
                    on_close(name, &mut groups, &mut shape, &mut pict, shapetypes);
                }
            }
            Event::End(element) => {
                let local = element.local_name();
                let name = local.as_ref();
                if let Some((_, _, depth)) = shapetype.as_mut() {
                    *depth -= 1;
                    if *depth == 0
                        && let Some((id, definition, _)) = shapetype.take()
                    {
                        shapetypes.register(id, definition);
                    }
                } else {
                    on_close(name, &mut groups, &mut shape, &mut pict, shapetypes);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    if let Some(builder) = shape.take() {
        pict.drawings
            .push(builder.finalize(groups.last(), shapetypes));
    }
    pict
}

impl VmlShapetypes {
    fn register(&mut self, id: String, definition: Shapetype) {
        if !id.is_empty() {
            self.types.insert(id, definition);
        }
    }
}

impl Shapetype {
    fn begin(element: &BytesStart<'_>) -> (String, Self) {
        let id = attr(element, b"id").unwrap_or_default();
        let definition = Self {
            path: attr(element, b"path"),
            coordsize: attr(element, b"coordsize")
                .as_deref()
                .and_then(parse_pair_i64),
            coordorigin: attr(element, b"coordorigin")
                .as_deref()
                .and_then(parse_pair_i64),
            adj: attr(element, b"adj")
                .as_deref()
                .map(parse_adj)
                .unwrap_or_default(),
            formulas: Vec::new(),
            spt: attr(element, b"spt")
                .and_then(|value| value.trim().parse::<f64>().ok())
                .map(|value| value as u32),
            filled: attr(element, b"filled").as_deref().map(parse_bool),
            stroked: attr(element, b"stroked").as_deref().map(parse_bool),
        };
        (id, definition)
    }

    fn apply_child(&mut self, name: &[u8], element: &BytesStart<'_>) {
        match name {
            b"path" if self.path.is_none() => self.path = attr(element, b"v"),
            b"f" => {
                if let Some(eqn) = attr(element, b"eqn") {
                    self.formulas.push(eqn);
                }
            }
            _ => {}
        }
    }
}

fn shape_local(name: &[u8]) -> Option<ShapeLocal> {
    match name {
        b"rect" => Some(ShapeLocal::Rect),
        b"roundrect" => Some(ShapeLocal::RoundRect),
        b"line" => Some(ShapeLocal::Line),
        b"oval" => Some(ShapeLocal::Oval),
        b"shape" | b"polyline" | b"curve" | b"arc" | b"image" => Some(ShapeLocal::Shape),
        _ => None,
    }
}

fn on_open(
    name: &[u8],
    element: &BytesStart<'_>,
    groups: &mut Vec<GroupCtx>,
    shape: &mut Option<ShapeBuilder>,
    pict: &mut VmlPict,
    is_start: bool,
) {
    if name == b"group" {
        let style = StyleProps::parse(&attr(element, b"style").unwrap_or_default());
        let top = pict.groups.len();
        let ctx = build_group_ctx(element, &style, groups.last(), top);
        if is_start {
            if groups.is_empty() {
                pict.groups.push(VmlGroupBox {
                    id: attr(element, b"id"),
                    position: top_level_position(&style),
                    wrap: ctx.wrap,
                    rotation_degrees: style.get("rotation").and_then(parse_fixed_point),
                });
            }
            groups.push(ctx);
        }
        return;
    }
    if let Some(local) = shape_local(name) {
        *shape = Some(ShapeBuilder::new(local, element));
        return;
    }
    if name == b"wrap" {
        if let Some(builder) = shape.as_mut() {
            builder.apply_wrap(element);
        } else if let Some(group) = groups.last_mut() {
            group.wrap.apply_element(element);
        }
        return;
    }
    let Some(builder) = shape.as_mut() else {
        return;
    };
    match name {
        b"fill" => builder.apply_fill(element),
        b"stroke" => builder.apply_stroke(element),
        b"path" => {
            if builder.path_child.is_none() {
                builder.path_child = attr(element, b"v");
            }
        }
        b"f" => {
            if let Some(eqn) = attr(element, b"eqn") {
                builder.formulas.push(eqn);
            }
        }
        b"imagedata" => {
            if builder.image_rid.is_none() {
                builder.image_rid = attr(element, b"id");
            }
            if !builder.image_effects.washed_out() {
                builder.image_effects = VmlImageEffects {
                    gain: attr(element, b"gain")
                        .as_deref()
                        .and_then(parse_fixed_point),
                    blacklevel: attr(element, b"blacklevel")
                        .as_deref()
                        .and_then(parse_fixed_point),
                };
            }
        }
        b"textpath" => {
            if builder.textpath.is_none() {
                builder.textpath = Some(parse_textpath(element));
            }
        }
        b"textbox" => {
            let style = StyleProps::parse(&attr(element, b"style").unwrap_or_default());
            let vertical_anchor = style
                .get("v-text-anchor")
                .map(str::to_owned)
                .or_else(|| attr(element, b"v-text-anchor"))
                .as_deref()
                .and_then(VmlTextAnchor::parse);
            let inset = attr(element, b"inset")
                .map(|value| parse_inset(&value))
                .unwrap_or([None; 4]);
            builder.textbox = Some(VmlTextbox {
                inset_twips: inset,
                vertical_anchor,
                fit_shape_to_text: style.get("mso-fit-shape-to-text").is_some_and(parse_bool),
                content_xml: None,
            });
        }
        _ => {}
    }
}

fn top_level_position(style: &StyleProps) -> VmlPosition {
    VmlPosition {
        left: abs_left_twips(style),
        top: abs_top_twips(style),
        width: style.len("width").map(Len::to_twips),
        height: style.len("height").map(Len::to_twips),
        z_index: style
            .get("z-index")
            .and_then(|z| z.trim().parse::<i32>().ok()),
        h_relative: style
            .get("mso-position-horizontal-relative")
            .map(VmlRelFrame::parse),
        v_relative: style
            .get("mso-position-vertical-relative")
            .map(VmlRelFrame::parse),
        h_align: style
            .get("mso-position-horizontal")
            .and_then(VmlHorizontalAlign::parse),
        v_align: style
            .get("mso-position-vertical")
            .and_then(VmlVerticalAlign::parse),
    }
}

fn on_close(
    name: &[u8],
    groups: &mut Vec<GroupCtx>,
    shape: &mut Option<ShapeBuilder>,
    pict: &mut VmlPict,
    shapetypes: &VmlShapetypes,
) {
    if name == b"group" {
        if let Some(closed) = groups.pop()
            && groups.is_empty()
            && let Some(group) = pict.groups.get_mut(closed.top)
        {
            group.wrap = closed.wrap;
            if group.position.h_relative.is_none() {
                group.position.h_relative = closed.wrap.anchor_x;
            }
            if group.position.v_relative.is_none() {
                group.position.v_relative = closed.wrap.anchor_y;
            }
        }
        return;
    }
    if shape_local(name).is_some()
        && let Some(builder) = shape.take()
    {
        pict.drawings
            .push(builder.finalize(groups.last(), shapetypes));
    }
}
fn capture_txbx(
    reader: &mut Reader<&[u8]>,
    buffer: &mut Vec<u8>,
    bytes: &[u8],
    shape: &mut Option<ShapeBuilder>,
) {
    let start = reader.buffer_position() as usize;
    let mut depth = 1_usize;
    let end = loop {
        let before = reader.buffer_position() as usize;
        buffer.clear();
        match reader.read_event_into(buffer) {
            Ok(Event::Start(e)) if e.local_name().as_ref() == b"txbxContent" => depth += 1,
            Ok(Event::End(e)) if e.local_name().as_ref() == b"txbxContent" => {
                depth -= 1;
                if depth == 0 {
                    break before;
                }
            }
            Ok(Event::Eof) | Err(_) => break before,
            _ => {}
        }
    };
    let content = bytes
        .get(start..end)
        .and_then(|slice| std::str::from_utf8(slice).ok())
        .map(str::to_string);
    if let Some(builder) = shape.as_mut() {
        match builder.textbox.as_mut() {
            Some(textbox) => textbox.content_xml = content,
            None => {
                builder.textbox = Some(VmlTextbox {
                    inset_twips: [None; 4],
                    vertical_anchor: None,
                    fit_shape_to_text: false,
                    content_xml: content,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textpath_rotation_and_shape_type_are_captured() {
        let xml = r##"<v:shape id="PowerPlusWaterMarkObject357476642" type="#_x0000_t136" style="position:absolute;margin-left:0;margin-top:0;width:527.85pt;height:131.95pt;rotation:315" fillcolor="#c0c0c0" stroked="f"><v:fill opacity=".5"/><v:textpath style="font-family:&quot;Calibri&quot;;font-size:1pt" string="DRAFT"/></v:shape>"##;
        let drawing = &parse_vml_pict(xml)[0];
        assert_eq!(drawing.shape_type.as_deref(), Some("#_x0000_t136"));
        assert_eq!(drawing.rotation_degrees, Some(315.0));
        let textpath = drawing.textpath.as_ref().expect("the textpath is captured");
        assert_eq!(textpath.string.as_deref(), Some("DRAFT"));
        assert_eq!(textpath.font_family.as_deref(), Some("Calibri"));
        assert_eq!(textpath.font_size_points, Some(1.0));
        assert!(!textpath.bold);
        assert!(!textpath.italic);
        assert!(textpath.on, "an absent `on` is read as displayed");
        assert_eq!(drawing.fill.opacity, Some(128));
        assert_eq!(drawing.fill.color.unwrap().a, 128);
    }

    #[test]
    fn textpath_weight_slant_and_switch_off_are_read() {
        let xml = r##"<v:shape type="#_x0000_t136" style="position:absolute;rotation:20643840f"><v:textpath on="f" style="font-family:'Times New Roman', serif;font-size:36pt;font-weight:700;font-style:italic" string="SAMPLE"/></v:shape>"##;
        let drawing = &parse_vml_pict(xml)[0];
        assert_eq!(drawing.rotation_degrees, Some(315.0));
        let textpath = drawing.textpath.as_ref().unwrap();
        assert_eq!(textpath.font_family.as_deref(), Some("Times New Roman"));
        assert_eq!(textpath.font_size_points, Some(36.0));
        assert!(textpath.bold, "a numeric weight >= 600 is bold");
        assert!(textpath.italic);
        assert!(!textpath.on);
    }

    #[test]
    fn imagedata_washout_pair_is_captured_and_absence_is_distinguishable() {
        let washed = r##"<v:shape id="WordPictureWatermark11122333" type="#_x0000_t75"><v:imagedata r:id="rId4" o:title="" gain="19661f" blacklevel="22938f"/></v:shape>"##;
        let drawing = &parse_vml_pict(washed)[0];
        assert_eq!(drawing.image_rid.as_deref(), Some("rId4"));
        assert!(drawing.image_effects.washed_out());
        let gain = drawing.image_effects.gain.expect("gain parsed");
        assert!((gain - 0.3).abs() < 0.001, "19661/65536 == 0.3, got {gain}");
        let black = drawing.image_effects.blacklevel.expect("blacklevel parsed");
        assert!((black - 0.35).abs() < 0.001, "22938/65536 == 0.35");

        let plain = r##"<v:shape type="#_x0000_t75"><v:imagedata r:id="rId4"/></v:shape>"##;
        let plain = &parse_vml_pict(plain)[0];
        assert!(!plain.image_effects.washed_out());
        assert_eq!(plain.rotation_degrees, None);
        assert!(plain.textpath.is_none());
    }

    #[test]
    fn a_shapetype_textpath_template_does_not_leak_onto_the_next_shape() {
        let xml = r##"<w:pict><v:shapetype id="_x0000_t136" coordsize="21600,21600" path="m@7,l@8,e"><v:path textpathok="t"/><v:textpath on="t" fitshape="t"/></v:shapetype><v:rect style="position:absolute;margin-left:1pt;margin-top:1pt;width:10pt;height:2pt" fillcolor="#000000"/></w:pict>"##;
        let drawings = parse_vml_pict(xml);
        assert_eq!(drawings.len(), 1, "the shapetype itself is not a shape");
        assert!(drawings[0].textpath.is_none());
        assert!(drawings[0].shape_type.is_none());
    }

    #[test]
    fn parse_len_units_and_edges() {
        assert_eq!(parse_len("456.55pt").unwrap().to_twips(), 9131);
        assert_eq!(parse_len(".48001pt").unwrap().to_twips(), 10);
        assert_eq!(parse_len("1in").unwrap().to_twips(), 1440);
        assert_eq!(parse_len("2.54cm").unwrap().to_twips(), 1440);
        assert_eq!(parse_len("25.4mm").unwrap().to_twips(), 1440);
        assert_eq!(parse_len("96px").unwrap().to_twips(), 1440);
        assert_eq!(parse_len("1pc").unwrap().to_twips(), 240);
        assert_eq!(parse_len("635emu").unwrap().to_twips(), 1);
        assert_eq!(parse_len("-15.3pt").unwrap().to_twips(), -306);
        assert_eq!(parse_len("  12pt ").unwrap().to_twips(), 240);
        assert!(parse_len("").is_none());
        assert!(parse_len("abc").is_none());
        assert!(parse_len("10furlongs").is_none());
    }

    #[test]
    fn style_parser_handles_whitespace_and_empty_decls() {
        let style = StyleProps::parse(" position:absolute ; left: 1in ; ;width:2in; ");
        assert_eq!(style.get("position"), Some("absolute"));
        assert_eq!(style.len("left").unwrap().to_twips(), 1440);
        assert_eq!(style.len("width").unwrap().to_twips(), 2880);
        assert!(style.get("missing").is_none());
        let messy = StyleProps::parse("junk;top:5pt");
        assert_eq!(messy.len("top").unwrap().to_twips(), 100);
    }

    #[test]
    fn rect_horizontal_rule_from_sds() {
        let xml = r##"<w:pict><v:rect style="position:absolute;margin-left:69.503998pt;margin-top:15.339811pt;width:456.55pt;height:.48001pt;mso-position-horizontal-relative:page;mso-position-vertical-relative:paragraph;z-index:-15728640" id="docshape10" filled="true" fillcolor="#000000" stroked="false"><v:fill type="solid"/><w10:wrap type="topAndBottom"/></v:rect></w:pict>"##;
        let drawings = parse_vml_pict(xml);
        assert_eq!(drawings.len(), 1);
        let d = &drawings[0];
        assert_eq!(d.id.as_deref(), Some("docshape10"));
        assert_eq!(d.kind, VmlShapeKind::Rect);
        assert_eq!(d.position.left, Some(1390));
        assert_eq!(d.position.top, Some(307));
        assert_eq!(d.position.width, Some(9131));
        assert_eq!(d.position.height, Some(10));
        assert_eq!(d.position.z_index, Some(-15_728_640));
        assert!(d.position.behind_doc());
        assert_eq!(d.position.h_relative, Some(VmlRelFrame::Page));
        assert_eq!(d.position.v_relative, Some(VmlRelFrame::Paragraph));
        assert!(d.fill.on);
        assert_eq!(
            d.fill.color,
            Some(VmlColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255
            })
        );
        assert!(!d.stroke.on);
        assert!(d.hr.is_none());
    }

    #[test]
    fn rect_with_o_hr_parses_the_horizontal_rule_marker() {
        let xml = r##"<v:rect style="width:0.0pt;height:1.5pt" o:hr="t" o:hrstd="t" o:hralign="center" fillcolor="#A0A0A0" stroked="f"/>"##;
        let d = &parse_vml_pict(xml)[0];
        let hr = d.hr.expect("o:hr=\"t\" is a horizontal-rule marker");
        assert_eq!(hr.align, VmlHrAlign::Center);
        assert!(hr.pct_permille.is_none(), "no o:hrpct → full width");
        assert_eq!(d.position.height, Some(30), "1.5pt == 30 twips thick");
    }

    #[test]
    fn rect_with_o_hr_percent_and_right_align() {
        let xml = r##"<v:rect style="height:2pt" o:hr="t" o:hralign="right" o:hrpct="750" fillcolor="#808080"/>"##;
        let hr = parse_vml_pict(xml)[0].hr.expect("o:hr marker");
        assert_eq!(hr.align, VmlHrAlign::Right);
        assert_eq!(hr.pct_permille, Some(750));
    }

    #[test]
    fn rect_filled_but_not_stroked() {
        let xml = r##"<v:rect style="position:absolute;margin-left:10pt;margin-top:10pt;width:50pt;height:5pt" id="bar" fillcolor="#e4e4e4" stroked="f"><v:fill type="solid"/></v:rect>"##;
        let d = &parse_vml_pict(xml)[0];
        assert!(d.fill.on);
        assert_eq!(
            d.fill.color,
            Some(VmlColor {
                r: 0xe4,
                g: 0xe4,
                b: 0xe4,
                a: 255
            })
        );
        assert!(!d.stroke.on);
        assert!(d.stroke.color.is_none());
    }

    #[test]
    fn line_horizontal_rule_endpoints() {
        let xml = r##"<v:line style="position:absolute;z-index:5" from="0pt,10pt" to="200pt,10pt" strokecolor="#FF0000" strokeweight="1.5pt"/>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(
            d.kind,
            VmlShapeKind::Line {
                from: Some((0, 200)),
                to: Some((4000, 200)),
            }
        );
        assert!(!d.position.behind_doc());
        assert!(d.stroke.on);
        assert_eq!(
            d.stroke.color,
            Some(VmlColor {
                r: 0xff,
                g: 0,
                b: 0,
                a: 255
            })
        );
        assert_eq!(d.stroke.weight_twips, Some(30));
    }

    #[test]
    fn line_falls_back_to_box_diagonal() {
        let xml = r##"<v:line style="position:absolute;margin-left:10pt;margin-top:20pt;width:100pt;height:40pt"/>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(
            d.kind,
            VmlShapeKind::Line {
                from: Some((200, 400)),
                to: Some((2200, 1200)),
            }
        );
    }

    #[test]
    fn shape_with_imagedata_carries_rid_and_box() {
        let xml = r##"<v:shape style="position:absolute;margin-left:10pt;margin-top:20pt;width:100pt;height:50pt" type="#_x0000_t75" id="img"><v:imagedata r:id="rId7" o:title=""/></v:shape>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(d.image_rid.as_deref(), Some("rId7"));
        assert_eq!(d.position.left, Some(200));
        assert_eq!(d.position.top, Some(400));
        assert_eq!(d.position.width, Some(2000));
        assert_eq!(d.position.height, Some(1000));
        assert!(matches!(d.kind, VmlShapeKind::Shape { .. }));
    }

    #[test]
    fn positive_z_index_is_in_front() {
        let xml = r##"<v:rect style="position:absolute;margin-left:1pt;margin-top:1pt;width:1pt;height:1pt;z-index:7"/>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(d.position.z_index, Some(7));
        assert!(!d.position.behind_doc());
    }

    #[test]
    fn group_flattens_children_to_absolute_twips() {
        let xml = r##"<w:pict><v:group style="position:absolute;margin-left:69.503998pt;margin-top:793.416016pt;width:456.55pt;height:13.25pt;mso-position-vertical-relative:page;z-index:-16119808" id="g" coordorigin="1390,15868" coordsize="9131,265"><v:rect style="position:absolute;left:1390;top:15882;width:9131;height:251" id="a" filled="true" fillcolor="#e4e4e4" stroked="false"><v:fill type="solid"/></v:rect><v:rect style="position:absolute;left:1390;top:15868;width:9131;height:15" id="b" filled="true" fillcolor="#000000" stroked="false"><v:fill type="solid"/></v:rect></v:group></w:pict>"##;
        let drawings = parse_vml_pict(xml);
        assert_eq!(drawings.len(), 2);
        let a = &drawings[0];
        assert_eq!(a.id.as_deref(), Some("a"));
        assert_eq!(a.position.left, Some(1390));
        assert_eq!(a.position.top, Some(15882));
        assert_eq!(a.position.width, Some(9131));
        assert_eq!(a.position.height, Some(251));
        assert_eq!(a.position.z_index, Some(-16_119_808));
        assert!(a.position.behind_doc());
        assert_eq!(a.position.v_relative, Some(VmlRelFrame::Page));
        let b = &drawings[1];
        assert_eq!(b.position.top, Some(15868));
        assert_eq!(
            b.fill.color,
            Some(VmlColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255
            })
        );
    }

    #[test]
    fn textbox_records_raw_content_without_flowing_it() {
        let xml = r##"<v:shape style="position:absolute;margin-left:10pt;margin-top:10pt;width:100pt;height:30pt" type="#_x0000_t202" id="tb" filled="false" stroked="false"><v:textbox inset="0,0,0,0"><w:txbxContent><w:p><w:r><w:t>Header text</w:t></w:r></w:p></w:txbxContent></v:textbox><w10:wrap type="none"/></v:shape>"##;
        let d = &parse_vml_pict(xml)[0];
        let tb = d.textbox.as_ref().expect("textbox marker present");
        assert_eq!(tb.inset_twips, [Some(0), Some(0), Some(0), Some(0)]);
        let content = tb.content_xml.as_deref().expect("raw content captured");
        assert!(content.contains("<w:t>Header text</w:t>"));
        assert!(!d.fill.on);
        assert!(!d.stroke.on);
    }

    #[test]
    fn textbox_preserves_alignment_wrap_distances_insets_anchor_and_autofit() {
        let xml = r##"<v:shape style="position:absolute;width:100pt;height:30pt;mso-position-horizontal:center;mso-position-horizontal-relative:left-margin;mso-position-vertical:bottom;mso-position-vertical-relative:bottom-margin;mso-wrap-distance-top:1pt;mso-wrap-distance-bottom:2pt;mso-wrap-distance-left:3pt;mso-wrap-distance-right:4pt" type="#_x0000_t202"><v:textbox inset="1pt,2pt,3pt,4pt" style="v-text-anchor:middle;mso-fit-shape-to-text:t"><w:txbxContent><w:p/></w:txbxContent></v:textbox><w10:wrap type="topAndBottom"/></v:shape>"##;
        let drawing = &parse_vml_pict(xml)[0];
        assert_eq!(drawing.position.h_relative, Some(VmlRelFrame::LeftMargin));
        assert_eq!(drawing.position.v_relative, Some(VmlRelFrame::BottomMargin));
        assert_eq!(drawing.position.h_align, Some(VmlHorizontalAlign::Center));
        assert_eq!(drawing.position.v_align, Some(VmlVerticalAlign::Bottom));
        assert_eq!(drawing.wrap.mode, Some(VmlWrapMode::TopAndBottom));
        assert_eq!(
            drawing.wrap.distances_twips,
            [Some(20), Some(40), Some(60), Some(80)]
        );
        let textbox = drawing.textbox.as_ref().expect("textbox is parsed");
        assert_eq!(
            textbox.inset_twips,
            [Some(20), Some(40), Some(60), Some(80)]
        );
        assert_eq!(textbox.vertical_anchor, Some(VmlTextAnchor::Middle));
        assert!(textbox.fit_shape_to_text);
    }

    #[test]
    fn group_wrap_metadata_is_inherited_by_child_shapes() {
        let xml = r##"<v:group style="position:absolute;margin-left:1pt;margin-top:2pt;width:10pt;height:10pt;mso-wrap-mode:square;mso-wrap-distance-left:3pt" coordsize="200,200"><w10:wrap type="topAndBottom"/><v:rect style="left:0;top:0;width:200;height:200"/></v:group>"##;
        let drawing = &parse_vml_pict(xml)[0];
        assert_eq!(drawing.wrap.mode, Some(VmlWrapMode::TopAndBottom));
        assert_eq!(drawing.wrap.distances_twips[2], Some(60));
    }

    #[test]
    fn shapetype_template_does_not_leak_into_following_shape() {
        let xml = r##"<w:pict><v:shapetype id="_x0000_t202" coordsize="21600,21600" path="m,l,21600r21600,l21600,xe"><v:stroke joinstyle="miter"/><v:path gradientshapeok="t"/></v:shapetype><v:shape style="position:absolute;margin-left:5pt;margin-top:5pt;width:50pt;height:20pt" type="#_x0000_t202" id="s" filled="false" stroked="false"><v:textbox inset="0,0,0,0"><w:txbxContent><w:p/></w:txbxContent></v:textbox></v:shape></w:pict>"##;
        let drawings = parse_vml_pict(xml);
        assert_eq!(drawings.len(), 1);
        assert!(!drawings[0].stroke.on);
        assert_eq!(drawings[0].id.as_deref(), Some("s"));
    }

    #[test]
    fn roundrect_corner_radius_from_arcsize() {
        let xml = r##"<v:roundrect style="position:absolute;margin-left:0pt;margin-top:0pt;width:100pt;height:50pt" arcsize="0.25" fillcolor="red"/>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(
            d.kind,
            VmlShapeKind::RoundRect {
                corner_radius_twips: Some(250)
            }
        );
        assert_eq!(
            d.fill.color,
            Some(VmlColor {
                r: 0xff,
                g: 0,
                b: 0,
                a: 255
            })
        );
    }

    #[test]
    fn fill_opacity_sets_alpha() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:1pt;height:1pt" fillcolor="#000000"><v:fill opacity="0.5"/></v:rect>"##;
        let d = &parse_vml_pict(xml)[0];
        assert_eq!(d.fill.color.map(|c| c.a), Some(128));
    }

    #[test]
    fn diagonal_path_shape_from_sds_keeps_path_and_box() {
        let xml = r##"<v:group style="position:absolute;margin-left:88.463997pt;margin-top:19.430771pt;width:439.9pt;height:75.4pt;z-index:-15728128" coordorigin="1769,389" coordsize="8798,1508"><v:shape style="position:absolute;left:1769;top:388;width:8798;height:1508" id="docshape12" path="m1779,993l1769,993xe" filled="true" fillcolor="#000000" stroked="false"><v:path arrowok="t"/><v:fill type="solid"/></v:shape></v:group>"##;
        let d = &parse_vml_pict(xml)[0];
        match &d.kind {
            VmlShapeKind::Shape { path, .. } => {
                assert!(path.as_deref().unwrap().starts_with("m1779,993"));
            }
            other => panic!("expected Shape, got {other:?}"),
        }
        assert_eq!(d.position.width, Some(8798));
        assert!(d.position.left.is_some());
    }

    #[test]
    fn malformed_fragment_returns_parsed_prefix() {
        let xml = r##"<v:rect style="position:absolute;margin-left:1pt;margin-top:1pt;width:1pt;height:1pt"/><v:oval "##;
        let drawings = parse_vml_pict(xml);
        assert_eq!(drawings.len(), 1);
        assert_eq!(drawings[0].kind, VmlShapeKind::Rect);
    }

    #[test]
    fn fill_angle_converts_from_vml_to_drawingml_convention() {
        assert_eq!(vml_fill_angle_to_model(0.0), 180 * 60_000);
        assert_eq!(vml_fill_angle_to_model(90.0), 270 * 60_000);
        assert_eq!(vml_fill_angle_to_model(45.0), 225 * 60_000);
        assert_eq!(vml_fill_angle_to_model(270.0), 90 * 60_000);
        assert_eq!(vml_fill_angle_to_model(-180.0), 0);
    }

    #[test]
    fn two_color_linear_gradient_parses_stops_kind_and_angle() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:100pt;height:20pt" fillcolor="#ff0000"><v:fill type="gradient" color2="#0000ff" angle="0"/></v:rect>"##;
        let d = &parse_vml_pict(xml)[0];
        let g = d.fill.gradient.as_ref().expect("gradient parsed");
        assert_eq!(
            g.kind,
            VmlGradientKind::Linear {
                angle: 180 * 60_000
            }
        );
        assert_eq!(
            g.stops,
            vec![
                VmlGradientStop {
                    position: 0,
                    color: VmlColor {
                        r: 0xff,
                        g: 0,
                        b: 0,
                        a: 255
                    },
                },
                VmlGradientStop {
                    position: 100_000,
                    color: VmlColor {
                        r: 0,
                        g: 0,
                        b: 0xff,
                        a: 255
                    },
                },
            ]
        );
        assert_eq!(d.fill.color.map(|c| (c.r, c.g, c.b)), Some((0xff, 0, 0)));
    }

    #[test]
    fn radial_gradient_maps_to_radial_kind() {
        let xml = r##"<v:oval style="position:absolute;margin-left:0pt;margin-top:0pt;width:60pt;height:60pt" fillcolor="red"><v:fill type="gradientRadial" color2="blue"/></v:oval>"##;
        let g = parse_vml_pict(xml)[0]
            .fill
            .gradient
            .clone()
            .expect("radial gradient parsed");
        assert_eq!(g.kind, VmlGradientKind::Radial);
        assert_eq!(g.stops.len(), 2);
        assert_eq!(g.stops[0].position, 0);
        assert_eq!(g.stops[1].position, 100_000);
    }

    #[test]
    fn multi_stop_colors_list_becomes_intermediate_stops() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" filled="true"><v:fill type="gradient" colors="0 #ff0000;.5 lime;100% #0000ff"/></v:rect>"##;
        let g = parse_vml_pict(xml)[0]
            .fill
            .gradient
            .clone()
            .expect("multi-stop gradient parsed");
        assert_eq!(
            g.stops,
            vec![
                VmlGradientStop {
                    position: 0,
                    color: VmlColor {
                        r: 0xff,
                        g: 0,
                        b: 0,
                        a: 255
                    },
                },
                VmlGradientStop {
                    position: 50_000,
                    color: VmlColor {
                        r: 0,
                        g: 0xff,
                        b: 0,
                        a: 255
                    },
                },
                VmlGradientStop {
                    position: 100_000,
                    color: VmlColor {
                        r: 0,
                        g: 0,
                        b: 0xff,
                        a: 255
                    },
                },
            ]
        );
    }

    #[test]
    fn explicit_endpoint_color_wins_over_duplicate_colors_entry() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" fillcolor="#ff0000"><v:fill type="gradient" color2="#0000ff" colors="0 #00ff00;1 #00ff00;.5 #ffffff"/></v:rect>"##;
        let g = parse_vml_pict(xml)[0].fill.gradient.clone().unwrap();
        assert_eq!(g.stops.len(), 3);
        assert_eq!(g.stops[0].position, 0);
        assert_eq!((g.stops[0].color.r, g.stops[0].color.b), (0xff, 0));
        assert_eq!(g.stops[2].position, 100_000);
        assert_eq!((g.stops[2].color.r, g.stops[2].color.b), (0, 0xff));
        assert_eq!(g.stops[1].position, 50_000);
    }

    #[test]
    fn gradient_opacity_sets_stop_alpha() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" fillcolor="#000000"><v:fill type="gradient" color2="#ffffff" opacity="0.5" opacity2="25%"/></v:rect>"##;
        let g = parse_vml_pict(xml)[0].fill.gradient.clone().unwrap();
        assert_eq!(g.stops[0].color.a, 128);
        assert_eq!(g.stops[1].color.a, 64);
    }

    #[test]
    fn solid_fill_has_no_gradient() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" fillcolor="#123456"><v:fill type="solid"/></v:rect>"##;
        let d = &parse_vml_pict(xml)[0];
        assert!(d.fill.gradient.is_none());
        assert_eq!(
            d.fill.color.map(|c| (c.r, c.g, c.b)),
            Some((0x12, 0x34, 0x56))
        );
    }

    #[test]
    fn gradient_with_a_single_color_falls_back_to_flat() {
        let xml = r##"<v:rect style="position:absolute;margin-left:0pt;margin-top:0pt;width:10pt;height:10pt" fillcolor="#abcdef"><v:fill type="gradient"/></v:rect>"##;
        let d = &parse_vml_pict(xml)[0];
        assert!(d.fill.gradient.is_none());
        assert_eq!(
            d.fill.color.map(|c| (c.r, c.g, c.b)),
            Some((0xab, 0xcd, 0xef))
        );
    }
}
