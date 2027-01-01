use crate::docs::layout::text::FontId;

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const ROBOTO_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const ROBOTO_REGULAR: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const ROBOTO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Bold.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const ROBOTO_BOLD: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const ROBOTO_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Italic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const ROBOTO_ITALIC: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const ROBOTO_BOLD_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Roboto-BoldItalic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const ROBOTO_BOLD_ITALIC: &[u8] = &[];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CALADEA_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Caladea-Regular.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CALADEA_REGULAR: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CALADEA_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Caladea-Bold.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CALADEA_BOLD: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CALADEA_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Caladea-Italic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CALADEA_ITALIC: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CALADEA_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/Caladea-BoldItalic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CALADEA_BOLD_ITALIC: &[u8] = &[];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CARLITO_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Carlito-Regular.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CARLITO_REGULAR: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CARLITO_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Carlito-Bold.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CARLITO_BOLD: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CARLITO_ITALIC: &[u8] = include_bytes!("../../../assets/fonts/Carlito-Italic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CARLITO_ITALIC: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const CARLITO_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/Carlito-BoldItalic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const CARLITO_BOLD_ITALIC: &[u8] = &[];

pub const LIBERATION_SANS_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSans-Regular.ttf");
pub const LIBERATION_SANS_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSans-Bold.ttf");
pub const LIBERATION_SANS_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSans-Italic.ttf");
pub const LIBERATION_SANS_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSans-BoldItalic.ttf");

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_SERIF_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSerif-Regular.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_SERIF_REGULAR: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_SERIF_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSerif-Bold.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_SERIF_BOLD: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_SERIF_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSerif-Italic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_SERIF_ITALIC: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_SERIF_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationSerif-BoldItalic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_SERIF_BOLD_ITALIC: &[u8] = &[];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_MONO_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationMono-Regular.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_MONO_REGULAR: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_MONO_BOLD: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationMono-Bold.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_MONO_BOLD: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_MONO_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationMono-Italic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_MONO_ITALIC: &[u8] = &[];
#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const LIBERATION_MONO_BOLD_ITALIC: &[u8] =
    include_bytes!("../../../assets/fonts/liberation/LiberationMono-BoldItalic.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const LIBERATION_MONO_BOLD_ITALIC: &[u8] = &[];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const NOTO_EMOJI_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/NotoEmoji-Variable.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const NOTO_EMOJI_REGULAR: &[u8] = &[];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const NOTO_SYMBOLS_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/NotoSansSymbols2-Subset.ttf");
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const NOTO_SYMBOLS_REGULAR: &[u8] = &[];

#[derive(Clone, Copy, Debug)]
pub struct BundledFamily {
    pub name: &'static str,
    pub base: u32,
    faces: [&'static [u8]; 4],
}

impl BundledFamily {
    #[must_use]
    pub const fn face_id(&self, bold: bool, italic: bool) -> FontId {
        FontId(self.base + ((bold as u32) | ((italic as u32) << 1)))
    }

    #[must_use]
    pub const fn face_bytes(&self, offset: u32) -> &'static [u8] {
        self.faces[offset as usize]
    }

    #[must_use]
    pub const fn contains(&self, id: FontId) -> bool {
        id.0 >= self.base && id.0 < self.base + 4
    }
}

pub const ROBOTO_FAMILY_NAME: &str = "Roboto";

pub const ROBOTO: BundledFamily = BundledFamily {
    name: "Roboto",
    base: 0,
    faces: [
        ROBOTO_REGULAR,
        ROBOTO_BOLD,
        ROBOTO_ITALIC,
        ROBOTO_BOLD_ITALIC,
    ],
};

pub const CALADEA: BundledFamily = BundledFamily {
    name: "Caladea",
    base: 4,
    faces: [
        CALADEA_REGULAR,
        CALADEA_BOLD,
        CALADEA_ITALIC,
        CALADEA_BOLD_ITALIC,
    ],
};

pub const CARLITO: BundledFamily = BundledFamily {
    name: "Carlito",
    base: 8,
    faces: [
        CARLITO_REGULAR,
        CARLITO_BOLD,
        CARLITO_ITALIC,
        CARLITO_BOLD_ITALIC,
    ],
};

pub const LIBERATION_SANS: BundledFamily = BundledFamily {
    name: "Liberation Sans",
    base: 12,
    faces: [
        LIBERATION_SANS_REGULAR,
        LIBERATION_SANS_BOLD,
        LIBERATION_SANS_ITALIC,
        LIBERATION_SANS_BOLD_ITALIC,
    ],
};

pub const LIBERATION_SERIF: BundledFamily = BundledFamily {
    name: "Liberation Serif",
    base: 16,
    faces: [
        LIBERATION_SERIF_REGULAR,
        LIBERATION_SERIF_BOLD,
        LIBERATION_SERIF_ITALIC,
        LIBERATION_SERIF_BOLD_ITALIC,
    ],
};

pub const LIBERATION_MONO: BundledFamily = BundledFamily {
    name: "Liberation Mono",
    base: 20,
    faces: [
        LIBERATION_MONO_REGULAR,
        LIBERATION_MONO_BOLD,
        LIBERATION_MONO_ITALIC,
        LIBERATION_MONO_BOLD_ITALIC,
    ],
};

pub const NOTO_EMOJI: BundledFamily = BundledFamily {
    name: "Noto Emoji",
    base: 24,
    faces: [
        NOTO_EMOJI_REGULAR,
        NOTO_EMOJI_REGULAR,
        NOTO_EMOJI_REGULAR,
        NOTO_EMOJI_REGULAR,
    ],
};

pub const NOTO_SYMBOLS: BundledFamily = BundledFamily {
    name: "Noto Sans Symbols 2",
    base: 28,
    faces: [
        NOTO_SYMBOLS_REGULAR,
        NOTO_SYMBOLS_REGULAR,
        NOTO_SYMBOLS_REGULAR,
        NOTO_SYMBOLS_REGULAR,
    ],
};

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const DEFAULT_FAMILY: &BundledFamily = &ROBOTO;
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const DEFAULT_FAMILY: &BundledFamily = &LIBERATION_SANS;

pub const RESOLVER_FAMILIES: [&BundledFamily; 8] = [
    &ROBOTO,
    &CALADEA,
    &CARLITO,
    &LIBERATION_SANS,
    &LIBERATION_SERIF,
    &LIBERATION_MONO,
    &NOTO_EMOJI,
    &NOTO_SYMBOLS,
];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const FAMILIES: [&BundledFamily; 8] = [
    &ROBOTO,
    &CALADEA,
    &CARLITO,
    &LIBERATION_SANS,
    &LIBERATION_SERIF,
    &LIBERATION_MONO,
    &NOTO_EMOJI,
    &NOTO_SYMBOLS,
];

#[cfg(not(all(feature = "viewer-core-fonts", target_arch = "wasm32")))]
pub const BUNDLED_FACES: [(FontId, &[u8]); 32] = [
    (FontId(0), ROBOTO_REGULAR),
    (FontId(1), ROBOTO_BOLD),
    (FontId(2), ROBOTO_ITALIC),
    (FontId(3), ROBOTO_BOLD_ITALIC),
    (FontId(4), CALADEA_REGULAR),
    (FontId(5), CALADEA_BOLD),
    (FontId(6), CALADEA_ITALIC),
    (FontId(7), CALADEA_BOLD_ITALIC),
    (FontId(8), CARLITO_REGULAR),
    (FontId(9), CARLITO_BOLD),
    (FontId(10), CARLITO_ITALIC),
    (FontId(11), CARLITO_BOLD_ITALIC),
    (FontId(12), LIBERATION_SANS_REGULAR),
    (FontId(13), LIBERATION_SANS_BOLD),
    (FontId(14), LIBERATION_SANS_ITALIC),
    (FontId(15), LIBERATION_SANS_BOLD_ITALIC),
    (FontId(16), LIBERATION_SERIF_REGULAR),
    (FontId(17), LIBERATION_SERIF_BOLD),
    (FontId(18), LIBERATION_SERIF_ITALIC),
    (FontId(19), LIBERATION_SERIF_BOLD_ITALIC),
    (FontId(20), LIBERATION_MONO_REGULAR),
    (FontId(21), LIBERATION_MONO_BOLD),
    (FontId(22), LIBERATION_MONO_ITALIC),
    (FontId(23), LIBERATION_MONO_BOLD_ITALIC),
    (FontId(24), NOTO_EMOJI_REGULAR),
    (FontId(25), NOTO_EMOJI_REGULAR),
    (FontId(26), NOTO_EMOJI_REGULAR),
    (FontId(27), NOTO_EMOJI_REGULAR),
    (FontId(28), NOTO_SYMBOLS_REGULAR),
    (FontId(29), NOTO_SYMBOLS_REGULAR),
    (FontId(30), NOTO_SYMBOLS_REGULAR),
    (FontId(31), NOTO_SYMBOLS_REGULAR),
];

#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const FAMILIES: [&BundledFamily; 1] = [&LIBERATION_SANS];

/// The faces the web build's core set embeds.
#[cfg(all(feature = "viewer-core-fonts", target_arch = "wasm32"))]
pub const BUNDLED_FACES: [(FontId, &[u8]); 4] = [
    (FontId(12), LIBERATION_SANS_REGULAR),
    (FontId(13), LIBERATION_SANS_BOLD),
    (FontId(14), LIBERATION_SANS_ITALIC),
    (FontId(15), LIBERATION_SANS_BOLD_ITALIC),
];

#[must_use]
pub fn face_id(bold: bool, italic: bool) -> FontId {
    DEFAULT_FAMILY.face_id(bold, italic)
}

#[must_use]
pub fn family_name(id: FontId) -> Option<&'static str> {
    FAMILIES
        .iter()
        .find(|family| family.contains(id))
        .map(|family| family.name)
}

