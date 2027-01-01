use std::collections::BTreeMap;

use crate::docs::model::v1::{
    FontName, HeaderFooterId, HeaderFooterKind, MAX_WATERMARK_TEXT_BYTES, MediaId, Rgba,
    SectionBoundary, Watermark, WatermarkContent, WatermarkLayout, WatermarkPicture, WatermarkText,
};
use crate::docs::model::v1::{MAX_WATERMARK_BOX_TWIPS, WatermarkBox};

use crate::docs::import::vml::{VmlColor, VmlDrawing};

const TEXT_WATERMARK_ID_PREFIX: &str = "powerpluswatermarkobject";

const PICTURE_WATERMARK_ID_PREFIX: &str = "wordpicturewatermark";

const PLAIN_TEXT_WORDART_TYPE: &str = "_x0000_t136";

const DIAGONAL_ROTATION_DEGREES: f64 = 315.0;

const ROTATION_EPSILON: f64 = 0.5;

const AUTO_FONT_SIZE_CEILING_POINTS: f64 = 1.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WatermarkLoss {
    NothingToStamp,
    UnresolvedMedia,
    WrongContainer,
    Duplicate,
}

impl WatermarkLoss {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::NothingToStamp => "nothing-to-stamp",
            Self::UnresolvedMedia => "unresolved-media",
            Self::WrongContainer => "wrong-container",
            Self::Duplicate => "duplicate",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Recognised {
    pub content: RecognisedContent,
    pub layout: WatermarkLayout,
    pub semi_transparent: bool,
    pub header_only: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RecognisedContent {
    Text(WatermarkText),
    Picture { image_rid: String, washout: bool },
    Lost(WatermarkLoss),
}

impl Recognised {
    pub(crate) fn into_watermark(
        self,
        resolve_media: impl FnOnce(&str) -> Option<MediaId>,
    ) -> Result<Watermark, WatermarkLoss> {
        let content = match self.content {
            RecognisedContent::Text(text) => WatermarkContent::Text(text),
            RecognisedContent::Picture { image_rid, washout } => {
                let media = resolve_media(&image_rid).ok_or(WatermarkLoss::UnresolvedMedia)?;
                WatermarkContent::Picture(WatermarkPicture {
                    media,
                    scale_percent: None,
                    washout,
                })
            }
            RecognisedContent::Lost(loss) => return Err(loss),
        };
        Ok(Watermark {
            content,
            layout: self.layout,
            semi_transparent: self.semi_transparent,
        })
    }
}

pub(crate) fn recognise(drawing: &VmlDrawing) -> Option<Recognised> {
    let id = drawing
        .id
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_plain_text_wordart = drawing
        .shape_type
        .as_deref()
        .map(|value| value.trim_start_matches('#').to_ascii_lowercase())
        .is_some_and(|value| value == PLAIN_TEXT_WORDART_TYPE);

    let by_text_id = id.starts_with(TEXT_WATERMARK_ID_PREFIX);
    let by_picture_id = id.starts_with(PICTURE_WATERMARK_ID_PREFIX);
    let by_geometry = !by_text_id && !by_picture_id && is_plain_text_wordart;

    let is_watermark_markup =
        by_text_id || by_picture_id || (by_geometry && drawing.textpath.is_some());
    if !is_watermark_markup {
        return None;
    }

    let semi_transparent = is_semi_transparent(drawing);
    let layout = layout_of(drawing);
    let header_only = by_geometry;

    let content = if by_picture_id {
        match drawing.image_rid.as_deref() {
            Some(rid) if !rid.is_empty() => RecognisedContent::Picture {
                image_rid: rid.to_owned(),
                washout: drawing.image_effects.washed_out(),
            },
            _ => RecognisedContent::Lost(WatermarkLoss::NothingToStamp),
        }
    } else {
        match watermark_text(drawing) {
            Some(text) => RecognisedContent::Text(text),
            None => RecognisedContent::Lost(WatermarkLoss::NothingToStamp),
        }
    };

    Some(Recognised {
        content,
        layout,
        semi_transparent,
        header_only,
    })
}

fn watermark_text(drawing: &VmlDrawing) -> Option<WatermarkText> {
    let textpath = drawing.textpath.as_ref()?;
    if !textpath.on {
        return None;
    }
    let string = textpath.string.as_deref()?;
    let text: String = string
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.trim().is_empty() || text.len() > MAX_WATERMARK_TEXT_BYTES {
        return None;
    }
    Some(WatermarkText {
        text,
        font: textpath
            .font_family
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| FontName {
                name: name.to_owned(),
            }),
        size_half_points: size_half_points(textpath.font_size_points),
        color: ink(drawing.fill.color),
        bold: textpath.bold,
        italic: textpath.italic,
        shape_box: shape_box(drawing),
    })
}

fn shape_box(drawing: &VmlDrawing) -> Option<WatermarkBox> {
    let side = |value: Option<i64>| {
        value
            .and_then(|twips| u32::try_from(twips).ok())
            .filter(|twips| (1..=MAX_WATERMARK_BOX_TWIPS).contains(twips))
    };
    Some(WatermarkBox {
        width_twips: side(drawing.position.width)?,
        height_twips: side(drawing.position.height)?,
    })
}

const DEFAULT_WATERMARK_GREY: Rgba = Rgba {
    r: 0xc0,
    g: 0xc0,
    b: 0xc0,
    a: 255,
};

fn ink(color: Option<VmlColor>) -> Rgba {
    match color {
        Some(color) => Rgba {
            r: color.r,
            g: color.g,
            b: color.b,
            a: 255,
        },
        None => DEFAULT_WATERMARK_GREY,
    }
}

fn size_half_points(points: Option<f64>) -> Option<u32> {
    let points = points?;
    if !points.is_finite() || points <= AUTO_FONT_SIZE_CEILING_POINTS {
        return None;
    }
    let half_points = (points * 2.0).round();
    (2.0..=3_276.0)
        .contains(&half_points)
        .then_some(half_points as u32)
}

fn is_semi_transparent(drawing: &VmlDrawing) -> bool {
    drawing.fill.opacity.is_some_and(|alpha| alpha < 255)
}

fn layout_of(drawing: &VmlDrawing) -> WatermarkLayout {
    let Some(degrees) = drawing.rotation_degrees else {
        return WatermarkLayout::Horizontal;
    };
    let normalised = degrees.rem_euclid(360.0);
    if (normalised - DIAGONAL_ROTATION_DEGREES).abs() <= ROTATION_EPSILON {
        WatermarkLayout::Diagonal
    } else {
        WatermarkLayout::Horizontal
    }
}

pub(crate) fn lift_header_watermarks(
    sections: &mut [SectionBoundary],
    by_header: &BTreeMap<HeaderFooterId, Watermark>,
) {
    if by_header.is_empty() {
        return;
    }
    for section in sections {
        if section.watermark.is_some() {
            continue;
        }
        section.watermark = [
            HeaderFooterKind::Default,
            HeaderFooterKind::First,
            HeaderFooterKind::Even,
        ]
        .into_iter()
        .find_map(|kind| {
            section
                .headers
                .iter()
                .find(|reference| reference.kind == kind)
                .and_then(|reference| by_header.get(&reference.reference))
                .cloned()
        });
    }
}
