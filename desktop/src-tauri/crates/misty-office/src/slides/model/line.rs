use crate::slides::model::color::Percentage;
use crate::slides::model::fill::Fill;
use crate::slides::model::geometry::Geometry;
use crate::slides::model::properties::token_enum;

pub const LINE_WIDTH_LIMIT: i32 = 20_116_800;

token_enum!(
    LineEndType {
        None = "none",
        Triangle = "triangle",
        Stealth = "stealth",
        Diamond = "diamond",
        Oval = "oval",
        Arrow = "arrow",
    }
);

token_enum!(
    LineEndWidth {
        Sm = "sm",
        Med = "med",
        Lg = "lg",
    }
);

token_enum!(
    LineEndLength {
        Sm = "sm",
        Med = "med",
        Lg = "lg",
    }
);

token_enum!(
    PresetLineDash {
        Solid = "solid",
        Dot = "dot",
        Dash = "dash",
        LgDash = "lgDash",
        DashDot = "dashDot",
        LgDashDot = "lgDashDot",
        LgDashDotDot = "lgDashDotDot",
        SysDash = "sysDash",
        SysDot = "sysDot",
        SysDashDot = "sysDashDot",
        SysDashDotDot = "sysDashDotDot",
    }
);

token_enum!(
    LineCap {
        Rnd = "rnd",
        Sq = "sq",
        Flat = "flat",
    }
);

token_enum!(
    PenAlignment {
        Ctr = "ctr",
        In = "in",
    }
);

token_enum!(
    CompoundLine {
        Sng = "sng",
        Dbl = "dbl",
        ThickThin = "thickThin",
        ThinThick = "thinThick",
        Tri = "tri",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineEnd {
    pub end_type: Option<LineEndType>,
    pub width: Option<LineEndWidth>,
    pub length: Option<LineEndLength>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DashStop {
    pub dash: Option<Percentage>,
    pub space: Option<Percentage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineDash {
    Preset(Option<PresetLineDash>),
    Custom(Vec<DashStop>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineJoin {
    Round,
    Bevel,
    Miter(Option<Percentage>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSketchType {
    None,
    Curved,
    Freehand,
    Scribble,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineSketch {
    pub seed_attribute: Option<u32>,
    pub geometry: Option<Geometry>,
    pub sketch_type: Option<Option<LineSketchType>>,
    pub seed: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub width: Option<i32>,
    pub cap: Option<LineCap>,
    pub compound: Option<CompoundLine>,
    pub align: Option<PenAlignment>,
    pub fill: Option<Fill>,
    pub dash: Option<LineDash>,
    pub join: Option<LineJoin>,
    pub head_end: Option<LineEnd>,
    pub tail_end: Option<LineEnd>,
    pub sketch: Option<LineSketch>,
}
