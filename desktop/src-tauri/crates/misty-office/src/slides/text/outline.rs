use std::sync::RwLock;

use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider as _;
use skrifa::{FontRef, GlyphId, MetadataProvider, instance::LocationRef, prelude::Size};

use crate::fonts::faces::FAMILIES;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutlineOp {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

const STYLES: [&str; 4] = ["Regular", "Bold", "Italic", "BoldItalic"];

static HASHED: RwLock<Vec<(&'static [u8], String)>> = RwLock::new(Vec::new());

fn same_face(a: &[u8], b: &[u8]) -> bool {
    core::ptr::eq(a, b) || a == b
}

fn bundled_key(face: &[u8]) -> Option<String> {
    FAMILIES.iter().find_map(|family| {
        STYLES.iter().enumerate().find_map(|(i, style)| {
            let bytes = family.face_bytes(i & 1 == 1, i & 2 == 2);
            same_face(bytes, face).then(|| format!("{}-{style}", family.name.replace(' ', "")))
        })
    })
}

fn hash_key(face: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in face {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("face-{:x}-{hash:016x}", face.len())
}

#[must_use]
pub fn face_key(face: &'static [u8]) -> String {
    if let Some(key) = bundled_key(face) {
        return key;
    }
    if let Ok(known) = HASHED.read()
        && let Some((_, key)) = known.iter().find(|(f, _)| core::ptr::eq(*f, face))
    {
        return key.clone();
    }
    let key = hash_key(face);
    if let Ok(mut known) = HASHED.write()
        && !known.iter().any(|(f, _)| core::ptr::eq(*f, face))
    {
        known.push((face, key.clone()));
    }
    key
}

#[must_use]
pub fn face_by_key(key: &str) -> Option<&'static [u8]> {
    let bundled = FAMILIES.iter().find_map(|family| {
        STYLES.iter().enumerate().find_map(|(i, style)| {
            let name = format!("{}-{style}", family.name.replace(' ', ""));
            (name == key).then(|| family.face_bytes(i & 1 == 1, i & 2 == 2))
        })
    });
    bundled.or_else(|| {
        HASHED
            .read()
            .ok()?
            .iter()
            .find(|(_, k)| k == key)
            .map(|(f, _)| *f)
    })
}

struct Pen<'a> {
    out: &'a mut Vec<OutlineOp>,
    k: f32,
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let k = self.k;
        self.out.push(OutlineOp::MoveTo(x * k, -y * k));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let k = self.k;
        self.out.push(OutlineOp::LineTo(x * k, -y * k));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let k = self.k;
        self.out
            .push(OutlineOp::QuadTo(cx0 * k, -cy0 * k, x * k, -y * k));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let k = self.k;
        self.out.push(OutlineOp::CubicTo(
            cx0 * k,
            -cy0 * k,
            cx1 * k,
            -cy1 * k,
            x * k,
            -y * k,
        ));
    }
    fn close(&mut self) {
        self.out.push(OutlineOp::Close);
    }
}

pub fn glyph_outline(face: &[u8], id: u32, size: f32, out: &mut Vec<OutlineOp>) -> bool {
    if !size.is_finite() || size <= 0.0 {
        return false;
    }
    let Ok(font) = FontRef::new(face) else {
        return false;
    };
    let Some(glyph) = font.outline_glyphs().get(GlyphId::new(id)) else {
        return false;
    };
    let upem = font
        .head()
        .map_or(1000.0, |h| f32::from(h.units_per_em().max(16)));
    let mut pen = Pen {
        out,
        k: size / upem,
    };
    glyph
        .draw(
            DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
            &mut pen,
        )
        .is_ok()
}

pub fn outline_by_key(key: &str, id: u32, size: f32, out: &mut Vec<OutlineOp>) -> bool {
    face_by_key(key).is_some_and(|face| glyph_outline(face, id, size, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_faces_round_trip_through_their_keys() {
        for family in FAMILIES {
            for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                let face = family.face_bytes(bold, italic);
                let key = face_key(face);
                assert!(!key.contains(' '), "{key}");
                let back = face_by_key(&key).expect("found again");
                assert_eq!(back, face, "{key}");
            }
        }
        assert_eq!(
            face_key(crate::fonts::faces::CARLITO.face_bytes(true, false)),
            "Carlito-Bold"
        );
    }

    #[test]
    fn another_face_is_named_by_its_bytes_and_found_again() {
        let mut bytes = crate::fonts::faces::CARLITO
            .face_bytes(false, false)
            .to_vec();
        bytes.push(0);
        let copy: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        let key = face_key(copy);
        assert!(key.starts_with("face-"), "{key}");
        assert_eq!(key, hash_key(copy), "the same bytes, the same key");
        assert!(core::ptr::eq(face_by_key(&key).expect("remembered"), copy));
        assert_eq!(face_by_key("no-such-face"), None);
    }

    #[test]
    fn a_letter_has_an_outline_scaled_to_the_size_and_above_the_baseline() {
        let face = crate::fonts::faces::CARLITO.face_bytes(false, false);
        let id = FontRef::new(face)
            .unwrap()
            .charmap()
            .map('H')
            .unwrap()
            .to_u32();
        let mut small = Vec::new();
        let mut large = Vec::new();
        assert!(glyph_outline(face, id, 10.0, &mut small));
        assert!(glyph_outline(face, id, 20.0, &mut large));
        assert!(!small.is_empty());
        assert_eq!(small.len(), large.len());
        let top = |ops: &[OutlineOp]| {
            ops.iter()
                .filter_map(|op| match *op {
                    OutlineOp::MoveTo(_, y) | OutlineOp::LineTo(_, y) => Some(y),
                    _ => None,
                })
                .fold(f32::INFINITY, f32::min)
        };
        assert!(
            top(&small) < 0.0,
            "y down: the letter is above the baseline"
        );
        assert!(
            (top(&large) - 2.0 * top(&small)).abs() <= 2.0 / 64.0,
            "linear within two 26.6 roundings"
        );
    }

    #[test]
    fn bad_input_gives_no_outline_and_no_panic() {
        let face = crate::fonts::faces::CARLITO.face_bytes(false, false);
        let mut out = Vec::new();
        assert!(!glyph_outline(b"not a font", 1, 10.0, &mut out));
        assert!(!glyph_outline(face, u32::MAX, 10.0, &mut out));
        assert!(!glyph_outline(face, 1, f32::NAN, &mut out));
        assert!(!glyph_outline(face, 1, -1.0, &mut out));
        assert!(out.is_empty());
    }
}
