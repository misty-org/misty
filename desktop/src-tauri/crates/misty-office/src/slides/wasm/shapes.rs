use crate::slides::geometry::{Adjust, AdjustHandle, Extents, GeometryDef, Segment, preset_shape};
use crate::slides::model::color::{
    Color, ColorTransform, ColorValue, ResolveContext, SchemeColor, TransformKind, resolve,
};
use crate::slides::model::drawing::ShapeProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::geometry::{GeomGuide, Geometry};
use crate::slides::model::line::{Line, LineDash, PresetLineDash};
use crate::slides::model::properties::Lexical;
use crate::slides::model::shape::{NodeKind, ObjectId, ShapeNode};
use crate::slides::model::theme::{FontCollectionIndex, FontRef, ShapeStyle, StyleMatrixRef};
use crate::slides::transaction::Operation;

use crate::slides::wasm::build::{Ends, Insert};
use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_LINE_WIDTH: i32 = 20_116_800;

const SAMPLES: usize = 48;
const REFINE: usize = 24;

pub fn preset_outline(name: &str, w: f64, h: f64) -> Option<String> {
    use crate::slides::geometry::FillMode;
    let def = preset_shape(name)?;
    let w = if w.is_finite() {
        w.clamp(1.0, 4096.0)
    } else {
        32.0
    };
    let h = if h.is_finite() {
        h.clamp(1.0, 4096.0)
    } else {
        32.0
    };
    let k = 12_700.0;
    let extents = Extents::new((w * k) as i64, (h * k) as i64);
    let resolved = def.evaluate(extents, &[]);
    let mut out = String::new();
    for path in &resolved.paths {
        let path = path.scaled_to(extents).with_arcs_as_cubics();
        let fill = match path.fill {
            FillMode::None => 'n',
            FillMode::Norm => 'f',
            FillMode::Lighten => 'l',
            FillMode::LightenLess => 'L',
            FillMode::Darken => 'd',
            FillMode::DarkenLess => 'D',
        };
        out.push(fill);
        out.push(if path.stroke { 's' } else { '-' });
        let p = |pt: crate::slides::geometry::Point| format!("{:.2} {:.2}", pt.x / k, pt.y / k);
        for seg in &path.segments {
            let text = match *seg {
                Segment::MoveTo(a) => format!(" M{}", p(a)),
                Segment::LineTo(a) => format!(" L{}", p(a)),
                Segment::QuadTo { ctrl, end } => format!(" Q{} {}", p(ctrl), p(end)),
                Segment::CubicTo { c1, c2, end } => format!(" C{} {} {}", p(c1), p(c2), p(end)),
                Segment::ArcTo(a) => format!(" L{}", p(a.end)),
                Segment::Close => " Z".to_owned(),
            };
            out.push_str(&text);
        }
        out.push('\n');
    }
    Some(out)
}

pub fn parse_color(spec: &str) -> Option<Color> {
    let mut words = spec.split_ascii_whitespace();
    let value = match words.next()? {
        "srgb" => {
            let hex = words.next()?;
            if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let n = u32::from_str_radix(hex, 16).ok()?;
            let [_, r, g, b] = n.to_be_bytes();
            return words.next().is_none().then(|| Color::srgb(r, g, b));
        }
        "scheme" => ColorValue::Scheme(SchemeColor::from_xml(words.next()?)?),
        _ => return None,
    };
    let mut color = Color::new(value);
    while let Some(kind) = words.next() {
        let kind = match kind {
            "lumMod" => TransformKind::LumMod,
            "lumOff" => TransformKind::LumOff,
            "shade" => TransformKind::Shade,
            "tint" => TransformKind::Tint,
            _ => return None,
        };
        let v: i32 = words.next()?.parse().ok()?;
        if !(0..=100_000).contains(&v) || color.transforms.len() >= 4 {
            return None;
        }
        color.transforms.push(ColorTransform::new(kind, v));
    }
    Some(color)
}

