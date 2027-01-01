use crate::fonts::faces as fonts;
mod images;
pub mod pdf;
mod tile;

pub use crate::fonts::cjk;

pub use tile::render_tile_png;

pub use crate::fonts::faces::{Resolved, TextFaces, register_face, registered_count, script_of};
#[cfg(feature = "shaping")]
use crate::fonts::shape;
pub use images::{
    ImageReport, ImageSource, MAX_IMAGE_PIXELS, NoImages, UndrawnImage, UndrawnReason,
};

use crate::sheets::layout::visible_range;
use crate::sheets::layout::{
    Align, BorderLine, DisplayList, GridGeometry, PaintItem, Pane, Point as LayoutPoint,
    Rect as LayoutRect, Viewport,
};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use tiny_skia::{
    Color, FillRule, FilterQuality, Mask, Paint, PathBuilder, Pattern, Pixmap, Rect, SpreadMode,
    Stroke, Transform,
};

fn default_border() -> Color {
    Color::BLACK
}

#[derive(Debug)]
#[non_exhaustive]
pub enum RenderError {
    InvalidSize { width: u32, height: u32 },
    Encode,
}

impl RenderError {
    pub fn code(&self) -> &'static str {
        "SHEETS-RND-0001"
    }
}

impl core::fmt::Display for RenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RenderError::InvalidSize { width, height } => {
                write!(f, "[{}] invalid surface size {width}x{height}", self.code())
            }
            RenderError::Encode => write!(f, "[{}] PNG encoding failed", self.code()),
        }
    }
}

impl std::error::Error for RenderError {}

fn twips_to_px(twips: i64, dpi: u32) -> f32 {
    twips as f32 * dpi as f32 / 1440.0
}

fn to_screen(rect: &LayoutRect, viewport: &Viewport, dpi: u32) -> Option<Rect> {
    Rect::from_xywh(
        twips_to_px(rect.x - viewport.x, dpi),
        twips_to_px(rect.y - viewport.y, dpi),
        twips_to_px(rect.w, dpi),
        twips_to_px(rect.h, dpi),
    )
}

pub fn render_pixmap(
    display_list: &DisplayList,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<Pixmap, RenderError> {
    render_pixmap_with_images(display_list, geometry, viewport, dpi, &NoImages).map(|(p, _)| p)
}

pub fn render_pixmap_with_images(
    display_list: &DisplayList,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
) -> Result<(Pixmap, ImageReport), RenderError> {
    let width = twips_to_px(viewport.width, dpi).ceil() as u32;
    let height = twips_to_px(viewport.height, dpi).ceil() as u32;
    let mut pixmap =
        Pixmap::new(width, height).ok_or(RenderError::InvalidSize { width, height })?;
    pixmap.fill(Color::WHITE);

    draw_gridlines(&mut pixmap, geometry, viewport, dpi);

    let mut report = ImageReport::default();
    for item in &display_list.items {
        draw_item(&mut pixmap, item, viewport, dpi, images, &mut report);
    }

    Ok((pixmap, report))
}

fn draw_item(
    pixmap: &mut Pixmap,
    item: &PaintItem,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
    report: &mut ImageReport,
) {
    match item {
        PaintItem::CellBackground { rect, fill } => {
            let Some(color) = fill.as_deref().and_then(parse_hex_color) else {
                return;
            };
            if let Some(screen) = to_screen(rect, viewport, dpi) {
                let mut paint = Paint::default();
                paint.set_color(color);
                paint.anti_alias = false;
                pixmap.fill_rect(screen, &paint, Transform::identity(), None);
            }
        }
        PaintItem::GridLine { rect } => {
            if let Some(screen) = to_screen(rect, viewport, dpi) {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(224, 224, 224, 255));
                paint.anti_alias = false;
                pixmap.fill_rect(screen, &paint, Transform::identity(), None);
            }
        }
        PaintItem::MergedRegion { rect, fill } => {
            let Some(screen) = to_screen(rect, viewport, dpi) else {
                return;
            };
            let mut ground = Paint::default();
            ground.set_color(
                fill.as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(Color::WHITE),
            );
            ground.anti_alias = false;
            pixmap.fill_rect(screen, &ground, Transform::identity(), None);

            let mut line = Paint::default();
            line.set_color(Color::from_rgba8(224, 224, 224, 255));
            line.anti_alias = false;
            let (x, y, w, h) = (screen.x(), screen.y(), screen.width(), screen.height());
            fill_thin(pixmap, &line, x, y, w, 1.0);
            fill_thin(pixmap, &line, x, y + h - 1.0, w, 1.0);
            fill_thin(pixmap, &line, x, y, 1.0, h);
            fill_thin(pixmap, &line, x + w - 1.0, y, 1.0, h);
        }
        PaintItem::DataBar {
            rect,
            fraction,
            color,
        } => {
            draw_data_bar(pixmap, rect, *fraction, color, viewport, dpi);
        }
        PaintItem::Text {
            rect,
            content,
            align,
            color,
            bold,
            italic,
            font_name,
            font_pt,
        } => {
            let color = color
                .as_deref()
                .and_then(parse_hex_color)
                .unwrap_or(Color::BLACK);
            draw_glyphs(
                pixmap,
                rect,
                content,
                *align,
                color,
                *bold,
                *italic,
                font_name.as_deref(),
                font_pt.unwrap_or(DEFAULT_FONT_PT),
                viewport,
                dpi,
                Ink::default(),
            );
        }
        PaintItem::Polyline {
            points,
            width,
            color,
        } => {
            draw_polyline(pixmap, points, *width, color, viewport, dpi);
        }
        PaintItem::Polygon { points, fill } => {
            draw_polygon(pixmap, points, fill, viewport, dpi);
        }
        PaintItem::Wedge {
            center,
            radius,
            inner_radius,
            from,
            sweep,
            fill,
        } => {
            draw_wedge(
                pixmap,
                *center,
                *radius,
                *inner_radius,
                *from,
                *sweep,
                fill,
                viewport,
                dpi,
            );
        }
        PaintItem::Image { rect, part } => {
            draw_image(pixmap, rect, part, viewport, dpi, images, report);
        }
        PaintItem::CellBorder {
            rect,
            left,
            right,
            top,
            bottom,
        } => {
            draw_borders(pixmap, rect, viewport, dpi, left, right, top, bottom);
        }
    }
}

