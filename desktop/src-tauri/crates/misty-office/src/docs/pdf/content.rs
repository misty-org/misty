use std::collections::BTreeMap;

use crate::docs::pdf::cluster::ClusterText;

use crate::docs::layout::display::Color;
use crate::docs::layout::display::DisplayList;
use crate::docs::layout::display::Fill;
use crate::docs::layout::display::Gradient;
use crate::docs::layout::display::GradientKind;
use crate::docs::layout::display::LayerBlend;
use crate::docs::layout::display::PaintItem;
use crate::docs::layout::display::PathCommand;
use crate::docs::layout::display::ShapeGeometry;
use crate::docs::layout::display::ShapeOutline;
use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::display::Stroke;
use crate::docs::layout::text::GlyphRun;
use crate::docs::layout::text::{SYNTHETIC_BOLD_STROKE_EM, SYNTHETIC_OBLIQUE_SHEAR};
use crate::docs::layout::units::Point;
use crate::docs::layout::units::Rect;
use crate::docs::layout::units::Twip;
use crate::docs::model::v1::CROP_FULL;
use crate::docs::model::v1::CropRect;
use crate::docs::model::v1::DashStyle;
use crate::docs::model::v1::LineEnd;
use crate::docs::model::v1::LineEndKind;
use crate::docs::model::v1::LineEndSize;
use crate::docs::model::v1::OPACITY_FULL;
use crate::docs::model::v1::UnderlineStyle;
use skrifa_docs::FontRef;
use skrifa_docs::GlyphId;
use skrifa_docs::MetadataProvider;
use skrifa_docs::instance::LocationRef;
use skrifa_docs::instance::Size as FontSize;
use skrifa_docs::metrics::Metrics;
use skrifa_docs::outline::{DrawSettings, OutlinePen};

use crate::docs::pdf::font::FontError;
use crate::docs::pdf::font::FontTable;
use crate::docs::pdf::font::PdfFontSource;
use crate::docs::pdf::picture::ImageTable;
use crate::docs::pdf::picture::PdfMediaSource;
use crate::docs::pdf::writer::Writer;
use crate::docs::pdf::writer::channel;
use crate::docs::pdf::writer::name as pdf_name;
use crate::docs::pdf::writer::num;

pub(crate) const MULTIPLY_GS_NAME: &str = "GSMultiply";

const TWIPS_PER_POINT: f32 = 20.0;

const PX96_TO_POINTS: f32 = 72.0 / 96.0;

const MIN_DECORATION_POINTS: f32 = 0.5;

const MAX_PATTERN_SEGMENTS: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub struct PdfPage<'a> {
    pub width: Twip,
    pub height: Twip,
    pub list: &'a DisplayList,
}

pub(crate) struct Transcriber<'a> {
    pub(crate) fonts: FontTable,
    pub(crate) images: ImageTable,
    alphas: BTreeMap<u8, String>,
    multiply_blend: bool,
    shadings: Vec<(String, String)>,
    gaps: BTreeMap<&'static str, usize>,
    font_source: &'a dyn PdfFontSource,
    media: &'a dyn PdfMediaSource,
    clusters: Option<&'a ClusterText>,
}

impl<'a> Transcriber<'a> {
    pub(crate) fn with_clusters(
        font_source: &'a dyn PdfFontSource,
        media: &'a dyn PdfMediaSource,
        clusters: &'a ClusterText,
    ) -> Self {
        Self {
            clusters: Some(clusters),
            ..Self::new(font_source, media)
        }
    }

    pub(crate) fn new(font_source: &'a dyn PdfFontSource, media: &'a dyn PdfMediaSource) -> Self {
        Self {
            clusters: None,
            fonts: FontTable::new(),
            images: ImageTable::new(),
            alphas: BTreeMap::new(),
            multiply_blend: false,
            shadings: Vec::new(),
            gaps: BTreeMap::new(),
            font_source,
            media,
        }
    }

    pub(crate) fn shadings(&self) -> &[(String, String)] {
        &self.shadings
    }

    pub(crate) fn uses_multiply_blend(&self) -> bool {
        self.multiply_blend
    }

    pub(crate) fn alphas(&self) -> impl Iterator<Item = (&String, f32)> {
        self.alphas
            .iter()
            .map(|(alpha, name)| (name, f32::from(*alpha) / 255.0))
    }