pub fn theme_style(row: u32, column: u32) -> Option<ShapeStyle> {
    let c = match column {
        0 => SchemeColor::Dk1,
        1 => SchemeColor::Accent1,
        2 => SchemeColor::Accent2,
        3 => SchemeColor::Accent3,
        4 => SchemeColor::Accent4,
        5 => SchemeColor::Accent5,
        6 => SchemeColor::Accent6,
        _ => return None,
    };
    let scheme = |s: SchemeColor| Color::new(ColorValue::Scheme(s));
    let shaded = || {
        let mut col = scheme(c);
        col.transforms
            .push(ColorTransform::new(TransformKind::Shade, 50_000));
        col
    };
    let r = |idx: u32, color: Color| {
        Some(StyleMatrixRef {
            idx: Some(idx),
            color: Some(color),
        })
    };
    let (line, fill, effect, font) = match row {
        0 => (
            r(2, scheme(c)),
            r(1, scheme(SchemeColor::Lt1)),
            r(0, scheme(c)),
            SchemeColor::Dk1,
        ),
        1 => (
            r(2, shaded()),
            r(1, scheme(c)),
            r(0, scheme(c)),
            SchemeColor::Lt1,
        ),
        2 => (
            r(3, scheme(SchemeColor::Lt1)),
            r(1, scheme(c)),
            r(1, scheme(c)),
            SchemeColor::Lt1,
        ),
        3 => (
            r(1, scheme(c)),
            r(2, scheme(c)),
            r(1, scheme(c)),
            SchemeColor::Dk1,
        ),
        4 => (
            r(0, scheme(c)),
            r(3, scheme(c)),
            r(2, scheme(c)),
            SchemeColor::Lt1,
        ),
        5 => (
            r(0, scheme(c)),
            r(3, scheme(c)),
            r(3, scheme(c)),
            SchemeColor::Lt1,
        ),
        _ => return None,
    };
    Some(ShapeStyle {
        line,
        fill,
        effect,
        font: Some(FontRef {
            idx: Some(FontCollectionIndex::Minor),
            color: Some(scheme(font)),
        }),
    })
}

fn own_adjusts(
    geometry: Option<&Geometry>,
) -> Option<(&'static GeometryDef, Vec<(String, String)>)> {
    let Some(Geometry::Preset(p)) = geometry else {
        return None;
    };
    let def = preset_shape(&p.preset?.to_lexical())?;
    let adjusts = p
        .adjust
        .iter()
        .flatten()
        .filter_map(|g| Some((g.name.clone()?, g.formula.clone()?)))
        .collect();
    Some((def, adjusts))
}

fn as_adjusts(list: &[(String, String)]) -> Vec<Adjust<'_>> {
    list.iter().map(|(n, f)| Adjust::formula(n, f)).collect()
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rot: f64,
    flip_h: bool,
    flip_v: bool,
}

impl Frame {
    fn to_slide(self, px: f64, py: f64) -> (f64, f64) {
        let (mut lx, mut ly) = (px - self.w / 2.0, py - self.h / 2.0);
        if self.flip_h {
            lx = -lx;
        }
        if self.flip_v {
            ly = -ly;
        }
        let (s, c) = self.rot.sin_cos();
        (
            self.x + self.w / 2.0 + lx * c - ly * s,
            self.y + self.h / 2.0 + lx * s + ly * c,
        )
    }

    fn to_shape(self, sx: f64, sy: f64) -> (f64, f64) {
        let (dx, dy) = (sx - self.x - self.w / 2.0, sy - self.y - self.h / 2.0);
        let (s, c) = self.rot.sin_cos();
        let (mut lx, mut ly) = (dx * c + dy * s, -dx * s + dy * c);
        if self.flip_h {
            lx = -lx;
        }
        if self.flip_v {
            ly = -ly;
        }
        (lx + self.w / 2.0, ly + self.h / 2.0)
    }
}

