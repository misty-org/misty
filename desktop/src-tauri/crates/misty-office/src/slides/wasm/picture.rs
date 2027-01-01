use crate::slides::model::color::{Angle, Color, Percentage};
use crate::slides::model::effect::{Effect, EffectProperties, OuterShadow};
use crate::slides::model::fill::{Fill, RectAlignment, RelativeRect};
use crate::slides::model::line::Line;
use crate::slides::model::presentation::Coordinate;
use crate::slides::model::shape::{NodeKind, ObjectId, ShapeNode};
use crate::slides::transaction::Operation;

use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_CROP: i32 = 99_000;

pub const MAX_PAD: i32 = 1_000_000;

fn percent(v: i32) -> Option<Percentage> {
    (v != 0).then_some(Percentage(v))
}

fn frame_line(width: i32, color: Color) -> Box<Line> {
    Box::new(Line {
        width: Some(width),
        fill: Some(Fill::Solid(Some(color))),
        ..Line::default()
    })
}

impl Viewer {
    fn picture_at(&self, index: usize, node: u32) -> Result<(ObjectId, &ShapeNode), BridgeError> {
        let id = ObjectId {
            part: self.slide_ordinal(index)?,
            node,
        };
        let shape = self
            .deck
            .parts()
            .get(id.part)
            .and_then(|p| p.node(id))
            .filter(|n| n.kind == NodeKind::Picture && n.properties.picture.is_some())
            .ok_or(BridgeError::BadArgument)?;
        Ok((id, shape))
    }

    pub fn picture_crop(&self, index: usize, node: u32) -> Result<[i32; 4], BridgeError> {
        let (_, shape) = self.picture_at(index, node)?;
        let r = shape
            .properties
            .picture
            .as_ref()
            .and_then(|p| p.source_rect)
            .unwrap_or_default();
        let v = |p: Option<Percentage>| p.map_or(0, |p| p.0);
        Ok([v(r.l), v(r.t), v(r.r), v(r.b)])
    }

    pub fn set_picture_crop(
        &mut self,
        index: usize,
        node: u32,
        crop: [i32; 4],
        frame: (i64, i64, i64, i64),
    ) -> Result<(), BridgeError> {
        let [l, t, r, b] = crop;
        let side_ok = |v: i32| (-MAX_PAD..=MAX_CROP).contains(&v);
        let pair_ok = |a: i32, c: i32| a.saturating_add(c) <= MAX_CROP;
        if !crop.iter().all(|&v| side_ok(v)) || !pair_ok(l, r) || !pair_ok(t, b) {
            return Err(BridgeError::BadArgument);
        }
        let (id, shape) = self.picture_at(index, node)?;
        let rotation = shape.transform.and_then(|t| t.rotation).unwrap_or(0);
        let mut properties = shape.properties.clone();
        let style = shape.style.clone();
        if let Some(fill) = properties.picture.as_mut() {
            fill.source_rect = (crop != [0; 4]).then_some(RelativeRect {
                l: percent(l),
                t: percent(t),
                r: percent(r),
                b: percent(b),
            });
        }
        let place = self.transform_op(index, node, frame, rotation)?;
        self.typing = None;
        self.history.apply(
            self.deck.parts_mut(),
            Operation::Batch(vec![
                Operation::SetLook {
                    node: id,
                    properties: Box::new(properties),
                    style,
                },
                place,
            ]),
        )?;
        self.reports.remove(&index);
        Ok(())
    }

    pub fn reset_picture(
        &mut self,
        index: usize,
        node: u32,
        and_size: bool,
    ) -> Result<bool, BridgeError> {
        let (id, shape) = self.picture_at(index, node)?;
        let mut properties = shape.properties.clone();
        properties.line = None;
        properties.effects = None;
        properties.scene3d = None;
        properties.sp3d = None;
        if let Some(blip) = properties.picture.as_mut().and_then(|p| p.blip.as_mut()) {
            blip.effects.clear();
        }
        let mut ops = Vec::with_capacity(2);
        if and_size {
            let [l, t, r, b] = self.picture_crop(index, node)?;
            if let Some(p) = properties.picture.as_mut() {
                p.source_rect = None;
            }
            let chain = crate::slides::style::Chain::of(self.deck.parts(), id.part);
            if let Some(e) = chain.transform(shape).map(|t| t.value) {
                let grow = |at: i64, size: i64, lead: i32, trail: i32| {
                    let kept = 100_000_i64 - i64::from(lead) - i64::from(trail);
                    let whole = size.saturating_mul(100_000) / kept.max(1);
                    (at - whole.saturating_mul(i64::from(lead)) / 100_000, whole)
                };
                let (x, cx) = grow(e.offset.x.0, e.extent.cx, l, r);
                let (y, cy) = grow(e.offset.y.0, e.extent.cy, t, b);
                ops.push(self.transform_op(index, node, (x, y, cx, cy), e.rotation)?);
            }
        }
        ops.insert(
            0,
            Operation::SetLook {
                node: id,
                properties: Box::new(properties),
                style: None,
            },
        );
        self.typing = None;
        let changed = self
            .history
            .apply(self.deck.parts_mut(), Operation::Batch(ops))?;
        self.reports.remove(&index);
        Ok(changed)
    }

    pub fn set_picture_style(
        &mut self,
        index: usize,
        node: u32,
        name: &str,
    ) -> Result<bool, BridgeError> {
        let (id, shape) = self.picture_at(index, node)?;
        let mut properties = shape.properties.clone();
        let white = Color::srgb(255, 255, 255);
        let black = Color::srgb(0, 0, 0);
        let shadow = || {
            let mut color = Color::srgb(0, 0, 0);
            color
                .transforms
                .push(crate::slides::model::color::ColorTransform::new(
                    crate::slides::model::color::TransformKind::Alpha,
                    40_000,
                ));
            EffectProperties::List(vec![Effect::OuterShadow(Box::new(OuterShadow {
                blur_radius: Some(Coordinate(76_200)),
                distance: Some(Coordinate(38_100)),
                direction: Some(Angle(2_700_000)),
                align: Some(RectAlignment::Tl),
                rotate_with_shape: Some(false),
                color: Some(color),
                ..OuterShadow::default()
            }))])
        };
        let (line, effects) = match name {
            "Simple Frame, White" => (Some(frame_line(88_900, white)), None),
            "Simple Frame, Black" => (Some(frame_line(88_900, black)), None),
            "Drop Shadow Rectangle" => (None, Some(shadow())),
            "Thick Matte, Black" => (Some(frame_line(190_500, black)), Some(shadow())),
            _ => return Err(BridgeError::BadArgument),
        };
        properties.line = line;
        properties.effects = effects;
        self.edit(
            Operation::SetLook {
                node: id,
                properties: Box::new(properties),
                style: None,
            },
            false,
        )
    }
}
