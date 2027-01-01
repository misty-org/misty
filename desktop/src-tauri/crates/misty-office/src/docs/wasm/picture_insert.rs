// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::refusal;
use crate::docs::edit::{FormatDelta, Mint, Operation, Pos, Range as EditRange};
use crate::docs::layout::compose::{ComposeOptions, compose_page_with};
use crate::docs::layout::document_layout::paginate_document;
use crate::docs::layout::formatting_marks::FormattingMarks;
use crate::docs::model::IdGenerator;
use crate::docs::model::v1::{
    BlockNode, Definitions, Document, Paragraph, SectionBoundary, VerticalAlignment,
};
use crate::docs::render::{RegistryFontSource, Surface, render};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{
    BorrowedMedia, ClipboardRun, WasmDocument, parse_hex_color, parse_highlight,
    parse_underline_style, to_js,
};

pub(crate) const MAX_PAGES: usize = 8;

pub(crate) const MAX_PICTURE_PIXELS: u64 = 36_000_000;

const MIN_DPI: f32 = 72.0;
const MAX_DPI: f32 = 288.0;

const SCRATCH_PAGE_HEIGHT: i32 = 31_680;

#[wasm_bindgen]
#[derive(Debug)]
pub struct PictureRaster {
    png: Vec<u8>,
    width_px: u32,
    height_px: u32,
    dpi: f32,
}

#[wasm_bindgen]
impl PictureRaster {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn png(&self) -> Vec<u8> {
        self.png.clone()
    }

    #[wasm_bindgen(getter, js_name = widthPx)]
    #[must_use]
    pub fn width_px(&self) -> u32 {
        self.width_px
    }

