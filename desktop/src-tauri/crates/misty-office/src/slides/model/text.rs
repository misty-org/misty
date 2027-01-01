use crate::slides::model::color::Color;
use crate::slides::model::d3::{FlatText, Scene3D, Shape3D};
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::geometry::PresetTextShape;
use crate::slides::model::line::Line;
use crate::slides::model::presentation::{Coordinate, Percentage, TextFont};
use crate::slides::model::properties::{Lexical, token_enum, trim_xml};
use crate::slides::model::shape::Hyperlink;

#[derive(Debug, Clone)]
pub struct Written<T> {
    value: T,
    written: Option<String>,
}

impl<T> Written<T> {
    pub fn new(value: T) -> Self {
        Self {
            value,
            written: None,
        }
    }

    pub fn value(&self) -> &T {
        &self.value
    }

    pub fn written(&self) -> Option<&str> {
        self.written.as_deref()
    }
}

impl<T: PartialEq> PartialEq for Written<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: Eq> Eq for Written<T> {}

impl<T: Lexical> Lexical for Written<T> {
    fn parse_lexical(s: &str) -> Option<Self> {
        Some(Self {
            value: T::parse_lexical(s)?,
            written: Some(s.to_owned()),
        })
    }
    fn to_lexical(&self) -> String {
        self.written
            .clone()
            .unwrap_or_else(|| self.value.to_lexical())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPoint(pub i32);

const EMU_PER_HUNDREDTH_POINT: i64 = 127;

impl Lexical for TextPoint {
    fn parse_lexical(s: &str) -> Option<Self> {
        let s = trim_xml(s);
        if let Ok(v) = s.parse::<i32>() {
            return Some(Self(v));
        }
        if s.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
            return None;
        }
        let emu = Coordinate::parse_lexical(s)?.0;
        let half = EMU_PER_HUNDREDTH_POINT / 2;
        let rounded = if emu < 0 {
            emu.checked_sub(half)?
        } else {
            emu.checked_add(half)?
        };
        i32::try_from(rounded / EMU_PER_HUNDREDTH_POINT)
            .ok()
            .map(Self)
    }
    fn to_lexical(&self) -> String {
        self.0.to_string()
    }
}

pub const FONT_SCALE_MIN: i32 = 1_000;
pub const FONT_SCALE_MAX: i32 = 100_000;
pub const FONT_SIZE_MIN: i32 = 100;
pub const TEXT_POINT_MAX: i32 = 400_000;
pub const SPACING_POINT_MAX: i32 = 158_400;
pub const SPACING_PERCENT_MAX: i32 = 13_200_000;
pub const BULLET_SIZE_MIN: i32 = 25_000;
pub const BULLET_SIZE_MAX: i32 = 400_000;
pub const TEXT_MARGIN_MAX: i32 = 51_206_400;
pub const TEXT_LEVEL_MAX: u8 = 8;
pub const TEXT_COLUMNS_MAX: u8 = 16;
pub const BULLET_START_MAX: i32 = 32_767;

token_enum!(
    TextAnchor {
        Top = "t",
        Center = "ctr",
        Bottom = "b",
        Justified = "just",
        Distributed = "dist",
    }
);

token_enum!(
    VerticalOverflow {
        Overflow = "overflow",
        Ellipsis = "ellipsis",
        Clip = "clip",
    }
);

token_enum!(
    HorizontalOverflow {
        Overflow = "overflow",
        Clip = "clip",
    }
);

token_enum!(
    TextVertical {
        Horz = "horz",
        Vert = "vert",
        Vert270 = "vert270",
        WordArtVert = "wordArtVert",
        EaVert = "eaVert",
        MongolianVert = "mongolianVert",
        WordArtVertRtl = "wordArtVertRtl",
    }
);

token_enum!(
    TextWrap {
        None = "none",
        Square = "square",
    }
);

token_enum!(
    AutonumberScheme {
        AlphaLcParenBoth = "alphaLcParenBoth",
        AlphaUcParenBoth = "alphaUcParenBoth",
        AlphaLcParenR = "alphaLcParenR",
        AlphaUcParenR = "alphaUcParenR",
        AlphaLcPeriod = "alphaLcPeriod",
        AlphaUcPeriod = "alphaUcPeriod",
        ArabicParenBoth = "arabicParenBoth",
        ArabicParenR = "arabicParenR",
        ArabicPeriod = "arabicPeriod",
        ArabicPlain = "arabicPlain",
        RomanLcParenBoth = "romanLcParenBoth",
        RomanUcParenBoth = "romanUcParenBoth",
        RomanLcParenR = "romanLcParenR",
        RomanUcParenR = "romanUcParenR",
        RomanLcPeriod = "romanLcPeriod",
        RomanUcPeriod = "romanUcPeriod",
        CircleNumDbPlain = "circleNumDbPlain",
        CircleNumWdBlackPlain = "circleNumWdBlackPlain",
        CircleNumWdWhitePlain = "circleNumWdWhitePlain",
        ArabicDbPeriod = "arabicDbPeriod",
        ArabicDbPlain = "arabicDbPlain",
        Ea1ChsPeriod = "ea1ChsPeriod",
        Ea1ChsPlain = "ea1ChsPlain",
        Ea1ChtPeriod = "ea1ChtPeriod",
        Ea1ChtPlain = "ea1ChtPlain",
        Ea1JpnChsDbPeriod = "ea1JpnChsDbPeriod",
        Ea1JpnKorPlain = "ea1JpnKorPlain",
        Ea1JpnKorPeriod = "ea1JpnKorPeriod",
        Arabic1Minus = "arabic1Minus",
        Arabic2Minus = "arabic2Minus",
        Hebrew2Minus = "hebrew2Minus",
        ThaiAlphaPeriod = "thaiAlphaPeriod",
        ThaiAlphaParenR = "thaiAlphaParenR",
        ThaiAlphaParenBoth = "thaiAlphaParenBoth",
        ThaiNumPeriod = "thaiNumPeriod",
        ThaiNumParenR = "thaiNumParenR",
        ThaiNumParenBoth = "thaiNumParenBoth",
        HindiAlphaPeriod = "hindiAlphaPeriod",
        HindiNumPeriod = "hindiNumPeriod",
        HindiNumParenR = "hindiNumParenR",
        HindiAlpha1Period = "hindiAlpha1Period",
    }
);

token_enum!(
    UnderlineType {
        None = "none",
        Words = "words",
        Sng = "sng",
        Dbl = "dbl",
        Heavy = "heavy",
        Dotted = "dotted",
        DottedHeavy = "dottedHeavy",
        Dash = "dash",
        DashHeavy = "dashHeavy",
        DashLong = "dashLong",
        DashLongHeavy = "dashLongHeavy",
        DotDash = "dotDash",
        DotDashHeavy = "dotDashHeavy",
        DotDotDash = "dotDotDash",
        DotDotDashHeavy = "dotDotDashHeavy",
        Wavy = "wavy",
        WavyHeavy = "wavyHeavy",
        WavyDbl = "wavyDbl",
    }
);

token_enum!(
    StrikeType {
        NoStrike = "noStrike",
        SngStrike = "sngStrike",
        DblStrike = "dblStrike",
    }
);

token_enum!(
    CapsType {
        None = "none",
        Small = "small",
        All = "all",
    }
);

token_enum!(
    TabAlign {
        Left = "l",
        Center = "ctr",
        Right = "r",
        Decimal = "dec",
    }
);

token_enum!(
    TextAlign {
        Left = "l",
        Center = "ctr",
        Right = "r",
        Justified = "just",
        JustifiedLow = "justLow",
        Distributed = "dist",
        ThaiDistributed = "thaiDist",
    }
);

token_enum!(
    FontAlign {
        Auto = "auto",
        Top = "t",
        Center = "ctr",
        Baseline = "base",
        Bottom = "b",
    }
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Autofit {
    None,
    Normal {
        font_scale: Option<Written<Percentage>>,
        line_spacing_reduction: Option<Written<Percentage>>,
    },
    Shape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text3D {
    Shape(Box<Shape3D>),
    Flat(FlatText),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyProperties {
    pub rotation: Option<i32>,
    pub space_first_last_paragraph: Option<bool>,
    pub vertical_overflow: Option<VerticalOverflow>,
    pub horizontal_overflow: Option<HorizontalOverflow>,
    pub vertical: Option<TextVertical>,
    pub wrap: Option<TextWrap>,
    pub inset_left: Option<Written<Coordinate>>,
    pub inset_top: Option<Written<Coordinate>>,
    pub inset_right: Option<Written<Coordinate>>,
    pub inset_bottom: Option<Written<Coordinate>>,
    pub columns: Option<u8>,
    pub column_spacing: Option<i32>,
    pub rtl_columns: Option<bool>,
    pub from_word_art: Option<bool>,
    pub anchor: Option<TextAnchor>,
    pub anchor_center: Option<bool>,
    pub force_antialias: Option<bool>,
    pub upright: Option<bool>,
    pub compat_line_spacing: Option<bool>,
    pub warp: Option<PresetTextShape>,
    pub autofit: Option<Autofit>,
    pub scene3d: Option<Box<Scene3D>>,
    pub text_3d: Option<Text3D>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSpacing {
    Percent(Written<Percentage>),
    Points(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulletColor {
    FollowText,
    Color(Option<Color>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulletSize {
    FollowText,
    Percent(Written<Percentage>),
    Points(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulletFont {
    FollowText,
    Font(TextFont),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bullet {
    None,
    AutoNumber {
        scheme: Option<AutonumberScheme>,
        start_at: Option<i32>,
    },
    Char(Option<String>),
    Picture(Option<Box<crate::slides::model::fill::Blip>>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabStop {
    pub position: Option<Written<Coordinate>>,
    pub align: Option<TabAlign>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParagraphProperties {
    pub margin_left: Option<i32>,
    pub margin_right: Option<i32>,
    pub level: Option<u8>,
    pub indent: Option<i32>,
    pub align: Option<TextAlign>,
    pub default_tab_size: Option<Written<Coordinate>>,
    pub rtl: Option<bool>,
    pub east_asian_line_break: Option<bool>,
    pub font_align: Option<FontAlign>,
    pub latin_line_break: Option<bool>,
    pub hanging_punctuation: Option<bool>,
    pub line_spacing: Option<TextSpacing>,
    pub space_before: Option<TextSpacing>,
    pub space_after: Option<TextSpacing>,
    pub bullet_color: Option<BulletColor>,
    pub bullet_size: Option<BulletSize>,
    pub bullet_font: Option<BulletFont>,
    pub bullet: Option<Bullet>,
    pub tabs: Option<Vec<TabStop>>,
    pub default_run: Option<Box<CharacterProperties>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnderlineLine {
    FollowText,
    Line(Box<Line>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnderlineFill {
    FollowText,
    Fill(Option<Fill>),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BooleanElement {
    pub value: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CharacterProperties {
    pub kumimoji: Option<bool>,
    pub lang: Option<String>,
    pub alt_lang: Option<String>,
    pub size: Option<i32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<UnderlineType>,
    pub strike: Option<StrikeType>,
    pub kerning: Option<i32>,
    pub caps: Option<CapsType>,
    pub spacing: Option<Written<TextPoint>>,
    pub normalize_height: Option<bool>,
    pub baseline: Option<Written<Percentage>>,
    pub no_proof: Option<bool>,
    pub dirty: Option<bool>,
    pub error: Option<bool>,
    pub smart_tag_clean: Option<bool>,
    pub smart_tag_id: Option<u32>,
    pub bookmark: Option<String>,
    pub line: Option<Box<Line>>,
    pub fill: Option<Fill>,
    pub effects: Option<Box<EffectProperties>>,
    pub highlight: Option<Option<Color>>,
    pub underline_line: Option<UnderlineLine>,
    pub underline_fill: Option<UnderlineFill>,
    pub latin: Option<Box<TextFont>>,
    pub east_asian: Option<Box<TextFont>>,
    pub complex_script: Option<Box<TextFont>>,
    pub symbol: Option<Box<TextFont>>,
    pub hyperlink_click: Option<Box<Hyperlink>>,
    pub hyperlink_mouse_over: Option<Box<Hyperlink>>,
    pub rtl: Option<BooleanElement>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextRun {
    pub properties: Option<Box<CharacterProperties>>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineBreak {
    pub properties: Option<Box<CharacterProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextField {
    pub id: Option<String>,
    pub field_type: Option<String>,
    pub properties: Option<Box<CharacterProperties>>,
    pub paragraph_properties: Option<Box<ParagraphProperties>>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextItem {
    Run(TextRun),
    Break(LineBreak),
    Field(TextField),
    Math(Box<crate::slides::model::math::InlineMath>),
    Retained(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paragraph {
    pub properties: Option<Box<ParagraphProperties>>,
    pub items: Vec<TextItem>,
    pub end_properties: Option<Box<CharacterProperties>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextListStyle {
    pub default: Option<Box<ParagraphProperties>>,
    pub levels: [Option<Box<ParagraphProperties>>; 9],
}

impl TextListStyle {
    pub fn level_element(level: usize) -> Option<&'static str> {
        const NAMES: [&str; 9] = [
            "lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr", "lvl8pPr",
            "lvl9pPr",
        ];
        NAMES.get(level).copied()
    }

    pub fn level(&self, level: u8) -> Option<&ParagraphProperties> {
        self.levels.get(usize::from(level))?.as_deref()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextBody {
    pub properties: Option<BodyProperties>,
    pub list_style: Option<TextListStyle>,
    pub paragraphs: Vec<Paragraph>,
}
