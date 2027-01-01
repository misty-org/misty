use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::slides::geometry::def::{
    Arg, AxisDef, Cmd, FillMode, GeometryDef, GuideDef, HandleDef, Op, PathDef, PtDef, RectDef,
    SiteDef,
};
use crate::slides::geometry::diagnostic::{Diagnostic, Diagnostics};
use crate::slides::geometry::generated::BUILTIN_ORDER;
use crate::slides::geometry::limits;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryError {
    TooManyGuides,
    TooManyPaths,
    TooManyPathPoints,
    TooManyHandles,
    TooManySites,
}

impl GeometryError {
    pub fn code(&self) -> &'static str {
        match self {
            GeometryError::TooManyGuides => "SLIDES-GEO-0001",
            GeometryError::TooManyPaths => "SLIDES-GEO-0002",
            GeometryError::TooManyPathPoints => "SLIDES-GEO-0003",
            GeometryError::TooManyHandles => "SLIDES-GEO-0004",
            GeometryError::TooManySites => "SLIDES-GEO-0005",
        }
    }
}

impl std::fmt::Display for GeometryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GeometryError::TooManyGuides => "custom geometry has too many guides",
            GeometryError::TooManyPaths => "custom geometry has too many paths",
            GeometryError::TooManyPathPoints => "custom geometry has too many path points",
            GeometryError::TooManyHandles => "custom geometry has too many adjust handles",
            GeometryError::TooManySites => "custom geometry has too many connection sites",
        })
    }
}

