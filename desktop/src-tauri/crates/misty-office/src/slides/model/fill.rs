use crate::slides::model::color::{Angle, Color, Percentage};
use crate::slides::model::effect::{Effect, ImageProperties};
use crate::slides::model::picture::{ImageFormula, OEmbed, SvgBlip};
use crate::slides::model::presentation::Coordinate;
use crate::slides::model::properties::token_enum;

token_enum!(
    PathShadeType {
        Shape = "shape",
        Circle = "circle",
        Rect = "rect",
    }
);

token_enum!(
    TileFlipMode {
        None = "none",
        X = "x",
        Y = "y",
        Xy = "xy",
    }
);

token_enum!(
    PresetPattern {
        Pct5 = "pct5",
        Pct10 = "pct10",
        Pct20 = "pct20",
        Pct25 = "pct25",
        Pct30 = "pct30",
        Pct40 = "pct40",
        Pct50 = "pct50",
        Pct60 = "pct60",
        Pct70 = "pct70",
        Pct75 = "pct75",
        Pct80 = "pct80",
        Pct90 = "pct90",
        Horz = "horz",
        Vert = "vert",
        LtHorz = "ltHorz",
        LtVert = "ltVert",
        DkHorz = "dkHorz",
        DkVert = "dkVert",
        NarHorz = "narHorz",
        NarVert = "narVert",
        DashHorz = "dashHorz",
        DashVert = "dashVert",
        Cross = "cross",
        DnDiag = "dnDiag",
        UpDiag = "upDiag",
        LtDnDiag = "ltDnDiag",
        LtUpDiag = "ltUpDiag",
        DkDnDiag = "dkDnDiag",
        DkUpDiag = "dkUpDiag",
        WdDnDiag = "wdDnDiag",
        WdUpDiag = "wdUpDiag",
        DashDnDiag = "dashDnDiag",
        DashUpDiag = "dashUpDiag",
        DiagCross = "diagCross",
        SmCheck = "smCheck",
        LgCheck = "lgCheck",
        SmGrid = "smGrid",
        LgGrid = "lgGrid",
        DotGrid = "dotGrid",
        SmConfetti = "smConfetti",
        LgConfetti = "lgConfetti",
        HorzBrick = "horzBrick",
        DiagBrick = "diagBrick",
        SolidDmnd = "solidDmnd",
        OpenDmnd = "openDmnd",
        DotDmnd = "dotDmnd",
        Plaid = "plaid",
        Sphere = "sphere",
        Weave = "weave",
        Divot = "divot",
        Shingle = "shingle",
        Wave = "wave",
        Trellis = "trellis",
        ZigZag = "zigZag",
    }
);

token_enum!(
    RectAlignment {
        Tl = "tl",
        T = "t",
        Tr = "tr",
        L = "l",
        Ctr = "ctr",
        R = "r",
        Bl = "bl",
        B = "b",
        Br = "br",
    }
);

token_enum!(
    BlipCompression {
        Email = "email",
        Screen = "screen",
        Print = "print",
        Hqprint = "hqprint",
        None = "none",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelativeRect {
    pub l: Option<Percentage>,
    pub t: Option<Percentage>,
    pub r: Option<Percentage>,
    pub b: Option<Percentage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GradientStop {
    pub position: Option<Percentage>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientShade {
    Linear {
        angle: Option<Angle>,
        scaled: Option<bool>,
    },
    Path {
        path: Option<PathShadeType>,
        fill_to_rect: Option<RelativeRect>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GradientFill {
    pub flip: Option<TileFlipMode>,
    pub rotate_with_shape: Option<bool>,
    pub stops: Option<Vec<GradientStop>>,
    pub shade: Option<GradientShade>,
    pub tile_rect: Option<RelativeRect>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatternFill {
    pub preset: Option<PresetPattern>,
    pub foreground: Option<Color>,
    pub background: Option<Color>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TileInfo {
    pub tx: Option<Coordinate>,
    pub ty: Option<Coordinate>,
    pub sx: Option<Percentage>,
    pub sy: Option<Percentage>,
    pub flip: Option<TileFlipMode>,
    pub align: Option<RectAlignment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlipFillMode {
    Tile(TileInfo),
    Stretch(Option<RelativeRect>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blip {
    pub embed: Option<String>,
    pub link: Option<String>,
    pub cstate: Option<BlipCompression>,
    pub effects: Vec<Effect>,
    pub image_properties: Option<ImageProperties>,
    pub use_local_dpi: Option<bool>,
    pub svg: Option<SvgBlip>,
    pub image_formula: Option<ImageFormula>,
    pub oembed: Option<OEmbed>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlipFill {
    pub dpi: Option<u32>,
    pub rotate_with_shape: Option<bool>,
    pub blip: Option<Blip>,
    pub source_rect: Option<RelativeRect>,
    pub mode: Option<BlipFillMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fill {
    None,
    Solid(Option<Color>),
    Gradient(Box<GradientFill>),
    Blip(Box<BlipFill>),
    Pattern(Box<PatternFill>),
    Group,
}