fn handle_pos(h: &AdjustHandle<'_>) -> (f64, f64) {
    match h {
        AdjustHandle::Xy { pos, .. } | AdjustHandle::Polar { pos, .. } => (pos.x, pos.y),
    }
}

fn axes<'d>(h: &AdjustHandle<'d>) -> Vec<(&'d str, f64, f64)> {
    let list = match h {
        AdjustHandle::Xy { x, y, .. } => [x, y],
        AdjustHandle::Polar { r, ang, .. } => [r, ang],
    };
    let mut out: Vec<(&'d str, f64, f64)> = Vec::new();
    for a in list {
        let Some(g) = a.guide else { continue };
        if out.iter().any(|o| o.0 == g) {
            continue;
        }
        let (lo, hi) = match (a.min, a.max) {
            (Some(lo), Some(hi)) if lo <= hi => (lo, hi),
            (Some(hi), Some(lo)) => (lo, hi),
            _ => (-100_000.0, 200_000.0),
        };
        out.push((g, lo, hi));
    }
    out
}

fn put(list: &mut Vec<(String, String)>, name: &str, value: i64) {
    let fmla = format!("val {value}");
    match list.iter_mut().find(|(n, _)| n == name) {
        Some(entry) => entry.1 = fmla,
        None => list.push((name.to_owned(), fmla)),
    }
}

pub(crate) fn solve_handle(
    def: &GeometryDef,
    extents: Extents,
    start: &[(String, String)],
    index: usize,
    target: (f64, f64),
) -> Option<Vec<(String, String)>> {
    let first = def.evaluate(extents, &as_adjusts(start));
    let handle = first.adjust_handles.get(index)?;
    let guides: Vec<(String, f64, f64)> = axes(handle)
        .into_iter()
        .map(|(g, lo, hi)| (g.to_owned(), lo, hi))
        .collect();
    if guides.is_empty() {
        return None;
    }
    let mut list = start.to_vec();
    let distance = |list: &[(String, String)]| -> f64 {
        let r = def.evaluate(extents, &as_adjusts(list));
        r.adjust_handles.get(index).map_or(f64::INFINITY, |h| {
            let (x, y) = handle_pos(h);
            (x - target.0).powi(2) + (y - target.1).powi(2)
        })
    };
    for _ in 0..2 {
        for (name, lo, hi) in &guides {
            let mut probe = list.clone();
            let at = |v: f64, probe: &mut Vec<(String, String)>| {
                put(probe, name, v.round() as i64);
                distance(probe)
            };
            let step = (hi - lo) / SAMPLES as f64;
            let (mut best, mut best_d) = (*lo, f64::INFINITY);
            for i in 0..=SAMPLES {
                let v = lo + step * i as f64;
                let d = at(v, &mut probe);
                if d < best_d {
                    (best, best_d) = (v, d);
                }
            }
            let (mut a, mut b) = ((best - step).max(*lo), (best + step).min(*hi));
            for _ in 0..REFINE {
                let m1 = a + (b - a) / 3.0;
                let m2 = b - (b - a) / 3.0;
                if at(m1, &mut probe) <= at(m2, &mut probe) {
                    b = m2;
                } else {
                    a = m1;
                }
            }
            let v = (a + b) / 2.0;
            if at(v, &mut probe) <= best_d {
                best = v;
            }
            put(&mut list, name, best.round() as i64);
        }
    }
    Some(list)
}

impl Viewer {
    fn top_shape(
        &self,
        index: usize,
        node: u32,
    ) -> Result<(ObjectId, &ShapeNode, Frame), BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let id = ObjectId {
            part: ordinal,
            node,
        };
        let parts = self.deck.parts();
        let shape = parts
            .get(ordinal)
            .and_then(|p| p.node(id))
            .ok_or(BridgeError::BadArgument)?;
        let t = crate::slides::style::Chain::of(parts, ordinal)
            .transform(shape)
            .ok_or(BridgeError::BadArgument)?
            .value;
        let frame = Frame {
            x: t.offset.x.0 as f64,
            y: t.offset.y.0 as f64,
            w: t.extent.cx as f64,
            h: t.extent.cy as f64,
            rot: f64::from(t.rotation) / 60_000.0 * core::f64::consts::PI / 180.0,
            flip_h: t.flip_h,
            flip_v: t.flip_v,
        };
        Ok((id, shape, frame))
    }

    pub fn insert_preset(
        &mut self,
        index: usize,
        preset: &str,
        ends: Ends,
        label: &str,
        b: [i64; 4],
        flip: (bool, bool),
    ) -> Result<u32, BridgeError> {
        let def = preset_shape(preset).ok_or(BridgeError::BadArgument)?;
        let name: &'static str = match &def.name {
            std::borrow::Cow::Borrowed(s) => s,
            std::borrow::Cow::Owned(_) => return Err(BridgeError::BadArgument),
        };
        let label = (!label.trim().is_empty()).then_some(label);
        self.insert_node(index, Insert::Preset(name, ends), None, b, flip, label)
    }

    pub fn handles(&self, index: usize, node: u32) -> Result<Vec<f64>, BridgeError> {
        let (_, shape, frame) = self.top_shape(index, node)?;
        let Some((def, adjusts)) = own_adjusts(shape.properties.geometry.as_ref()) else {
            return Ok(Vec::new());
        };
        let extents = Extents::new(frame.w as i64, frame.h as i64);
        let resolved = def.evaluate(extents, &as_adjusts(&adjusts));
        let mut out = Vec::new();
        for h in &resolved.adjust_handles {
            let (px, py) = handle_pos(h);
            let (sx, sy) = frame.to_slide(px, py);
            out.extend([sx, sy]);
        }
        Ok(out)
    }

    pub fn drag_handle(
        &mut self,
        index: usize,
        node: u32,
        handle: usize,
        (x, y): (f64, f64),
        first: bool,
    ) -> Result<bool, BridgeError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(BridgeError::BadArgument);
        }
        let (id, shape, frame) = self.top_shape(index, node)?;
        let Some(Geometry::Preset(preset)) = shape.properties.geometry.as_ref() else {
            return Err(BridgeError::BadArgument);
        };
        let (def, adjusts) =
            own_adjusts(shape.properties.geometry.as_ref()).ok_or(BridgeError::BadArgument)?;
        let extents = Extents::new(frame.w as i64, frame.h as i64);
        let target = frame.to_shape(x, y);
        let list =
            solve_handle(def, extents, &adjusts, handle, target).ok_or(BridgeError::BadArgument)?;
        let mut av: Vec<GeomGuide> = Vec::new();
        for g in def.av.iter() {
            let formula = match list.iter().find(|(n, _)| n.as_str() == g.name.as_ref()) {
                Some((_, f)) => f.clone(),
                None => match (g.op, g.a) {
                    (crate::slides::geometry::Op::Val, crate::slides::geometry::Arg::Lit(n)) => {
                        format!("val {n}")
                    }
                    _ => continue,
                },
            };
            av.push(GeomGuide {
                name: Some(g.name.to_string()),
                formula: Some(formula),
            });
        }
        let mut geometry = preset.clone();
        geometry.adjust = Some(av);
        let mut properties = shape.properties.clone();
        properties.geometry = Some(Geometry::Preset(geometry));
        let style = shape.style.clone();
        if first {
            self.typing = None;
        }
        self.edit(
            Operation::SetLook {
                node: id,
                properties: Box::new(properties),
                style,
            },
            true,
        )
    }

    fn change_look(
        &mut self,
        index: usize,
        node: u32,
        f: impl FnOnce(&mut ShapeProperties, &mut Option<Box<ShapeStyle>>, NodeKind) -> Option<()>,
    ) -> Result<bool, BridgeError> {
        let (id, shape, _) = self.top_shape(index, node)?;
        if !matches!(shape.kind, NodeKind::Shape | NodeKind::Connector) {
            return Err(BridgeError::BadArgument);
        }
        let mut properties = shape.properties.clone();
        let mut style = shape.style.clone();
        f(&mut properties, &mut style, shape.kind).ok_or(BridgeError::BadArgument)?;
        self.edit(
            Operation::SetLook {
                node: id,
                properties: Box::new(properties),
                style,
            },
            false,
        )
    }

    pub fn set_fill(&mut self, index: usize, node: u32, spec: &str) -> Result<bool, BridgeError> {
        let fill = match spec {
            "none" => Fill::None,
            _ => Fill::Solid(Some(parse_color(spec).ok_or(BridgeError::BadArgument)?)),
        };
        self.change_look(index, node, |p, _, _| {
            p.fill = Some(fill);
            Some(())
        })
    }

    pub fn set_outline(
        &mut self,
        index: usize,
        node: u32,
        what: u32,
        value: &str,
    ) -> Result<bool, BridgeError> {
        self.change_look(index, node, |p, _, _| {
            let line = p.line.get_or_insert_with(Box::default);
            match what {
                0 => {
                    line.fill = Some(match value {
                        "none" => Fill::None,
                        spec => Fill::Solid(Some(parse_color(spec)?)),
                    });
                }
                1 => {
                    let w: i32 = value.parse().ok()?;
                    line.width = Some(w.clamp(0, MAX_LINE_WIDTH));
                }
                2 => {
                    line.dash = Some(LineDash::Preset(Some(PresetLineDash::parse_lexical(
                        value,
                    )?)))
                }
                3 => {
                    let end = || {
                        Some(crate::slides::model::line::LineEnd {
                            end_type: Some(crate::slides::model::line::LineEndType::Triangle),
                            ..Default::default()
                        })
                    };
                    let (head, tail) = match value {
                        "none" => (None, None),
                        "tail" => (None, end()),
                        "head" => (end(), None),
                        "both" => (end(), end()),
                        _ => return None,
                    };
                    line.head_end = head;
                    line.tail_end = tail;
                }
                _ => return None,
            }
            Some(())
        })
    }

    pub fn set_theme_style(
        &mut self,
        index: usize,
        node: u32,
        row: u32,
        column: u32,
    ) -> Result<bool, BridgeError> {
        let style = theme_style(row, column).ok_or(BridgeError::BadArgument)?;
        self.change_look(index, node, |p, s, _| {
            p.fill = None;
            p.line = p.line.take().and_then(|l| {
                (l.head_end.is_some() || l.tail_end.is_some()).then(|| {
                    Box::new(Line {
                        head_end: l.head_end,
                        tail_end: l.tail_end,
                        ..Line::default()
                    })
                })
            });
            *s = Some(Box::new(style));
            Some(())
        })
    }

    pub fn palette(&self, index: usize) -> Result<Vec<String>, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let theme = self.deck.theme_of_slide(index);
        let chain = crate::slides::style::Chain::of(self.deck.parts(), ordinal);
        let ctx = ResolveContext {
            scheme: theme
                .and_then(|t| t.elements.as_ref())
                .and_then(|e| e.color_scheme.as_ref()),
            map: chain.color_map().map(|m| m.value),
            placeholder: None,
            system_palette: None,
        };
        Ok([
            SchemeColor::Bg1,
            SchemeColor::Tx1,
            SchemeColor::Bg2,
            SchemeColor::Tx2,
            SchemeColor::Accent1,
            SchemeColor::Accent2,
            SchemeColor::Accent3,
            SchemeColor::Accent4,
            SchemeColor::Accent5,
            SchemeColor::Accent6,
        ]
        .into_iter()
        .map(|s| {
            resolve(&Color::new(ColorValue::Scheme(s)), &ctx).map_or(String::new(), |c| {
                format!("{:02X}{:02X}{:02X}", c.rgb.r, c.rgb.g, c.rgb.b)
            })
        })
        .collect())
    }
}

#[cfg(test)]
mod tests;
