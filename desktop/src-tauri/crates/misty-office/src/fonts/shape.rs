use harfrust::{Direction, FontRef, ShapeOptions, ShaperData, UnicodeBuffer};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub id: u16,
    pub advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    pub cluster: u32,
}

#[must_use]
pub fn run(bytes: &[u8], text: &str, size_px: f32) -> Option<Vec<Placed>> {
    run_directed(bytes, text, size_px, None)
}

#[must_use]
pub fn run_directed(
    bytes: &[u8],
    text: &str,
    size_px: f32,
    rtl: Option<bool>,
) -> Option<Vec<Placed>> {
    let font = FontRef::from_index(bytes, 0).ok()?;

    let data = ShaperData::new(&font);
    let shaper = data.shaper(&font).build();

    let upem = shaper.units_per_em();
    if upem <= 0 {
        return None;
    }
    let scale = size_px / upem as f32;

    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    if let Some(rtl) = rtl {
        buffer.set_direction(if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
    }
    buffer.guess_segment_properties();

    let shaped = shaper.shape(buffer, ShapeOptions::new());
    let positions = shaped.glyph_positions();
    let infos = shaped.glyph_infos();
    Some(
        infos
            .iter()
            .zip(positions)
            .map(|(info, pos)| Placed {
                id: u16::try_from(info.glyph_id).unwrap_or(u16::MAX),
                advance: pos.x_advance as f32 * scale,
                x_offset: pos.x_offset as f32 * scale,
                y_offset: pos.y_offset as f32 * scale,
                cluster: info.cluster,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hebrew_comes_back_in_visual_order_which_is_the_reverse_of_memory_order() {
        use skrifa::MetadataProvider as _;

        let bytes = crate::fonts::faces::coverage_face_bytes('\u{05d0}', false, false)
            .expect("a bundled face covers Hebrew; if this fails the premise has moved");
        let glyphs = run(bytes, "\u{05d0}\u{05d1}\u{05d2}", 16.0).expect("shaped");

        let font = skrifa::FontRef::new(bytes).expect("readable");
        let charmap = font.charmap();
        let naive: Vec<u16> = "\u{05d0}\u{05d1}\u{05d2}"
            .chars()
            .map(|c| charmap.map(c).map(|g| g.to_u32() as u16).unwrap_or(0))
            .collect();
        let shaped: Vec<u16> = glyphs.iter().map(|g| g.id).collect();

        assert_eq!(shaped.len(), naive.len(), "same glyphs, different order");
        assert_ne!(
            shaped, naive,
            "shaping must not return memory order for a right-to-left run"
        );
        let mut reversed = naive.clone();
        reversed.reverse();
        assert_eq!(
            shaped, reversed,
            "visual order for this run is exactly memory order reversed"
        );
    }

    #[test]
    fn the_scripts_the_bundled_fonts_do_not_cover_are_known() {
        let covered = |ch| crate::fonts::faces::coverage_face_bytes(ch, false, false).is_some();
        assert!(covered('A'), "Latin");
        assert!(covered('\u{05d0}'), "Hebrew");
        assert!(covered('\u{0645}'), "Arabic");
        for (script, ch) in [("Devanagari", '\u{0915}'), ("Thai", '\u{0e01}')] {
            assert!(
                !covered(ch),
                "{script} is now covered: move it to the covered list"
            );
        }
    }

    #[test]
    fn latin_still_shapes_to_one_glyph_per_letter() {
        let bytes = crate::fonts::faces::face_bytes_for(None, false, false);
        let Some(glyphs) = run(bytes, "Total", 16.0) else {
            return;
        };
        assert_eq!(glyphs.len(), 5, "no ligature in this word: {glyphs:?}");
        assert!(glyphs.iter().all(|g| g.advance > 0.0));
    }
}
