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

/// How wide `text` is, in pixels, in the face a request resolves to.
///
/// The sum of per-glyph advances, with the **same coverage fallback the
/// renderer draws with**: a character the chosen face has no glyph for is
/// measured in whichever face will actually be used for it. Measuring in one
/// face and drawing in another is how a string comes out a different width than
/// the box reserved for it.
///
/// Zero for an empty string, a non-positive size, or bytes that will not parse
/// as a font — every caller is sizing a box, and a box of nothing is a better
/// answer than a panic.
///
/// # A note on what this is *not*
///
/// This is not what a browser would measure. The editor canvas draws with the
/// system UI face and `measureText`; this measures the bundled face. The two
/// differ, and the headless render has always differed from the canvas in
/// exactly that way for cell text. What matters is that a string is measured in
/// the face it is drawn in, which is what makes a rectangle fit its contents.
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

/// How far one character advances the pen, in pixels at `px`, in the face it
/// resolved to.
///
/// With no face — a CJK slice that has not loaded yet — the width is the one
/// every CJK face gives it ([`cjk::nominal_advance_em`]): one em for an
/// ideograph, kana or hangul syllable, half for the half-width forms. So a
/// column measured before the face arrives is already the right width for
/// that text, and the renderers leave the same gap a drawn glyph would.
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
