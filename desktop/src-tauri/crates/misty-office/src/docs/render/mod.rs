// SPDX-License-Identifier: Apache-2.0

pub mod image_text;
mod shadow;

use std::collections::HashMap;
use std::io::Cursor;

use crate::docs::layout::display::LayerBlend;
use crate::docs::layout::display::PathCommand;
use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::display::{
    Color as DisplayColor, Fill, Gradient, GradientKind, ShapeGeometry, ShapeOutline,
};
use crate::docs::layout::display::{DisplayList, PaintItem};
use crate::docs::layout::font_registry::{DynFace, FontRegistry};
use crate::docs::layout::text::{FontId, GlyphRun};
use crate::docs::layout::text::{SYNTHETIC_BOLD_STROKE_EM, SYNTHETIC_OBLIQUE_SHEAR};
use crate::docs::layout::units::{Point, Rect, Twip};
use crate::docs::model::v1::FillRule as ModelFillRule;
use crate::docs::model::v1::{CROP_FULL, CropRect, OPACITY_FULL};
use crate::docs::model::v1::{DashStyle, LineEnd, LineEndKind, LineEndSize};
use skrifa_docs::bitmap::BitmapData;
use skrifa_docs::color::{Brush, ColorPainter, PaintCachedColorGlyph, PaintError};
use skrifa_docs::instance::{LocationRef, Size};
use skrifa_docs::metrics::Metrics;
use skrifa_docs::outline::{DrawSettings, OutlinePen};
use skrifa_docs::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop as SkGradientStop, IntRect, IntSize,
    LinearGradient, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Point as SkPoint,
    RadialGradient, Rect as SkRect, Shader, SpreadMode, Stroke, StrokeDash, Transform,
};

const MAX_DECODED_IMAGE_DIMENSION: u32 = 32_768;
const MAX_DECODED_IMAGE_PIXELS: u64 = 100_000_000;
const MAX_DECODED_IMAGE_BYTES: u64 = MAX_DECODED_IMAGE_PIXELS * 4;

pub trait GlyphSource {
    fn font_data(&self, font: FontId) -> Option<&[u8]>;

    fn face_index(&self, _font: FontId) -> u32 {
        0
    }
}

pub trait MediaSource {
    fn media_bytes(&self, media: &str) -> Option<&[u8]>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RenderError {
    InvalidSize,
    PngEncode,
}

#[derive(Clone, Debug)]
pub struct Surface {
    pixmap: Pixmap,
}

impl Surface {
    pub fn new(width: u32, height: u32) -> Result<Self, RenderError> {
        Self::with_background(width, height, [255, 255, 255])
    }

    pub fn with_background(
        width: u32,
        height: u32,
        [r, g, b]: [u8; 3],
    ) -> Result<Self, RenderError> {
        let mut pixmap = Pixmap::new(width, height).ok_or(RenderError::InvalidSize)?;
        pixmap.fill(Color::from_rgba8(r, g, b, 255));
        Ok(Self { pixmap })
    }

    pub fn transparent(width: u32, height: u32) -> Result<Self, RenderError> {
        let pixmap = Pixmap::new(width, height).ok_or(RenderError::InvalidSize)?;
        Ok(Self { pixmap })
    }

