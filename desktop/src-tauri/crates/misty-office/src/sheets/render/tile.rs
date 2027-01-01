//! Drawing one tile of a sheet, with cell text set the way its style asks.
//!
//! [`crate::sheets::layout::layout_tile`] says what each cell wants and how far
//! its text may be seen; this measures the text and breaks, shrinks, shortens or
//! turns it to fit.

use crate::sheets::layout::{Align, CellText, Tile, Upright, format_general_fit};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use tiny_skia::{Mask, Pixmap, Rect, Transform};

use crate::sheets::render::{
    Color, DEFAULT_FONT_PT, FillRule, GridGeometry, ImageReport, ImageSource, Ink, LayoutRect,
    Paint, PathBuilder, RenderError, TEXT_PAD_TWIPS, Viewport, draw_glyphs, draw_gridlines,
    draw_item, fonts, parse_hex_color, twips_to_px,
};

/// Rotation's own code for letters stacked upright.
const STACKED: u16 = 255;

/// Render a tile to a PNG, drawing the pictures `images` supplies.
///
/// # Errors
///
/// [`RenderError::InvalidSize`] when the viewport has no area.
pub fn render_tile_png(
    tile: &Tile,
    gridlines: bool,
    geometry: &GridGeometry,
    viewport: &Viewport,
    dpi: u32,
    images: &dyn ImageSource,
) -> Result<Vec<u8>, RenderError> {
    let width = twips_to_px(viewport.width, dpi).ceil() as u32;
    let height = twips_to_px(viewport.height, dpi).ceil() as u32;
    let mut pixmap =
        Pixmap::new(width, height).ok_or(RenderError::InvalidSize { width, height })?;
    pixmap.fill(Color::WHITE);
    if gridlines {
        draw_gridlines(&mut pixmap, geometry, viewport, dpi);
    }
    let mut report = ImageReport::default();
    for item in &tile.ground.items {
        draw_item(&mut pixmap, item, viewport, dpi, images, &mut report);
    }
    let mut mask = Mask::new(width, height).ok_or(RenderError::InvalidSize { width, height })?;
    for text in &tile.texts {
        Setting::new(text, viewport, dpi).draw(&mut pixmap, &mut mask);
    }
    for item in &tile.drawings.items {
        draw_item(&mut pixmap, item, viewport, dpi, images, &mut report);
    }
    pixmap.encode_png().map_err(|_| RenderError::Encode)
}

/// One cell's text while it is being fitted. Lengths are in pixels.
struct Setting<'a> {
    text: &'a CellText,
    viewport: &'a Viewport,
    dpi: u32,
    /// Font size in points, after any shrinking.
    pt: f32,
}

impl<'a> Setting<'a> {
    fn new(text: &'a CellText, viewport: &'a Viewport, dpi: u32) -> Self {
        Self {
            text,
            viewport,
            dpi,
            pt: text.font_pt.unwrap_or(DEFAULT_FONT_PT),
        }
    }

    fn px(&self, twips: i64) -> f32 {
        twips_to_px(twips, self.dpi)
    }

    fn twips(&self, px: f32) -> i64 {
        (px * 1440.0 / self.dpi as f32).round() as i64
    }

    fn size(&self) -> f32 {
        self.pt * self.dpi as f32 / 72.0
    }

    fn width(&self, line: &str) -> f32 {
        let text = self.text;
        let faces = fonts::TextFaces::new(text.font_name.as_deref(), text.bold, text.italic, line);
        line.chars()
            .map(|ch| crate::fonts::char_advance(&faces.resolve(ch), ch, self.size()))
            .sum()
    }

    /// A line's height, and what to add to it to reach the next one.
    fn line(&self) -> (f32, f32) {
        let text = self.text;
        let faces = fonts::TextFaces::new(
            text.font_name.as_deref(),
            text.bold,
            text.italic,
            &text.content,
        );
        let Ok(font) = FontRef::new(faces.primary()) else {
            return (self.size() * 1.2, 0.0);
        };
        let metrics = font.metrics(Size::new(self.size()), LocationRef::default());
        (metrics.ascent - metrics.descent, metrics.leading.max(0.0))
    }