#[must_use]
pub fn face_bytes(id: FontId) -> &'static [u8] {
    BUNDLED_FACES
        .iter()
        .find(|(face, _)| *face == id)
        .map_or(DEFAULT_FAMILY.face_bytes(0), |(_, bytes)| bytes)
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_bundled_face_budget_does_not_grow_unnoticed() {
        let mut seen: Vec<*const u8> = Vec::new();
        let mut total = 0usize;
        for (_, bytes) in BUNDLED_FACES {
            if seen.contains(&bytes.as_ptr()) {
                continue;
            }
            seen.push(bytes.as_ptr());
            total += bytes.len();
        }
        const CAP_BYTES: usize = 11_685_000;
        assert!(
            total <= CAP_BYTES,
            "bundled faces are {:.2} MB, over the {:.0} MB cap — adding a family \
             costs every visitor on every deploy, so raise the cap deliberately",
            total as f64 / 1_048_576.0,
            CAP_BYTES as f64 / 1_048_576.0,
        );
    }
    use super::*;

    #[test]
    fn face_id_encodes_bold_and_italic() {
        assert_eq!(face_id(false, false), FontId(0));
        assert_eq!(face_id(true, false), FontId(1));
        assert_eq!(face_id(false, true), FontId(2));
        assert_eq!(face_id(true, true), FontId(3));
    }

    #[test]
    fn caladea_block_follows_roboto() {
        assert_eq!(CALADEA.face_id(false, false), FontId(4));
        assert_eq!(CALADEA.face_id(true, true), FontId(7));
        assert!(ROBOTO.contains(FontId(0)) && ROBOTO.contains(FontId(3)));
        assert!(!ROBOTO.contains(FontId(4)));
        assert!(CALADEA.contains(FontId(4)) && CALADEA.contains(FontId(7)));
    }

    #[test]
    fn carlito_block_follows_caladea() {
        assert_eq!(CARLITO.face_id(false, false), FontId(8));
        assert_eq!(CARLITO.face_id(true, true), FontId(11));
        assert!(!CALADEA.contains(FontId(8)));
        assert!(CARLITO.contains(FontId(8)) && CARLITO.contains(FontId(11)));
    }

    #[test]
    fn liberation_blocks_follow_carlito() {
        assert_eq!(LIBERATION_SANS.face_id(false, false), FontId(12));
        assert_eq!(LIBERATION_SANS.face_id(true, true), FontId(15));
        assert_eq!(LIBERATION_SERIF.face_id(false, false), FontId(16));
        assert_eq!(LIBERATION_SERIF.face_id(true, true), FontId(19));
        assert_eq!(LIBERATION_MONO.face_id(false, false), FontId(20));
        assert_eq!(LIBERATION_MONO.face_id(true, true), FontId(23));
        assert!(!CARLITO.contains(FontId(12)));
        assert!(LIBERATION_SANS.contains(FontId(12)) && LIBERATION_SANS.contains(FontId(15)));
        assert!(LIBERATION_SERIF.contains(FontId(16)) && LIBERATION_SERIF.contains(FontId(19)));
        assert!(LIBERATION_MONO.contains(FontId(20)) && LIBERATION_MONO.contains(FontId(23)));
    }

    #[test]
    fn family_name_maps_each_block() {
        assert_eq!(family_name(FontId(0)), Some("Roboto"));
        assert_eq!(family_name(FontId(3)), Some("Roboto"));
        assert_eq!(family_name(FontId(4)), Some("Caladea"));
        assert_eq!(family_name(FontId(7)), Some("Caladea"));
        assert_eq!(family_name(FontId(8)), Some("Carlito"));
        assert_eq!(family_name(FontId(11)), Some("Carlito"));
        assert_eq!(family_name(FontId(12)), Some("Liberation Sans"));
        assert_eq!(family_name(FontId(15)), Some("Liberation Sans"));
        assert_eq!(family_name(FontId(16)), Some("Liberation Serif"));
        assert_eq!(family_name(FontId(19)), Some("Liberation Serif"));
        assert_eq!(family_name(FontId(20)), Some("Liberation Mono"));
        assert_eq!(family_name(FontId(23)), Some("Liberation Mono"));
        assert_eq!(family_name(FontId(99)), None);
        assert_eq!(
            family_name(FontId(
                crate::docs::layout::font_registry::DYNAMIC_FONT_BASE
            )),
            None
        );
    }

    #[test]
    fn liberation_faces_are_valid_truetype() {
        for family in [&LIBERATION_SANS, &LIBERATION_SERIF, &LIBERATION_MONO] {
            for offset in 0..4u32 {
                let bytes = family.face_bytes(offset);
                assert!(bytes.len() > 10_000, "{} face looks truncated", family.name);
                assert_eq!(&bytes[0..4], &[0x00, 0x01, 0x00, 0x00]);
            }
        }
    }

    #[test]
    fn every_bundled_face_has_bytes() {
        for (id, bytes) in BUNDLED_FACES {
            assert!(!bytes.is_empty());
            assert_eq!(face_bytes(id), bytes);
        }
    }
}
