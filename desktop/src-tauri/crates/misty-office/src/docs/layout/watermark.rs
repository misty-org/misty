use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Document, SectionId, Watermark, WatermarkContent, WatermarkLayout, WatermarkText,
};

use crate::docs::layout::model::{ModelPos, ModelRange};

use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::page::{PaginatedLayout, PlacedWatermark, PlacedWatermarkContent};
use crate::docs::layout::text::{Decoration, GlyphRun, LineShaper, StyledRun};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

const AUTO_FIT_REFERENCE: Twip = Twip(2_000);

const AUTO_FIT_FRACTION: f32 = 0.85;

const DIAGONAL_ROTATION: i32 = 315 * 60_000;

const SEMI_TRANSPARENT_ALPHA: f32 = 0.5;

pub(crate) fn place_watermarks(
    layout: &mut PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
) {
    let sections = &document.definitions().sections;
    if sections.iter().all(|section| section.watermark.is_none()) {
        return;
    }
    let mut resolved: Vec<(SectionId, Size, Option<PlacedWatermark>)> = Vec::new();
    for page in &mut layout.pages {
        let Some(watermark) = sections
            .iter()
            .find(|section| section.id == page.section)
            .and_then(|section| section.watermark.as_ref())
        else {
            continue;
        };
        let cached = resolved
            .iter()
            .find(|(id, size, _)| *id == page.section && *size == page.page_size);
        let stamp = match cached {
            Some((_, _, stamp)) => stamp.clone(),
            None => {
                let stamp = resolve_watermark(watermark, page.page_size, shaper);
                resolved.push((page.section, page.page_size, stamp.clone()));
                stamp
            }
        };
        page.watermark = stamp;
    }
}

fn resolve_watermark(
    watermark: &Watermark,
    page_size: Size,
    shaper: &dyn LineShaper,
) -> Option<PlacedWatermark> {
    let transform = match watermark.layout {
        WatermarkLayout::Diagonal => Some(ShapeTransform {
            rotation: DIAGONAL_ROTATION,
            flip_h: false,
            flip_v: false,
            center: page_centre(page_size),
        }),
        WatermarkLayout::Horizontal => None,
    };
    let content = match &watermark.content {
        WatermarkContent::Text(text) => resolve_text(text, watermark, page_size, shaper)
            .map(|runs| PlacedWatermarkContent::Text { runs })?,
        WatermarkContent::Picture(picture) => PlacedWatermarkContent::Picture {
            media: picture.media.node_id().to_string(),
            rect: picture_rect(picture.scale_percent, page_size),
            opacity: picture_opacity(picture.washout, watermark.semi_transparent),
        },
    };
    Some(PlacedWatermark { content, transform })
}

fn page_centre(page_size: Size) -> Point {
    Point::new(
        Twip(page_size.width.raw() / 2),
        Twip(page_size.height.raw() / 2),
    )
}

fn fitted_length(layout: WatermarkLayout, page_size: Size, aspect: f32) -> f32 {
    let w = page_size.width.raw() as f32;
    let h = page_size.height.raw() as f32;
    let (sin, cos) = match layout {
        WatermarkLayout::Diagonal => {
            let theta = (f64::from(DIAGONAL_ROTATION) / 60_000.0).to_radians();
            (theta.sin().abs() as f32, theta.cos().abs() as f32)
        }
        WatermarkLayout::Horizontal => (0.0, 1.0),
    };
    let bound = |extent: f32, along: f32, across: f32| {
        let per_unit = along + aspect * across;
        if per_unit > f32::EPSILON {
            extent / per_unit
        } else {
            f32::MAX
        }
    };
    bound(w, cos, sin).min(bound(h, sin, cos))
}

