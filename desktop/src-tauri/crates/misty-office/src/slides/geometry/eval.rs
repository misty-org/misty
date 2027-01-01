use std::collections::BTreeMap;

use crate::slides::geometry::def::{
    Arg, AxisDef, Cmd, FillMode, GeometryDef, GuideDef, HandleDef, Op, PathDef, PtDef,
};
use crate::slides::geometry::diagnostic::{Diagnostic, Diagnostics};
use crate::slides::geometry::generated::BUILTIN_ORDER;
use crate::slides::geometry::math::{
    COORD_LIMIT, TURN, atan2, coordinate, saturate, sin_cos, unit_vector,
};
use crate::slides::geometry::{compile, limits};

const MAX_EXTENT: i64 = 27_273_042_316_900;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extents {
    pub w: i64,
    pub h: i64,
}

impl Extents {
    pub fn new(w: i64, h: i64) -> Extents {
        Extents {
            w: w.clamp(0, MAX_EXTENT),
            h: h.clamp(0, MAX_EXTENT),
        }
    }
}

fn builtins(extents: Extents) -> [f64; BUILTIN_ORDER.len()] {
    let (w, h) = (extents.w as f64, extents.h as f64);
    let (ss, ls) = (w.min(h), w.max(h));
    [
        16_200_000.0,
        8_100_000.0,
        13_500_000.0,
        18_900_000.0,
        h,
        10_800_000.0,
        5_400_000.0,
        2_700_000.0,
        h,
        w / 2.0,
        h / 10.0,
        h / 2.0,
        h / 3.0,
        h / 4.0,
        h / 5.0,
        h / 6.0,
        h / 8.0,
        0.0,
        ls,
        w,
        ss,
        ss / 16.0,
        ss / 2.0,
        ss / 32.0,
        ss / 4.0,
        ss / 6.0,
        ss / 8.0,
        0.0,
        h / 2.0,
        w,
        w / 10.0,
        w / 12.0,
        w / 16.0,
        w / 2.0,
        w / 3.0,
        w / 32.0,
        w / 4.0,
        w / 5.0,
        w / 6.0,
        w / 8.0,
    ]
}