fn to_screen_point(p: LayoutPoint, viewport: &Viewport, dpi: u32) -> (f32, f32) {
    (
        twips_to_px(p.x - viewport.x, dpi),
        twips_to_px(p.y - viewport.y, dpi),
    )
}

fn draw_polyline(
    pixmap: &mut Pixmap,
    points: &[LayoutPoint],
    width: i64,
    color: &str,
    viewport: &Viewport,
    dpi: u32,
) {
    let Some(color) = parse_hex_color(color) else {
        return;
    };
    if points.len() < 2 {
        return;
    }
    let mut builder = PathBuilder::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = to_screen_point(*p, viewport, dpi);
        if i == 0 {
            builder.move_to(x, y);
        } else {
            builder.line_to(x, y);
        }
    }
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: twips_to_px(width, dpi).max(1.0),
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn draw_polygon(
    pixmap: &mut Pixmap,
    points: &[LayoutPoint],
    fill: &str,
    viewport: &Viewport,
    dpi: u32,
) {
    let Some(color) = parse_hex_color(fill) else {
        return;
    };
    if points.len() < 3 {
        return;
    }
    let mut builder = PathBuilder::new();
    for (i, p) in points.iter().enumerate() {
        let (x, y) = to_screen_point(*p, viewport, dpi);
        if i == 0 {
            builder.move_to(x, y);
        } else {
            builder.line_to(x, y);
        }
    }
    builder.close();
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn arc_point(cx: f32, cy: f32, r: f32, angle_deg: f64) -> (f32, f32) {
    let t = angle_deg.to_radians();
    (cx + r * t.sin() as f32, cy - r * t.cos() as f32)
}

fn arc_tangent(angle_deg: f64) -> (f32, f32) {
    let t = angle_deg.to_radians();
    (t.cos() as f32, t.sin() as f32)
}

fn arc_to(builder: &mut PathBuilder, cx: f32, cy: f32, r: f32, from: f64, sweep: f64) {
    if sweep == 0.0 || r <= 0.0 {
        return;
    }
    let segments = (sweep.abs() / 90.0).ceil().max(1.0);
    let step = sweep / segments;
    let k = (4.0 / 3.0) * (step.to_radians() / 4.0).tan() * f64::from(r);
    let k = k as f32;
    let mut a0 = from;
    for _ in 0..(segments as u32) {
        let a1 = a0 + step;
        let (x0, y0) = arc_point(cx, cy, r, a0);
        let (x1, y1) = arc_point(cx, cy, r, a1);
        let (tx0, ty0) = arc_tangent(a0);
        let (tx1, ty1) = arc_tangent(a1);
        builder.cubic_to(
            x0 + k * tx0,
            y0 + k * ty0,
            x1 - k * tx1,
            y1 - k * ty1,
            x1,
            y1,
        );
        a0 = a1;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_wedge(
    pixmap: &mut Pixmap,
    center: LayoutPoint,
    radius: i64,
    inner_radius: i64,
    from: f64,
    sweep: f64,
    fill: &str,
    viewport: &Viewport,
    dpi: u32,
) {
    let Some(color) = parse_hex_color(fill) else {
        return;
    };
    if radius <= 0 || !from.is_finite() || !sweep.is_finite() || sweep == 0.0 {
        return;
    }
    let inner = inner_radius.clamp(0, radius);
    let (cx, cy) = to_screen_point(center, viewport, dpi);
    let r = twips_to_px(radius, dpi);
    let ri = twips_to_px(inner, dpi);
    if r <= 0.0 {
        return;
    }
    let sweep = sweep.clamp(-360.0, 360.0);
    let to = from + sweep;

    let mut builder = PathBuilder::new();
    if ri > 0.0 {
        let (sx, sy) = arc_point(cx, cy, ri, from);
        builder.move_to(sx, sy);
    } else {
        builder.move_to(cx, cy);
    }
    let (ox, oy) = arc_point(cx, cy, r, from);
    builder.line_to(ox, oy);
    arc_to(&mut builder, cx, cy, r, from, sweep);
    if ri > 0.0 {
        let (ix, iy) = arc_point(cx, cy, ri, to);
        builder.line_to(ix, iy);
        arc_to(&mut builder, cx, cy, ri, to, -sweep);
    }
    builder.close();
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn draw_image(
    pixmap: &mut Pixmap,
    rect: &LayoutRect,
    part: &str,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
    report: &mut ImageReport,
) {
    let Some(screen) = to_screen(rect, viewport, dpi) else {
        return;
    };
    let source = match images::decode(part, images) {
        Ok(pixmap) => pixmap,
        Err(reason) => {
            report.missed(part, reason);
            return;
        }
    };
    let scale_x = screen.width() / source.width() as f32;
    let scale_y = screen.height() / source.height() as f32;
    let paint = Paint {
        shader: Pattern::new(
            source.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            1.0,
            Transform::from_row(scale_x, 0.0, 0.0, scale_y, screen.x(), screen.y()),
        ),
        anti_alias: false,
        ..Paint::default()
    };
    pixmap.fill_rect(screen, &paint, Transform::identity(), None);
    report.drew();
}

const DEFAULT_FONT_PT: f32 = 11.0;
#[must_use]
pub const fn shaping_available() -> bool {
    cfg!(feature = "shaping")
}

pub const DATA_BAR_PAD_X: f32 = 1.0;
pub const DATA_BAR_PAD_Y: f32 = 2.0;
pub const DATA_BAR_ALPHA: f32 = 0.45;
pub const DEFAULT_DATA_BAR: &str = "638EC6";

#[must_use]
pub const fn data_bar_style() -> DataBarStyle {
    DataBarStyle {
        pad_x: DATA_BAR_PAD_X,
        pad_y: DATA_BAR_PAD_Y,
        alpha: DATA_BAR_ALPHA,
        default_color: DEFAULT_DATA_BAR,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataBarStyle {
    pub pad_x: f32,
    pub pad_y: f32,
    pub alpha: f32,
    pub default_color: &'static str,
}

fn default_data_bar() -> Color {
    parse_hex_color(DEFAULT_DATA_BAR).unwrap_or(Color::BLACK)
}

const TEXT_PAD_TWIPS: i64 = 30;

fn draw_data_bar(
    pixmap: &mut Pixmap,
    rect: &LayoutRect,
    fraction: f64,
    color: &str,
    viewport: &Viewport,
    dpi: u32,
) {
    let Some(screen) = to_screen(rect, viewport, dpi) else {
        return;
    };
    let inner_w = (screen.width() - 2.0 * DATA_BAR_PAD_X).max(0.0);
    let inner_h = (screen.height() - 2.0 * DATA_BAR_PAD_Y).max(0.0);
    let width = inner_w * fraction.clamp(0.0, 1.0) as f32;
    if width <= 0.0 || inner_h <= 0.0 {
        return;
    }
    let mut fill = parse_hex_color(color).unwrap_or_else(default_data_bar);
    fill.set_alpha(DATA_BAR_ALPHA);
    let mut paint = Paint::default();
    paint.set_color(fill);
    paint.anti_alias = false;
    fill_thin(
        pixmap,
        &paint,
        screen.x() + DATA_BAR_PAD_X,
        screen.y() + DATA_BAR_PAD_Y,
        width,
        inner_h,
    );
}

/// How drawn text lands on the picture: turned, and only inside a mask.
#[derive(Clone, Copy, Default)]
struct Ink<'a> {
    transform: Transform,
    mask: Option<&'a Mask>,
}

#[allow(clippy::too_many_arguments)]
fn draw_glyphs(
    pixmap: &mut Pixmap,
    rect: &LayoutRect,
    content: &str,
    align: Align,
    color: Color,
    bold: bool,
    italic: bool,
    font_name: Option<&str>,
    font_pt: f32,
    viewport: &Viewport,
    dpi: u32,
    ink: Ink<'_>,
) {
    let faces = fonts::TextFaces::new(font_name, bold, italic, content);
    let bytes = faces.primary();
    let Ok(font) = FontRef::new(bytes) else {
        return;
    };
    let size_px = font_pt * dpi as f32 / 72.0;
    if size_px <= 0.0 {
        return;
    }
    let size = Size::new(size_px);
    let loc = LocationRef::default();
    let metrics = font.metrics(size, loc);

    let resolved: Vec<(char, fonts::Resolved)> =
        content.chars().map(|ch| (ch, faces.resolve(ch))).collect();
    let advance =
        |ch: char, r: &fonts::Resolved| -> f32 { crate::fonts::char_advance(r, ch, size_px) };
    let total: f32 = resolved.iter().map(|(ch, r)| advance(*ch, r)).sum();

    let x0 = twips_to_px(rect.x - viewport.x, dpi);
    let y0 = twips_to_px(rect.y - viewport.y, dpi);
    let w = twips_to_px(rect.w, dpi);
    let h = twips_to_px(rect.h, dpi);
    let pad = twips_to_px(TEXT_PAD_TWIPS, dpi);
    let mut pen_x = match align {
        Align::Left => x0 + pad,
        Align::Right => x0 + w - pad - total,
        Align::Center => x0 + (w - total) / 2.0,
    };
    let text_h = metrics.ascent - metrics.descent;
    let baseline_y = y0 + ((h - text_h) / 2.0).max(0.0) + metrics.ascent;

    let mut builder = PathBuilder::new();
    let mut emboldened = PathBuilder::new();

    #[cfg(feature = "shaping")]
    if let Some((face_bytes, synthetic)) = single_face_for(&resolved)
        && let Some(shaped) = shape::run(face_bytes, content, size_px)
        && let Ok(shaped_font) = FontRef::new(face_bytes)
    {
        let shaped_outlines = shaped_font.outline_glyphs();
        let total_shaped: f32 = shaped.iter().map(|g| g.advance).sum();
        let mut x = match align {
            Align::Left => x0 + pad,
            Align::Right => x0 + w - pad - total_shaped,
            Align::Center => x0 + (w - total_shaped) / 2.0,
        };
        let target = if synthetic {
            &mut emboldened
        } else {
            &mut builder
        };
        for glyph in &shaped {
            if let Some(outline) = shaped_outlines.get(skrifa::GlyphId::from(glyph.id)) {
                let mut pen = GlyphPen {
                    builder: target,
                    origin_x: x + glyph.x_offset,
                    baseline_y: baseline_y - glyph.y_offset,
                };
                let _ = outline.draw(DrawSettings::unhinted(size, loc), &mut pen);
            }
            x += glyph.advance;
        }
        finish_text(pixmap, builder, color, ink);
        finish_emboldened(pixmap, emboldened, color, size_px, ink);
        return;
    }

    for (ch, r) in &resolved {
        if let Some(face) = r.face
            && let Ok(fb) = FontRef::new(face)
            && let Some(gid) = fb.charmap().map(*ch)
            && let Some(glyph) = fb.outline_glyphs().get(gid)
        {
            let mut pen = GlyphPen {
                builder: if r.synthetic_bold {
                    &mut emboldened
                } else {
                    &mut builder
                },
                origin_x: pen_x,
                baseline_y,
            };
            let _ = glyph.draw(DrawSettings::unhinted(size, loc), &mut pen);
        }
        pen_x += advance(*ch, r);
    }
    finish_text(pixmap, builder, color, ink);
    finish_emboldened(pixmap, emboldened, color, size_px, ink);
}

#[cfg(feature = "shaping")]
fn single_face_for(resolved: &[(char, fonts::Resolved)]) -> Option<(&'static [u8], bool)> {
    let (_, first) = resolved.first()?;
    let face = first.face?;
    resolved
        .iter()
        .all(|(_, r)| {
            r.face.is_some_and(|f| std::ptr::eq(f, face))
                && r.synthetic_bold == first.synthetic_bold
        })
        .then_some((face, first.synthetic_bold))
}

fn finish_emboldened(
    pixmap: &mut Pixmap,
    builder: PathBuilder,
    color: Color,
    size_px: f32,
    ink: Ink<'_>,
) {
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, ink.transform, ink.mask);
    let stroke = tiny_skia::Stroke {
        width: (size_px * SYNTHETIC_BOLD_EM).max(0.5),
        ..tiny_skia::Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, ink.transform, ink.mask);
}

pub(crate) const SYNTHETIC_BOLD_EM: f32 = 0.02;

fn finish_text(pixmap: &mut Pixmap, builder: PathBuilder, color: Color, ink: Ink<'_>) {
    let Some(path) = builder.finish() else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(&path, &paint, FillRule::Winding, ink.transform, ink.mask);
}

struct GlyphPen<'a> {
    builder: &'a mut PathBuilder,
    origin_x: f32,
    baseline_y: f32,
}

impl GlyphPen<'_> {
    fn map(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin_x + x, self.baseline_y - y)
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

#[allow(clippy::too_many_arguments)]
fn draw_borders(
    pixmap: &mut Pixmap,
    rect: &LayoutRect,
    viewport: &Viewport,
    dpi: u32,
    left: &Option<BorderLine>,
    right: &Option<BorderLine>,
    top: &Option<BorderLine>,
    bottom: &Option<BorderLine>,
) {
    let x = twips_to_px(rect.x - viewport.x, dpi);
    let y = twips_to_px(rect.y - viewport.y, dpi);
    let w = twips_to_px(rect.w, dpi);
    let h = twips_to_px(rect.h, dpi);

    let mut stroke = |bx: f32, by: f32, bw: f32, bh: f32, line: &BorderLine| {
        let color = line
            .color
            .as_deref()
            .and_then(parse_hex_color)
            .unwrap_or_else(default_border);
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = false;
        fill_thin(pixmap, &paint, bx, by, bw, bh);
    };

    if let Some(line) = left {
        stroke(x, y, line.width as f32, h, line);
    }
    if let Some(line) = right {
        let px = line.width as f32;
        stroke(x + w - px, y, px, h, line);
    }
    if let Some(line) = top {
        stroke(x, y, w, line.width as f32, line);
    }
    if let Some(line) = bottom {
        let px = line.width as f32;
        stroke(x, y + h - px, w, px, line);
    }
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    let (r, g, b, a) = match hex.len() {
        6 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            255,
        ),
        8 => (
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            u8::from_str_radix(&hex[6..8], 16).ok()?,
            u8::from_str_radix(&hex[0..2], 16).ok()?,
        ),
        _ => return None,
    };
    Some(Color::from_rgba8(r, g, b, a))
}

pub fn render_png(
    display_list: &DisplayList,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<Vec<u8>, RenderError> {
    render_pixmap(display_list, geometry, viewport, dpi)?
        .encode_png()
        .map_err(|_| RenderError::Encode)
}

#[derive(Debug, Clone, Copy)]
pub struct PanePaint<'a> {
    pub pane: Pane,
    pub display_list: &'a DisplayList,
}

pub fn render_panes(
    panes: &[PanePaint<'_>],
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
) -> Result<Pixmap, RenderError> {
    render_panes_with_images(panes, geometry, viewport, dpi, &NoImages).map(|(p, _)| p)
}

pub fn render_panes_with_images(
    panes: &[PanePaint<'_>],
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
) -> Result<(Pixmap, ImageReport), RenderError> {
    let width = twips_to_px(viewport.width.max(0), dpi).ceil() as u32;
    let height = twips_to_px(viewport.height.max(0), dpi).ceil() as u32;
    let mut pixmap =
        Pixmap::new(width, height).ok_or(RenderError::InvalidSize { width, height })?;
    pixmap.fill(Color::WHITE);

    let mut report = ImageReport::default();
    for paint in panes {
        let (rendered, pane_report) = render_pixmap_with_images(
            paint.display_list,
            geometry,
            &paint.pane.viewport,
            dpi,
            images,
        )?;
        report.absorb(pane_report);
        blit(
            &mut pixmap,
            &rendered,
            twips_to_px(paint.pane.origin.0, dpi).round() as i64,
            twips_to_px(paint.pane.origin.1, dpi).round() as i64,
        );
    }

    draw_freeze_lines(&mut pixmap, panes, dpi);
    Ok((pixmap, report))
}

pub fn render_panes_png_with_images(
    panes: &[PanePaint<'_>],
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
) -> Result<(Vec<u8>, ImageReport), RenderError> {
    let (pixmap, report) = render_panes_with_images(panes, geometry, viewport, dpi, images)?;
    let png = pixmap.encode_png().map_err(|_| RenderError::Encode)?;
    Ok((png, report))
}

fn blit(dst: &mut Pixmap, src: &Pixmap, x: i64, y: i64) {
    let (dst_w, dst_h) = (i64::from(dst.width()), i64::from(dst.height()));
    let (src_w, src_h) = (i64::from(src.width()), i64::from(src.height()));

    let (dx, dy) = (x.max(0), y.max(0));
    let (sx, sy) = (dx - x, dy - y);
    let w = (src_w - sx).min(dst_w - dx);
    let h = (src_h - sy).min(dst_h - dy);
    if w <= 0 || h <= 0 {
        return;
    }

    let src_data = src.data();
    let dst_data = dst.data_mut();
    let bytes = (w * 4) as usize;
    for row in 0..h {
        let from = (((sy + row) * src_w + sx) * 4) as usize;
        let to = (((dy + row) * dst_w + dx) * 4) as usize;
        dst_data[to..to + bytes].copy_from_slice(&src_data[from..from + bytes]);
    }
}

fn draw_freeze_lines(pixmap: &mut Pixmap, panes: &[PanePaint<'_>], dpi: u32) {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(95, 99, 104, 255));
    paint.anti_alias = false;

    let width = pixmap.width() as f32;
    let height = pixmap.height() as f32;

    let mut xs: Vec<i64> = panes
        .iter()
        .map(|p| p.pane.origin.0)
        .filter(|x| *x > 0)
        .collect();
    let mut ys: Vec<i64> = panes
        .iter()
        .map(|p| p.pane.origin.1)
        .filter(|y| *y > 0)
        .collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();

    for x in xs {
        fill_thin(
            pixmap,
            &paint,
            twips_to_px(x, dpi).round() - 1.0,
            0.0,
            1.0,
            height.max(1.0),
        );
    }
    for y in ys {
        fill_thin(
            pixmap,
            &paint,
            0.0,
            twips_to_px(y, dpi).round() - 1.0,
            width.max(1.0),
            1.0,
        );
    }
}

fn draw_gridlines(pixmap: &mut Pixmap, geometry: &GridGeometry, viewport: &Viewport, dpi: u32) {
    let range = visible_range(geometry, viewport);
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(224, 224, 224, 255));
    paint.anti_alias = false;

    let width = twips_to_px(viewport.width, dpi);
    let height = twips_to_px(viewport.height, dpi);

    for col in range.cols.0..=range.cols.1.saturating_add(1) {
        let x = twips_to_px(geometry.columns.offset(col) - viewport.x, dpi);
        fill_thin(pixmap, &paint, x, 0.0, 1.0, height.max(1.0));
    }
    for row in range.rows.0..=range.rows.1.saturating_add(1) {
        let y = twips_to_px(geometry.rows.offset(row) - viewport.y, dpi);
        fill_thin(pixmap, &paint, 0.0, y, width.max(1.0), 1.0);
    }
}

fn fill_thin(pixmap: &mut Pixmap, paint: &Paint, x: f32, y: f32, w: f32, h: f32) {
    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
        pixmap.fill_rect(rect, paint, Transform::identity(), None);
    }
}

#[cfg(test)]
mod cjk_tests;
#[cfg(test)]
mod tests;