fn resolve_text(
    text: &WatermarkText,
    watermark: &Watermark,
    page_size: Size,
    shaper: &dyn LineShaper,
) -> Option<Vec<GlyphRun>> {
    if text.text.trim().is_empty() {
        return None;
    }
    let mut color = [text.color.r, text.color.g, text.color.b, text.color.a];
    if watermark.semi_transparent {
        color[3] = (f32::from(color[3]) * SEMI_TRANSPARENT_ALPHA).round() as u8;
    }

    let size = match text.size_half_points {
        Some(half_points) => Twip(i32::try_from(half_points).unwrap_or(i32::MAX) * 10),
        None => {
            let reference = shape_once(text, color, AUTO_FIT_REFERENCE, shaper)?;
            let advance = reference.1.raw() as f32;
            if advance <= 0.0 {
                return None;
            }
            let aspect = reference.3.raw().max(0) as f32 / advance;
            let page_fit = fitted_length(watermark.layout, page_size, aspect) * AUTO_FIT_FRACTION;
            let target = text.shape_box.map_or(page_fit, |shape_box| {
                let width = shape_box.width_twips as f32;
                let box_aspect = shape_box.height_twips as f32 / width;
                width.min(fitted_length(watermark.layout, page_size, box_aspect))
            });
            Twip(((AUTO_FIT_REFERENCE.raw() as f32) * (target / advance)).round() as i32)
        }
    };
    let (mut runs, advance, ascent) = {
        let (runs, advance, ascent, _) = shape_once(text, color, size, shaper)?;
        (runs, advance, ascent)
    };
    if runs.is_empty() {
        return None;
    }

    let centre = page_centre(page_size);
    let dx = Twip(centre.x.raw() - advance.raw() / 2);
    let dy = Twip(centre.y.raw() - ascent.raw() / 2);
    for run in &mut runs {
        run.origin = Point::new(
            Twip(run.origin.x.raw() + dx.raw()),
            Twip(run.origin.y.raw() + dy.raw()),
        );
    }
    Some(runs)
}

fn shape_once(
    text: &WatermarkText,
    color: [u8; 4],
    size: Twip,
    shaper: &dyn LineShaper,
) -> Option<(Vec<GlyphRun>, Twip, Twip, Twip)> {
    let styled = StyledRun {
        text: text.text.as_str().into(),
        requested_family: text.font.as_ref().map(|font| font.name.as_str().into()),
        requested_family_kind: None,
        font: crate::docs::layout::fonts::face_id(text.bold, text.italic),
        size,
        character_scale_percent: 100,
        bold: text.bold,
        italic: text.italic,
        letter_spacing: Twip::ZERO,
        color,
        decoration: Decoration::default(),
        highlight: None,
        shading: None,
        baseline_shift: Twip::ZERO,
    };
    let node = NodeId::from_parts(1, 1).expect("1/1 is a valid node id");
    let range = ModelRange::new(ModelPos::new(node, 0), ModelPos::new(node, 0));
    let layout = shaper.shape_paragraph(
        &[styled],
        crate::docs::layout::tabs::unwrapped_constraints(),
        range,
    );
    let line = layout.lines.first()?;
    let runs: Vec<GlyphRun> = line.runs.clone();
    let advance = runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .fold(Twip::ZERO, |sum, glyph| sum + glyph.advance);
    Some((runs, advance, line.ascent, line.ascent + line.descent))
}

fn picture_rect(scale_percent: Option<u32>, page_size: Size) -> Rect {
    let shorter = page_size.width.raw().min(page_size.height.raw());
    let side = match scale_percent {
        Some(percent) => (i64::from(shorter) * i64::from(percent) / 100) as i32,
        None => (shorter as f32 * AUTO_FIT_FRACTION).round() as i32,
    }
    .max(1);
    Rect::new(
        Point::new(
            Twip((page_size.width.raw() - side) / 2),
            Twip((page_size.height.raw() - side) / 2),
        ),
        Size::new(Twip(side), Twip(side)),
    )
}

fn picture_opacity(washout: bool, semi_transparent: bool) -> Option<u32> {
    match (washout, semi_transparent) {
        (true, _) => Some(20_000),
        (false, true) => Some(50_000),
        (false, false) => None,
    }
}
