//! The bundled fonts, and the font logic Misty Docs, Sheets and Slides share.
//!
//! - [`substitution`]: which bundled family stands in for a requested one.
//! - [`faces`]: the bundled bytes, and the face each character is drawn in.
//! - [`cjk`] and [`woff2`]: the East Asian slices a host supplies.
//! - `shape`: text to positioned glyph ids, with the `shaping` feature.
//! - [`subset`]: a font cut down to its drawn glyphs, for embedding in a PDF.
//! - [`advance_width`]: how wide a string is in those bytes. It sits below
//!   layout, so a box is measured in the face its text is drawn in.
//!
//! Docs embeds the files in `files/` through its own table.

pub mod cjk;
pub mod faces;
#[cfg(feature = "shaping")]
pub mod shape;
pub mod subset;
pub mod substitution;
pub mod woff2;

use skrifa::{FontRef, MetadataProvider, instance::LocationRef, prelude::Size};

#[must_use]
pub fn advance_width(text: &str, px: f32, bold: bool, italic: bool, family: Option<&str>) -> f32 {
    if text.is_empty() || !px.is_finite() || px <= 0.0 {
        return 0.0;
    }
    let faces = faces::TextFaces::new(family, bold, italic, text);
    text.chars()
        .map(|ch| char_advance(&faces.resolve(ch), ch, px))
        .sum()
}

#[must_use]
pub fn char_advance(resolved: &faces::Resolved, ch: char, px: f32) -> f32 {
    let drawn = resolved.face.and_then(|bytes| {
        let font = FontRef::new(bytes).ok()?;
        let g = font.charmap().map(ch)?;
        font.glyph_metrics(Size::new(px), LocationRef::default())
            .advance_width(g)
    });
    drawn
        .or_else(|| resolved.nominal_em.map(|em| em * px))
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests;