    #[must_use]
    pub fn data(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn encode_png(&self) -> Result<Vec<u8>, RenderError> {
        self.pixmap.encode_png().map_err(|_| RenderError::PngEncode)
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }

    pub fn draw_surface(&mut self, source: &Surface, x: i32, y: i32) {
        self.pixmap.draw_pixmap(
            x,
            y,
            source.pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}

pub fn render(
    list: &DisplayList,
    surface: &mut Surface,
    dpi: f32,
    fonts: &dyn GlyphSource,
    media: &dyn MediaSource,
) {
    let mut clip_stack: Vec<Mask> = Vec::new();
    let mut items = list.items.iter();
    #[allow(clippy::while_let_on_iterator)]
    while let Some(item) = items.next() {
        if let PaintItem::PushLayer { transform, blend } = item {
            let nested = collect_layer(&mut items);
            draw_layer(
                &nested,
                surface,
                dpi,
                fonts,
                media,
                *transform,
                *blend,
                &clip_stack,
            );
            continue;
        }
        match item {
            PaintItem::Rect { rect, fill, stroke } => {
                if let Some(path) = rect_path(*rect, dpi) {
                    paint_path(
                        surface,
                        &path,
                        fill.as_ref(),
                        stroke.as_ref(),
                        clip_stack.last(),
                    );
                }
            }
            PaintItem::Ellipse { rect, fill, stroke } => {
                if let Some(path) = ellipse_path(*rect, dpi) {
                    paint_path(
                        surface,
                        &path,
                        fill.as_ref(),
                        stroke.as_ref(),
                        clip_stack.last(),
                    );
                }
            }
            PaintItem::RoundedRect {
                rect,
                radius,
                fill,
                stroke,
            } => {
                if let Some(path) = rounded_rect_path(*rect, *radius, dpi) {
                    paint_path(
                        surface,
                        &path,
                        fill.as_ref(),
                        stroke.as_ref(),
                        clip_stack.last(),
                    );
                }
            }
            PaintItem::Polygon {
                points,
                fill,
                stroke,
            } => {
                if let Some(path) = polygon_path(points, true, dpi) {
                    paint_path(
                        surface,
                        &path,
                        fill.as_ref(),
                        stroke.as_ref(),
                        clip_stack.last(),
                    );
                }
            }
            PaintItem::Shape {
                geometry,
                fill,
                stroke,
                head_end,
                tail_end,
                transform,
            } => {
                render_shape(
                    surface,
                    geometry,
                    fill.as_ref(),
                    stroke.as_ref(),
                    head_end.as_ref(),
                    tail_end.as_ref(),
                    dpi,
                    clip_stack.last(),
                    object_transform(transform.as_ref(), dpi),
                );
            }
            PaintItem::Shadow {
                geometry,
                filled,
                stroke_width,
                color,
                offset,
                blur,
                transform,
            } => shadow::render_shadow(
                surface,
                &shadow::ShadowPaint {
                    geometry,
                    filled: *filled,
                    stroke_width: *stroke_width,
                    color: *color,
                    offset: *offset,
                    blur: *blur,
                    transform: transform.as_ref(),
                },
                dpi,
                clip_stack.last(),
            ),
            PaintItem::Glyphs { run } => {
                render_glyph_run(run, surface, dpi, fonts, clip_stack.last());
            }
            PaintItem::PushClip(rect) => {
                if let Some(mask) = build_clip_mask(&surface.pixmap, *rect, dpi, clip_stack.last())
                {
                    clip_stack.push(mask);
                } else if let Some(parent) = clip_stack.last() {
                    let inherited = parent.clone();
                    clip_stack.push(inherited);
                }
            }
            PaintItem::PopClip => {
                clip_stack.pop();
            }
            PaintItem::PushLayer { .. } | PaintItem::PopLayer => {}
            PaintItem::Image {
                media: id,
                rect,
                crop,
                transform,
                opacity,
            } => {
                render_image(
                    id,
                    *rect,
                    crop.as_ref(),
                    surface,
                    dpi,
                    media,
                    clip_stack.last(),
                    object_transform(transform.as_ref(), dpi),
                    *opacity,
                );
            }
            PaintItem::Line { from, to, stroke } => {
                let clip = clip_stack.last();
                let mut paint = Paint::default();
                paint.set_color_rgba8(
                    stroke.color.r,
                    stroke.color.g,
                    stroke.color.b,
                    stroke.color.a,
                );
                paint.anti_alias = true;
                let mut builder = PathBuilder::new();
                builder.move_to(from.x.to_device_px(dpi), from.y.to_device_px(dpi));
                builder.line_to(to.x.to_device_px(dpi), to.y.to_device_px(dpi));
                if let Some(path) = builder.finish() {
                    surface.pixmap.stroke_path(
                        &path,
                        &paint,
                        &Stroke {
                            width: stroke.width,
                            ..Stroke::default()
                        },
                        Transform::identity(),
                        clip,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_image(
    media_id: &str,
    rect: Rect,
    crop: Option<&CropRect>,
    surface: &mut Surface,
    dpi: f32,
    media: &dyn MediaSource,
    clip: Option<&Mask>,
    transform: Transform,
    opacity: Option<u32>,
) {
    let Some(bytes) = media.media_bytes(media_id) else {
        return;
    };
    let dx = rect.origin.x.to_device_px(dpi);
    let dy = rect.origin.y.to_device_px(dpi);
    let dw = rect.size.width.to_device_px(dpi);
    let dh = rect.size.height.to_device_px(dpi);
    if dw <= 0.0 || dh <= 0.0 {
        return;
    }
    let source = decode_to_pixmap(bytes);
    #[cfg(not(target_arch = "wasm32"))]
    let source = source.or_else(|| {
        looks_like_svg(bytes)
            .then(|| rasterize_svg(bytes, dw.ceil() as u32, dh.ceil() as u32))
            .flatten()
    });
    let Some(source) = source else {
        render_undecodable_placeholder(rect, surface, dpi, clip, transform);
        return;
    };
    let source = match crop.filter(|crop| !crop.is_identity()) {
        Some(crop) => match crop_pixmap(&source, crop) {
            Some(cropped) => cropped,
            None => return,
        },
        None => source,
    };
    let (src_w, src_h) = (source.width() as f32, source.height() as f32);
    if src_w <= 0.0 || src_h <= 0.0 {
        return;
    }
    let placement = Transform::from_row(dw / src_w, 0.0, 0.0, dh / src_h, dx, dy);
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        opacity: opacity.map_or(1.0, |amount| {
            (amount as f32 / OPACITY_FULL as f32).clamp(0.0, 1.0)
        }),
        ..PixmapPaint::default()
    };
    surface.pixmap.draw_pixmap(
        0,
        0,
        source.as_ref(),
        &paint,
        transform.pre_concat(placement),
        clip,
    );
}

fn collect_layer<'a>(items: &mut impl Iterator<Item = &'a PaintItem>) -> DisplayList {
    let mut depth = 1_usize;
    let mut nested = DisplayList::new();
    for item in items {
        match item {
            PaintItem::PushLayer { .. } => depth += 1,
            PaintItem::PopLayer => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        nested.push(item.clone());
    }
    nested
}

#[allow(clippy::too_many_arguments)]
fn draw_layer(
    nested: &DisplayList,
    surface: &mut Surface,
    dpi: f32,
    fonts: &dyn GlyphSource,
    media: &dyn MediaSource,
    transform: Option<ShapeTransform>,
    blend: LayerBlend,
    clip_stack: &[Mask],
) {
    let (page_w, page_h) = (surface.pixmap.width(), surface.pixmap.height());
    let Some(bounds) = layer_bounds(nested, dpi) else {
        return;
    };
    let step = i64::from(whole_pixel_twips(dpi));
    let origin_twip = |px: f32| -> i32 {
        let twip = (f64::from(px) * 1440.0 / f64::from(dpi)).floor() as i64;
        (twip.div_euclid(step) * step).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    };
    let (ox, oy) = (origin_twip(bounds.left()), origin_twip(bounds.top()));
    let (x, y) = (Twip(ox).to_device_px(dpi), Twip(oy).to_device_px(dpi));
    let (w, h) = (
        (bounds.right() - x).ceil().max(1.0),
        (bounds.bottom() - y).ceil().max(1.0),
    );
    let page_area = f64::from(page_w) * f64::from(page_h);
    let sized = f64::from(w) * f64::from(h) < page_area;
    let moved;
    let (list, x, y, w, h) = if sized {
        let mut shifted = DisplayList::new();
        for item in &nested.items {
            let mut item = item.clone();
            item.translate(Twip(-ox), Twip(-oy));
            shifted.push(item);
        }
        moved = shifted;
        (&moved, x, y, w as u32, h as u32)
    } else {
        (nested, 0.0, 0.0, page_w, page_h)
    };
    let Some(pixmap) = Pixmap::new(w, h) else {
        return;
    };
    LAYER_PIXELS.with(|n| n.set(n.get() + u64::from(w) * u64::from(h)));
    let mut offscreen = Surface { pixmap };
    render(list, &mut offscreen, dpi, fonts, media);
    let turned = object_transform(transform.as_ref(), dpi);
    let place = if turned.is_identity() {
        Transform::from_translate(x.round(), y.round())
    } else {
        turned.pre_translate(x, y)
    };
    surface.pixmap.draw_pixmap(
        0,
        0,
        offscreen.pixmap.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            blend_mode: match blend {
                LayerBlend::Normal => BlendMode::SourceOver,
                LayerBlend::Multiply => BlendMode::Multiply,
            },
            ..PixmapPaint::default()
        },
        place,
        clip_stack.last(),
    );
}

thread_local! {
    static LAYER_PIXELS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[doc(hidden)]
#[must_use]
pub fn layer_pixels_allocated() -> u64 {
    LAYER_PIXELS.with(core::cell::Cell::get)
}

fn layer_bounds(nested: &DisplayList, dpi: f32) -> Option<SkRect> {
    fn union(a: Option<SkRect>, b: Option<SkRect>) -> Option<SkRect> {
        match (a, b) {
            (Some(a), Some(b)) => SkRect::from_ltrb(
                a.left().min(b.left()),
                a.top().min(b.top()),
                a.right().max(b.right()),
                a.bottom().max(b.bottom()),
            ),
            (a, None) => a,
            (None, b) => b,
        }
    }
    let px = |t: Twip| t.to_device_px(dpi);
    let rect_box = |r: &Rect, pad: f32| {
        SkRect::from_ltrb(
            px(r.origin.x) - pad,
            px(r.origin.y) - pad,
            px(r.origin.x) + px(r.size.width) + pad,
            px(r.origin.y) + px(r.size.height) + pad,
        )
    };
    let points_box = |points: &mut dyn Iterator<Item = Point>, pad: f32| {
        let mut out: Option<SkRect> = None;
        for p in points {
            let (x, y) = (px(p.x), px(p.y));
            out = union(out, SkRect::from_ltrb(x - pad, y - pad, x + pad, y + pad));
        }
        out
    };
    let geometry_box = |geometry: &ShapeGeometry, pad: f32| match geometry {
        ShapeGeometry::Rect { rect }
        | ShapeGeometry::Ellipse { rect }
        | ShapeGeometry::RoundedRect { rect, .. } => rect_box(rect, pad),
        ShapeGeometry::Path { commands, .. } => points_box(
            &mut commands.iter().flat_map(|command| command.points()),
            pad,
        ),
        ShapeGeometry::Line { from, to } => points_box(&mut [*from, *to].into_iter(), pad),
    };
    let through = |b: Option<SkRect>, transform: Option<&ShapeTransform>| {
        b.and_then(|b| b.transform(object_transform(transform, dpi)))
    };

    let mut out: Option<SkRect> = None;
    let mut items = nested.items.iter();
    while let Some(item) = items.next() {
        let b = match item {
            PaintItem::PushLayer { transform, .. } => {
                let mut depth = 1usize;
                let mut inner = DisplayList::new();
                for next in items.by_ref() {
                    match next {
                        PaintItem::PushLayer { .. } => depth += 1,
                        PaintItem::PopLayer => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    inner.push(next.clone());
                }
                through(layer_bounds(&inner, dpi), transform.as_ref())
            }
            PaintItem::Glyphs { run } => {
                let size = run.size.to_device_px(dpi);
                let advance: f32 = run.glyphs.iter().map(|g| g.advance.to_device_px(dpi)).sum();
                let (x, y) = (px(run.origin.x), px(run.origin.y));
                SkRect::from_ltrb(
                    x - size - 2.0,
                    y - 2.0 * size - 2.0,
                    x + advance + size + 2.0,
                    y + size + 2.0,
                )
            }
            PaintItem::Shape {
                geometry,
                stroke,
                transform,
                ..
            } => {
                let pad = stroke.as_ref().map_or(1.0, |s| s.width.max(1.0)) * 10.0 + 2.0;
                through(geometry_box(geometry, pad), transform.as_ref())
            }
            PaintItem::Shadow {
                geometry,
                stroke_width,
                offset,
                blur,
                transform,
                ..
            } => {
                let pad = blur.to_device_px(dpi) * 1.5 + stroke_width.unwrap_or(0.0) + 4.0;
                through(geometry_box(geometry, pad), transform.as_ref()).and_then(|b| {
                    b.transform(Transform::from_translate(px(offset.x), px(offset.y)))
                })
            }
            PaintItem::Image {
                rect, transform, ..
            } => through(rect_box(rect, 2.0), transform.as_ref()),
            PaintItem::Rect { rect, .. }
            | PaintItem::Ellipse { rect, .. }
            | PaintItem::RoundedRect { rect, .. } => rect_box(rect, 4.0),
            PaintItem::Polygon { points, .. } => points_box(&mut points.iter().copied(), 4.0),
            PaintItem::Line { from, to, stroke } => {
                points_box(&mut [*from, *to].into_iter(), stroke.width + 2.0)
            }
            PaintItem::PushClip(_) | PaintItem::PopClip | PaintItem::PopLayer => None,
        };
        out = union(out, b);
    }
    out
}

fn whole_pixel_twips(dpi: f32) -> i32 {
    if dpi.fract() != 0.0 || dpi <= 0.0 {
        return 1;
    }
    let (mut a, mut b) = (1440_i64, dpi as i64);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i32::try_from(1440 / a.abs().max(1)).unwrap_or(1)
}

fn crop_pixmap(source: &Pixmap, crop: &CropRect) -> Option<Pixmap> {
    let w = source.width() as i64;
    let h = source.height() as i64;
    let full = i64::from(CROP_FULL);
    let axis = |size: i64, near: i32, far: i32| -> Option<(i32, u32)> {
        let start = (size * i64::from(near.max(0)) / full).clamp(0, size);
        let end = (size - size * i64::from(far.max(0)) / full).clamp(0, size);
        let start = start.min(end.saturating_sub(1)).max(0);
        let len = (end - start).max(1).min(size - start);
        (len > 0).then_some((start as i32, len as u32))
    };
    let (x, cw) = axis(w, crop.left, crop.right)?;
    let (y, ch) = axis(h, crop.top, crop.bottom)?;
    let sub = IntRect::from_xywh(x, y, cw, ch)?;
    source.clone_rect(sub)
}

const PLACEHOLDER_STROKE: (u8, u8, u8, u8) = (150, 150, 150, 255);

fn render_undecodable_placeholder(
    rect: Rect,
    surface: &mut Surface,
    dpi: f32,
    clip: Option<&Mask>,
    transform: Transform,
) {
    let dx = rect.origin.x.to_device_px(dpi);
    let dy = rect.origin.y.to_device_px(dpi);
    let dw = rect.size.width.to_device_px(dpi);
    let dh = rect.size.height.to_device_px(dpi);
    if dw <= 0.0 || dh <= 0.0 {
        return;
    }
    let mut paint = Paint::default();
    let (r, g, b, a) = PLACEHOLDER_STROKE;
    paint.set_color_rgba8(r, g, b, a);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: (dw.min(dh) * 0.02).max(1.0),
        ..Stroke::default()
    };

    if let Some(border) = SkRect::from_xywh(dx, dy, dw, dh) {
        let mut builder = PathBuilder::new();
        builder.push_rect(border);
        if let Some(path) = builder.finish() {
            surface
                .pixmap
                .stroke_path(&path, &paint, &stroke, transform, clip);
        }
    }

    let mut cross = PathBuilder::new();
    cross.move_to(dx, dy);
    cross.line_to(dx + dw, dy + dh);
    cross.move_to(dx + dw, dy);
    cross.line_to(dx, dy + dh);
    if let Some(path) = cross.finish() {
        surface
            .pixmap
            .stroke_path(&path, &paint, &stroke, transform, clip);
    }
}

fn decode_to_pixmap(bytes: &[u8]) -> Option<Pixmap> {
    let format = image::guess_format(bytes).ok()?;
    let (width, height) = image::ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .ok()?;
    if !image_dimensions_within_limits(width, height) {
        return None;
    }

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODED_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_DECODED_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_DECODED_IMAGE_BYTES);
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    if !image_dimensions_within_limits(image.width(), image.height()) {
        return None;
    }
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut data = rgba.into_raw();
    for px in data.chunks_exact_mut(4) {
        let a = u16::from(px[3]);
        px[0] = (u16::from(px[0]) * a / 255) as u8;
        px[1] = (u16::from(px[1]) * a / 255) as u8;
        px[2] = (u16::from(px[2]) * a / 255) as u8;
    }
    Pixmap::from_vec(data, IntSize::from_wh(w, h)?)
}

fn image_dimensions_within_limits(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= MAX_DECODED_IMAGE_DIMENSION
        && height <= MAX_DECODED_IMAGE_DIMENSION
        && u64::from(width)
            .checked_mul(u64::from(height))
            .is_some_and(|pixels| pixels <= MAX_DECODED_IMAGE_PIXELS)
}

#[cfg(not(target_arch = "wasm32"))]
fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    head.windows(4).any(|w| w.eq_ignore_ascii_case(b"<svg"))
}

#[cfg(not(target_arch = "wasm32"))]
fn rasterize_svg(bytes: &[u8], width_px: u32, height_px: u32) -> Option<Pixmap> {
    if !image_dimensions_within_limits(width_px, height_px) {
        return None;
    }
    let tree =
        resvg_docs::usvg::Tree::from_data(bytes, &resvg_docs::usvg::Options::default()).ok()?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let mut pixmap = Pixmap::new(width_px, height_px)?;
    let transform = Transform::from_scale(
        width_px as f32 / size.width(),
        height_px as f32 / size.height(),
    );
    resvg_docs::render(&tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
}

fn build_clip_mask(pixmap: &Pixmap, rect: Rect, dpi: f32, parent: Option<&Mask>) -> Option<Mask> {
    let path = rect_path(rect, dpi)?;
    match parent {
        Some(parent) => {
            let mut mask = parent.clone();
            mask.intersect_path(&path, FillRule::Winding, true, Transform::identity());
            Some(mask)
        }
        None => {
            let mut mask = Mask::new(pixmap.width(), pixmap.height())?;
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
            Some(mask)
        }
    }
}

fn render_glyph_run(
    run: &GlyphRun,
    surface: &mut Surface,
    dpi: f32,
    fonts: &dyn GlyphSource,
    clip: Option<&Mask>,
) {
    let Some(bytes) = fonts.font_data(run.font) else {
        return;
    };
    let Ok(font) = FontRef::from_index(bytes, fonts.face_index(run.font)) else {
        return;
    };
    let outlines = font.outline_glyphs();
    let size_px = run.size.to_device_px(dpi);
    let scale_x = f32::from(run.character_scale_percent) / 100.0;
    let start_x = run.origin.x.to_device_px(dpi);
    let mut pen_x = start_x;
    let baseline_y = run.origin.y.to_device_px(dpi);

    let mut builder = PathBuilder::new();
    let mut wrote_any = false;
    for glyph in &run.glyphs {
        if !run.decoration.effects.is_empty()
            && render_color_effect_glyph(
                &font,
                glyph.id,
                pen_x,
                baseline_y,
                size_px,
                scale_x,
                run.color,
                run.decoration.effects,
                surface,
                clip,
            )
        {
            wrote_any = true;
            pen_x += glyph.advance.to_device_px(dpi);
            continue;
        }
        if render_bitmap_glyph(
            &font, glyph.id, pen_x, baseline_y, size_px, scale_x, surface, clip,
        ) {
            wrote_any = true;
            pen_x += glyph.advance.to_device_px(dpi);
            continue;
        }
        if render_colr_glyph(
            &font, glyph.id, pen_x, baseline_y, size_px, scale_x, surface, clip,
        ) {
            wrote_any = true;
            pen_x += glyph.advance.to_device_px(dpi);
            continue;
        }
        if let Some(outline) = outlines.get(GlyphId::new(glyph.id)) {
            let mut pen = GlyphPen {
                builder: &mut builder,
                origin_x: pen_x,
                baseline_y,
                scale_x,
                transform: synthetic_oblique_transform(run),
            };
            let settings = DrawSettings::unhinted(Size::new(size_px), LocationRef::default());
            if outline.draw(settings, &mut pen).is_ok() {
                wrote_any = true;
            }
        }
        pen_x += glyph.advance.to_device_px(dpi);
    }

    if wrote_any && let Some(path) = builder.finish() {
        let mut paint = Paint::default();
        paint.set_color_rgba8(run.color[0], run.color[1], run.color[2], run.color[3]);
        paint.anti_alias = true;
        let effects = run.decoration.effects;
        let offset = (size_px / 24.0).max(0.5);
        if effects.shadow {
            let mut shadow = paint.clone();
            shadow.set_color_rgba8(0, 0, 0, run.color[3] / 2);
            surface.pixmap.fill_path(
                &path,
                &shadow,
                FillRule::Winding,
                Transform::from_translate(offset, offset),
                clip,
            );
        }
        if effects.emboss || effects.imprint {
            let direction = if effects.imprint { -1.0 } else { 1.0 };
            let mut relief = paint.clone();
            relief.set_color_rgba8(255, 255, 255, run.color[3]);
            surface.pixmap.fill_path(
                &path,
                &relief,
                FillRule::Winding,
                Transform::from_translate(-offset * direction, -offset * direction),
                clip,
            );
            relief.set_color_rgba8(0, 0, 0, run.color[3] / 2);
            surface.pixmap.fill_path(
                &path,
                &relief,
                FillRule::Winding,
                Transform::from_translate(offset * direction, offset * direction),
                clip,
            );
        }
        let embolden = if effects.synthetic_bold {
            size_px * SYNTHETIC_BOLD_STROKE_EM
        } else {
            0.0
        };
        if effects.outline {
            let stroke = tiny_skia::Stroke {
                width: (size_px / 32.0).max(0.5) + embolden,
                ..Default::default()
            };
            surface
                .pixmap
                .stroke_path(&path, &paint, &stroke, Transform::identity(), clip);
        } else {
            surface.pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                clip,
            );
            if embolden > 0.0 {
                let stroke = tiny_skia::Stroke {
                    width: embolden,
                    line_join: tiny_skia::LineJoin::Round,
                    ..Default::default()
                };
                surface
                    .pixmap
                    .stroke_path(&path, &paint, &stroke, Transform::identity(), clip);
            }
        }
    }

    if run.decoration.underline || run.decoration.strikethrough || run.decoration.double_strike {
        let advance = pen_x - start_x;
        if advance > 0.0 {
            let metrics = Metrics::new(&font, Size::new(size_px), LocationRef::default());
            if run.decoration.underline {
                let (offset, thickness) = metrics
                    .underline
                    .map(|d| (d.offset, d.thickness))
                    .unwrap_or((-size_px * 0.12, size_px * 0.06));
                let underline_color = run.decoration.underline_color.unwrap_or(run.color);
                draw_underline(
                    surface,
                    clip,
                    start_x,
                    baseline_y - offset,
                    advance,
                    thickness,
                    underline_color,
                    run.decoration.underline_style,
                    &run.glyphs,
                    dpi,
                );
            }
            if run.decoration.strikethrough || run.decoration.double_strike {
                let (offset, thickness) = metrics
                    .strikeout
                    .map(|d| (d.offset, d.thickness))
                    .unwrap_or((size_px * 0.26, size_px * 0.06));
                let ys: &[f32] = if run.decoration.double_strike {
                    &[offset + thickness, offset - thickness]
                } else {
                    &[offset]
                };
                for line_offset in ys {
                    draw_decoration(
                        surface,
                        clip,
                        start_x,
                        baseline_y - line_offset,
                        advance,
                        thickness,
                        run.color,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_color_effect_glyph(
    font: &FontRef<'_>,
    id: u32,
    pen_x: f32,
    baseline: f32,
    size: f32,
    scale: f32,
    color: [u8; 4],
    effects: crate::docs::layout::text::GlyphEffects,
    surface: &mut Surface,
    clip: Option<&Mask>,
) -> bool {
    if font.color_glyphs().get(GlyphId::new(id)).is_none()
        && font
            .bitmap_strikes()
            .glyph_for_size(Size::new(size), GlyphId::new(id))
            .is_none()
    {
        return false;
    }
    let metrics = Metrics::new(font, Size::new(size), LocationRef::default());
    let (xmin, ymin, xmax, ymax) = metrics
        .bounds
        .map(|b| (b.x_min, b.y_min, b.x_max, b.y_max))
        .unwrap_or((-size, -size, size * 2.0, size * 2.0));
    let pad = (size / 12.0).max(3.0);
    let left = (pen_x + xmin * scale - pad).floor().max(0.0);
    let top = (baseline - ymax - pad).floor().max(0.0);
    let right = (pen_x + xmax * scale + pad)
        .ceil()
        .min(surface.pixmap.width() as f32);
    let bottom = (baseline - ymin + pad)
        .ceil()
        .min(surface.pixmap.height() as f32);
    if right <= left || bottom <= top {
        return false;
    }
    let (w, h) = ((right - left) as u32, (bottom - top) as u32);
    if u64::from(w) * u64::from(h) > 1_048_576 {
        return false;
    }
    let Some(pixmap) = Pixmap::new(w, h) else {
        return false;
    };
    let mut ink = Surface { pixmap };
    if !render_bitmap_glyph(
        font,
        id,
        pen_x - left,
        baseline - top,
        size,
        scale,
        &mut ink,
        None,
    ) && !render_colr_glyph(
        font,
        id,
        pen_x - left,
        baseline - top,
        size,
        scale,
        &mut ink,
        None,
    ) {
        return false;
    }
    paint_color_effects(&ink.pixmap, left, top, size, color, effects, surface, clip);
    true
}

#[allow(clippy::too_many_arguments)]
fn paint_color_effects(
    ink: &Pixmap,
    x: f32,
    y: f32,
    size: f32,
    color: [u8; 4],
    effects: crate::docs::layout::text::GlyphEffects,
    surface: &mut Surface,
    clip: Option<&Mask>,
) {
    let mut mask = ink.clone();
    let tint = |mask: &mut Pixmap, rgba: [u8; 4]| {
        for (source, dest) in ink
            .data()
            .chunks_exact(4)
            .zip(mask.data_mut().chunks_exact_mut(4))
        {
            let alpha = (u16::from(source[3]) * u16::from(rgba[3]) / 255) as u8;
            for channel in 0..3 {
                dest[channel] = (u16::from(rgba[channel]) * u16::from(alpha) / 255) as u8;
            }
            dest[3] = alpha;
        }
    };
    let draw = |surface: &mut Surface, mask: &Pixmap, dx: f32, dy: f32| {
        surface.pixmap.draw_pixmap(
            0,
            0,
            mask.as_ref(),
            &PixmapPaint::default(),
            Transform::from_translate(x + dx, y + dy),
            clip,
        );
    };
    let offset = (size / 24.0).max(0.5);
    if effects.shadow {
        tint(&mut mask, [0, 0, 0, color[3] / 2]);
        draw(surface, &mask, offset, offset);
    }
    if effects.emboss || effects.imprint {
        let sign = if effects.imprint { -1.0 } else { 1.0 };
        tint(&mut mask, [255, 255, 255, color[3]]);
        draw(surface, &mask, -offset * sign, -offset * sign);
        tint(&mut mask, [0, 0, 0, color[3] / 2]);
        draw(surface, &mask, offset * sign, offset * sign);
    }
    if effects.outline {
        let radius = (size / 64.0).ceil().clamp(1.0, 4.0) as i32;
        let width = ink.width() as i32;
        let height = ink.height() as i32;
        for py in 0..height {
            for px in 0..width {
                let (mut low, mut high) = (255u8, 0u8);
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let (sx, sy) = (px + dx, py + dy);
                        let alpha = if sx >= 0 && sy >= 0 && sx < width && sy < height {
                            ink.data()[((sy * width + sx) * 4 + 3) as usize]
                        } else {
                            0
                        };
                        low = low.min(alpha);
                        high = high.max(alpha);
                    }
                }
                let alpha = (u16::from(high - low) * u16::from(color[3]) / 255) as u8;
                let pixel = &mut mask.data_mut()[((py * width + px) * 4) as usize..][..4];
                for channel in 0..3 {
                    pixel[channel] = (u16::from(color[channel]) * u16::from(alpha) / 255) as u8;
                }
                pixel[3] = alpha;
            }
        }
        draw(surface, &mask, 0.0, 0.0);
    } else {
        draw(surface, ink, 0.0, 0.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_bitmap_glyph(
    font: &FontRef<'_>,
    glyph_id: u32,
    pen_x: f32,
    baseline_y: f32,
    size_px: f32,
    scale_x: f32,
    surface: &mut Surface,
    clip: Option<&Mask>,
) -> bool {
    let Some(glyph) = font
        .bitmap_strikes()
        .glyph_for_size(Size::new(size_px), GlyphId::new(glyph_id))
    else {
        return false;
    };
    let BitmapData::Png(bytes) = glyph.data else {
        return false;
    };
    let Some(pixmap) = decode_to_pixmap(bytes) else {
        return false;
    };
    let scale = size_px / glyph.ppem_y.max(1.0);
    let x = pen_x + glyph.inner_bearing_x * scale * scale_x;
    let y = match glyph.placement_origin {
        skrifa_docs::bitmap::Origin::BottomLeft => {
            baseline_y - glyph.inner_bearing_y * scale - pixmap.height() as f32 * scale
        }
        skrifa_docs::bitmap::Origin::TopLeft => baseline_y - glyph.inner_bearing_y * scale,
    };
    surface.pixmap.draw_pixmap(
        0,
        0,
        pixmap.as_ref(),
        &PixmapPaint::default(),
        bitmap_glyph_transform(x, y, scale * scale_x, scale),
        clip,
    );
    true
}

fn bitmap_glyph_transform(x: f32, y: f32, scale_x: f32, scale_y: f32) -> Transform {
    Transform::from_row(scale_x, 0.0, 0.0, scale_y, x, y)
}

#[allow(clippy::too_many_arguments)]
fn render_colr_glyph(
    font: &FontRef<'_>,
    glyph_id: u32,
    origin_x: f32,
    baseline_y: f32,
    size_px: f32,
    scale_x: f32,
    surface: &mut Surface,
    clip: Option<&Mask>,
) -> bool {
    let Some(color_glyph) = font.color_glyphs().get(GlyphId::new(glyph_id)) else {
        return false;
    };
    let palettes = font.color_palettes();
    let Some(palette) = palettes.get(0) else {
        return false;
    };
    let mut painter = ColrPainter {
        outlines: &font.outline_glyphs(),
        palette: palette.colors(),
        origin_x,
        baseline_y,
        size_px,
        scale_x,
        surface,
        clip,
        current_glyph: None,
        painted: false,
        transform: Default::default(),
        transform_stack: Vec::new(),
    };
    color_glyph
        .paint(LocationRef::default(), &mut painter)
        .is_ok()
        && painter.painted
}

struct ColrPainter<'a> {
    outlines: &'a skrifa_docs::outline::OutlineGlyphCollection<'a>,
    palette: &'a [skrifa_docs::color::Color],
    origin_x: f32,
    baseline_y: f32,
    size_px: f32,
    scale_x: f32,
    surface: &'a mut Surface,
    clip: Option<&'a Mask>,
    current_glyph: Option<GlyphId>,
    painted: bool,
    transform: skrifa_docs::color::Transform,
    transform_stack: Vec<skrifa_docs::color::Transform>,
}

fn concat_font_transform(
    outer: skrifa_docs::color::Transform,
    inner: skrifa_docs::color::Transform,
) -> skrifa_docs::color::Transform {
    skrifa_docs::color::Transform {
        xx: outer.xx * inner.xx + outer.xy * inner.yx,
        xy: outer.xx * inner.xy + outer.xy * inner.yy,
        yx: outer.yx * inner.xx + outer.yy * inner.yx,
        yy: outer.yx * inner.xy + outer.yy * inner.yy,
        dx: outer.xx * inner.dx + outer.xy * inner.dy + outer.dx,
        dy: outer.yx * inner.dx + outer.yy * inner.dy + outer.dy,
    }
}

impl ColorPainter for ColrPainter<'_> {
    fn push_transform(&mut self, transform: skrifa_docs::color::Transform) {
        self.transform_stack.push(self.transform);
        self.transform = concat_font_transform(self.transform, transform);
    }

    fn pop_transform(&mut self) {
        if let Some(transform) = self.transform_stack.pop() {
            self.transform = transform;
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        self.current_glyph = Some(glyph_id);
    }

    fn push_clip_box(&mut self, _clip_box: skrifa_docs::raw::types::BoundingBox<f32>) {}

    fn pop_clip(&mut self) {
        self.current_glyph = None;
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let Some(glyph_id) = self.current_glyph else {
            return;
        };
        let Some(outline) = self.outlines.get(glyph_id) else {
            return;
        };
        let mut builder = PathBuilder::new();
        let mut pen = GlyphPen {
            builder: &mut builder,
            origin_x: self.origin_x,
            baseline_y: self.baseline_y,
            scale_x: self.scale_x,
            transform: Some(self.transform),
        };
        let settings = DrawSettings::unhinted(Size::new(self.size_px), LocationRef::default());
        if outline.draw(settings, &mut pen).is_err() {
            return;
        }
        let Some(path) = builder.finish() else {
            return;
        };
        let mut paint = Paint::default();
        match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => {
                let Some(color) = self.palette.get(usize::from(palette_index)) else {
                    return;
                };
                let alpha = (f32::from(color.alpha()) / 255.0 * alpha).clamp(0.0, 1.0);
                paint.set_color_rgba8(
                    color.red(),
                    color.green(),
                    color.blue(),
                    (alpha * 255.0).round() as u8,
                );
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => {
                let Some(shader) = self.gradient_shader(
                    color_stops,
                    self.map_color_point(p0),
                    self.map_color_point(p1),
                    extend,
                ) else {
                    return;
                };
                paint.shader = shader;
            }
            Brush::RadialGradient {
                c0,
                r0: _,
                c1,
                r1,
                color_stops,
                extend,
            } => {
                let center = self.map_color_point(c0);
                let focal = self.map_color_point(c1);
                let radius = (r1 * self.size_px / 1000.0).abs().max(0.01);
                let Some(shader) = self.radial_shader(color_stops, center, focal, radius, extend)
                else {
                    return;
                };
                paint.shader = shader;
            }
            Brush::SweepGradient { .. } => return,
        }
        paint.anti_alias = true;
        self.surface.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.clip,
        );
        self.painted = true;
    }

    fn paint_cached_color_glyph(
        &mut self,
        _glyph: GlyphId,
    ) -> Result<PaintCachedColorGlyph, PaintError> {
        Ok(PaintCachedColorGlyph::Unimplemented)
    }

    fn push_layer(&mut self, _composite_mode: skrifa_docs::color::CompositeMode) {}
}

impl ColrPainter<'_> {
    fn map_color_point(&self, point: skrifa_docs::raw::types::Point<f32>) -> SkPoint {
        let (x, y) = (
            self.transform.xx * point.x + self.transform.xy * point.y + self.transform.dx,
            self.transform.yx * point.x + self.transform.yy * point.y + self.transform.dy,
        );
        SkPoint::from_xy(self.origin_x + x * self.scale_x, self.baseline_y - y)
    }

    fn gradient_shader(
        &self,
        color_stops: &[skrifa_docs::color::ColorStop],
        start: SkPoint,
        end: SkPoint,
        extend: skrifa_docs::color::Extend,
    ) -> Option<Shader<'static>> {
        if color_stops.is_empty() || color_stops.len() > 64 {
            return None;
        }
        let stops = color_stops
            .iter()
            .filter_map(|stop| {
                let color = self.palette.get(usize::from(stop.palette_index))?;
                let alpha = (f32::from(color.alpha()) / 255.0 * stop.alpha).clamp(0.0, 1.0);
                Some(SkGradientStop::new(
                    stop.offset.clamp(0.0, 1.0),
                    Color::from_rgba8(
                        color.red(),
                        color.green(),
                        color.blue(),
                        (alpha * 255.0).round() as u8,
                    ),
                ))
            })
            .collect::<Vec<_>>();
        if stops.is_empty() {
            return None;
        }
        let spread = match extend {
            skrifa_docs::color::Extend::Repeat => SpreadMode::Repeat,
            skrifa_docs::color::Extend::Reflect => SpreadMode::Reflect,
            _ => SpreadMode::Pad,
        };
        LinearGradient::new(start, end, stops, spread, Transform::identity())
    }

    fn radial_shader(
        &self,
        color_stops: &[skrifa_docs::color::ColorStop],
        center: SkPoint,
        focal: SkPoint,
        radius: f32,
        extend: skrifa_docs::color::Extend,
    ) -> Option<Shader<'static>> {
        if color_stops.is_empty() || color_stops.len() > 64 {
            return None;
        }
        let stops = color_stops
            .iter()
            .filter_map(|stop| {
                let color = self.palette.get(usize::from(stop.palette_index))?;
                let alpha = (f32::from(color.alpha()) / 255.0 * stop.alpha).clamp(0.0, 1.0);
                Some(SkGradientStop::new(
                    stop.offset.clamp(0.0, 1.0),
                    Color::from_rgba8(
                        color.red(),
                        color.green(),
                        color.blue(),
                        (alpha * 255.0).round() as u8,
                    ),
                ))
            })
            .collect::<Vec<_>>();
        let spread = match extend {
            skrifa_docs::color::Extend::Repeat => SpreadMode::Repeat,
            skrifa_docs::color::Extend::Reflect => SpreadMode::Reflect,
            _ => SpreadMode::Pad,
        };
        RadialGradient::new(center, focal, radius, stops, spread, Transform::identity())
    }
}

fn draw_decoration(
    surface: &mut Surface,
    clip: Option<&Mask>,
    x: f32,
    y_center: f32,
    advance: f32,
    thickness: f32,
    color: [u8; 4],
) {
    let h = thickness.max(1.0);
    let Some(rect) = SkRect::from_xywh(x, y_center - h / 2.0, advance, h) else {
        return;
    };
    let mut builder = PathBuilder::new();
    builder.push_rect(rect);
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
    paint.anti_alias = true;
    surface.pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        clip,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_underline(
    surface: &mut Surface,
    clip: Option<&Mask>,
    x: f32,
    y_center: f32,
    advance: f32,
    thickness: f32,
    color: [u8; 4],
    style: crate::docs::model::v1::UnderlineStyle,
    glyphs: &[crate::docs::layout::text::Glyph],
    dpi: f32,
) {
    use crate::docs::model::v1::UnderlineStyle;
    let line = |surface: &mut Surface, x: f32, w: f32, y: f32, t: f32| {
        draw_decoration(surface, clip, x, y, w, t, color);
    };
    const MIN_PATTERN_STEP: f32 = 0.5;
    let dashed = |surface: &mut Surface, on: f32, off: f32| {
        let step = if (on + off).is_finite() {
            (on + off).max(MIN_PATTERN_STEP)
        } else {
            MIN_PATTERN_STEP
        };
        let mut cursor = 0.0_f32;
        while cursor < advance {
            let seg = on.min(advance - cursor);
            if seg > 0.0 {
                line(surface, x + cursor, seg, y_center, thickness);
            }
            cursor += step;
        }
    };
    match style {
        UnderlineStyle::Single => {
            line(surface, x, advance, y_center, thickness);
        }
        UnderlineStyle::Words => visit_word_underline_segments(glyphs, dpi, |offset, width| {
            line(surface, x + offset, width, y_center, thickness);
        }),
        UnderlineStyle::Wavy => {
            let amplitude = (thickness * 1.5).max(1.0);
            let period = (thickness * 6.0).max(4.0);
            let step = (period / 8.0).clamp(0.75, 2.0);
            let wave_y =
                |px: f32| y_center + amplitude * (std::f32::consts::TAU * px / period).sin();
            let mut builder = PathBuilder::new();
            builder.move_to(x, wave_y(0.0));
            let mut px = step;
            while px < advance {
                builder.line_to(x + px, wave_y(px));
                px += step;
            }
            builder.line_to(x + advance, wave_y(advance));
            if let Some(path) = builder.finish() {
                let mut paint = Paint::default();
                paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
                paint.anti_alias = true;
                surface.pixmap.stroke_path(
                    &path,
                    &paint,
                    &Stroke {
                        width: thickness.max(1.0),
                        ..Stroke::default()
                    },
                    Transform::identity(),
                    clip,
                );
            }
        }
        UnderlineStyle::Double => {
            let gap = (thickness * 2.0).max(1.5);
            line(surface, x, advance, y_center - gap / 2.0, thickness);
            line(surface, x, advance, y_center + gap / 2.0, thickness);
        }
        UnderlineStyle::Thick => {
            line(surface, x, advance, y_center, (thickness * 2.0).max(1.5));
        }
        UnderlineStyle::Dotted => dashed(surface, thickness.max(1.0), thickness * 1.6),
        UnderlineStyle::Dashed => dashed(surface, thickness * 4.0, thickness * 3.0),
        UnderlineStyle::DotDash => {
            let (dash, dot, gap) = (thickness * 4.0, thickness.max(1.0), thickness * 2.5);
            let period = {
                let raw = dash + gap + dot + gap;
                if raw.is_finite() {
                    raw.max(MIN_PATTERN_STEP)
                } else {
                    MIN_PATTERN_STEP
                }
            };
            let mut base = 0.0_f32;
            while base < advance {
                let d = dash.min(advance - base);
                if d > 0.0 {
                    line(surface, x + base, d, y_center, thickness);
                }
                let dot_start = base + dash + gap;
                if dot_start < advance {
                    let d2 = dot.min(advance - dot_start);
                    line(surface, x + dot_start, d2, y_center, thickness);
                }
                base += period;
            }
        }
    }
}

fn visit_word_underline_segments(
    glyphs: &[crate::docs::layout::text::Glyph],
    dpi: f32,
    mut visit: impl FnMut(f32, f32),
) {
    let mut cursor = 0.0_f32;
    let mut word_start = None;
    for glyph in glyphs {
        if glyph.is_whitespace {
            if let Some(start) = word_start.take()
                && cursor > start
            {
                visit(start, cursor - start);
            }
        } else if word_start.is_none() {
            word_start = Some(cursor);
        }
        cursor += glyph.advance.to_device_px(dpi);
    }
    if let Some(start) = word_start
        && cursor > start
    {
        visit(start, cursor - start);
    }
}

fn synthetic_oblique_transform(run: &GlyphRun) -> Option<skrifa_docs::color::Transform> {
    run.decoration
        .effects
        .synthetic_oblique
        .then_some(skrifa_docs::color::Transform {
            xx: 1.0,
            yx: 0.0,
            xy: SYNTHETIC_OBLIQUE_SHEAR,
            yy: 1.0,
            dx: 0.0,
            dy: 0.0,
        })
}

struct GlyphPen<'a> {
    builder: &'a mut PathBuilder,
    origin_x: f32,
    baseline_y: f32,
    scale_x: f32,
    transform: Option<skrifa_docs::color::Transform>,
}

impl GlyphPen<'_> {
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let (x, y) = self
            .transform
            .map(|t| (t.xx * x + t.xy * y + t.dx, t.yx * x + t.yy * y + t.dy))
            .unwrap_or((x, y));
        (self.origin_x + x * self.scale_x, self.baseline_y - y)
    }
}

impl OutlinePen for GlyphPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.builder.move_to(px, py);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (px, py) = self.map(x, y);
        self.builder.line_to(px, py);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (cx, cy) = self.map(cx0, cy0);
        let (px, py) = self.map(x, y);
        self.builder.quad_to(cx, cy, px, py);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map(cx0, cy0);
        let (c1x, c1y) = self.map(cx1, cy1);
        let (px, py) = self.map(x, y);
        self.builder.cubic_to(c0x, c0y, c1x, c1y, px, py);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

fn rect_path(rect: Rect, dpi: f32) -> Option<tiny_skia::Path> {
    let x = rect.origin.x.to_device_px(dpi);
    let y = rect.origin.y.to_device_px(dpi);
    let w = hairline_snap(rect.size.width.to_device_px(dpi));
    let h = hairline_snap(rect.size.height.to_device_px(dpi));
    let mut builder = PathBuilder::new();
    builder.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h)?);
    builder.finish()
}

fn hairline_snap(extent: f32) -> f32 {
    if extent > 0.0 && extent < 1.0 {
        1.0
    } else {
        extent.max(0.0)
    }
}

fn ellipse_path(rect: Rect, dpi: f32) -> Option<tiny_skia::Path> {
    let x = rect.origin.x.to_device_px(dpi);
    let y = rect.origin.y.to_device_px(dpi);
    let width = rect.size.width.to_device_px(dpi).max(0.0);
    let height = rect.size.height.to_device_px(dpi).max(0.0);
    PathBuilder::from_oval(SkRect::from_xywh(x, y, width, height)?)
}

fn polygon_path(points: &[Point], closed: bool, dpi: f32) -> Option<tiny_skia::Path> {
    let (first, rest) = points.split_first()?;
    if rest.len() < if closed { 2 } else { 1 } {
        return None;
    }
    let mut builder = PathBuilder::new();
    builder.move_to(first.x.to_device_px(dpi), first.y.to_device_px(dpi));
    for point in rest {
        builder.line_to(point.x.to_device_px(dpi), point.y.to_device_px(dpi));
    }
    if closed {
        builder.close();
    }
    builder.finish()
}

fn command_path(commands: &[PathCommand], closed: bool, dpi: f32) -> Option<tiny_skia::Path> {
    let (first, rest) = commands.split_first()?;
    let segments = rest.iter().filter(|command| command.is_segment()).count();
    if segments < if closed { 2 } else { 1 } {
        return None;
    }
    let point = |p: Point| (p.x.to_device_px(dpi), p.y.to_device_px(dpi));
    let mut builder = PathBuilder::new();
    let start = first.endpoint()?;
    let (x, y) = point(start);
    builder.move_to(x, y);
    for command in rest {
        match *command {
            PathCommand::MoveTo { point: p } => {
                let (x, y) = point(p);
                builder.move_to(x, y);
            }
            PathCommand::LineTo { point: p } => {
                let (x, y) = point(p);
                builder.line_to(x, y);
            }
            PathCommand::CubicTo {
                control1,
                control2,
                point: p,
            } => {
                let (x1, y1) = point(control1);
                let (x2, y2) = point(control2);
                let (x, y) = point(p);
                builder.cubic_to(x1, y1, x2, y2, x, y);
            }
            PathCommand::QuadTo { control, point: p } => {
                let (cx, cy) = point(control);
                let (x, y) = point(p);
                builder.quad_to(cx, cy, x, y);
            }
            PathCommand::Close => builder.close(),
        }
    }
    if closed {
        builder.close();
    }
    builder.finish()
}

fn rounded_rect_path(
    rect: Rect,
    radius: crate::docs::layout::units::Twip,
    dpi: f32,
) -> Option<tiny_skia::Path> {
    let x = rect.origin.x.to_device_px(dpi);
    let y = rect.origin.y.to_device_px(dpi);
    let width = rect.size.width.to_device_px(dpi).max(0.0);
    let height = rect.size.height.to_device_px(dpi).max(0.0);
    let radius = radius
        .to_device_px(dpi)
        .max(0.0)
        .min(width / 2.0)
        .min(height / 2.0);
    let right = x + width;
    let bottom = y + height;
    let mut builder = PathBuilder::new();
    builder.move_to(x + radius, y);
    builder.line_to(right - radius, y);
    builder.quad_to(right, y, right, y + radius);
    builder.line_to(right, bottom - radius);
    builder.quad_to(right, bottom, right - radius, bottom);
    builder.line_to(x + radius, bottom);
    builder.quad_to(x, bottom, x, bottom - radius);
    builder.line_to(x, y + radius);
    builder.quad_to(x, y, x + radius, y);
    builder.close();
    builder.finish()
}

fn paint_path(
    surface: &mut Surface,
    path: &tiny_skia::Path,
    fill: Option<&crate::docs::layout::display::Color>,
    stroke: Option<&crate::docs::layout::display::Stroke>,
    clip: Option<&Mask>,
) {
    if let Some(color) = fill {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        surface
            .pixmap
            .fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip);
    }
    if let Some(stroke) = stroke {
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            stroke.color.r,
            stroke.color.g,
            stroke.color.b,
            stroke.color.a,
        );
        paint.anti_alias = true;
        surface.pixmap.stroke_path(
            path,
            &paint,
            &Stroke {
                width: stroke.width,
                ..Stroke::default()
            },
            Transform::identity(),
            clip,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn object_transform(transform: Option<&ShapeTransform>, dpi: f32) -> Transform {
    let Some(t) = transform else {
        return Transform::identity();
    };
    if t.rotation == 0 && !t.flip_h && !t.flip_v {
        return Transform::identity();
    }
    let cx = t.center.x.to_device_px(dpi);
    let cy = t.center.y.to_device_px(dpi);
    let angle_deg = t.rotation as f32 / 60_000.0;
    let sx = if t.flip_h { -1.0 } else { 1.0 };
    let sy = if t.flip_v { -1.0 } else { 1.0 };
    Transform::from_translate(cx, cy)
        .pre_concat(Transform::from_rotate(angle_deg))
        .pre_concat(Transform::from_scale(sx, sy))
        .pre_concat(Transform::from_translate(-cx, -cy))
}

#[allow(clippy::too_many_arguments)]
fn render_shape(
    surface: &mut Surface,
    geometry: &ShapeGeometry,
    fill: Option<&Fill>,
    stroke: Option<&ShapeOutline>,
    head_end: Option<&LineEnd>,
    tail_end: Option<&LineEnd>,
    dpi: f32,
    clip: Option<&Mask>,
    transform: Transform,
) {
    let (path, bounds) = match geometry {
        ShapeGeometry::Rect { rect } => (rect_path(*rect, dpi), device_bounds(*rect, dpi)),
        ShapeGeometry::Ellipse { rect } => (ellipse_path(*rect, dpi), device_bounds(*rect, dpi)),
        ShapeGeometry::RoundedRect { rect, radius } => (
            rounded_rect_path(*rect, *radius, dpi),
            device_bounds(*rect, dpi),
        ),
        ShapeGeometry::Path {
            commands, closed, ..
        } => (
            command_path(commands, *closed, dpi),
            command_bounds(commands, dpi),
        ),
        ShapeGeometry::Line { from, to } => {
            let mut builder = PathBuilder::new();
            builder.move_to(from.x.to_device_px(dpi), from.y.to_device_px(dpi));
            builder.line_to(to.x.to_device_px(dpi), to.y.to_device_px(dpi));
            (builder.finish(), None)
        }
    };
    let Some(path) = path else {
        return;
    };

    if let Some(fill) = fill {
        let mut paint = Paint::default();
        match fill {
            Fill::Solid(color) => {
                paint.set_color_rgba8(color.r, color.g, color.b, color.a);
            }
            Fill::Gradient(gradient) => {
                if let Some(bounds) = bounds
                    && let Some(shader) = gradient_shader(gradient, bounds)
                {
                    paint.shader = shader;
                } else if let Some(first) = fill_fallback_color(fill) {
                    paint.set_color_rgba8(first.0, first.1, first.2, first.3);
                }
            }
        }
        paint.anti_alias = true;
        let rule = match geometry {
            ShapeGeometry::Path {
                fill_rule: ModelFillRule::EvenOdd,
                ..
            } => FillRule::EvenOdd,
            _ => FillRule::Winding,
        };
        surface
            .pixmap
            .fill_path(&path, &paint, rule, transform, clip);
    }

    if let Some(stroke) = stroke {
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            stroke.color.r,
            stroke.color.g,
            stroke.color.b,
            stroke.color.a,
        );
        paint.anti_alias = true;
        let width = stroke.width.max(1.0);
        let sk_stroke = Stroke {
            width,
            dash: dash_pattern(stroke.dash, width),
            ..Stroke::default()
        };
        surface
            .pixmap
            .stroke_path(&path, &paint, &sk_stroke, transform, clip);

        let ends = match geometry {
            ShapeGeometry::Line { from, to } => Some(((*from, *to), (*to, *from))),
            ShapeGeometry::Path {
                commands, closed, ..
            } if !*closed => crate::docs::layout::display::open_path_ends(commands),
            _ => None,
        };
        if let Some(((start, start_toward), (end, end_from))) = ends {
            let device = |p: Point| SkPoint::from_xy(p.x.to_device_px(dpi), p.y.to_device_px(dpi));
            let mut points = [
                device(start),
                device(start_toward),
                device(end),
                device(end_from),
            ];
            transform.map_points(&mut points);
            let [start, start_toward, end, end_from] = points;
            if let Some(head) = head_end {
                draw_arrowhead(
                    surface,
                    start,
                    start_toward,
                    head,
                    width,
                    stroke.color,
                    clip,
                );
            }
            if let Some(tail) = tail_end {
                draw_arrowhead(surface, end, end_from, tail, width, stroke.color, clip);
            }
        }
    }
}

fn device_bounds(rect: Rect, dpi: f32) -> Option<SkRect> {
    SkRect::from_xywh(
        rect.origin.x.to_device_px(dpi),
        rect.origin.y.to_device_px(dpi),
        rect.size.width.to_device_px(dpi).max(0.0),
        rect.size.height.to_device_px(dpi).max(0.0),
    )
}

fn command_bounds(commands: &[PathCommand], dpi: f32) -> Option<SkRect> {
    let points = commands.iter().flat_map(|command| command.points());
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for point in points {
        let x = point.x.to_device_px(dpi);
        let y = point.y.to_device_px(dpi);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    SkRect::from_xywh(
        min_x,
        min_y,
        (max_x - min_x).max(0.0),
        (max_y - min_y).max(0.0),
    )
}

fn fill_fallback_color(fill: &Fill) -> Option<(u8, u8, u8, u8)> {
    match fill {
        Fill::Solid(color) => Some((color.r, color.g, color.b, color.a)),
        Fill::Gradient(gradient) => gradient
            .stops
            .first()
            .map(|stop| (stop.color.r, stop.color.g, stop.color.b, stop.color.a)),
    }
}

fn gradient_shader(gradient: &Gradient, bounds: SkRect) -> Option<Shader<'static>> {
    let stops: Vec<SkGradientStop> = gradient
        .stops
        .iter()
        .map(|stop| {
            SkGradientStop::new(
                stop.position.clamp(0.0, 1.0),
                Color::from_rgba8(stop.color.r, stop.color.g, stop.color.b, stop.color.a),
            )
        })
        .collect();
    if stops.len() < 2 {
        return None;
    }
    let (cx, cy) = (
        bounds.x() + bounds.width() / 2.0,
        bounds.y() + bounds.height() / 2.0,
    );
    match gradient.kind {
        GradientKind::Linear { angle_deg } => {
            let radians = angle_deg.to_radians();
            let (dx, dy) = (radians.cos(), radians.sin());
            let half = (bounds.width() / 2.0 * dx).abs() + (bounds.height() / 2.0 * dy).abs();
            let half = half.max(0.5);
            let start = SkPoint::from_xy(cx - dx * half, cy - dy * half);
            let end = SkPoint::from_xy(cx + dx * half, cy + dy * half);
            LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
        }
        GradientKind::Radial => {
            let radius = (bounds.width().max(bounds.height()) / 2.0).max(0.5);
            RadialGradient::new(
                SkPoint::from_xy(cx, cy),
                SkPoint::from_xy(cx, cy),
                radius,
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )
        }
    }
}

fn dash_pattern(dash: DashStyle, width: f32) -> Option<StrokeDash> {
    let unit = width.max(1.0);
    let ratios: &[f32] = match dash {
        DashStyle::Solid => return None,
        DashStyle::Dot | DashStyle::SystemDot => &[1.0, 3.0],
        DashStyle::Dash => &[4.0, 3.0],
        DashStyle::LargeDash => &[8.0, 3.0],
        DashStyle::DashDot => &[4.0, 3.0, 1.0, 3.0],
        DashStyle::LargeDashDot => &[8.0, 3.0, 1.0, 3.0],
        DashStyle::LargeDashDotDot => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
        DashStyle::SystemDash => &[3.0, 1.0],
        DashStyle::SystemDashDot => &[3.0, 1.0, 1.0, 1.0],
        DashStyle::SystemDashDotDot => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    };
    let array: Vec<f32> = ratios.iter().map(|r| (r * unit).max(0.1)).collect();
    StrokeDash::new(array, 0.0)
}

fn draw_arrowhead(
    surface: &mut Surface,
    tip: SkPoint,
    other: SkPoint,
    end: &LineEnd,
    width: f32,
    color: DisplayColor,
    clip: Option<&Mask>,
) {
    if matches!(end.kind, LineEndKind::None) {
        return;
    }
    let (dx, dy) = (tip.x - other.x, tip.y - other.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len <= f32::EPSILON {
        return;
    }
    let (ux, uy) = (dx / len, dy / len);
    let (px, py) = (-uy, ux);
    let unit = width.max(1.0);
    let half_w = unit * size_factor(end.width) * 1.5;
    let length = unit * size_factor(end.length) * 3.0;
    let base = SkPoint::from_xy(tip.x - ux * length, tip.y - uy * length);
    let left = SkPoint::from_xy(base.x + px * half_w, base.y + py * half_w);
    let right = SkPoint::from_xy(base.x - px * half_w, base.y - py * half_w);

    let mut builder = PathBuilder::new();
    match end.kind {
        LineEndKind::Triangle | LineEndKind::Arrow => {
            builder.move_to(tip.x, tip.y);
            builder.line_to(left.x, left.y);
            builder.line_to(right.x, right.y);
            builder.close();
        }
        LineEndKind::Stealth => {
            let notch = SkPoint::from_xy(tip.x - ux * length * 0.6, tip.y - uy * length * 0.6);
            builder.move_to(tip.x, tip.y);
            builder.line_to(left.x, left.y);
            builder.line_to(notch.x, notch.y);
            builder.line_to(right.x, right.y);
            builder.close();
        }
        LineEndKind::Diamond => {
            let far = SkPoint::from_xy(tip.x - ux * length * 2.0, tip.y - uy * length * 2.0);
            builder.move_to(tip.x, tip.y);
            builder.line_to(left.x, left.y);
            builder.line_to(far.x, far.y);
            builder.line_to(right.x, right.y);
            builder.close();
        }
        LineEndKind::Oval => {
            let radius = half_w.max(length / 2.0);
            let center = SkPoint::from_xy(tip.x - ux * radius, tip.y - uy * radius);
            if let Some(rect) = SkRect::from_xywh(
                center.x - radius,
                center.y - radius,
                radius * 2.0,
                radius * 2.0,
            ) && let Some(oval) = PathBuilder::from_oval(rect)
            {
                fill_solid(surface, &oval, color, clip);
            }
            return;
        }
        LineEndKind::None => return,
    }
    if let Some(path) = builder.finish() {
        fill_solid(surface, &path, color, clip);
    }
}

fn fill_solid(
    surface: &mut Surface,
    path: &tiny_skia::Path,
    color: DisplayColor,
    clip: Option<&Mask>,
) {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    paint.anti_alias = true;
    surface
        .pixmap
        .fill_path(path, &paint, FillRule::Winding, Transform::identity(), clip);
}

fn size_factor(size: Option<LineEndSize>) -> f32 {
    match size {
        Some(LineEndSize::Small) => 0.75,
        None | Some(LineEndSize::Medium) => 1.0,
        Some(LineEndSize::Large) => 1.5,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SingleFontSource<'a> {
    data: &'a [u8],
}

impl<'a> SingleFontSource<'a> {
    #[must_use]
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }
}

impl GlyphSource for SingleFontSource<'_> {
    fn font_data(&self, font: FontId) -> Option<&[u8]> {
        (font == FontId(0)).then_some(self.data)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BundledFontSource;

impl GlyphSource for BundledFontSource {
    fn font_data(&self, font: FontId) -> Option<&[u8]> {
        Some(crate::docs::layout::fonts::face_bytes(font))
    }
}

#[derive(Clone, Debug, Default)]
pub struct RegistryFontSource {
    dynamic: HashMap<u32, DynFace>,
}

impl RegistryFontSource {
    #[must_use]
    pub fn new(registry: &FontRegistry) -> Self {
        let dynamic = registry
            .snapshot()
            .into_iter()
            .map(|(id, face)| (id.0, face))
            .collect();
        Self { dynamic }
    }
}

impl GlyphSource for RegistryFontSource {
    fn font_data(&self, font: FontId) -> Option<&[u8]> {
        if let Some(face) = self.dynamic.get(&font.0) {
            Some(face.bytes.as_slice())
        } else {
            Some(crate::docs::layout::fonts::face_bytes(font))
        }
    }

    fn face_index(&self, font: FontId) -> u32 {
        self.dynamic.get(&font.0).map_or(0, |face| face.index)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoMediaSource;

impl MediaSource for NoMediaSource {
    fn media_bytes(&self, _media: &str) -> Option<&[u8]> {
        None
    }
}

#[derive(Clone, Debug, Default)]
pub struct MapMediaSource {
    parts: HashMap<String, Vec<u8>>,
}

impl MapMediaSource {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, media: impl Into<String>, bytes: Vec<u8>) {
        self.parts.insert(media.into(), bytes);
    }
}

impl MediaSource for MapMediaSource {
    fn media_bytes(&self, media: &str) -> Option<&[u8]> {
        self.parts.get(media).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::compose::compose_paragraph;
    use crate::docs::layout::fonts::ROBOTO_REGULAR;
    use crate::docs::layout::model::{ModelPos, ModelRange};
    use crate::docs::layout::shape::ParleyShaper;
    use crate::docs::layout::text::{Decoration, LineConstraints, LineShaper, StyledRun};
    use crate::docs::layout::units::{Point, Twip};
    use crate::docs::model::NodeId;

    fn dark_pixel_count(surface: &Surface) -> usize {
        surface
            .data()
            .chunks_exact(4)
            .filter(|px| px[0] < 200 || px[1] < 200 || px[2] < 200)
            .count()
    }

    #[test]
    fn renders_shaped_text_to_non_blank_pixels() {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(1, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: "Hello, misty-docs!".into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(24),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let list = compose_paragraph(
            &layout,
            Point::new(Twip::from_points(12), Twip::from_points(24)),
        );

        let mut surface = Surface::new(400, 100).unwrap();
        let fonts = SingleFontSource::new(ROBOTO_REGULAR);
        render(&list, &mut surface, 96.0, &fonts, &NoMediaSource);

        let ink = dark_pixel_count(&surface);
        assert!(
            ink > 200,
            "shaped text rasterized to glyph ink (got {ink} dark px)"
        );
        assert!(!surface.encode_png().unwrap().is_empty());
    }

    #[test]
    fn unknown_font_is_skipped_not_panicked() {
        let mut surface = Surface::new(50, 50).unwrap();
        let run = GlyphRun {
            node: None,
            font: FontId(9),
            size: Twip::from_points(12),
            ascent: Twip(0),
            descent: Twip(0),
            character_scale_percent: 100,
            color: [0, 0, 0, 255],
            origin: Point::new(Twip::ZERO, Twip::from_points(12)),
            bidi_level: 0,
            decoration: Decoration::default(),
            highlight: None,
            shading: None,
            glyphs: vec![crate::docs::layout::text::Glyph {
                id: 5,
                advance: Twip::from_points(6),
                cluster: 0,
                is_whitespace: false,
            }],
            is_marker: false,
            is_leader: false,
        };
        let mut list = DisplayList::new();
        list.push(PaintItem::Glyphs { run });
        let fonts = SingleFontSource::new(ROBOTO_REGULAR);
        render(&list, &mut surface, 96.0, &fonts, &NoMediaSource);
        assert_eq!(dark_pixel_count(&surface), 0, "unknown font paints nothing");
    }

    #[test]
    fn a_push_clip_prevents_painting_outside_the_clip_rect() {
        use crate::docs::layout::display::Color as DisplayColor;
        use crate::docs::layout::units::{Rect, Size};

        let dpi = 1440.0;
        let mut surface = Surface::new(100, 100).unwrap();

        let clip = Rect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(40), Twip(40)));
        let full = Rect::new(
            Point::new(Twip(0), Twip(0)),
            Size::new(Twip(100), Twip(100)),
        );

        let mut list = DisplayList::new();
        list.push(PaintItem::PushClip(clip));
        list.push(PaintItem::Rect {
            rect: full,
            fill: Some(DisplayColor::BLACK),
            stroke: None,
        });
        list.push(PaintItem::PopClip);

        let fonts = SingleFontSource::new(ROBOTO_REGULAR);
        render(&list, &mut surface, dpi, &fonts, &NoMediaSource);

        let pixel = |x: usize, y: usize| {
            let i = (y * 100 + x) * 4;
            let px = &surface.data()[i..i + 4];
            [px[0], px[1], px[2], px[3]]
        };
        let inside = pixel(10, 10);
        assert!(
            inside[0] < 40 && inside[1] < 40 && inside[2] < 40,
            "content inside the clip is painted (got {inside:?})"
        );
        assert_eq!(
            pixel(60, 60),
            [255, 255, 255, 255],
            "content beyond the clip rect is not drawn"
        );
    }

    #[test]
    fn a_popped_clip_no_longer_restricts_painting() {
        use crate::docs::layout::display::Color as DisplayColor;
        use crate::docs::layout::units::{Rect, Size};

        let dpi = 1440.0;
        let mut surface = Surface::new(100, 100).unwrap();
        let clip = Rect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(40), Twip(40)));
        let full = Rect::new(
            Point::new(Twip(0), Twip(0)),
            Size::new(Twip(100), Twip(100)),
        );

        let mut list = DisplayList::new();
        list.push(PaintItem::PushClip(clip));
        list.push(PaintItem::PopClip);
        list.push(PaintItem::Rect {
            rect: full,
            fill: Some(DisplayColor::BLACK),
            stroke: None,
        });

        let fonts = SingleFontSource::new(ROBOTO_REGULAR);
        render(&list, &mut surface, dpi, &fonts, &NoMediaSource);

        let i = (60 * 100 + 60) * 4;
        let px = &surface.data()[i..i + 4];
        assert!(
            px[0] < 40 && px[1] < 40 && px[2] < 40,
            "with the clip popped, the whole rect is painted (got {:?})",
            &px[..4]
        );
    }

    #[test]
    fn a_sub_pixel_border_rect_snaps_to_a_visible_hairline() {
        use crate::docs::layout::display::Color as DisplayColor;
        use crate::docs::layout::units::{Rect, Size};

        let dpi = 110.0;
        let width = 20usize;
        let height = 40usize;
        let mut surface = Surface::new(width as u32, height as u32).unwrap();
        let border = Rect::new(
            Point::new(Twip::from_points(1), Twip::from_points(1)),
            Size::new(Twip(1), Twip::from_points(10)),
        );
        let mut list = DisplayList::new();
        list.push(PaintItem::Rect {
            rect: border,
            fill: Some(DisplayColor::BLACK),
            stroke: None,
        });

        let fonts = SingleFontSource::new(ROBOTO_REGULAR);
        render(&list, &mut surface, dpi, &fonts, &NoMediaSource);

        let inked_columns: Vec<usize> = (0..width)
            .filter(|&x| {
                (0..height).any(|y| {
                    let px = &surface.data()[(y * width + x) * 4..][..4];
                    px[0] < 200 && px[1] < 200 && px[2] < 200
                })
            })
            .collect();
        assert!(
            !inked_columns.is_empty(),
            "a sub-pixel border must snap to a visible one-pixel hairline"
        );
        assert!(
            inked_columns.len() <= 2,
            "the hairline stays ~1px wide (inked columns: {inked_columns:?})"
        );
    }

    #[test]
    fn ellipse_and_rounded_rectangle_leave_their_bounding_corners_unpainted() {
        use crate::docs::layout::display::Color as DisplayColor;
        use crate::docs::layout::units::{Rect, Size};

        let dpi = 1440.0;
        let mut list = DisplayList::new();
        list.push(PaintItem::Ellipse {
            rect: Rect::new(
                Point::new(Twip(10), Twip(10)),
                Size::new(Twip(40), Twip(40)),
            ),
            fill: Some(DisplayColor::rgb(200, 20, 20)),
            stroke: None,
        });
        list.push(PaintItem::RoundedRect {
            rect: Rect::new(
                Point::new(Twip(70), Twip(10)),
                Size::new(Twip(40), Twip(40)),
            ),
            radius: Twip(12),
            fill: Some(DisplayColor::rgb(20, 80, 200)),
            stroke: None,
        });

        let mut surface = Surface::new(120, 60).unwrap();
        render(
            &list,
            &mut surface,
            dpi,
            &SingleFontSource::new(ROBOTO_REGULAR),
            &NoMediaSource,
        );

        assert_eq!(
            pixel_at(&surface, 120, 10, 10),
            [255, 255, 255, 255],
            "an ellipse does not fill its rectangular corner"
        );
        assert_eq!(pixel_at(&surface, 120, 30, 30), [200, 20, 20, 255]);
        assert_eq!(
            pixel_at(&surface, 120, 70, 10),
            [255, 255, 255, 255],
            "a rounded rectangle does not fill its rectangular corner"
        );
        assert_eq!(pixel_at(&surface, 120, 90, 30), [20, 80, 200, 255]);
    }

    #[test]
    fn angular_polygons_leave_bounding_corners_unpainted() {
        use crate::docs::layout::display::Color as DisplayColor;

        let dpi = 1440.0;
        let mut list = DisplayList::new();
        for (points, color) in [
            (
                vec![
                    Point::new(Twip(30), Twip(10)),
                    Point::new(Twip(50), Twip(50)),
                    Point::new(Twip(10), Twip(50)),
                ],
                DisplayColor::rgb(200, 20, 20),
            ),
            (
                vec![
                    Point::new(Twip(70), Twip(10)),
                    Point::new(Twip(110), Twip(50)),
                    Point::new(Twip(70), Twip(50)),
                ],
                DisplayColor::rgb(20, 160, 60),
            ),
            (
                vec![
                    Point::new(Twip(150), Twip(10)),
                    Point::new(Twip(170), Twip(30)),
                    Point::new(Twip(150), Twip(50)),
                    Point::new(Twip(130), Twip(30)),
                ],
                DisplayColor::rgb(20, 80, 200),
            ),
        ] {
            list.push(PaintItem::Polygon {
                points,
                fill: Some(color),
                stroke: None,
            });
        }

        let mut surface = Surface::new(180, 60).unwrap();
        render(
            &list,
            &mut surface,
            dpi,
            &SingleFontSource::new(ROBOTO_REGULAR),
            &NoMediaSource,
        );

        for (x, y) in [(10, 10), (110, 10), (130, 10)] {
            assert_eq!(
                pixel_at(&surface, 180, x, y),
                [255, 255, 255, 255],
                "polygon corner ({x}, {y}) stays outside the silhouette"
            );
        }
        assert_eq!(pixel_at(&surface, 180, 30, 35), [200, 20, 20, 255]);
        assert_eq!(pixel_at(&surface, 180, 80, 35), [20, 160, 60, 255]);
        assert_eq!(pixel_at(&surface, 180, 150, 30), [20, 80, 200, 255]);
    }

    const DECO_W: u32 = 300;
    const DECO_H: u32 = 140;

    #[test]
    fn character_color_effects_preserve_intrinsic_fill_and_outline_the_alpha_boundary() {
        use crate::docs::layout::text::GlyphEffects;
        let mut ink = Pixmap::new(16, 16).unwrap();
        let mut paint = Paint::default();
        paint.set_color_rgba8(240, 30, 20, 255);
        ink.fill_rect(
            tiny_skia::Rect::from_xywh(4.0, 4.0, 8.0, 8.0).unwrap(),
            &paint,
            Transform::identity(),
            None,
        );
        let mut shadow = Surface::new(40, 40).unwrap();
        paint_color_effects(
            &ink,
            8.0,
            8.0,
            24.0,
            [0, 0, 0, 255],
            GlyphEffects {
                shadow: true,
                ..Default::default()
            },
            &mut shadow,
            None,
        );
        assert_eq!(
            pixel_at(&shadow, 40, 16, 16),
            [240, 30, 20, 255],
            "intrinsic color must survive effects"
        );
        assert!(
            pixel_at(&shadow, 40, 20, 20)[0] < 255,
            "shadow extends past original ink"
        );
        let mut outline = Surface::new(40, 40).unwrap();
        paint_color_effects(
            &ink,
            8.0,
            8.0,
            24.0,
            [0, 0, 0, 255],
            GlyphEffects {
                outline: true,
                ..Default::default()
            },
            &mut outline,
            None,
        );
        assert_eq!(
            pixel_at(&outline, 40, 16, 16),
            [255, 255, 255, 255],
            "color glyph outline must have a hollow interior"
        );
        assert!(
            pixel_at(&outline, 40, 12, 12)[0] < 80,
            "alpha boundary must remain visible"
        );
    }

    #[test]
    fn character_effects_change_ink_and_outline_keeps_a_hollow_interior() {
        use crate::docs::layout::text::GlyphEffects;
        let (plain, _) = render_decorated(Decoration::default());
        let (outline, _) = render_decorated(Decoration {
            effects: GlyphEffects {
                outline: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let opaque = |surface: &Surface| {
            surface
                .data()
                .chunks_exact(4)
                .filter(|p| p[0] < 80 && p[3] > 200)
                .count()
        };
        assert!(
            plain
                .data()
                .chunks_exact(4)
                .zip(outline.data().chunks_exact(4))
                .any(|(a, b)| a[0] < 80 && a[3] > 200 && (b[3] < 80 || b[0] > 200)),
            "outline must remove filled interior pixels (plain {}, outline {})",
            opaque(&plain),
            opaque(&outline)
        );
        let (shadow, _) = render_decorated(Decoration {
            effects: GlyphEffects {
                shadow: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let (emboss, _) = render_decorated(Decoration {
            effects: GlyphEffects {
                emboss: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let (imprint, _) = render_decorated(Decoration {
            effects: GlyphEffects {
                imprint: true,
                ..Default::default()
            },
            ..Default::default()
        });
        for surface in [&outline, &shadow, &emboss, &imprint] {
            assert_ne!(
                surface.data(),
                plain.data(),
                "the effect must reach actual glyph ink"
            );
        }
        assert_ne!(
            emboss.data(),
            imprint.data(),
            "raised and inset relief have opposite lighting"
        );
    }

    fn render_synthesized(bold: bool, oblique: bool) -> Surface {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(1, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: "Hello".into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(24),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let mut list = compose_paragraph(
            &layout,
            Point::new(Twip::from_points(6), Twip::from_points(20)),
        );
        for item in &mut list.items {
            if let PaintItem::Glyphs { run } = item {
                run.decoration.effects.synthetic_bold = bold;
                run.decoration.effects.synthetic_oblique = oblique;
            }
        }
        let mut surface = Surface::new(DECO_W, DECO_H).unwrap();
        render(
            &list,
            &mut surface,
            96.0,
            &SingleFontSource::new(ROBOTO_REGULAR),
            &NoMediaSource,
        );
        surface
    }

    #[test]
    fn synthetic_bold_adds_ink_and_synthetic_italic_leans_the_glyphs() {
        let ink = |surface: &Surface| {
            surface
                .data()
                .chunks_exact(4)
                .filter(|p| p[0] < 128 && p[3] > 128)
                .count()
        };
        let plain = render_synthesized(false, false);
        let bold = render_synthesized(true, false);
        let (plain_ink, bold_ink) = (ink(&plain), ink(&bold));
        assert!(
            bold_ink * 100 >= plain_ink * 115,
            "synthetic bold must add at least 15% ink ({plain_ink} -> {bold_ink})"
        );
        let leftmost = |surface: &Surface, rows: std::ops::Range<usize>| {
            let w = DECO_W as usize;
            rows.flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = &surface.data()[(y * w + x) * 4..(y * w + x) * 4 + 4];
                    p[0] < 128 && p[3] > 128
                })
                .map(|(x, _)| x)
                .min()
                .expect("ink in the band")
        };
        let rows: Vec<usize> = (0..DECO_H as usize)
            .filter(|&y| {
                (0..DECO_W as usize).any(|x| {
                    let i = (y * DECO_W as usize + x) * 4;
                    plain.data()[i] < 128 && plain.data()[i + 3] > 128
                })
            })
            .collect();
        let top = rows[0];
        let oblique = render_synthesized(false, true);
        let top_band = top..top + 4;
        let lean = leftmost(&oblique, top_band.clone()) as i64 - leftmost(&plain, top_band) as i64;
        assert!(
            lean >= 3,
            "synthetic italic leans the cap height right (moved {lean}px)"
        );
    }

    fn render_decorated(decoration: Decoration) -> (Surface, usize) {
        let (surface, baseline, _) = render_decorated_text("Hello", decoration);
        (surface, baseline)
    }

    fn render_decorated_text(
        text: &str,
        decoration: Decoration,
    ) -> (Surface, usize, Vec<(usize, usize)>) {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(1, 1).unwrap();
        let origin = Point::new(Twip::from_points(6), Twip::from_points(20));
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: text.into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(24),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration,
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let baseline_twips = origin.y + layout.lines[0].runs[0].origin.y;
        let baseline_px = baseline_twips.to_device_px(96.0).round() as usize;
        let list = compose_paragraph(&layout, origin);
        let whitespace_spans = list
            .items
            .iter()
            .filter_map(|item| match item {
                PaintItem::Glyphs { run } => Some(run),
                _ => None,
            })
            .flat_map(|run| {
                let mut cursor = run.origin.x.to_device_px(96.0);
                run.glyphs.iter().filter_map(move |glyph| {
                    let start = cursor;
                    cursor += glyph.advance.to_device_px(96.0);
                    glyph.is_whitespace.then_some((
                        start.ceil().max(0.0) as usize,
                        cursor.floor().max(0.0) as usize,
                    ))
                })
            })
            .filter(|(start, end)| end > start)
            .collect();
        let mut surface = Surface::new(DECO_W, DECO_H).unwrap();
        render(
            &list,
            &mut surface,
            96.0,
            &SingleFontSource::new(ROBOTO_REGULAR),
            &NoMediaSource,
        );
        (surface, baseline_px, whitespace_spans)
    }

    fn band_dark(surface: &Surface, y0: usize, y1: usize) -> usize {
        let mut count = 0;
        for y in y0..y1 {
            for x in 0..DECO_W as usize {
                let i = (y * DECO_W as usize + x) * 4;
                let px = &surface.data()[i..i + 4];
                if px[0] < 200 || px[1] < 200 || px[2] < 200 {
                    count += 1;
                }
            }
        }
        count
    }

    fn max_row_dark(surface: &Surface, y0: usize, y1: usize) -> usize {
        (y0..y1)
            .map(|y| band_dark(surface, y, y + 1))
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn underline_draws_a_line_below_the_baseline() {
        let (plain, baseline) = render_decorated(Decoration::default());
        let (underlined, _) = render_decorated(Decoration {
            underline: true,
            strikethrough: false,
            double_strike: false,
            underline_color: None,
            underline_style: crate::docs::model::v1::UnderlineStyle::Single,
            ..Decoration::default()
        });
        let plain_below = band_dark(&plain, baseline + 2, baseline + 10);
        let under_below = band_dark(&underlined, baseline + 2, baseline + 10);
        assert_eq!(
            plain_below, 0,
            "a plain run paints nothing below the baseline"
        );
        assert!(
            under_below > 20,
            "the underline paints a line below the baseline (got {under_below} px)"
        );
    }

    #[test]
    fn strikethrough_draws_a_line_through_the_middle() {
        let (plain, baseline) = render_decorated(Decoration::default());
        let (struck, _) = render_decorated(Decoration {
            underline: false,
            strikethrough: true,
            double_strike: false,
            underline_color: None,
            underline_style: crate::docs::model::v1::UnderlineStyle::Single,
            ..Decoration::default()
        });
        let (y0, y1) = (baseline.saturating_sub(20), baseline);
        let plain_row = max_row_dark(&plain, y0, y1);
        let struck_row = max_row_dark(&struck, y0, y1);
        assert!(
            struck_row > plain_row + 30,
            "strikethrough makes one dense horizontal row (struck {struck_row} vs plain {plain_row})"
        );
        assert!(
            dark_pixel_count(&struck) > dark_pixel_count(&plain),
            "the strike adds net ink over the plain glyphs"
        );
    }

    #[test]
    fn double_strike_draws_two_lines_more_ink_than_a_single_strike() {
        let (single, _) = render_decorated(Decoration {
            underline: false,
            strikethrough: true,
            double_strike: false,
            underline_color: None,
            underline_style: crate::docs::model::v1::UnderlineStyle::Single,
            ..Decoration::default()
        });
        let (double, _) = render_decorated(Decoration {
            underline: false,
            strikethrough: false,
            double_strike: true,
            underline_color: None,
            underline_style: crate::docs::model::v1::UnderlineStyle::Single,
            ..Decoration::default()
        });
        assert!(
            dark_pixel_count(&double) > dark_pixel_count(&single),
            "double strike ({}) lays down more ink than a single strike ({})",
            dark_pixel_count(&double),
            dark_pixel_count(&single),
        );
    }

    #[test]
    fn a_double_underline_draws_more_ink_than_a_single_underline() {
        use crate::docs::layout::text::Decoration;
        let single = render_decorated(Decoration {
            underline: true,
            ..Decoration::default()
        })
        .0;
        let double = render_decorated(Decoration {
            underline: true,
            underline_style: crate::docs::model::v1::UnderlineStyle::Double,
            ..Decoration::default()
        })
        .0;
        assert!(
            dark_pixel_count(&double) > dark_pixel_count(&single),
            "the double underline ({}) lays down more ink than a single ({})",
            dark_pixel_count(&double),
            dark_pixel_count(&single),
        );
    }

    #[test]
    fn a_wavy_underline_spreads_ink_above_and_below_the_flat_line() {
        use crate::docs::layout::text::Decoration;
        let (single, baseline) = render_decorated(Decoration {
            underline: true,
            underline_style: crate::docs::model::v1::UnderlineStyle::Single,
            ..Decoration::default()
        });
        let (wavy, _) = render_decorated(Decoration {
            underline: true,
            underline_style: crate::docs::model::v1::UnderlineStyle::Wavy,
            ..Decoration::default()
        });
        let center = (baseline + 1..baseline + 20)
            .max_by_key(|&y| band_dark(&single, y, y + 1))
            .expect("a densest underline row");
        let wings = |s: &Surface| -> usize {
            band_dark(s, center.saturating_sub(4), center.saturating_sub(1))
                + band_dark(s, center + 2, center + 5)
        };
        let single_wings = wings(&single);
        let wavy_wings = wings(&wavy);
        assert!(
            wavy_wings > single_wings + 15,
            "the wavy underline spreads ink into the rows above/below the flat \
             line's center (wavy {wavy_wings} vs flat {single_wings})"
        );
        assert!(
            band_dark(&wavy, baseline + 1, baseline + 20) > 20,
            "the wavy underline still paints a visible line below the baseline"
        );
    }

    #[test]
    fn words_only_underline_leaves_the_shaped_space_advance_unpainted() {
        use crate::docs::model::v1::UnderlineStyle;

        let single_decoration = Decoration {
            underline: true,
            underline_style: UnderlineStyle::Single,
            ..Decoration::default()
        };
        let words_decoration = Decoration {
            underline: true,
            underline_style: UnderlineStyle::Words,
            ..Decoration::default()
        };
        let (single, baseline, _) = render_decorated_text("Hello world", single_decoration);
        let (words, _, gaps) = render_decorated_text("Hello world", words_decoration);
        let &(gap_start, gap_end) = gaps
            .iter()
            .max_by_key(|(start, end)| end - start)
            .expect("the shaper reports the source space span");
        let gap_x = gap_start + (gap_end - gap_start) / 2;
        let underline_y = (baseline + 1..baseline + 20)
            .max_by_key(|&y| band_dark(&single, y, y + 1))
            .expect("a densest underline row");

        let single_gap = pixel_at(&single, DECO_W as usize, gap_x, underline_y);
        let words_gap = pixel_at(&words, DECO_W as usize, gap_x, underline_y);
        assert!(
            single_gap[0] < 80 && single_gap[1] < 80 && single_gap[2] < 80,
            "a single underline paints through the space: {single_gap:?}"
        );
        assert!(
            words_gap[0] > 240 && words_gap[1] > 240 && words_gap[2] > 240,
            "words-only underline leaves the shaped space white: {words_gap:?}"
        );
        assert!(
            band_dark(&words, baseline + 1, baseline + 20) > 20,
            "the two surrounding words remain visibly underlined"
        );
    }

    #[test]
    fn a_plain_run_draws_no_decoration_line() {
        let (plain, baseline) = render_decorated(Decoration::default());
        assert_eq!(
            band_dark(&plain, baseline + 2, baseline + 12),
            0,
            "a plain run has no underline"
        );
    }

    fn solid_image(w: u32, h: u32, rgba: [u8; 4], format: image::ImageFormat) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        for pixel in img.pixels_mut() {
            *pixel = image::Rgba(rgba);
        }
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, format)
            .unwrap();
        buf.into_inner()
    }

    fn pixel_at(surface: &Surface, w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * w + x) * 4;
        let d = &surface.data()[i..i + 4];
        [d[0], d[1], d[2], d[3]]
    }

    fn render_one_image(media_bytes: Vec<u8>) -> Surface {
        use crate::docs::layout::units::Size;
        let mut media = MapMediaSource::new();
        media.insert("pic", media_bytes);
        let rect = Rect::new(
            Point::new(Twip(10), Twip(10)),
            Size::new(Twip(20), Twip(20)),
        );
        let mut list = DisplayList::new();
        list.push(PaintItem::Image {
            opacity: None,
            media: "pic".to_owned(),
            rect,
            crop: None,
            transform: None,
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(&list, &mut surface, 1440.0, &BundledFontSource, &media);
        surface
    }

    fn render_one_image_cropped(media_bytes: Vec<u8>, crop: Option<CropRect>) -> Surface {
        use crate::docs::layout::units::Size;
        let mut media = MapMediaSource::new();
        media.insert("pic", media_bytes);
        let rect = Rect::new(
            Point::new(Twip(10), Twip(10)),
            Size::new(Twip(20), Twip(20)),
        );
        let mut list = DisplayList::new();
        list.push(PaintItem::Image {
            opacity: None,
            media: "pic".to_owned(),
            rect,
            crop,
            transform: None,
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(&list, &mut surface, 1440.0, &BundledFontSource, &media);
        surface
    }

    fn render_one_image_at_opacity(media_bytes: Vec<u8>, opacity: Option<u32>) -> Surface {
        use crate::docs::layout::units::Size;
        let mut media = MapMediaSource::new();
        media.insert("pic", media_bytes);
        let rect = Rect::new(
            Point::new(Twip(10), Twip(10)),
            Size::new(Twip(20), Twip(20)),
        );
        let mut list = DisplayList::new();
        list.push(PaintItem::Rect {
            rect: Rect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(50), Twip(50))),
            fill: Some(DisplayColor::WHITE),
            stroke: None,
        });
        list.push(PaintItem::Image {
            media: "pic".to_owned(),
            rect,
            crop: None,
            transform: None,
            opacity,
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(&list, &mut surface, 1440.0, &BundledFontSource, &media);
        surface
    }

    #[test]
    fn a_picture_with_an_alpha_paints_lighter_than_an_opaque_one() {
        let black = solid_image(4, 4, [0, 0, 0, 255], image::ImageFormat::Png);
        let opaque = render_one_image_at_opacity(black.clone(), None);
        let faint = render_one_image_at_opacity(black, Some(20_000));

        let opaque_px = pixel_at(&opaque, 50, 25, 25);
        let faint_px = pixel_at(&faint, 50, 25, 25);
        assert!(
            opaque_px[0] < 32,
            "the control must be a solid black picture: {opaque_px:?}",
        );
        assert!(
            faint_px[0] > opaque_px[0] + 64,
            "a 20% picture must paint far lighter over white than an opaque one \
             (opaque {opaque_px:?}, 20% {faint_px:?})",
        );
        assert!(
            faint_px[0] < 250,
            "a 20% picture must still be drawn, not skipped: {faint_px:?}",
        );
    }

    #[test]
    fn a_fully_opaque_alpha_renders_as_no_alpha() {
        let black = solid_image(4, 4, [0, 0, 0, 255], image::ImageFormat::Png);
        let absent = render_one_image_at_opacity(black.clone(), None);
        let explicit = render_one_image_at_opacity(black, Some(100_000));
        assert_eq!(absent.data(), explicit.data());
    }

    fn split_image(w: u32, h: u32, left: [u8; 4], right: [u8; 4]) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, h);
        for (x, _y, pixel) in img.enumerate_pixels_mut() {
            *pixel = image::Rgba(if x < w / 2 { left } else { right });
        }
        let mut buf = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn a_crop_selects_only_the_visible_source_region() {
        let red = [220, 30, 30, 255];
        let blue = [30, 30, 220, 255];
        let bytes = split_image(16, 16, red, blue);

        let cropped = render_one_image_cropped(
            bytes.clone(),
            Some(CropRect {
                left: CROP_FULL / 2,
                top: 0,
                right: 0,
                bottom: 0,
            }),
        );
        let left_px = pixel_at(&cropped, 50, 13, 20);
        let right_px = pixel_at(&cropped, 50, 27, 20);
        assert!(
            left_px[2] > 150 && left_px[0] < 120,
            "the cropped box shows the blue right half at its left edge (got {left_px:?})"
        );
        assert!(
            right_px[2] > 150 && right_px[0] < 120,
            "and blue across to its right edge (got {right_px:?})"
        );

        let plain = render_one_image_cropped(bytes, None);
        let plain_left = pixel_at(&plain, 50, 13, 20);
        assert!(
            plain_left[0] > 150 && plain_left[2] < 120,
            "uncropped, the box's left edge shows the red left half (got {plain_left:?})"
        );
    }

    #[test]
    fn a_png_image_decodes_and_blits_pixels_into_its_rect() {
        let bytes = solid_image(8, 8, [210, 40, 40, 255], image::ImageFormat::Png);
        let surface = render_one_image(bytes);
        let inside = pixel_at(&surface, 50, 20, 20);
        assert!(
            inside[0] > 150 && inside[1] < 120 && inside[2] < 120,
            "the PNG's red ink lands inside the box (got {inside:?})"
        );
        assert_eq!(
            pixel_at(&surface, 50, 2, 2),
            [255, 255, 255, 255],
            "outside the image box stays background white"
        );
    }

    #[test]
    fn a_jpeg_image_decodes_and_blits_pixels_into_its_rect() {
        let bytes = solid_image(16, 16, [200, 30, 30, 255], image::ImageFormat::Jpeg);
        let surface = render_one_image(bytes);
        let inside = pixel_at(&surface, 50, 20, 20);
        assert!(
            inside[0] > 130 && inside[0] > inside[2] + 40,
            "the JPEG's red ink lands inside the box (got {inside:?})"
        );
        assert_eq!(
            pixel_at(&surface, 50, 2, 2),
            [255, 255, 255, 255],
            "outside the image box stays background white"
        );
    }

    #[test]
    fn gif_bmp_tiff_images_decode_and_blit_pixels_into_their_rect() {
        for format in [
            image::ImageFormat::Gif,
            image::ImageFormat::Bmp,
            image::ImageFormat::Tiff,
        ] {
            let bytes = solid_image(8, 8, [210, 40, 40, 255], format);
            assert!(
                decode_to_pixmap(&bytes).is_some(),
                "{format:?} decodes to a pixmap"
            );
            let surface = render_one_image(bytes);
            let inside = pixel_at(&surface, 50, 20, 20);
            assert!(
                inside[0] > 150 && inside[0] > inside[2] + 40,
                "the {format:?} red ink lands inside the box (got {inside:?})"
            );
            assert_eq!(
                pixel_at(&surface, 50, 2, 2),
                [255, 255, 255, 255],
                "outside the {format:?} image box stays background white"
            );
        }
    }

    #[test]
    fn a_webp_image_decodes_and_blits_pixels_into_its_rect() {
        let bytes = solid_image(8, 8, [210, 40, 40, 255], image::ImageFormat::WebP);
        assert!(
            decode_to_pixmap(&bytes).is_some(),
            "WEBP decodes to a pixmap"
        );
        let surface = render_one_image(bytes);
        let inside = pixel_at(&surface, 50, 20, 20);
        assert!(
            inside[0] > 150 && inside[0] > inside[2] + 40,
            "the WEBP red ink lands inside the box (got {inside:?})"
        );
        assert_eq!(
            pixel_at(&surface, 50, 2, 2),
            [255, 255, 255, 255],
            "outside the WEBP image box stays background white"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_svg_image_rasterizes_and_blits_pixels_into_its_rect() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(210,40,40)"/></svg>"#;
        assert!(
            decode_to_pixmap(svg).is_none(),
            "the raster decoder does not handle a vector SVG"
        );
        assert!(
            rasterize_svg(svg, 20, 20).is_some(),
            "the SVG rasterizes to a pixmap"
        );
        let surface = render_one_image(svg.to_vec());
        let inside = pixel_at(&surface, 50, 20, 20);
        assert!(
            inside[0] > 150 && inside[1] < 120 && inside[2] < 120,
            "the SVG's red ink lands inside the box (got {inside:?})"
        );
        assert_eq!(
            pixel_at(&surface, 50, 2, 2),
            [255, 255, 255, 255],
            "outside the SVG image box stays background white"
        );
    }

    #[test]
    fn an_image_over_the_dimension_limit_is_rejected_before_decode_and_placeholdered() {
        let bytes = solid_image(32_769, 1, [200, 30, 30, 255], image::ImageFormat::Png);
        let surface = render_one_image(bytes);
        assert!(
            dark_pixel_count(&surface) > 0,
            "an image over the 32,768-pixel decode limit is rejected but still \
             placeholdered, not silently blank"
        );
    }

    #[test]
    fn decoded_image_dimension_and_pixel_boundaries_are_enforced() {
        assert!(image_dimensions_within_limits(32_768, 1));
        assert!(image_dimensions_within_limits(10_000, 10_000));
        assert!(!image_dimensions_within_limits(32_769, 1));
        assert!(!image_dimensions_within_limits(10_001, 10_000));
        assert!(!image_dimensions_within_limits(0, 1));
    }

    #[test]
    fn unknown_media_renders_nothing_and_does_not_panic() {
        use crate::docs::layout::units::Size;
        let rect = Rect::new(
            Point::new(Twip(10), Twip(10)),
            Size::new(Twip(20), Twip(20)),
        );
        let mut list = DisplayList::new();
        list.push(PaintItem::Image {
            opacity: None,
            media: "missing".to_owned(),
            rect,
            crop: None,
            transform: None,
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(
            &list,
            &mut surface,
            1440.0,
            &BundledFontSource,
            &NoMediaSource,
        );
        assert_eq!(
            dark_pixel_count(&surface),
            0,
            "unknown media (no bytes at all) paints nothing"
        );
    }

    #[test]
    fn undecodable_media_with_bytes_present_paints_a_visible_placeholder() {
        use crate::docs::layout::units::Size;
        let rect = Rect::new(
            Point::new(Twip(10), Twip(10)),
            Size::new(Twip(20), Twip(20)),
        );
        let mut media = MapMediaSource::new();
        media.insert("junk", vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let mut list = DisplayList::new();
        list.push(PaintItem::Image {
            opacity: None,
            media: "junk".to_owned(),
            rect,
            crop: None,
            transform: None,
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(&list, &mut surface, 1440.0, &BundledFontSource, &media);

        assert!(
            dark_pixel_count(&surface) > 0,
            "undecodable-but-present media paints a visible placeholder, not nothing"
        );
        let center = pixel_at(&surface, 50, 20, 20);
        assert!(
            center[0] < 220 && center[1] < 220 && center[2] < 220,
            "the placeholder's diagonal cross lands on the box center (got {center:?})"
        );
        assert_eq!(
            pixel_at(&surface, 50, 2, 2),
            [255, 255, 255, 255],
            "the placeholder stays within the image's own rect"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn cjk_renders_real_ink_with_system_fonts() {
        let shaper = ParleyShaper::new();
        let node = NodeId::from_parts(1, 1).unwrap();
        let layout = shaper.shape_paragraph(
            &[StyledRun {
                text: "中文字".into(),
                requested_family: None,
                requested_family_kind: None,
                font: FontId(0),
                size: Twip::from_points(32),
                character_scale_percent: 100,
                bold: false,
                italic: false,
                letter_spacing: Twip::ZERO,
                color: [0, 0, 0, 255],
                decoration: Decoration::default(),
                highlight: None,
                shading: None,
                baseline_shift: Twip::ZERO,
            }],
            LineConstraints {
                max_width: Twip::from_points(500),
                ..LineConstraints::default()
            },
            ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0)),
        );
        let covered = layout.lines[0]
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .any(|g| g.id != 0);
        if !covered {
            return;
        }
        let list = compose_paragraph(
            &layout,
            Point::new(Twip::from_points(6), Twip::from_points(32)),
        );
        let fonts = RegistryFontSource::new(&shaper.registry());
        let mut surface = Surface::new(240, 90).unwrap();
        render(&list, &mut surface, 96.0, &fonts, &NoMediaSource);
        assert!(
            dark_pixel_count(&surface) > 100,
            "the OS fallback face rasterizes real CJK ink (not blank / not tofu)"
        );
    }

    use crate::docs::layout::display::ShapeTransform;
    use crate::docs::layout::display::{
        Color as ShapeColor, Fill as DisplayFill, Gradient, GradientKind, GradientStop,
        ShapeGeometry, ShapeOutline,
    };
    use crate::docs::layout::units::{Rect as UnitRect, Size};
    use crate::docs::model::v1::{DashStyle, LineEnd, LineEndKind};

    fn shape_surface(list: &DisplayList, w: u32, h: u32) -> Surface {
        let mut surface = Surface::new(w, h).unwrap();
        render(
            list,
            &mut surface,
            1440.0,
            &SingleFontSource::new(ROBOTO_REGULAR),
            &NoMediaSource,
        );
        surface
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_rotated_shape_paints_at_its_rotated_bounds() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Rect {
                rect: UnitRect::new(Point::new(Twip(30), Twip(10)), Size::new(Twip(40), Twip(8))),
            },
            fill: Some(DisplayFill::Solid(ShapeColor::rgb(220, 30, 30))),
            stroke: None,
            head_end: None,
            tail_end: None,
            transform: Some(ShapeTransform {
                rotation: 90 * 60_000,
                flip_h: false,
                flip_v: false,
                center: Point::new(Twip(50), Twip(14)),
            }),
        });
        let surface = shape_surface(&list, 100, 60);
        let inside_rotated = pixel_at(&surface, 100, 50, 30);
        assert!(
            inside_rotated[0] > 150 && inside_rotated[1] < 120 && inside_rotated[2] < 120,
            "the rotated bar paints red where only a 90°-rotated rect reaches (got {inside_rotated:?})"
        );
        let was_unrotated = pixel_at(&surface, 100, 30, 14);
        assert!(
            was_unrotated[0] > 200 && was_unrotated[1] > 200 && was_unrotated[2] > 200,
            "the unrotated footprint is now empty background (got {was_unrotated:?})"
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_horizontally_flipped_image_swaps_left_and_right() {
        let red = [220, 30, 30, 255];
        let blue = [30, 30, 220, 255];
        let bytes = split_image(16, 16, red, blue);
        let mut media = MapMediaSource::new();
        media.insert("pic", bytes);
        let mut list = DisplayList::new();
        list.push(PaintItem::Image {
            opacity: None,
            media: "pic".to_owned(),
            rect: Rect::new(
                Point::new(Twip(10), Twip(10)),
                Size::new(Twip(20), Twip(20)),
            ),
            crop: None,
            transform: Some(ShapeTransform {
                rotation: 0,
                flip_h: true,
                flip_v: false,
                center: Point::new(Twip(20), Twip(20)),
            }),
        });
        let mut surface = Surface::new(50, 50).unwrap();
        render(&list, &mut surface, 1440.0, &BundledFontSource, &media);
        let left_px = pixel_at(&surface, 50, 13, 20);
        let right_px = pixel_at(&surface, 50, 27, 20);
        assert!(
            left_px[2] > 150 && left_px[0] < 120,
            "flipH shows the blue (originally right) half at the box's left edge (got {left_px:?})"
        );
        assert!(
            right_px[0] > 150 && right_px[2] < 120,
            "and the red (originally left) half at the box's right edge (got {right_px:?})"
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn linear_gradient_fill_ramps_from_start_to_end_color() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Rect {
                rect: UnitRect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(100), Twip(20))),
            },
            fill: Some(DisplayFill::Gradient(Gradient {
                stops: vec![
                    GradientStop {
                        position: 0.0,
                        color: ShapeColor::rgb(255, 0, 0),
                    },
                    GradientStop {
                        position: 1.0,
                        color: ShapeColor::rgb(0, 0, 255),
                    },
                ],
                kind: GradientKind::Linear { angle_deg: 0.0 },
            })),
            stroke: None,
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 100, 20);

        let left = pixel_at(&surface, 100, 4, 10);
        let right = pixel_at(&surface, 100, 95, 10);
        assert!(
            left[0] > 150 && left[2] < 100,
            "the gradient start is red (got {left:?})"
        );
        assert!(
            right[2] > 150 && right[0] < 100,
            "the gradient end is blue (got {right:?})"
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn radial_gradient_fill_differs_center_from_edge() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Rect {
                rect: UnitRect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(60), Twip(60))),
            },
            fill: Some(DisplayFill::Gradient(Gradient {
                stops: vec![
                    GradientStop {
                        position: 0.0,
                        color: ShapeColor::rgb(255, 0, 0),
                    },
                    GradientStop {
                        position: 1.0,
                        color: ShapeColor::rgb(0, 0, 255),
                    },
                ],
                kind: GradientKind::Radial,
            })),
            stroke: None,
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 60, 60);

        let center = pixel_at(&surface, 60, 30, 30);
        let edge = pixel_at(&surface, 60, 30, 2);
        assert!(center[0] > 150, "the radial center is red (got {center:?})");
        assert!(edge[2] > 150, "the radial edge is blue (got {edge:?})");
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn dashed_outline_leaves_gaps_a_solid_one_does_not() {
        let line = |dash| {
            let mut list = DisplayList::new();
            list.push(PaintItem::Shape {
                geometry: ShapeGeometry::Line {
                    from: Point::new(Twip(0), Twip(10)),
                    to: Point::new(Twip(100), Twip(10)),
                },
                fill: None,
                stroke: Some(ShapeOutline {
                    color: ShapeColor::BLACK,
                    width: 2.0,
                    dash,
                }),
                head_end: None,
                tail_end: None,
                transform: None,
            });
            shape_surface(&list, 100, 20)
        };
        let dashed = line(DashStyle::Dash);
        let solid = line(DashStyle::Solid);

        assert!(
            pixel_at(&dashed, 100, 3, 10)[0] < 100,
            "the first dash is painted"
        );
        assert!(
            pixel_at(&dashed, 100, 11, 10)[0] > 200,
            "the first gap is blank"
        );
        assert!(
            pixel_at(&solid, 100, 11, 10)[0] < 100,
            "a solid stroke paints the same span with no gap"
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_cubic_bezier_bends_away_from_its_chord() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Path {
                commands: vec![
                    PathCommand::MoveTo {
                        point: Point::new(Twip(10), Twip(50)),
                    },
                    PathCommand::CubicTo {
                        control1: Point::new(Twip(10), Twip(10)),
                        control2: Point::new(Twip(90), Twip(10)),
                        point: Point::new(Twip(90), Twip(50)),
                    },
                ],
                closed: false,
                fill_rule: crate::docs::model::v1::FillRule::NonZero,
            },
            fill: None,
            stroke: Some(ShapeOutline {
                color: ShapeColor::BLACK,
                width: 3.0,
                dash: DashStyle::Solid,
            }),
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 100, 60);
        assert!(
            pixel_at(&surface, 100, 50, 20)[0] < 100,
            "the curve must be stroked at its apex (50,20) (got {:?})",
            pixel_at(&surface, 100, 50, 20)
        );
        assert!(
            pixel_at(&surface, 100, 50, 50)[0] > 200,
            "the chord the curve does NOT follow must stay blank (got {:?})",
            pixel_at(&surface, 100, 50, 50)
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_quadratic_bezier_bends_to_its_own_midpoint() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Path {
                commands: vec![
                    PathCommand::MoveTo {
                        point: Point::new(Twip(10), Twip(50)),
                    },
                    PathCommand::QuadTo {
                        control: Point::new(Twip(50), Twip(10)),
                        point: Point::new(Twip(90), Twip(50)),
                    },
                ],
                closed: false,
                fill_rule: crate::docs::model::v1::FillRule::NonZero,
            },
            fill: None,
            stroke: Some(ShapeOutline {
                color: ShapeColor::BLACK,
                width: 3.0,
                dash: DashStyle::Solid,
            }),
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 100, 60);
        assert!(
            pixel_at(&surface, 100, 50, 30)[0] < 100,
            "the quadratic must be stroked at (50,30) (got {:?})",
            pixel_at(&surface, 100, 50, 30)
        );
        assert!(
            pixel_at(&surface, 100, 50, 50)[0] > 200,
            "its chord must stay blank (got {:?})",
            pixel_at(&surface, 100, 50, 50)
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn an_open_path_strokes_its_segments_and_leaves_the_rest_of_the_box_blank() {
        let polyline = |closed| {
            let mut list = DisplayList::new();
            list.push(PaintItem::Shape {
                geometry: ShapeGeometry::Path {
                    commands: vec![
                        PathCommand::MoveTo {
                            point: Point::new(Twip(10), Twip(10)),
                        },
                        PathCommand::LineTo {
                            point: Point::new(Twip(90), Twip(10)),
                        },
                        PathCommand::LineTo {
                            point: Point::new(Twip(90), Twip(50)),
                        },
                    ],
                    closed,
                    fill_rule: crate::docs::model::v1::FillRule::NonZero,
                },
                fill: None,
                stroke: Some(ShapeOutline {
                    color: ShapeColor::BLACK,
                    width: 2.0,
                    dash: DashStyle::Solid,
                }),
                head_end: None,
                tail_end: None,
                transform: None,
            });
            shape_surface(&list, 100, 60)
        };
        let open = polyline(false);

        assert!(
            pixel_at(&open, 100, 50, 10)[0] < 100,
            "the moveTo -> lnTo segment is stroked (got {:?})",
            pixel_at(&open, 100, 50, 10)
        );
        assert!(
            pixel_at(&open, 100, 90, 30)[0] < 100,
            "the second segment is stroked"
        );
        for (x, y, edge) in [(10, 30, "left"), (50, 50, "bottom")] {
            assert!(
                pixel_at(&open, 100, x, y)[0] > 200,
                "the unvisited {edge} edge of the box stays blank (got {:?})",
                pixel_at(&open, 100, x, y)
            );
        }

        let closed = polyline(true);
        assert!(
            pixel_at(&closed, 100, 50, 30)[0] < 100,
            "a closed path strokes the closing edge (got {:?})",
            pixel_at(&closed, 100, 50, 30)
        );
        assert!(
            pixel_at(&open, 100, 50, 30)[0] > 200,
            "and the open one does not (got {:?})",
            pixel_at(&open, 100, 50, 30)
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_two_point_open_path_is_not_dropped_as_a_degenerate_polygon() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Path {
                commands: vec![
                    PathCommand::MoveTo {
                        point: Point::new(Twip(5), Twip(10)),
                    },
                    PathCommand::LineTo {
                        point: Point::new(Twip(95), Twip(10)),
                    },
                ],
                closed: false,
                fill_rule: crate::docs::model::v1::FillRule::NonZero,
            },
            fill: None,
            stroke: Some(ShapeOutline {
                color: ShapeColor::BLACK,
                width: 2.0,
                dash: DashStyle::Solid,
            }),
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 100, 20);
        assert!(
            pixel_at(&surface, 100, 50, 10)[0] < 100,
            "the two-point rule is painted (got {:?})",
            pixel_at(&surface, 100, 50, 10)
        );
    }

    fn black_outline() -> ShapeOutline {
        ShapeOutline {
            color: ShapeColor::BLACK,
            width: 2.0,
            dash: DashStyle::Solid,
        }
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn a_mid_path_close_restarts_the_next_segment_at_the_subpath_start() {
        let at = |x, y| Point::new(Twip(x), Twip(y));
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Path {
                commands: vec![
                    PathCommand::MoveTo { point: at(10, 10) },
                    PathCommand::LineTo { point: at(90, 10) },
                    PathCommand::LineTo { point: at(90, 50) },
                    PathCommand::Close,
                    PathCommand::LineTo { point: at(10, 50) },
                ],
                closed: false,
                fill_rule: crate::docs::model::v1::FillRule::NonZero,
            },
            fill: None,
            stroke: Some(black_outline()),
            head_end: None,
            tail_end: None,
            transform: None,
        });
        let surface = shape_surface(&list, 100, 60);
        assert!(
            pixel_at(&surface, 100, 50, 30)[0] < 100,
            "the close strokes the diagonal back to the start (got {:?})",
            pixel_at(&surface, 100, 50, 30)
        );
        assert!(
            pixel_at(&surface, 100, 10, 30)[0] < 100,
            "the next line starts at the subpath start: the left edge (got {:?})",
            pixel_at(&surface, 100, 10, 30)
        );
        assert!(
            pixel_at(&surface, 100, 50, 50)[0] > 200,
            "and not from where the pen was before the close (got {:?})",
            pixel_at(&surface, 100, 50, 50)
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn an_open_path_draws_its_tail_arrowhead_along_its_arriving_tangent() {
        let at = |x, y| Point::new(Twip(x), Twip(y));
        let curve = |tail_end| {
            let mut list = DisplayList::new();
            list.push(PaintItem::Shape {
                geometry: ShapeGeometry::Path {
                    commands: vec![
                        PathCommand::MoveTo { point: at(10, 50) },
                        PathCommand::CubicTo {
                            control1: at(30, 50),
                            control2: at(60, 30),
                            point: at(80, 30),
                        },
                    ],
                    closed: false,
                    fill_rule: crate::docs::model::v1::FillRule::NonZero,
                },
                fill: None,
                stroke: Some(black_outline()),
                head_end: None,
                tail_end,
                transform: None,
            });
            shape_surface(&list, 100, 60)
        };
        let arrow = curve(Some(LineEnd {
            kind: LineEndKind::Triangle,
            width: None,
            length: None,
        }));
        assert!(
            pixel_at(&arrow, 100, 75, 28)[0] < 100,
            "the arrowhead spreads above the arriving stroke (got {:?})",
            pixel_at(&arrow, 100, 75, 28)
        );
        let plain = curve(None);
        assert!(
            pixel_at(&plain, 100, 75, 28)[0] > 200,
            "and the stroke alone does not reach there (got {:?})",
            pixel_at(&plain, 100, 75, 28)
        );
    }

    #[test]
    #[cfg_attr(target_os = "windows", ignore)]
    fn arrowhead_paints_beyond_the_thin_line_at_the_endpoint() {
        let mut list = DisplayList::new();
        list.push(PaintItem::Shape {
            geometry: ShapeGeometry::Line {
                from: Point::new(Twip(10), Twip(30)),
                to: Point::new(Twip(90), Twip(30)),
            },
            fill: None,
            stroke: Some(ShapeOutline {
                color: ShapeColor::BLACK,
                width: 2.0,
                dash: DashStyle::Solid,
            }),
            head_end: None,
            tail_end: Some(LineEnd {
                kind: LineEndKind::Triangle,
                width: Some(crate::docs::model::v1::LineEndSize::Large),
                length: Some(crate::docs::model::v1::LineEndSize::Large),
            }),
            transform: None,
        });
        let surface = shape_surface(&list, 100, 60);

        assert!(
            pixel_at(&surface, 100, 85, 28)[0] < 100,
            "the arrowhead fills beyond the line thickness (got {:?})",
            pixel_at(&surface, 100, 85, 28)
        );
        assert!(
            pixel_at(&surface, 100, 85, 18)[0] > 200,
            "outside the arrowhead stays blank"
        );
    }

    #[test]
    fn a_bitmap_colour_glyph_is_positioned_at_the_pen_not_scaled_toward_the_origin() {
        let pen_x = 200.0_f32;
        let baseline_y = 300.0_f32;
        let strike_scale = 15.0 / 109.0;

        let transform = bitmap_glyph_transform(pen_x, baseline_y, strike_scale, strike_scale);
        let mut corner = [tiny_skia::Point::from_xy(0.0, 0.0)];
        transform.map_points(&mut corner);

        assert!(
            (corner[0].x - pen_x).abs() < 0.01 && (corner[0].y - baseline_y).abs() < 0.01,
            "the glyph's top-left must land at the pen ({pen_x}, {baseline_y}), got {:?}",
            corner[0]
        );

        let mut extent = [tiny_skia::Point::from_xy(109.0, 109.0)];
        transform.map_points(&mut extent);
        assert!(
            (extent[0].x - pen_x - 15.0).abs() < 0.5,
            "the strike is scaled to the run size, got width {}",
            extent[0].x - pen_x
        );
    }

    #[test]
    fn a_zero_thickness_dashed_underline_terminates() {
        use crate::docs::model::v1::UnderlineStyle;

        for style in [
            UnderlineStyle::Dashed,
            UnderlineStyle::Dotted,
            UnderlineStyle::DotDash,
        ] {
            for thickness in [0.0_f32, -3.0, f32::NAN] {
                let mut surface = Surface::new(200, 40).unwrap();
                draw_underline(
                    &mut surface,
                    None,
                    0.0,
                    20.0,
                    180.0,
                    thickness,
                    [0, 0, 0, 255],
                    style,
                    &[],
                    96.0,
                );
            }
        }
    }
}