    pub(crate) fn gaps(&self) -> &BTreeMap<&'static str, usize> {
        &self.gaps
    }

    fn gap(&mut self, code: &'static str) {
        *self.gaps.entry(code).or_insert(0) += 1;
    }

    pub(crate) fn page(
        &mut self,
        writer: &mut Writer,
        page: PdfPage<'_>,
    ) -> Result<Vec<u8>, FontError> {
        let height = pt(page.height);
        let mut out = Content {
            bytes: Vec::with_capacity(4 * 1024),
            height,
            clips: 0,
        };
        for item in &page.list.items {
            self.item(writer, &mut out, item)?;
        }
        for _ in 0..out.clips {
            out.op("Q");
        }
        Ok(out.bytes)
    }

    fn item(
        &mut self,
        writer: &mut Writer,
        out: &mut Content,
        item: &PaintItem,
    ) -> Result<(), FontError> {
        match item {
            PaintItem::Glyphs { run } => self.glyphs(writer, out, run)?,
            PaintItem::Rect { rect, fill, stroke } => {
                out.path_rect(*rect);
                self.paint(out, fill.as_ref(), stroke.as_ref());
            }
            PaintItem::Ellipse { rect, fill, stroke } => {
                out.path_ellipse(*rect);
                self.paint(out, fill.as_ref(), stroke.as_ref());
            }
            PaintItem::RoundedRect {
                rect,
                radius,
                fill,
                stroke,
            } => {
                out.path_rounded_rect(*rect, *radius);
                self.paint(out, fill.as_ref(), stroke.as_ref());
            }
            PaintItem::Polygon {
                points,
                fill,
                stroke,
            } => {
                out.path_polygon(points, true);
                self.paint(out, fill.as_ref(), stroke.as_ref());
            }
            PaintItem::Line { from, to, stroke } => {
                out.set_stroke(stroke);
                out.line(*from, *to);
                out.op("S");
            }
            PaintItem::Image {
                media,
                rect,
                crop,
                transform,
                opacity,
            } => self.image(
                writer,
                out,
                media,
                *rect,
                ImageLook {
                    crop: crop.as_ref(),
                    transform: transform.as_ref(),
                    opacity: *opacity,
                },
            ),
            PaintItem::Shape {
                geometry,
                fill,
                stroke,
                head_end,
                tail_end,
                transform,
            } => {
                self.shape(
                    out,
                    geometry,
                    fill.as_ref(),
                    stroke.as_ref(),
                    transform.as_ref(),
                    head_end.as_ref(),
                    tail_end.as_ref(),
                );
            }
            PaintItem::Shadow {
                geometry,
                filled,
                stroke_width,
                color,
                offset,
                transform,
                ..
            } => {
                let moved = geometry.translated(offset.x, offset.y);
                let turned = transform.map(|transform| ShapeTransform {
                    center: Point::new(
                        Twip(transform.center.x.raw().saturating_add(offset.x.raw())),
                        Twip(transform.center.y.raw().saturating_add(offset.y.raw())),
                    ),
                    ..transform
                });
                let fill = filled.then_some(Fill::Solid(*color));
                let outline = stroke_width.map(|width| ShapeOutline {
                    color: *color,
                    width,
                    dash: crate::docs::model::v1::DashStyle::Solid,
                });
                self.shape(
                    out,
                    &moved,
                    fill.as_ref(),
                    outline.as_ref(),
                    turned.as_ref(),
                    None,
                    None,
                );
            }
            PaintItem::PushClip(rect) => {
                out.op("q");
                out.path_rect(*rect);
                out.op("W n");
                out.clips += 1;
            }
            PaintItem::PopClip => {
                if out.clips > 0 {
                    out.clips -= 1;
                    out.op("Q");
                }
            }
            PaintItem::PushLayer { transform, blend } => {
                out.op("q");
                out.clips += 1;
                if matches!(blend, LayerBlend::Multiply) {
                    self.blend_multiply(out);
                }
                if let Some(transform) = transform {
                    out.concat_transform(transform);
                }
            }
            PaintItem::PopLayer => {
                if out.clips > 0 {
                    out.clips -= 1;
                    out.op("Q");
                }
            }
        }
        Ok(())
    }

    fn paint(&mut self, out: &mut Content, fill: Option<&Color>, stroke: Option<&Stroke>) {
        match (fill, stroke) {
            (Some(fill), Some(stroke)) => {
                self.alpha(out, fill.a.min(stroke.color.a));
                out.set_fill_color(*fill);
                out.set_stroke(stroke);
                out.op("B");
            }
            (Some(fill), None) => {
                self.alpha(out, fill.a);
                out.set_fill_color(*fill);
                out.op("f");
            }
            (None, Some(stroke)) => {
                self.alpha(out, stroke.color.a);
                out.set_stroke(stroke);
                out.op("S");
            }
            (None, None) => out.op("n"),
        }
    }

    fn blend_multiply(&mut self, out: &mut Content) {
        self.multiply_blend = true;
        out.bytes
            .extend_from_slice(format!("{} gs\n", pdf_name(MULTIPLY_GS_NAME)).as_bytes());
    }

    fn alpha(&mut self, out: &mut Content, alpha: u8) {
        if alpha == 255 {
            return;
        }
        let next = self.alphas.len() + 1;
        let name = self
            .alphas
            .entry(alpha)
            .or_insert_with(|| format!("GS{next}"));
        out.bytes
            .extend_from_slice(format!("{} gs\n", pdf_name(name)).as_bytes());
    }

    fn glyphs(
        &mut self,
        writer: &mut Writer,
        out: &mut Content,
        run: &GlyphRun,
    ) -> Result<(), FontError> {
        if run.glyphs.is_empty() {
            return Ok(());
        }
        let resource = match self.fonts.use_face(
            writer,
            self.font_source,
            run.font,
            run.glyphs
                .iter()
                .filter_map(|glyph| u16::try_from(glyph.id).ok()),
        ) {
            Ok(resource) => resource,
            Err(error @ FontError::EmbeddingRestricted(..)) => return Err(error),
            Err(_) => {
                self.gap("pdf.font.skipped");
                return Ok(());
            }
        };
        if self
            .font_source
            .font_data(run.font)
            .and_then(|bytes| {
                crate::docs::pdf::subset::Face::parse(bytes, self.font_source.face_index(run.font))
                    .ok()
            })
            .is_some_and(|face| face.has_colour_glyphs())
        {
            self.gap("pdf.font.colour_glyphs");
        }
        let units = f32::from(self.fonts.units_per_em(run.font).unwrap_or(1000));
        let size = pt(run.size);
        let scale = f32::from(run.character_scale_percent) / 100.0;
        let bytes = self
            .font_source
            .font_data(run.font)
            .ok_or(FontError::Unavailable(run.font.0))?;
        let face = FontRef::from_index(bytes, self.font_source.face_index(run.font)).ok();

        let mut array = String::from("[<");
        let mut open = true;
        let mut span: Option<u32> = None;
        for (index, glyph) in run.glyphs.iter().enumerate() {
            let starts = index == 0 || run.glyphs[index - 1].cluster != glyph.cluster;
            if starts {
                if span.take().is_some() {
                    close_tj(&mut array, open);
                    array.push_str("EMC\n[<");
                    open = true;
                }
                if let Some(text) = run
                    .node
                    .zip(self.clusters)
                    .and_then(|(node, clusters)| clusters.span(node, glyph.cluster))
                {
                    close_tj(&mut array, open);
                    array.push_str(&format!(
                        "/Span<</ActualText{}>>BDC\n[<",
                        crate::docs::pdf::writer::text_string(text)
                    ));
                    open = true;
                    span = Some(glyph.cluster);
                }
            }
            if !open {
                array.push('<');
                open = true;
            }
            array.push_str(&format!("{:04X}", glyph.id.min(u32::from(u16::MAX))));
            let width = face
                .as_ref()
                .and_then(|face| {
                    u16::try_from(glyph.id)
                        .ok()
                        .map(|id| advance_units(face, id))
                })
                .unwrap_or(0.0)
                / units;
            let wanted = if scale.abs() > f32::EPSILON {
                pt(glyph.advance) / scale
            } else {
                0.0
            };
            let adjust = if size.abs() > f32::EPSILON {
                1000.0 * (width - wanted / size)
            } else {
                0.0
            };
            if adjust.abs() > 0.01 {
                array.push_str(&format!(">{}", num(adjust)));
                open = false;
            }
        }
        close_tj(&mut array, open);
        if span.is_some() {
            array.push_str("EMC\n");
        }
        array.push_str("ET\n");
        let effects = run.decoration.effects;
        let offset = (size / 24.0).max(0.375);
        let mut passes = Vec::new();
        if effects.shadow {
            passes.push((offset, -offset, [0, 0, 0, run.color[3] / 2]));
        }
        if effects.emboss || effects.imprint {
            let direction = if effects.imprint { -1.0 } else { 1.0 };
            passes.push((
                -offset * direction,
                offset * direction,
                [255, 255, 255, run.color[3]],
            ));
            passes.push((
                offset * direction,
                -offset * direction,
                [0, 0, 0, run.color[3] / 2],
            ));
        }
        if !passes.is_empty()
            && let Some(face) = &face
        {
            let mut path = PdfGlyphPen::default();
            let outlines = face.outline_glyphs();
            let mut x = pt(run.origin.x);
            for glyph in &run.glyphs {
                path.origin = (x, out.height - pt(run.origin.y));
                path.scale = scale;
                if let Some(outline) = outlines.get(GlyphId::new(glyph.id)) {
                    let _ = outline.draw(
                        DrawSettings::unhinted(FontSize::new(size), LocationRef::default()),
                        &mut path,
                    );
                }
                x += pt(glyph.advance);
            }
            for (dx, dy, color) in passes {
                out.bytes.extend_from_slice(b"q\n");
                self.alpha(out, color[3]);
                out.bytes.extend_from_slice(
                    format!(
                        "1 0 0 1 {} {} cm\n{} {} {} rg\n",
                        num(dx),
                        num(dy),
                        channel(color[0]),
                        channel(color[1]),
                        channel(color[2])
                    )
                    .as_bytes(),
                );
                out.bytes.extend_from_slice(path.commands.as_bytes());
                out.bytes.extend_from_slice(b"f\nQ\n");
            }
        }
        self.alpha(out, run.color[3]);
        out.bytes.extend_from_slice(
            format!("BT\n{} {} Tf\n", pdf_name(&resource), num(size)).as_bytes(),
        );
        if (scale - 1.0).abs() > f32::EPSILON {
            out.bytes
                .extend_from_slice(format!("{} Tz\n", num(scale * 100.0)).as_bytes());
        }
        let shear = if effects.synthetic_oblique {
            num(SYNTHETIC_OBLIQUE_SHEAR)
        } else {
            "0".to_owned()
        };
        out.bytes.extend_from_slice(
            format!(
                "{} {} {} rg\n1 0 {shear} 1 {} {} Tm\n",
                channel(run.color[0]),
                channel(run.color[1]),
                channel(run.color[2]),
                num(pt(run.origin.x)),
                num(out.height - pt(run.origin.y)),
            )
            .as_bytes(),
        );

        let embolden = if effects.synthetic_bold {
            size * SYNTHETIC_BOLD_STROKE_EM
        } else {
            0.0
        };
        let render_mode = if effects.outline {
            Some(("1", (size / 32.0).max(0.375) + embolden))
        } else if embolden > 0.0 {
            Some(("2", embolden))
        } else {
            None
        };
        if let Some((mode, width)) = render_mode {
            out.bytes.extend_from_slice(
                format!(
                    "{mode} Tr\n{} w\n{} {} {} RG\n",
                    num(width),
                    channel(run.color[0]),
                    channel(run.color[1]),
                    channel(run.color[2])
                )
                .as_bytes(),
            );
        }
        out.bytes.extend_from_slice(array.as_bytes());

        if render_mode.is_some() {
            out.bytes.extend_from_slice(b"0 Tr\n");
        }
        self.decorations(out, run, face.as_ref(), size);
        Ok(())
    }

    fn decorations(
        &mut self,
        out: &mut Content,
        run: &GlyphRun,
        face: Option<&FontRef<'_>>,
        size: f32,
    ) {
        let decoration = &run.decoration;
        if !(decoration.underline || decoration.strikethrough || decoration.double_strike) {
            return;
        }
        let advance: f32 = run.glyphs.iter().map(|glyph| pt(glyph.advance)).sum();
        if advance <= 0.0 {
            return;
        }
        let metrics =
            face.map(|face| Metrics::new(face, FontSize::new(size), LocationRef::default()));
        let x = pt(run.origin.x);
        let baseline = out.height - pt(run.origin.y);

        if decoration.underline {
            let (offset, thickness) = metrics
                .as_ref()
                .and_then(|metrics| metrics.underline)
                .map_or((-size * 0.12, size * 0.06), |d| (d.offset, d.thickness));
            let color = decoration.underline_color.unwrap_or(run.color);
            self.underline(
                out,
                x,
                baseline + offset,
                advance,
                thickness,
                color,
                decoration.underline_style,
                run,
            );
        }
        if decoration.strikethrough || decoration.double_strike {
            let (offset, thickness) = metrics
                .as_ref()
                .and_then(|metrics| metrics.strikeout)
                .map_or((size * 0.26, size * 0.06), |d| (d.offset, d.thickness));
            let offsets: &[f32] = if decoration.double_strike {
                &[offset + thickness, offset - thickness]
            } else {
                &[offset]
            };
            for line in offsets {
                self.alpha(out, run.color[3]);
                out.rule(x, baseline + line, advance, thickness, run.color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn underline(
        &mut self,
        out: &mut Content,
        x: f32,
        y: f32,
        advance: f32,
        thickness: f32,
        color: [u8; 4],
        style: UnderlineStyle,
        run: &GlyphRun,
    ) {
        self.alpha(out, color[3]);
        let dashed = |on: f32, off: f32, out: &mut Content| {
            let step = if (on + off).is_finite() {
                (on + off).max(MIN_DECORATION_POINTS)
            } else {
                MIN_DECORATION_POINTS
            };
            let mut cursor = 0.0_f32;
            let mut drawn = 0;
            while cursor < advance && drawn < MAX_PATTERN_SEGMENTS {
                let segment = on.min(advance - cursor);
                if segment > 0.0 {
                    out.rule(x + cursor, y, segment, thickness, color);
                }
                cursor += step;
                drawn += 1;
            }
        };
        match style {
            UnderlineStyle::Single => out.rule(x, y, advance, thickness, color),
            UnderlineStyle::Words => {
                let mut cursor = 0.0_f32;
                let mut start: Option<f32> = None;
                for glyph in &run.glyphs {
                    if glyph.is_whitespace {
                        if let Some(from) = start.take()
                            && cursor > from
                        {
                            out.rule(x + from, y, cursor - from, thickness, color);
                        }
                    } else if start.is_none() {
                        start = Some(cursor);
                    }
                    cursor += pt(glyph.advance);
                }
                if let Some(from) = start
                    && cursor > from
                {
                    out.rule(x + from, y, cursor - from, thickness, color);
                }
            }
            UnderlineStyle::Wavy => {
                let amplitude = (thickness * 1.5).max(MIN_DECORATION_POINTS);
                let period = (thickness * 6.0).max(4.0 * MIN_DECORATION_POINTS);
                let step = (period / 8.0).clamp(0.5, 2.0);
                out.set_stroke_color(color);
                out.bytes.extend_from_slice(
                    format!("{} w\n", num(thickness.max(MIN_DECORATION_POINTS))).as_bytes(),
                );
                let wave = |px: f32| y - amplitude * (std::f32::consts::TAU * px / period).sin();
                out.bytes
                    .extend_from_slice(format!("{} {} m\n", num(x), num(wave(0.0))).as_bytes());
                let mut px = step;
                let mut drawn = 0;
                while px < advance && drawn < MAX_PATTERN_SEGMENTS {
                    out.bytes.extend_from_slice(
                        format!("{} {} l\n", num(x + px), num(wave(px))).as_bytes(),
                    );
                    px += step;
                    drawn += 1;
                }
                out.bytes.extend_from_slice(
                    format!("{} {} l\nS\n", num(x + advance), num(wave(advance))).as_bytes(),
                );
            }
            UnderlineStyle::Double => {
                let gap = (thickness * 2.0).max(1.5 * MIN_DECORATION_POINTS);
                out.rule(x, y + gap / 2.0, advance, thickness, color);
                out.rule(x, y - gap / 2.0, advance, thickness, color);
            }
            UnderlineStyle::Thick => out.rule(
                x,
                y,
                advance,
                (thickness * 2.0).max(1.5 * MIN_DECORATION_POINTS),
                color,
            ),
            UnderlineStyle::Dotted => {
                dashed(thickness.max(MIN_DECORATION_POINTS), thickness * 1.6, out)
            }
            UnderlineStyle::Dashed => dashed(thickness * 4.0, thickness * 3.0, out),
            UnderlineStyle::DotDash => {
                let (dash, dot, gap) = (
                    thickness * 4.0,
                    thickness.max(MIN_DECORATION_POINTS),
                    thickness * 2.5,
                );
                let raw = dash + gap + dot + gap;
                let period = if raw.is_finite() {
                    raw.max(MIN_DECORATION_POINTS)
                } else {
                    MIN_DECORATION_POINTS
                };
                let mut base = 0.0_f32;
                let mut drawn = 0;
                while base < advance && drawn < MAX_PATTERN_SEGMENTS {
                    let width = dash.min(advance - base);
                    if width > 0.0 {
                        out.rule(x + base, y, width, thickness, color);
                    }
                    let dot_start = base + dash + gap;
                    if dot_start < advance {
                        out.rule(
                            x + dot_start,
                            y,
                            dot.min(advance - dot_start),
                            thickness,
                            color,
                        );
                    }
                    base += period;
                    drawn += 1;
                }
            }
        }
    }

    fn image(
        &mut self,
        writer: &mut Writer,
        out: &mut Content,
        media: &str,
        rect: Rect,
        look: ImageLook<'_>,
    ) {
        let Some(resource) = self.images.use_image(writer, self.media, media) else {
            self.gap("pdf.image.unresolved");
            self.placeholder(out, rect, look.transform);
            return;
        };
        let (x, y, width, height) = out.rect_points(rect);
        out.op("q");
        if let Some(amount) = look.opacity.filter(|amount| *amount < OPACITY_FULL) {
            let scaled = (f64::from(amount) / f64::from(OPACITY_FULL) * 255.0).round();
            self.alpha(out, scaled.clamp(0.0, 255.0) as u8);
        }
        if let Some(transform) = look.transform {
            out.concat_transform(transform);
        }
        let (place_x, place_y, place_w, place_h) = look
            .crop
            .filter(|crop| !crop.is_identity())
            .and_then(|crop| cropped_placement(x, y, width, height, crop))
            .unwrap_or((x, y, width, height));
        if (place_x, place_y, place_w, place_h) != (x, y, width, height) {
            out.bytes.extend_from_slice(
                format!(
                    "{} {} {} {} re W n\n",
                    num(x),
                    num(y),
                    num(width),
                    num(height)
                )
                .as_bytes(),
            );
        }
        out.bytes.extend_from_slice(
            format!(
                "{} 0 0 {} {} {} cm\n{} Do\nQ\n",
                num(place_w),
                num(place_h),
                num(place_x),
                num(place_y),
                pdf_name(&resource)
            )
            .as_bytes(),
        );
    }

    fn placeholder(&mut self, out: &mut Content, rect: Rect, transform: Option<&ShapeTransform>) {
        const PLACEHOLDER_GREY: [u8; 4] = [150, 150, 150, 255];
        let (x, y, width, height) = out.rect_points(rect);
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        out.op("q");
        if let Some(transform) = transform {
            out.concat_transform(transform);
        }
        out.set_stroke_color(PLACEHOLDER_GREY);
        out.bytes.extend_from_slice(
            format!(
                "{} w\n{} {} {} {} re S\n{} {} m\n{} {} l\n{} {} m\n{} {} l\nS\nQ\n",
                num((width.min(height) * 0.02).max(MIN_DECORATION_POINTS)),
                num(x),
                num(y),
                num(width),
                num(height),
                num(x),
                num(y),
                num(x + width),
                num(y + height),
                num(x + width),
                num(y),
                num(x),
                num(y + height),
            )
            .as_bytes(),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn shape(
        &mut self,
        out: &mut Content,
        geometry: &ShapeGeometry,
        fill: Option<&Fill>,
        stroke: Option<&ShapeOutline>,
        transform: Option<&ShapeTransform>,
        head_end: Option<&LineEnd>,
        tail_end: Option<&LineEnd>,
    ) {
        let transformed = transform.is_some();
        if transformed {
            out.op("q");
            out.concat_transform(transform.expect("checked"));
        }
        match fill {
            Some(Fill::Solid(color)) => {
                out.geometry(geometry);
                self.alpha(out, color.a);
                out.set_fill_color(*color);
                out.op(if even_odd(geometry) { "f*" } else { "f" });
            }
            Some(Fill::Gradient(gradient)) => self.gradient(out, geometry, gradient),
            None => {}
        }
        if let Some(stroke) = stroke {
            out.geometry(geometry);
            self.alpha(out, stroke.color.a);
            out.set_stroke_color([
                stroke.color.r,
                stroke.color.g,
                stroke.color.b,
                stroke.color.a,
            ]);
            out.bytes.extend_from_slice(
                format!("{} w\n", num((stroke.width * PX96_TO_POINTS).max(0.1))).as_bytes(),
            );
            out.set_dash(stroke.dash, stroke.width * PX96_TO_POINTS);
            out.op("S");
            out.op("[] 0 d");
            let ends = match geometry {
                ShapeGeometry::Line { from, to } => Some(((*from, *to), (*to, *from))),
                ShapeGeometry::Path {
                    commands, closed, ..
                } if !*closed => crate::docs::layout::display::open_path_ends(commands),
                _ => None,
            };
            if let Some(((start, start_toward), (end, end_from))) = ends {
                let width = (stroke.width * PX96_TO_POINTS).max(MIN_DECORATION_POINTS);
                let color = [
                    stroke.color.r,
                    stroke.color.g,
                    stroke.color.b,
                    stroke.color.a,
                ];
                let height = out.height;
                let page = |p: Point| (pt(p.x), height - pt(p.y));
                if let Some(head) = head_end {
                    self.alpha(out, stroke.color.a);
                    out.arrowhead(page(start), page(start_toward), head, width, color);
                }
                if let Some(tail) = tail_end {
                    self.alpha(out, stroke.color.a);
                    out.arrowhead(page(end), page(end_from), tail, width, color);
                }
            }
        }
        if transformed {
            out.op("Q");
        }
    }

    fn gradient(&mut self, out: &mut Content, geometry: &ShapeGeometry, gradient: &Gradient) {
        let Some(bounds) = geometry_bounds(geometry) else {
            self.gap("pdf.shape.gradient");
            return;
        };
        let (x, y, width, height) = out.rect_points(bounds);
        let Some(dictionary) = shading_dictionary(gradient, x, y, width, height) else {
            self.gap("pdf.shape.gradient");
            return;
        };
        let name = format!("Sh{}", self.shadings.len() + 1);
        self.shadings.push((name.clone(), dictionary));
        out.op("q");
        out.geometry(geometry);
        out.op(if even_odd(geometry) { "W* n" } else { "W n" });
        out.bytes
            .extend_from_slice(format!("{} sh\nQ\n", pdf_name(&name)).as_bytes());
    }
}

struct Content {
    bytes: Vec<u8>,
    height: f32,
    clips: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct ImageLook<'a> {
    crop: Option<&'a CropRect>,
    transform: Option<&'a ShapeTransform>,
    opacity: Option<u32>,
}

fn even_odd(geometry: &ShapeGeometry) -> bool {
    matches!(
        geometry,
        ShapeGeometry::Path {
            fill_rule: crate::docs::model::v1::FillRule::EvenOdd,
            ..
        }
    )
}

impl Content {
    fn op(&mut self, op: &str) {
        self.bytes.extend_from_slice(op.as_bytes());
        self.bytes.push(b'\n');
    }

    fn rect_points(&self, rect: Rect) -> (f32, f32, f32, f32) {
        let width = pt(rect.size.width);
        let height = pt(rect.size.height);
        let x = pt(rect.origin.x);
        let y = self.height - pt(rect.origin.y) - height;
        (x, y, width, height)
    }

    fn path_rect(&mut self, rect: Rect) {
        let (x, y, width, height) = self.rect_points(rect);
        self.bytes.extend_from_slice(
            format!("{} {} {} {} re\n", num(x), num(y), num(width), num(height)).as_bytes(),
        );
    }

    fn path_ellipse(&mut self, rect: Rect) {
        let (x, y, width, height) = self.rect_points(rect);
        self.path_ellipse_points(x, y, width, height);
    }

    fn path_ellipse_points(&mut self, x: f32, y: f32, width: f32, height: f32) {
        const KAPPA: f32 = 0.552_284_8;
        let (rx, ry) = (width / 2.0, height / 2.0);
        let (cx, cy) = (x + rx, y + ry);
        let (ox, oy) = (rx * KAPPA, ry * KAPPA);
        self.bytes.extend_from_slice(
            format!(
                "{} {} m\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\n{} {} {} {} {} {} c\nh\n",
                num(cx - rx), num(cy),
                num(cx - rx), num(cy + oy), num(cx - ox), num(cy + ry), num(cx), num(cy + ry),
                num(cx + ox), num(cy + ry), num(cx + rx), num(cy + oy), num(cx + rx), num(cy),
                num(cx + rx), num(cy - oy), num(cx + ox), num(cy - ry), num(cx), num(cy - ry),
                num(cx - ox), num(cy - ry), num(cx - rx), num(cy - oy), num(cx - rx), num(cy),
            )
            .as_bytes(),
        );
    }

    fn path_rounded_rect(&mut self, rect: Rect, radius: Twip) {
        const KAPPA: f32 = 0.552_284_8;
        let (x, y, width, height) = self.rect_points(rect);
        let r = pt(radius).min(width / 2.0).min(height / 2.0).max(0.0);
        if r <= 0.0 {
            self.path_rect(rect);
            return;
        }
        let k = r * KAPPA;
        let (x1, y1) = (x + width, y + height);
        self.bytes.extend_from_slice(
            format!(
                "{} {} m\n{} {} l\n{} {} {} {} {} {} c\n{} {} l\n{} {} {} {} {} {} c\n{} {} l\n{} {} {} {} {} {} c\n{} {} l\n{} {} {} {} {} {} c\nh\n",
                num(x + r), num(y),
                num(x1 - r), num(y),
                num(x1 - r + k), num(y), num(x1), num(y + r - k), num(x1), num(y + r),
                num(x1), num(y1 - r),
                num(x1), num(y1 - r + k), num(x1 - r + k), num(y1), num(x1 - r), num(y1),
                num(x + r), num(y1),
                num(x + r - k), num(y1), num(x), num(y1 - r + k), num(x), num(y1 - r),
                num(x), num(y + r),
                num(x), num(y + r - k), num(x + r - k), num(y), num(x + r), num(y),
            )
            .as_bytes(),
        );
    }

    fn path_polygon(&mut self, points: &[Point], closed: bool) {
        let Some(first) = points.first() else {
            self.op("n");
            return;
        };
        self.move_to_point(*first);
        for point in &points[1..] {
            self.segment_to(*point, "l");
        }
        if closed {
            self.op("h");
        }
    }

    fn path_commands(&mut self, commands: &[PathCommand], closed: bool) {
        let Some(start) = commands.first().and_then(|first| first.endpoint()) else {
            self.op("n");
            return;
        };
        self.move_to_point(start);
        let mut current = start;
        let mut subpath_start = start;
        for command in &commands[1..] {
            match *command {
                PathCommand::MoveTo { point } => {
                    self.move_to_point(point);
                    subpath_start = point;
                }
                PathCommand::Close => {
                    self.op("h");
                    current = subpath_start;
                    continue;
                }
                PathCommand::LineTo { point } => self.segment_to(point, "l"),
                PathCommand::CubicTo {
                    control1,
                    control2,
                    point,
                } => self.cubic_to(control1, control2, point),
                PathCommand::QuadTo { control, point } => {
                    let lift = |from: Point, to: Point| {
                        Point::new(
                            Twip(from.x.raw() + (to.x.raw() - from.x.raw()) * 2 / 3),
                            Twip(from.y.raw() + (to.y.raw() - from.y.raw()) * 2 / 3),
                        )
                    };
                    self.cubic_to(lift(current, control), lift(point, control), point);
                }
            }
            current = command.endpoint().unwrap_or(current);
        }
        if closed {
            self.op("h");
        }
    }

    fn move_to_point(&mut self, point: Point) {
        self.segment_to(point, "m");
    }

    fn segment_to(&mut self, point: Point, op: &str) {
        self.bytes.extend_from_slice(
            format!(
                "{} {} {op}\n",
                num(pt(point.x)),
                num(self.height - pt(point.y))
            )
            .as_bytes(),
        );
    }

    fn cubic_to(&mut self, control1: Point, control2: Point, point: Point) {
        self.bytes.extend_from_slice(
            format!(
                "{} {} {} {} {} {} c\n",
                num(pt(control1.x)),
                num(self.height - pt(control1.y)),
                num(pt(control2.x)),
                num(self.height - pt(control2.y)),
                num(pt(point.x)),
                num(self.height - pt(point.y))
            )
            .as_bytes(),
        );
    }

    fn line(&mut self, from: Point, to: Point) {
        self.bytes.extend_from_slice(
            format!(
                "{} {} m\n{} {} l\n",
                num(pt(from.x)),
                num(self.height - pt(from.y)),
                num(pt(to.x)),
                num(self.height - pt(to.y))
            )
            .as_bytes(),
        );
    }

    fn geometry(&mut self, geometry: &ShapeGeometry) {
        match geometry {
            ShapeGeometry::Rect { rect } => self.path_rect(*rect),
            ShapeGeometry::Ellipse { rect } => self.path_ellipse(*rect),
            ShapeGeometry::RoundedRect { rect, radius } => self.path_rounded_rect(*rect, *radius),
            ShapeGeometry::Path {
                commands, closed, ..
            } => self.path_commands(commands, *closed),
            ShapeGeometry::Line { from, to } => self.line(*from, *to),
        }
    }

    fn rule(&mut self, x: f32, y: f32, width: f32, thickness: f32, color: [u8; 4]) {
        let height = thickness.max(MIN_DECORATION_POINTS);
        self.set_fill_color(Color {
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        });
        self.bytes.extend_from_slice(
            format!(
                "{} {} {} {} re f\n",
                num(x),
                num(y - height / 2.0),
                num(width),
                num(height)
            )
            .as_bytes(),
        );
    }

    fn arrowhead(
        &mut self,
        tip: (f32, f32),
        other: (f32, f32),
        end: &LineEnd,
        width: f32,
        color: [u8; 4],
    ) {
        if matches!(end.kind, LineEndKind::None) {
            return;
        }
        let (dx, dy) = (tip.0 - other.0, tip.1 - other.1);
        let length_of_segment = dx.hypot(dy);
        if length_of_segment <= f32::EPSILON {
            return;
        }
        let (ux, uy) = (dx / length_of_segment, dy / length_of_segment);
        let (px, py) = (-uy, ux);
        let half_w = width * size_factor(end.width) * 1.5;
        let length = width * size_factor(end.length) * 3.0;
        let base = (tip.0 - ux * length, tip.1 - uy * length);
        let left = (base.0 + px * half_w, base.1 + py * half_w);
        let right = (base.0 - px * half_w, base.1 - py * half_w);
        self.set_fill_color(Color {
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        });
        let mut path = String::new();
        match end.kind {
            LineEndKind::Triangle | LineEndKind::Arrow => {
                path.push_str(&format!(
                    "{} {} m\n{} {} l\n{} {} l\nh\n",
                    num(tip.0),
                    num(tip.1),
                    num(left.0),
                    num(left.1),
                    num(right.0),
                    num(right.1)
                ));
            }
            LineEndKind::Stealth => {
                let notch = (tip.0 - ux * length * 0.6, tip.1 - uy * length * 0.6);
                path.push_str(&format!(
                    "{} {} m\n{} {} l\n{} {} l\n{} {} l\nh\n",
                    num(tip.0),
                    num(tip.1),
                    num(left.0),
                    num(left.1),
                    num(notch.0),
                    num(notch.1),
                    num(right.0),
                    num(right.1)
                ));
            }
            LineEndKind::Diamond => {
                let far = (tip.0 - ux * length * 2.0, tip.1 - uy * length * 2.0);
                path.push_str(&format!(
                    "{} {} m\n{} {} l\n{} {} l\n{} {} l\nh\n",
                    num(tip.0),
                    num(tip.1),
                    num(left.0),
                    num(left.1),
                    num(far.0),
                    num(far.1),
                    num(right.0),
                    num(right.1)
                ));
            }
            LineEndKind::Oval => {
                let radius = half_w.max(length / 2.0);
                let center = (tip.0 - ux * radius, tip.1 - uy * radius);
                self.path_ellipse_points(
                    center.0 - radius,
                    center.1 - radius,
                    radius * 2.0,
                    radius * 2.0,
                );
                self.op("f");
                return;
            }
            LineEndKind::None => return,
        }
        self.bytes.extend_from_slice(path.as_bytes());
        self.op("f");
    }

    fn set_fill_color(&mut self, color: Color) {
        self.bytes.extend_from_slice(
            format!(
                "{} {} {} rg\n",
                channel(color.r),
                channel(color.g),
                channel(color.b)
            )
            .as_bytes(),
        );
    }

    fn set_stroke_color(&mut self, color: [u8; 4]) {
        self.bytes.extend_from_slice(
            format!(
                "{} {} {} RG\n",
                channel(color[0]),
                channel(color[1]),
                channel(color[2])
            )
            .as_bytes(),
        );
    }

    fn set_stroke(&mut self, stroke: &Stroke) {
        self.set_stroke_color([
            stroke.color.r,
            stroke.color.g,
            stroke.color.b,
            stroke.color.a,
        ]);
        self.bytes.extend_from_slice(
            format!("{} w\n", num((stroke.width * PX96_TO_POINTS).max(0.1))).as_bytes(),
        );
    }

    fn set_dash(&mut self, dash: DashStyle, width: f32) {
        let unit = width.max(0.1);
        let pattern: &[f32] = match dash {
            DashStyle::Solid => &[],
            DashStyle::Dot | DashStyle::SystemDot => &[1.0, 2.0],
            DashStyle::Dash | DashStyle::SystemDash => &[4.0, 3.0],
            DashStyle::LargeDash => &[8.0, 3.0],
            DashStyle::DashDot | DashStyle::SystemDashDot => &[4.0, 3.0, 1.0, 3.0],
            DashStyle::LargeDashDot => &[8.0, 3.0, 1.0, 3.0],
            DashStyle::LargeDashDotDot | DashStyle::SystemDashDotDot => {
                &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0]
            }
        };
        if pattern.is_empty() {
            self.op("[] 0 d");
            return;
        }
        let values: Vec<String> = pattern.iter().map(|step| num(step * unit)).collect();
        self.bytes
            .extend_from_slice(format!("[{}] 0 d\n", values.join(" ")).as_bytes());
    }

    fn concat_transform(&mut self, transform: &ShapeTransform) {
        let cx = pt(transform.center.x);
        let cy = self.height - pt(transform.center.y);
        let (sx, sy) = (
            if transform.flip_h { -1.0_f32 } else { 1.0 },
            if transform.flip_v { -1.0_f32 } else { 1.0 },
        );
        let angle = f32::from(i16::try_from(transform.rotation / 60_000).unwrap_or(0)).to_radians();
        let (sin, cos) = angle.sin_cos();
        let (a, b, c, d) = (cos * sx, -sin * sx, sin * sy, cos * sy);
        let e = cx - (a * cx + c * cy);
        let f = cy - (b * cx + d * cy);
        self.bytes.extend_from_slice(
            format!(
                "{} {} {} {} {} {} cm\n",
                num(a),
                num(b),
                num(c),
                num(d),
                num(e),
                num(f)
            )
            .as_bytes(),
        );
    }
}

fn size_factor(size: Option<LineEndSize>) -> f32 {
    match size {
        Some(LineEndSize::Small) => 0.75,
        None | Some(LineEndSize::Medium) => 1.0,
        Some(LineEndSize::Large) => 1.5,
    }
}

fn pt(value: Twip) -> f32 {
    value.raw() as f32 / TWIPS_PER_POINT
}

fn advance_units(face: &FontRef<'_>, glyph: u16) -> f32 {
    face.glyph_metrics(FontSize::unscaled(), LocationRef::default())
        .advance_width(skrifa_docs::GlyphId::new(u32::from(glyph)))
        .unwrap_or(0.0)
}

fn cropped_placement(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    crop: &CropRect,
) -> Option<(f32, f32, f32, f32)> {
    let full = CROP_FULL as f32;
    let left = crop.left.clamp(0, CROP_FULL) as f32 / full;
    let right = crop.right.clamp(0, CROP_FULL) as f32 / full;
    let top = crop.top.clamp(0, CROP_FULL) as f32 / full;
    let bottom = crop.bottom.clamp(0, CROP_FULL) as f32 / full;
    let visible_w = 1.0 - left - right;
    let visible_h = 1.0 - top - bottom;
    if visible_w <= f32::EPSILON || visible_h <= f32::EPSILON {
        return None;
    }
    let full_w = width / visible_w;
    let full_h = height / visible_h;
    Some((x - left * full_w, y - bottom * full_h, full_w, full_h))
}

fn geometry_bounds(geometry: &ShapeGeometry) -> Option<Rect> {
    match geometry {
        ShapeGeometry::Rect { rect }
        | ShapeGeometry::Ellipse { rect }
        | ShapeGeometry::RoundedRect { rect, .. } => Some(*rect),
        ShapeGeometry::Path { commands, .. } => {
            let points: Vec<Point> = commands
                .iter()
                .flat_map(|command| command.points())
                .collect();
            let points = &points[..];
            let first = points.first()?;
            let (mut min_x, mut min_y, mut max_x, mut max_y) =
                (first.x.raw(), first.y.raw(), first.x.raw(), first.y.raw());
            for point in points {
                min_x = min_x.min(point.x.raw());
                min_y = min_y.min(point.y.raw());
                max_x = max_x.max(point.x.raw());
                max_y = max_y.max(point.y.raw());
            }
            Some(Rect::new(
                Point::new(Twip(min_x), Twip(min_y)),
                crate::docs::layout::units::Size::new(Twip(max_x - min_x), Twip(max_y - min_y)),
            ))
        }
        ShapeGeometry::Line { .. } => None,
    }
}

fn shading_dictionary(
    gradient: &Gradient,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Option<String> {
    if gradient.stops.is_empty() {
        return None;
    }
    let function = stitched_function(gradient);
    let coords = match gradient.kind {
        GradientKind::Linear { angle_deg } => {
            let angle = angle_deg.to_radians();
            let (sin, cos) = angle.sin_cos();
            let (dx, dy) = (cos, -sin);
            let half = (width * dx.abs() + height * dy.abs()) / 2.0;
            let (cx, cy) = (x + width / 2.0, y + height / 2.0);
            format!(
                "/Coords[{} {} {} {}]",
                num(cx - dx * half),
                num(cy - dy * half),
                num(cx + dx * half),
                num(cy + dy * half)
            )
        }
        GradientKind::Radial => {
            let (cx, cy) = (x + width / 2.0, y + height / 2.0);
            let radius = (width * width + height * height).sqrt() / 2.0;
            format!(
                "/Coords[{} {} 0 {} {} {}]",
                num(cx),
                num(cy),
                num(cx),
                num(cy),
                num(radius)
            )
        }
    };
    let shading_type = match gradient.kind {
        GradientKind::Linear { .. } => 2,
        GradientKind::Radial => 3,
    };
    Some(format!(
        "<</ShadingType {shading_type}/ColorSpace/DeviceRGB{coords}/Function {function}/Extend[true true]>>"
    ))
}

fn stitched_function(gradient: &Gradient) -> String {
    let mut stops = gradient.stops.clone();
    stops.sort_by(|a, b| a.position.total_cmp(&b.position));
    if stops.len() == 1 {
        let color = stops[0].color;
        return exponential(color, color);
    }
    let mut functions = Vec::new();
    let mut bounds = Vec::new();
    let mut encode = Vec::new();
    for pair in stops.windows(2) {
        functions.push(exponential(pair[0].color, pair[1].color));
        encode.push("0 1".to_owned());
    }
    for stop in &stops[1..stops.len() - 1] {
        bounds.push(num(stop.position.clamp(0.0, 1.0)));
    }
    if functions.len() == 1 {
        return functions.remove(0);
    }
    format!(
        "<</FunctionType 3/Domain[0 1]/Functions[{}]/Bounds[{}]/Encode[{}]>>",
        functions.join(""),
        bounds.join(" "),
        encode.join(" ")
    )
}

fn exponential(from: Color, to: Color) -> String {
    format!(
        "<</FunctionType 2/Domain[0 1]/C0[{} {} {}]/C1[{} {} {}]/N 1>>",
        channel(from.r),
        channel(from.g),
        channel(from.b),
        channel(to.r),
        channel(to.g),
        channel(to.b)
    )
}

fn close_tj(array: &mut String, open: bool) {
    if array.ends_with("[<") {
        array.truncate(array.len() - 2);
        return;
    }
    if open {
        array.push('>');
    }
    array.push_str("] TJ\n");
}

#[cfg(test)]
mod path_tests {
    use super::*;

    fn stream(commands: &[PathCommand], closed: bool) -> String {
        let mut content = Content {
            bytes: Vec::new(),
            height: 100.0,
            clips: 0,
        };
        content.path_commands(commands, closed);
        String::from_utf8(content.bytes).expect("ascii operators")
    }

    fn cubic_operands(stream: &str) -> Vec<f32> {
        let line = stream
            .lines()
            .find(|line| line.ends_with(" c"))
            .expect("a cubic operator");
        line.trim_end_matches(" c")
            .split_whitespace()
            .map(|n| n.parse().expect("numeric operand"))
            .collect()
    }

    #[test]
    fn a_cubic_emits_one_c_operator_with_both_controls() {
        let out = stream(
            &[
                PathCommand::MoveTo {
                    point: Point::new(Twip(0), Twip(0)),
                },
                PathCommand::CubicTo {
                    control1: Point::new(Twip(200), Twip(400)),
                    control2: Point::new(Twip(400), Twip(400)),
                    point: Point::new(Twip(600), Twip(0)),
                },
            ],
            false,
        );
        assert_eq!(out.matches(" c\n").count(), 1, "exactly one curve: {out}");
        assert_eq!(
            cubic_operands(&out),
            vec![10.0, 80.0, 20.0, 80.0, 30.0, 100.0]
        );
    }

    #[test]
    fn a_quadratic_is_promoted_to_the_exact_equivalent_cubic() {
        let out = stream(
            &[
                PathCommand::MoveTo {
                    point: Point::new(Twip(0), Twip(0)),
                },
                PathCommand::QuadTo {
                    control: Point::new(Twip(300), Twip(600)),
                    point: Point::new(Twip(600), Twip(0)),
                },
            ],
            false,
        );
        assert_eq!(
            out.matches(" c\n").count(),
            1,
            "promoted to one cubic: {out}"
        );
        assert_eq!(
            cubic_operands(&out),
            vec![10.0, 80.0, 20.0, 80.0, 30.0, 100.0]
        );
    }

    #[test]
    fn a_closed_path_emits_h_and_an_open_one_does_not() {
        let commands = [
            PathCommand::MoveTo {
                point: Point::new(Twip(0), Twip(0)),
            },
            PathCommand::LineTo {
                point: Point::new(Twip(200), Twip(0)),
            },
            PathCommand::LineTo {
                point: Point::new(Twip(200), Twip(200)),
            },
        ];
        assert!(stream(&commands, true).contains("h\n"));
        assert!(!stream(&commands, false).contains("h\n"));
    }
}

#[derive(Default)]
struct PdfGlyphPen {
    commands: String,
    origin: (f32, f32),
    scale: f32,
    current: (f32, f32),
}
impl PdfGlyphPen {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.origin.0 + x * self.scale, self.origin.1 + y)
    }
}
impl OutlinePen for PdfGlyphPen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.current = (x, y);
        self.commands
            .push_str(&format!("{} {} m\n", num(x), num(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.current = (x, y);
        self.commands
            .push_str(&format!("{} {} l\n", num(x), num(y)));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (cx, cy) = self.point(cx, cy);
        let (x, y) = self.point(x, y);
        let (px, py) = self.current;
        self.commands.push_str(&format!(
            "{} {} {} {} {} {} c\n",
            num(px + (cx - px) * 2.0 / 3.0),
            num(py + (cy - py) * 2.0 / 3.0),
            num(x + (cx - x) * 2.0 / 3.0),
            num(y + (cy - y) * 2.0 / 3.0),
            num(x),
            num(y)
        ));
        self.current = (x, y);
    }
    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        let (cx, cy) = self.point(cx, cy);
        let (dx, dy) = self.point(dx, dy);
        let (x, y) = self.point(x, y);
        self.commands.push_str(&format!(
            "{} {} {} {} {} {} c\n",
            num(cx),
            num(cy),
            num(dx),
            num(dy),
            num(x),
            num(y)
        ));
        self.current = (x, y);
    }
    fn close(&mut self) {
        self.commands.push_str("h\n");
    }
}