    fn draw(mut self, pixmap: &mut Pixmap, mask: &mut Mask) {
        let text = self.text;
        let turned = matches!(text.rotation, 1..=180 | STACKED);
        let cell = self.px(text.rect.w);
        let room = cell - 2.0 * self.px(TEXT_PAD_TWIPS) - self.px(text.indent);
        let lines: Vec<String> = if text.rotation == STACKED {
            text.content
                .chars()
                .filter(|ch| !ch.is_control())
                .map(String::from)
                .collect()
        } else if turned {
            text.content.lines().map(str::to_owned).collect()
        } else if text.wrap {
            self.wrapped(room)
        } else {
            let line = text.content.replace(['\r', '\n'], "");
            if text.shrink {
                let width = self.width(&line);
                if width > room {
                    self.pt = (self.pt * room / width).max(1.0);
                }
            }
            vec![if text.number {
                self.fitted(line, cell)
            } else {
                line
            }]
        };
        if lines.is_empty() {
            return;
        }

        let (height, leading) = self.line();
        let widths: Vec<f32> = lines.iter().map(|line| self.width(line)).collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        let block = height * lines.len() as f32 + leading * (lines.len() - 1) as f32;

        // Where the block of lines sits, in the tile.
        let (x, y) = (
            self.px(text.rect.x - self.viewport.x),
            self.px(text.rect.y - self.viewport.y),
        );
        let tall = self.px(text.rect.h);
        let upright = |block: f32| match text.upright {
            Upright::Top => 0.0,
            Upright::Middle => (tall - block) / 2.0,
            Upright::Bottom => tall - block,
        };
        let mut transform = Transform::identity();
        // The box the lines are aligned in, and how.
        let (box_x, box_w, align, top) = if turned {
            let angle = match text.rotation {
                STACKED => 0.0,
                up @ 0..=90 => -f32::from(up),
                down => f32::from(down - 90),
            };
            let (sin, cos) = angle.to_radians().sin_cos();
            let across = (widest * cos).abs() + (block * sin).abs();
            let down = (widest * sin).abs() + (block * cos).abs();
            let pad = self.px(TEXT_PAD_TWIPS);
            let center_x = x + match text.align {
                Align::Left => pad + across / 2.0,
                Align::Center => cell / 2.0,
                Align::Right => cell - pad - across / 2.0,
            };
            let center_y = y + upright(down).max(0.0) + down / 2.0;
            transform = Transform::from_rotate_at(angle, center_x, center_y);
            (
                center_x - widest / 2.0,
                widest,
                Align::Center,
                center_y - block / 2.0,
            )
        } else {
            let indent = self.px(text.indent);
            let start = if text.align == Align::Left {
                indent
            } else {
                0.0
            };
            let inset = if text.align == Align::Center {
                0.0
            } else {
                indent
            };
            // Too tall for its cell, it keeps its first line rather than its last.
            (
                x + start,
                cell - inset,
                text.align,
                y + upright(block).max(0.0),
            )
        };

        let fits =
            !turned && block <= tall + 0.5 && widest + 2.0 * self.px(TEXT_PAD_TWIPS) <= box_w;
        // Slanted text leans over its neighbours; everything else stays inside.
        let slanted = turned && !matches!(text.rotation, 90 | 180 | STACKED);
        let clipped = !fits && !slanted;
        if clipped {
            self.show_only(mask, &text.clip);
        }
        let ink = Ink {
            transform,
            mask: clipped.then_some(&*mask),
        };
        let color = text
            .color
            .as_deref()
            .and_then(parse_hex_color)
            .unwrap_or(Color::BLACK);
        for (index, (line, width)) in lines.iter().zip(&widths).enumerate() {
            let line_y = top + (height + leading) * index as f32;
            let rect = LayoutRect {
                x: self.viewport.x + self.twips(box_x),
                y: self.viewport.y + self.twips(line_y),
                w: self.twips(box_w),
                h: self.twips(height),
            };
            draw_glyphs(
                pixmap,
                &rect,
                line,
                align,
                color,
                text.bold,
                text.italic,
                text.font_name.as_deref(),
                self.pt,
                self.viewport,
                self.dpi,
                ink,
            );
            let pad = self.px(TEXT_PAD_TWIPS);
            let line_x = match align {
                Align::Left => box_x + pad,
                Align::Right => box_x + box_w - pad - width,
                Align::Center => box_x + (box_w - width) / 2.0,
            };
            for (wanted, share) in [(text.underline, 0.88), (text.strike, 0.56)] {
                if wanted {
                    let thick = (self.size() / 15.0).max(1.0);
                    rule(
                        pixmap,
                        color,
                        line_x,
                        line_y + height * share,
                        *width,
                        thick,
                        ink,
                    );
                }
            }
        }
    }

    /// A number in the room it has: General drops digits, and anything else
    /// that is too long shows as `####` rather than as a different number.
    fn fitted(&self, line: String, cell: f32) -> String {
        if self.width(&line) <= cell {
            return line;
        }
        let shorter = self.text.general.and_then(|value| {
            (1..line.chars().count())
                .rev()
                .filter_map(|budget| format_general_fit(value, budget))
                .find(|short| self.width(short) <= cell)
        });
        shorter.unwrap_or_else(|| {
            let count = (cell / self.width("#").max(1.0)) as usize;
            "#".repeat(count.max(1))
        })
    }

    /// The text broken into lines no wider than `room`: at spaces, or inside a
    /// word that is longer than a line by itself.
    fn wrapped(&self, room: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in self.text.content.lines() {
            let mut line = String::new();
            let mut used = 0.0;
            for word in paragraph.split_inclusive(' ') {
                let width = self.width(word.trim_end());
                if !line.is_empty() && used + width > room {
                    lines.push(std::mem::take(&mut line));
                    used = 0.0;
                }
                if width <= room {
                    line.push_str(word);
                    used += self.width(word);
                    continue;
                }
                for ch in word.chars() {
                    let width = self.width(ch.encode_utf8(&mut [0; 4]));
                    if !line.is_empty() && ch != ' ' && used + width > room {
                        lines.push(std::mem::take(&mut line));
                        used = 0.0;
                    }
                    line.push(ch);
                    used += width;
                }
            }
            lines.push(line);
        }
        for line in &mut lines {
            line.truncate(line.trim_end().len());
        }
        lines
    }

    /// Leave only `area` of the tile open to drawing.
    fn show_only(&self, mask: &mut Mask, area: &LayoutRect) {
        let (width, height) = (mask.width() as usize, mask.height() as usize);
        let edge = |twips: i64, most: usize| (self.px(twips).round().max(0.0) as usize).min(most);
        let x = edge(area.x - self.viewport.x, width);
        let right = edge(area.x + area.w - self.viewport.x, width);
        let y = edge(area.y - self.viewport.y, height);
        let bottom = edge(area.y + area.h - self.viewport.y, height);
        let data = mask.data_mut();
        data.fill(0);
        for row in y..bottom {
            data[row * width + x..row * width + right.max(x)].fill(255);
        }
    }
}

/// A line under or through some text.
fn rule(pixmap: &mut Pixmap, color: Color, x: f32, y: f32, w: f32, h: f32, ink: Ink<'_>) {
    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let path = PathBuilder::from_rect(rect);
    pixmap.fill_path(&path, &paint, FillRule::Winding, ink.transform, ink.mask);
}