pub fn apply(op: Op, x: f64, y: f64, z: f64) -> f64 {
    let divide = |numerator: f64, denominator: f64| {
        if denominator == 0.0 {
            0.0
        } else {
            numerator / denominator
        }
    };
    saturate(match op {
        Op::Val => x,
        Op::Abs => x.abs(),
        Op::Sqrt => {
            if x > 0.0 {
                x.sqrt()
            } else {
                0.0
            }
        }
        Op::At2 => atan2(y, x),
        Op::Cos => x * sin_cos(y).1,
        Op::Sin => x * sin_cos(y).0,
        Op::Tan => {
            let (s, c) = sin_cos(y);
            x * divide(s, c)
        }
        Op::Max => x.max(y),
        Op::Min => x.min(y),
        Op::MulDiv => divide(x * y, z),
        Op::AddSub => x + y - z,
        Op::AddDiv => divide(x + y, z),
        Op::If => {
            if x > 0.0 {
                y
            } else {
                z
            }
        }
        Op::Cat2 => x * unit_vector(y, z).0,
        Op::Sat2 => x * unit_vector(y, z).1,
        Op::Mod => (x * x + y * y + z * z).sqrt(),
        Op::Pin => {
            if y < x {
                x
            } else if y > z {
                z
            } else {
                y
            }
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub wr: f64,
    pub hr: f64,
    pub st_ang: f64,
    pub sw_ang: f64,
    pub center: Point,
    pub start_param: f64,
    pub sweep_param: f64,
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    MoveTo(Point),
    LineTo(Point),
    ArcTo(Arc),
    QuadTo { ctrl: Point, end: Point },
    CubicTo { c1: Point, c2: Point, end: Point },
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPath {
    pub w: i64,
    pub h: i64,
    pub fill: FillMode,
    pub stroke: bool,
    pub extrusion_ok: bool,
    pub segments: Vec<Segment>,
}

impl ResolvedPath {
    pub fn scale(&self, extents: Extents) -> (f64, f64) {
        let axis = |size: i64, extent: i64| {
            if size > 0 {
                extent as f64 / size as f64
            } else {
                1.0
            }
        };
        let e = Extents::new(extents.w, extents.h);
        (axis(self.w, e.w), axis(self.h, e.h))
    }

    pub fn scaled_to(&self, extents: Extents) -> ResolvedPath {
        let (sx, sy) = self.scale(extents);
        let pt = |p: Point| Point {
            x: coordinate(p.x * sx),
            y: coordinate(p.y * sy),
        };
        let segments = self
            .segments
            .iter()
            .map(|segment| match *segment {
                Segment::MoveTo(p) => Segment::MoveTo(pt(p)),
                Segment::LineTo(p) => Segment::LineTo(pt(p)),
                Segment::QuadTo { ctrl, end } => Segment::QuadTo {
                    ctrl: pt(ctrl),
                    end: pt(end),
                },
                Segment::CubicTo { c1, c2, end } => Segment::CubicTo {
                    c1: pt(c1),
                    c2: pt(c2),
                    end: pt(end),
                },
                Segment::ArcTo(arc) => Segment::ArcTo(Arc {
                    wr: coordinate(arc.wr * sx),
                    hr: coordinate(arc.hr * sy),
                    center: pt(arc.center),
                    start: pt(arc.start),
                    end: pt(arc.end),
                    ..arc
                }),
                Segment::Close => Segment::Close,
            })
            .collect();
        ResolvedPath {
            w: 0,
            h: 0,
            segments,
            ..*self
        }
    }

    pub fn with_arcs_as_cubics(&self) -> ResolvedPath {
        let mut segments = Vec::with_capacity(self.segments.len());
        for segment in &self.segments {
            match segment {
                Segment::ArcTo(arc) => arc.push_cubics(&mut segments),
                other => segments.push(*other),
            }
        }
        ResolvedPath {
            w: self.w,
            h: self.h,
            segments,
            ..*self
        }
    }
}

impl Arc {
    fn push_cubics(&self, out: &mut Vec<Segment>) {
        let count = (self.sweep_param.abs() / (TURN / 4.0))
            .ceil()
            .clamp(1.0, 4.0);
        let step = self.sweep_param / count;
        let (quarter_sin, quarter_cos) = sin_cos(step / 4.0);
        let k = if quarter_cos == 0.0 {
            0.0
        } else {
            4.0 / 3.0 * (quarter_sin / quarter_cos)
        };
        let at = |param: f64| {
            let (s, c) = sin_cos(param);
            (
                Point {
                    x: coordinate(self.center.x + self.wr * c),
                    y: coordinate(self.center.y + self.hr * s),
                },
                s,
                c,
            )
        };
        let mut param = self.start_param;
        let (first_sin, first_cos) = sin_cos(param);
        let (mut from, mut s0, mut c0) = (self.start, first_sin, first_cos);
        for index in 0..count as usize {
            param += step;
            let last = index + 1 == count as usize;
            let (mut to, s1, c1) = at(param);
            if last {
                to = self.end;
            }
            out.push(Segment::CubicTo {
                c1: Point {
                    x: coordinate(from.x - k * self.wr * s0),
                    y: coordinate(from.y + k * self.hr * c0),
                },
                c2: Point {
                    x: coordinate(to.x + k * self.wr * s1),
                    y: coordinate(to.y - k * self.hr * c1),
                },
                end: to,
            });
            (from, s0, c0) = (to, s1, c1);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct TextRect {
    pub l: f64,
    pub t: f64,
    pub r: f64,
    pub b: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectionSite {
    pub pos: Point,
    pub ang: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandleAxis<'d> {
    pub guide: Option<&'d str>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AdjustHandle<'d> {
    Xy {
        x: HandleAxis<'d>,
        y: HandleAxis<'d>,
        pos: Point,
    },
    Polar {
        r: HandleAxis<'d>,
        ang: HandleAxis<'d>,
        pos: Point,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjust<'a> {
    pub name: &'a str,
    pub value: AdjustValue<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdjustValue<'a> {
    Number(i64),
    Formula(&'a str),
}

impl<'a> Adjust<'a> {
    pub fn val(name: &'a str, value: i64) -> Adjust<'a> {
        Adjust {
            name,
            value: AdjustValue::Number(value),
        }
    }

    pub fn formula(name: &'a str, formula: &'a str) -> Adjust<'a> {
        Adjust {
            name,
            value: AdjustValue::Formula(formula),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedGeometry<'d> {
    pub extents: Extents,
    pub paths: Vec<ResolvedPath>,
    pub text_rect: TextRect,
    pub connection_sites: Vec<ConnectionSite>,
    pub adjust_handles: Vec<AdjustHandle<'d>>,
    pub diagnostics: Diagnostics,
    def: &'d GeometryDef,
    slots: Vec<f64>,
}

impl ResolvedGeometry<'_> {
    pub fn guide(&self, name: &str) -> Option<f64> {
        let base = BUILTIN_ORDER.len();
        let (av, gd) = (&self.def.av, &self.def.gd);
        if let Some(i) = gd.iter().rposition(|g| g.name == name) {
            return self.slots.get(base + av.len() + i).copied();
        }
        if let Some(i) = av.iter().rposition(|g| g.name == name) {
            return self.slots.get(base + i).copied();
        }
        let i = BUILTIN_ORDER.binary_search(&name).ok()?;
        self.slots.get(i).copied()
    }
}

fn ellipse_param(angle: f64, wr: f64, hr: f64) -> f64 {
    if wr == hr {
        return angle;
    }
    let turns = (angle / TURN).floor();
    let within = angle - turns * TURN;
    let (s, c) = sin_cos(within);
    let mut param = atan2(wr * s, hr * c);
    if param < 0.0 {
        param += TURN;
    }
    param + turns * TURN
}

struct Machine {
    slots: Vec<f64>,
}

impl Machine {
    fn get(&self, arg: Arg) -> f64 {
        match arg {
            Arg::Lit(value) => saturate(value as f64),
            Arg::Slot(slot) => self.slots.get(usize::from(slot)).copied().unwrap_or(0.0),
        }
    }

    fn guide(&self, guide: &GuideDef) -> f64 {
        apply(
            guide.op,
            self.get(guide.a),
            self.get(guide.b),
            self.get(guide.c),
        )
    }

    fn point(&self, p: PtDef) -> Point {
        Point {
            x: coordinate(self.get(p.x)),
            y: coordinate(self.get(p.y)),
        }
    }

    fn axis<'d>(&self, axis: &'d AxisDef) -> HandleAxis<'d> {
        HandleAxis {
            guide: axis.guide.as_deref(),
            min: axis.min.map(|a| coordinate(self.get(a))),
            max: axis.max.map(|a| coordinate(self.get(a))),
        }
    }

    fn path(&self, path: &PathDef, diagnostics: &mut Diagnostics) -> ResolvedPath {
        let mut segments = Vec::with_capacity(path.cmds.len());
        let mut current = Point::default();
        let mut subpath_start = Point::default();
        for (index, cmd) in path.cmds.iter().enumerate() {
            if index == 0 && !matches!(cmd, Cmd::MoveTo(_)) {
                diagnostics.push(Diagnostic::PathWithoutMoveTo);
                segments.push(Segment::MoveTo(current));
            }
            match *cmd {
                Cmd::MoveTo(p) => {
                    current = self.point(p);
                    subpath_start = current;
                    segments.push(Segment::MoveTo(current));
                }
                Cmd::LineTo(p) => {
                    current = self.point(p);
                    segments.push(Segment::LineTo(current));
                }
                Cmd::QuadTo(ctrl, end) => {
                    current = self.point(end);
                    segments.push(Segment::QuadTo {
                        ctrl: self.point(ctrl),
                        end: current,
                    });
                }
                Cmd::CubicTo(c1, c2, end) => {
                    current = self.point(end);
                    segments.push(Segment::CubicTo {
                        c1: self.point(c1),
                        c2: self.point(c2),
                        end: current,
                    });
                }
                Cmd::ArcTo { wr, hr, st, sw } => {
                    let arc = resolve_arc(
                        current,
                        coordinate(self.get(wr)),
                        coordinate(self.get(hr)),
                        coordinate(self.get(st)),
                        coordinate(self.get(sw)),
                    );
                    current = arc.end;
                    segments.push(Segment::ArcTo(arc));
                }
                Cmd::Close => {
                    current = subpath_start;
                    segments.push(Segment::Close);
                }
            }
        }
        ResolvedPath {
            w: path.w,
            h: path.h,
            fill: path.fill,
            stroke: path.stroke,
            extrusion_ok: path.extrusion_ok,
            segments,
        }
    }
}

fn resolve_arc(start: Point, wr: f64, hr: f64, st_ang: f64, sw_ang: f64) -> Arc {
    let (wr, hr) = (wr.abs(), hr.abs());
    let sw_ang = sw_ang.clamp(-TURN, TURN);
    let start_param = ellipse_param(st_ang, wr, hr);
    let sweep_param = saturate(ellipse_param(st_ang + sw_ang, wr, hr) - start_param);
    let (s0, c0) = sin_cos(start_param);
    let (s1, c1) = sin_cos(start_param + sweep_param);
    let center = Point {
        x: coordinate(start.x - wr * c0),
        y: coordinate(start.y - hr * s0),
    };
    let end = if sweep_param == 0.0 {
        start
    } else {
        Point {
            x: coordinate(center.x + wr * c1),
            y: coordinate(center.y + hr * s1),
        }
    };
    Arc {
        wr,
        hr,
        st_ang,
        sw_ang,
        center,
        start_param,
        sweep_param,
        start,
        end,
    }
}

impl GeometryDef {
    pub fn evaluate(&self, extents: Extents, adjusts: &[Adjust<'_>]) -> ResolvedGeometry<'_> {
        let extents = Extents::new(extents.w, extents.h);
        let mut diagnostics = Diagnostics::default();
        let mut machine = Machine {
            slots: Vec::with_capacity(BUILTIN_ORDER.len() + self.av.len() + self.gd.len()),
        };
        machine.slots.extend_from_slice(&builtins(extents));

        let overrides = self.collect_overrides(adjusts, &mut diagnostics);
        let mut scope: BTreeMap<&str, u16> = BTreeMap::new();
        for guide in self.av.iter() {
            let value = match overrides.get(guide.name.as_ref()) {
                None => machine.guide(guide),
                Some(AdjustValue::Number(number)) => saturate(*number as f64),
                Some(AdjustValue::Formula(formula)) => {
                    match compile::parse_formula(formula, |name| scope.get(name).copied()) {
                        Ok(parsed) => {
                            for problem in parsed.problems {
                                diagnostics.push(problem);
                            }
                            apply(
                                parsed.op,
                                machine.get(parsed.a),
                                machine.get(parsed.b),
                                machine.get(parsed.c),
                            )
                        }
                        Err(problem) => {
                            diagnostics.push(problem);
                            machine.guide(guide)
                        }
                    }
                }
            };
            if !overrides.is_empty() {
                scope.insert(guide.name.as_ref(), machine.slots.len() as u16);
            }
            machine.slots.push(value);
        }
        for guide in self.gd.iter() {
            let value = machine.guide(guide);
            machine.slots.push(value);
        }

        let paths = self
            .paths
            .iter()
            .map(|path| machine.path(path, &mut diagnostics))
            .collect();
        let text_rect = match self.rect {
            Some(rect) => TextRect {
                l: coordinate(machine.get(rect.l)),
                t: coordinate(machine.get(rect.t)),
                r: coordinate(machine.get(rect.r)),
                b: coordinate(machine.get(rect.b)),
            },
            None => TextRect {
                l: 0.0,
                t: 0.0,
                r: extents.w as f64,
                b: extents.h as f64,
            },
        };
        let connection_sites = self
            .sites
            .iter()
            .map(|site| ConnectionSite {
                pos: machine.point(site.pos),
                ang: coordinate(machine.get(site.ang)),
            })
            .collect();
        let adjust_handles = self
            .handles
            .iter()
            .map(|handle| match handle {
                HandleDef::Xy { x, y, pos } => AdjustHandle::Xy {
                    x: machine.axis(x),
                    y: machine.axis(y),
                    pos: machine.point(*pos),
                },
                HandleDef::Polar { r, ang, pos } => AdjustHandle::Polar {
                    r: machine.axis(r),
                    ang: machine.axis(ang),
                    pos: machine.point(*pos),
                },
            })
            .collect();
        ResolvedGeometry {
            extents,
            paths,
            text_rect,
            connection_sites,
            adjust_handles,
            diagnostics,
            def: self,
            slots: machine.slots,
        }
    }

    fn collect_overrides<'a>(
        &self,
        adjusts: &[Adjust<'a>],
        diagnostics: &mut Diagnostics,
    ) -> BTreeMap<&'a str, AdjustValue<'a>> {
        let mut overrides = BTreeMap::new();
        if adjusts.len() > limits::MAX_GUIDES {
            diagnostics.push(Diagnostic::TooManyAdjusts);
        }
        for adjust in adjusts.iter().take(limits::MAX_GUIDES) {
            if self.av.iter().any(|g| g.name == adjust.name) {
                overrides.insert(adjust.name, adjust.value);
            } else {
                diagnostics.push(Diagnostic::UnknownAdjust);
            }
        }
        overrides
    }
}

const _: () = assert!(COORD_LIMIT > MAX_EXTENT as f64);