impl std::error::Error for GeometryError {}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawGuide {
    pub name: String,
    pub fmla: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawPoint {
    pub x: String,
    pub y: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawCommand {
    MoveTo(RawPoint),
    LineTo(RawPoint),
    ArcTo {
        wr: String,
        hr: String,
        st_ang: String,
        sw_ang: String,
    },
    QuadBezTo(RawPoint, RawPoint),
    CubicBezTo(RawPoint, RawPoint, RawPoint),
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawPath {
    pub w: i64,
    pub h: i64,
    pub fill: FillMode,
    pub stroke: bool,
    pub extrusion_ok: bool,
    pub commands: Vec<RawCommand>,
}

impl Default for RawPath {
    fn default() -> RawPath {
        RawPath {
            w: 0,
            h: 0,
            fill: FillMode::Norm,
            stroke: true,
            extrusion_ok: true,
            commands: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawAxis {
    pub guide: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawHandle {
    Xy {
        x: RawAxis,
        y: RawAxis,
        pos: RawPoint,
    },
    Polar {
        r: RawAxis,
        ang: RawAxis,
        pos: RawPoint,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawSite {
    pub ang: String,
    pub pos: RawPoint,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawRect {
    pub l: String,
    pub t: String,
    pub r: String,
    pub b: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RawGeometry {
    pub av: Vec<RawGuide>,
    pub gd: Vec<RawGuide>,
    pub handles: Vec<RawHandle>,
    pub sites: Vec<RawSite>,
    pub rect: Option<RawRect>,
    pub paths: Vec<RawPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledGeometry {
    pub def: GeometryDef,
    pub diagnostics: Diagnostics,
}

pub(crate) struct ParsedFormula {
    pub op: Op,
    pub a: Arg,
    pub b: Arg,
    pub c: Arg,
    pub problems: Vec<Diagnostic>,
}

fn operator(token: &str) -> Option<(Op, usize)> {
    Some(match token {
        "val" => (Op::Val, 1),
        "abs" => (Op::Abs, 1),
        "sqrt" => (Op::Sqrt, 1),
        "at2" => (Op::At2, 2),
        "cos" => (Op::Cos, 2),
        "sin" => (Op::Sin, 2),
        "tan" => (Op::Tan, 2),
        "max" => (Op::Max, 2),
        "min" => (Op::Min, 2),
        "*/" => (Op::MulDiv, 3),
        "+-" => (Op::AddSub, 3),
        "+/" => (Op::AddDiv, 3),
        "?:" => (Op::If, 3),
        "cat2" => (Op::Cat2, 3),
        "sat2" => (Op::Sat2, 3),
        "mod" => (Op::Mod, 3),
        "pin" => (Op::Pin, 3),
        _ => return None,
    })
}

fn integer(token: &str) -> Option<i64> {
    let (negative, digits) = match token.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, token.strip_prefix('+').unwrap_or(token)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(
        token
            .parse::<i64>()
            .unwrap_or(if negative { i64::MIN } else { i64::MAX }),
    )
}

fn universal_measure(token: &str) -> Option<i64> {
    let split = token.len().checked_sub(2)?;
    if !token.is_char_boundary(split) {
        return None;
    }
    let (number, unit) = token.split_at(split);
    let emu_per_unit = match unit {
        "mm" => 36_000.0,
        "cm" => 360_000.0,
        "in" => 914_400.0,
        "pt" => 12_700.0,
        "pc" | "pi" => 152_400.0,
        _ => return None,
    };
    let unsigned = number.strip_prefix('-').unwrap_or(number);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(fraction) {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    Some((value * emu_per_unit).round() as i64)
}

fn builtin_slot(name: &str) -> Option<u16> {
    BUILTIN_ORDER.binary_search(&name).ok().map(|i| i as u16)
}

pub(crate) fn parse_formula(
    formula: &str,
    lookup: impl Fn(&str) -> Option<u16>,
) -> Result<ParsedFormula, Diagnostic> {
    if formula.len() > limits::MAX_FORMULA_LEN {
        return Err(Diagnostic::TooLong);
    }
    let mut tokens = formula.split_ascii_whitespace();
    let first = tokens.next().unwrap_or("");
    let Some((op, arity)) = operator(first) else {
        return Err(Diagnostic::UnknownOperator);
    };
    let mut args = [Arg::Lit(0); 3];
    let mut problems = Vec::new();
    let mut given = 0;
    for token in tokens {
        if let Some(arg) = args.get_mut(given).filter(|_| given < arity) {
            *arg = if let Some(value) = integer(token) {
                Arg::Lit(value)
            } else if let Some(slot) = lookup(token).or_else(|| builtin_slot(token)) {
                Arg::Slot(slot)
            } else {
                problems.push(Diagnostic::UnknownGuide);
                Arg::Lit(0)
            };
        }
        given += 1;
    }
    if given < arity {
        return Err(Diagnostic::WrongOperandCount);
    }
    if given > arity {
        problems.push(Diagnostic::WrongOperandCount);
    }
    let [a, b, c] = args;
    Ok(ParsedFormula {
        op,
        a,
        b,
        c,
        problems,
    })
}

struct Compiler {
    scope: BTreeMap<String, u16>,
    next_slot: usize,
    diagnostics: Diagnostics,
}

impl Compiler {
    fn guides(&mut self, list: &[RawGuide]) -> Vec<GuideDef> {
        let mut out = Vec::with_capacity(list.len());
        for raw in list {
            let name = if raw.name.len() > limits::MAX_NAME_LEN {
                self.diagnostics.push(Diagnostic::TooLong);
                String::new()
            } else {
                raw.name.clone()
            };
            let scope = &self.scope;
            let (op, a, b, c) = match parse_formula(&raw.fmla, |n| scope.get(n).copied()) {
                Ok(parsed) => {
                    for problem in parsed.problems {
                        self.diagnostics.push(problem);
                    }
                    (parsed.op, parsed.a, parsed.b, parsed.c)
                }
                Err(problem) => {
                    self.diagnostics.push(problem);
                    (Op::Val, Arg::Lit(0), Arg::Lit(0), Arg::Lit(0))
                }
            };
            if !name.is_empty() {
                self.scope.insert(name.clone(), self.next_slot as u16);
            }
            out.push(GuideDef {
                name: Cow::Owned(name),
                op,
                a,
                b,
                c,
            });
            self.next_slot += 1;
        }
        out
    }

    fn arg(&mut self, token: &str) -> Arg {
        let token = token.trim_ascii();
        if let Some(value) = integer(token) {
            return Arg::Lit(value);
        }
        let slot = self.scope.get(token).copied();
        if let Some(slot) = slot.or_else(|| builtin_slot(token)) {
            return Arg::Slot(slot);
        }
        if let Some(value) = universal_measure(token) {
            return Arg::Lit(value);
        }
        self.diagnostics.push(Diagnostic::UnknownGuide);
        Arg::Lit(0)
    }

    fn point(&mut self, point: &RawPoint) -> PtDef {
        PtDef {
            x: self.arg(&point.x),
            y: self.arg(&point.y),
        }
    }

    fn axis(&mut self, axis: &RawAxis) -> AxisDef {
        AxisDef {
            guide: axis.guide.as_ref().and_then(|name| {
                if name.len() > limits::MAX_NAME_LEN {
                    self.diagnostics.push(Diagnostic::TooLong);
                    return None;
                }
                Some(Cow::Owned(name.clone()))
            }),
            min: axis.min.as_deref().map(|token| self.arg(token)),
            max: axis.max.as_deref().map(|token| self.arg(token)),
        }
    }

    fn command(&mut self, command: &RawCommand) -> Cmd {
        match command {
            RawCommand::MoveTo(p) => Cmd::MoveTo(self.point(p)),
            RawCommand::LineTo(p) => Cmd::LineTo(self.point(p)),
            RawCommand::ArcTo {
                wr,
                hr,
                st_ang,
                sw_ang,
            } => Cmd::ArcTo {
                wr: self.arg(wr),
                hr: self.arg(hr),
                st: self.arg(st_ang),
                sw: self.arg(sw_ang),
            },
            RawCommand::QuadBezTo(c, e) => Cmd::QuadTo(self.point(c), self.point(e)),
            RawCommand::CubicBezTo(a, b, e) => {
                Cmd::CubicTo(self.point(a), self.point(b), self.point(e))
            }
            RawCommand::Close => Cmd::Close,
        }
    }
}

fn point_count(path: &RawPath) -> usize {
    path.commands
        .iter()
        .map(|command| match command {
            RawCommand::Close => 0usize,
            RawCommand::MoveTo(_) | RawCommand::LineTo(_) | RawCommand::ArcTo { .. } => 1,
            RawCommand::QuadBezTo(..) => 2,
            RawCommand::CubicBezTo(..) => 3,
        })
        .sum::<usize>()
        .max(path.commands.len())
}

impl RawGeometry {
    pub fn compile(&self) -> Result<CompiledGeometry, GeometryError> {
        let guides = self.av.len().saturating_add(self.gd.len());
        if guides > limits::MAX_GUIDES {
            return Err(GeometryError::TooManyGuides);
        }
        if self.paths.len() > limits::MAX_PATHS {
            return Err(GeometryError::TooManyPaths);
        }
        let points = self
            .paths
            .iter()
            .fold(0usize, |sum, path| sum.saturating_add(point_count(path)));
        if points > limits::MAX_PATH_POINTS {
            return Err(GeometryError::TooManyPathPoints);
        }
        if self.handles.len() > limits::MAX_HANDLES {
            return Err(GeometryError::TooManyHandles);
        }
        if self.sites.len() > limits::MAX_SITES {
            return Err(GeometryError::TooManySites);
        }

        let mut compiler = Compiler {
            scope: BTreeMap::new(),
            next_slot: BUILTIN_ORDER.len(),
            diagnostics: Diagnostics::default(),
        };
        let av = compiler.guides(&self.av);
        let gd = compiler.guides(&self.gd);
        let handles = self
            .handles
            .iter()
            .map(|handle| match handle {
                RawHandle::Xy { x, y, pos } => HandleDef::Xy {
                    x: compiler.axis(x),
                    y: compiler.axis(y),
                    pos: compiler.point(pos),
                },
                RawHandle::Polar { r, ang, pos } => HandleDef::Polar {
                    r: compiler.axis(r),
                    ang: compiler.axis(ang),
                    pos: compiler.point(pos),
                },
            })
            .collect::<Vec<_>>();
        let sites = self
            .sites
            .iter()
            .map(|site| SiteDef {
                ang: compiler.arg(&site.ang),
                pos: compiler.point(&site.pos),
            })
            .collect::<Vec<_>>();
        let rect = self.rect.as_ref().map(|rect| RectDef {
            l: compiler.arg(&rect.l),
            t: compiler.arg(&rect.t),
            r: compiler.arg(&rect.r),
            b: compiler.arg(&rect.b),
        });
        let paths = self
            .paths
            .iter()
            .map(|path| PathDef {
                w: path.w.max(0),
                h: path.h.max(0),
                fill: path.fill,
                stroke: path.stroke,
                extrusion_ok: path.extrusion_ok,
                cmds: Cow::Owned(path.commands.iter().map(|c| compiler.command(c)).collect()),
            })
            .collect::<Vec<_>>();
        Ok(CompiledGeometry {
            def: GeometryDef {
                name: Cow::Borrowed(""),
                av: Cow::Owned(av),
                gd: Cow::Owned(gd),
                handles: Cow::Owned(handles),
                sites: Cow::Owned(sites),
                rect,
                paths: Cow::Owned(paths),
            },
            diagnostics: compiler.diagnostics,
        })
    }
}
