use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    Lit(i64),
    Slot(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Val,
    Abs,
    Sqrt,
    At2,
    Cos,
    Sin,
    Tan,
    Max,
    Min,
    MulDiv,
    AddSub,
    AddDiv,
    If,
    Cat2,
    Sat2,
    Mod,
    Pin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuideDef {
    pub name: Cow<'static, str>,
    pub op: Op,
    pub a: Arg,
    pub b: Arg,
    pub c: Arg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtDef {
    pub x: Arg,
    pub y: Arg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    MoveTo(PtDef),
    LineTo(PtDef),
    ArcTo { wr: Arg, hr: Arg, st: Arg, sw: Arg },
    QuadTo(PtDef, PtDef),
    CubicTo(PtDef, PtDef, PtDef),
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FillMode {
    None,
    #[default]
    Norm,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

impl FillMode {
    pub fn parse(token: &str) -> Option<FillMode> {
        Some(match token {
            "none" => FillMode::None,
            "norm" => FillMode::Norm,
            "lighten" => FillMode::Lighten,
            "lightenLess" => FillMode::LightenLess,
            "darken" => FillMode::Darken,
            "darkenLess" => FillMode::DarkenLess,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathDef {
    pub w: i64,
    pub h: i64,
    pub fill: FillMode,
    pub stroke: bool,
    pub extrusion_ok: bool,
    pub cmds: Cow<'static, [Cmd]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AxisDef {
    pub guide: Option<Cow<'static, str>>,
    pub min: Option<Arg>,
    pub max: Option<Arg>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandleDef {
    Xy {
        x: AxisDef,
        y: AxisDef,
        pos: PtDef,
    },
    Polar {
        r: AxisDef,
        ang: AxisDef,
        pos: PtDef,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiteDef {
    pub ang: Arg,
    pub pos: PtDef,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectDef {
    pub l: Arg,
    pub t: Arg,
    pub r: Arg,
    pub b: Arg,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryDef {
    pub name: Cow<'static, str>,
    pub av: Cow<'static, [GuideDef]>,
    pub gd: Cow<'static, [GuideDef]>,
    pub handles: Cow<'static, [HandleDef]>,
    pub sites: Cow<'static, [SiteDef]>,
    pub rect: Option<RectDef>,
    pub paths: Cow<'static, [PathDef]>,
}

pub(crate) mod ctor {
    use super::{Arg, AxisDef, Cmd, GuideDef, HandleDef, Op, PtDef, RectDef, SiteDef};
    use std::borrow::Cow::{self, Borrowed};

    pub(crate) const fn g(name: &'static str, op: Op, a: Arg, b: Arg, c: Arg) -> GuideDef {
        GuideDef {
            name: Borrowed(name),
            op,
            a,
            b,
            c,
        }
    }
    const fn pt(x: Arg, y: Arg) -> PtDef {
        PtDef { x, y }
    }
    pub(crate) const fn m(x: Arg, y: Arg) -> Cmd {
        Cmd::MoveTo(pt(x, y))
    }
    pub(crate) const fn l(x: Arg, y: Arg) -> Cmd {
        Cmd::LineTo(pt(x, y))
    }
    pub(crate) const fn a(wr: Arg, hr: Arg, st: Arg, sw: Arg) -> Cmd {
        Cmd::ArcTo { wr, hr, st, sw }
    }
    pub(crate) const fn q(x1: Arg, y1: Arg, x2: Arg, y2: Arg) -> Cmd {
        Cmd::QuadTo(pt(x1, y1), pt(x2, y2))
    }
    pub(crate) const fn c(x1: Arg, y1: Arg, x2: Arg, y2: Arg, x3: Arg, y3: Arg) -> Cmd {
        Cmd::CubicTo(pt(x1, y1), pt(x2, y2), pt(x3, y3))
    }
    pub(crate) const fn s(ang: Arg, x: Arg, y: Arg) -> SiteDef {
        SiteDef { ang, pos: pt(x, y) }
    }
    pub(crate) const fn r(l: Arg, t: Arg, r: Arg, b: Arg) -> RectDef {
        RectDef { l, t, r, b }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) const fn hxy(
        x: Option<Cow<'static, str>>,
        min_x: Option<Arg>,
        max_x: Option<Arg>,
        y: Option<Cow<'static, str>>,
        min_y: Option<Arg>,
        max_y: Option<Arg>,
        px: Arg,
        py: Arg,
    ) -> HandleDef {
        HandleDef::Xy {
            x: AxisDef {
                guide: x,
                min: min_x,
                max: max_x,
            },
            y: AxisDef {
                guide: y,
                min: min_y,
                max: max_y,
            },
            pos: pt(px, py),
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) const fn hpolar(
        r: Option<Cow<'static, str>>,
        min_r: Option<Arg>,
        max_r: Option<Arg>,
        ang: Option<Cow<'static, str>>,
        min_ang: Option<Arg>,
        max_ang: Option<Arg>,
        px: Arg,
        py: Arg,
    ) -> HandleDef {
        HandleDef::Polar {
            r: AxisDef {
                guide: r,
                min: min_r,
                max: max_r,
            },
            ang: AxisDef {
                guide: ang,
                min: min_ang,
                max: max_ang,
            },
            pos: pt(px, py),
        }
    }
}