    #[wasm_bindgen(getter, js_name = heightPx)]
    #[must_use]
    pub fn height_px(&self) -> u32 {
        self.height_px
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn dpi(&self) -> f32 {
        self.dpi
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = rasterizeClipboard)]
    pub fn rasterize_clipboard(
        &self,
        node: &str,
        runs_json: &str,
        dpi: f32,
    ) -> Result<PictureRaster, JsValue> {
        self.rasterize_clipboard_inner(node, runs_json, dpi)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn rasterize_clipboard_inner(
        &self,
        node: &str,
        runs_json: &str,
        dpi: f32,
    ) -> Result<PictureRaster, String> {
        let runs: Vec<ClipboardRun> = serde_json::from_str(runs_json)
            .map_err(|e| format!("invalid clipboard payload: {e}"))?;
        let dpi = if dpi.is_finite() {
            dpi.clamp(MIN_DPI, MAX_DPI)
        } else {
            96.0
        };
        let scratch = self.scratch_document(node, &runs)?;
        let layout = paginate_document(&scratch, &self.shaper);
        if layout.pages.len() > MAX_PAGES {
            return Err(too_large());
        }
        let registry = self.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        let media = BorrowedMedia(self.resources.as_map());
        let options = ComposeOptions {
            marks: FormattingMarks::default(),
        };

        let mut painted = Vec::with_capacity(layout.pages.len());
        for page in &layout.pages {
            let width_px = page.page_size.width.to_device_px(dpi).ceil() as u32;
            let height_px = page.page_size.height.to_device_px(dpi).ceil() as u32;
            if u64::from(width_px) * u64::from(height_px) > MAX_PICTURE_PIXELS {
                return Err(too_large());
            }
            let mut surface = Surface::transparent(width_px.max(1), height_px.max(1))
                .map_err(|e| format!("allocate surface: {e:?}"))?;
            render(
                &compose_page_with(page, &options),
                &mut surface,
                dpi,
                &fonts,
                &media,
            );
            if let Some(ink) = ink_bounds(&surface) {
                painted.push((surface, ink));
            }
        }
        let Some(picture) = stitch(&painted)? else {
            return Err(refusal::marked(
                "paste.picture-empty",
                "There is nothing visible on the clipboard to paste as a picture.",
            ));
        };
        let png = picture
            .encode_png()
            .map_err(|e| format!("encode picture: {e:?}"))?;
        Ok(PictureRaster {
            png,
            width_px: picture.width(),
            height_px: picture.height(),
            dpi,
        })
    }

    fn scratch_document(&self, node: &str, runs: &[ClipboardRun]) -> Result<Document, String> {
        let mut ids = IdGenerator::new(1);
        let document_id = fresh(&mut ids)?;
        let first = fresh(&mut ids)?;
        let paragraph = || {
            BlockNode::Paragraph(Paragraph {
                id: first,
                properties: Default::default(),
                inlines: Vec::new(),
            })
        };
        let section = self.scratch_section(node);
        let live = self.document.definitions();
        let mut definitions = Definitions {
            styles: live.styles.clone(),
            abstract_numbering: live.abstract_numbering.clone(),
            numbering: live.numbering.clone(),
            document_defaults: live.document_defaults.clone(),
            latent_styles: live.latent_styles.clone(),
            font_table: live.font_table.clone(),
            font_scheme: live.font_scheme.clone(),
            color_scheme: live.color_scheme.clone(),
            ..Definitions::default()
        };
        definitions.sections.extend(section.clone());
        let mut document = match Document::new(document_id, vec![paragraph()], definitions) {
            Ok(document) => document,
            Err(_) => {
                let mut bare = Definitions::default();
                bare.sections.extend(section);
                Document::new(document_id, vec![paragraph()], bare)
                    .map_err(|e| format!("scratch document: {e}"))?
            }
        };

        let mut cursor = Pos::new(first, 0);
        for run in runs {
            if run.paragraph_break {
                let new_id = fresh(&mut ids)?;
                apply(
                    &mut document,
                    &mut ids,
                    &Operation::SplitParagraph {
                        at: cursor,
                        new_id,
                        properties: None,
                    },
                )?;
                cursor = Pos::new(new_id, 0);
                continue;
            }
            if run.text.is_empty() {
                continue;
            }
            let end = Pos::new(cursor.node, cursor.offset + run.text.len() as u32);
            apply(
                &mut document,
                &mut ids,
                &Operation::InsertText {
                    at: cursor,
                    text: run.text.clone(),
                },
            )?;
            let delta = clipboard_run_delta(run)?;
            if delta != FormatDelta::default() {
                apply(
                    &mut document,
                    &mut ids,
                    &Operation::FormatText {
                        range: EditRange { start: cursor, end },
                        delta,
                    },
                )?;
            }
            cursor = end;
        }
        Ok(document)
    }

    fn scratch_section(&self, node: &str) -> Option<SectionBoundary> {
        let id = self.section_of(node);
        let sections = &self.document.definitions().sections;
        let live = sections
            .iter()
            .find(|section| section.id.node_id() == id)
            .or_else(|| sections.first())?;
        let mut section = live.clone();
        let margins = &section.page_margins;
        let text_width = section.page_size.width_twips - margins.start_twips - margins.end_twips;
        let columns = i32::from(section.columns.count.max(1));
        let gap = section.columns.space_twips.unwrap_or(720);
        let column = if columns > 1 {
            section
                .columns
                .columns
                .first()
                .map(|first| first.width_twips)
                .unwrap_or((text_width - gap * (columns - 1)) / columns)
        } else {
            text_width
        }
        .max(720);
        section.page_size.width_twips = margins.start_twips + column + margins.end_twips;
        section.page_size.height_twips = SCRATCH_PAGE_HEIGHT;
        section.columns.count = 1;
        section.columns.columns.clear();
        section.columns.separator = None;
        section.headers.clear();
        section.footers.clear();
        section.title_page = None;
        section.vertical_alignment = None;
        section.page_borders = Default::default();
        section.line_numbering = Default::default();
        section.watermark = None;
        section.section_change = None;
        Some(section)
    }
}

fn fresh(ids: &mut IdGenerator) -> Result<crate::docs::model::NodeId, String> {
    ids.next_id().map_err(|_| "id space exhausted".to_owned())
}

fn apply(document: &mut Document, ids: &mut IdGenerator, op: &Operation) -> Result<(), String> {
    let mint = Mint::reserve(ids, 1).ok_or_else(|| "id space exhausted".to_owned())?;
    crate::docs::edit::apply(document, mint, op)
        .map(|_| ())
        .map_err(|e| format!("scratch edit: {e:?}"))
}

fn clipboard_run_delta(run: &ClipboardRun) -> Result<FormatDelta, String> {
    let underline_style = run
        .underline_style
        .as_deref()
        .map(parse_underline_style)
        .transpose()?;
    let underline_color = run
        .underline_color
        .as_deref()
        .map(|color| {
            parse_hex_color(color)
                .ok_or_else(|| format!("invalid clipboard underline color: {color}"))
        })
        .transpose()?
        .map(Some);
    Ok(FormatDelta {
        bold: run.bold,
        italic: run.italic,
        underline: run.underline,
        underline_style,
        underline_color,
        strike: run.strike,
        color: run.color.as_deref().and_then(parse_hex_color),
        highlight: run.highlight.as_deref().map(parse_highlight),
        size_half_points: run.size_half_points,
        vertical_alignment: run.vert_align.as_deref().map(|v| match v {
            "super" => VerticalAlignment::Superscript,
            "sub" => VerticalAlignment::Subscript,
            _ => VerticalAlignment::Baseline,
        }),
        font: run.font.clone(),
        rtl: None,
        character: None,
    })
}

type Ink = (u32, u32, u32, u32);

fn too_large() -> String {
    refusal::marked(
        "paste.picture-too-large",
        "The clipboard is too large to paste as one picture.",
    )
}

pub(crate) fn ink_bounds(surface: &Surface) -> Option<Ink> {
    let width = surface.width() as usize;
    let data = surface.data();
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for (row, pixels) in data.chunks_exact(width * 4).enumerate() {
        for (column, pixel) in pixels.chunks_exact(4).enumerate() {
            if pixel[3] != 0 {
                left = left.min(column);
                right = right.max(column + 1);
                top = top.min(row);
                bottom = bottom.max(row + 1);
            }
        }
    }
    (left != usize::MAX).then_some((left as u32, top as u32, right as u32, bottom as u32))
}

fn stitch(painted: &[(Surface, Ink)]) -> Result<Option<Surface>, String> {
    let Some(left) = painted.iter().map(|(_, ink)| ink.0).min() else {
        return Ok(None);
    };
    let right = painted.iter().map(|(_, ink)| ink.2).max().unwrap_or(left);
    let width = right.saturating_sub(left).max(1);
    let height: u32 = painted
        .iter()
        .map(|(_, (_, top, _, bottom))| bottom - top)
        .sum::<u32>()
        .max(1);
    if u64::from(width) * u64::from(height) > MAX_PICTURE_PIXELS {
        return Err(too_large());
    }
    let mut picture =
        Surface::transparent(width, height).map_err(|e| format!("allocate picture: {e:?}"))?;
    let mut y = 0i32;
    for (surface, (_, top, _, bottom)) in painted {
        picture.draw_surface(surface, -(left as i32), y - *top as i32);
        y += (bottom - top) as i32;
    }
    Ok(Some(picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_bounds_finds_the_painted_rectangle() {
        let mut surface = Surface::transparent(10, 10).unwrap();
        let dot = Surface::new(2, 3).unwrap();
        surface.draw_surface(&dot, 4, 5);
        assert_eq!(ink_bounds(&surface), Some((4, 5, 6, 8)));
        assert_eq!(ink_bounds(&Surface::transparent(3, 3).unwrap()), None);
    }
}
