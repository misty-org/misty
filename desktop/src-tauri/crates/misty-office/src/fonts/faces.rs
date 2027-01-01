use crate::fonts::substitution::substitute;
use skrifa::{FontRef, MetadataProvider};

macro_rules! face {
    ($path:literal) => {
        include_bytes!(concat!("../../assets/fonts/", $path))
    };
}

#[derive(Clone, Copy, Debug)]
pub struct BundledFamily {
    pub name: &'static str,
    faces: [&'static [u8]; 4],
}

impl BundledFamily {
    #[must_use]
    pub fn face_bytes(&self, bold: bool, italic: bool) -> &'static [u8] {
        self.faces[(bold as usize) | ((italic as usize) << 1)]
    }
}

pub const ROBOTO: BundledFamily = BundledFamily {
    name: "Roboto",
    faces: [
        face!("Roboto-Regular.ttf"),
        face!("Roboto-Bold.ttf"),
        face!("Roboto-Italic.ttf"),
        face!("Roboto-BoldItalic.ttf"),
    ],
};
pub const CALADEA: BundledFamily = BundledFamily {
    name: "Caladea",
    faces: [
        face!("Caladea-Regular.ttf"),
        face!("Caladea-Bold.ttf"),
        face!("Caladea-Italic.ttf"),
        face!("Caladea-BoldItalic.ttf"),
    ],
};
pub const CARLITO: BundledFamily = BundledFamily {
    name: "Carlito",
    faces: [
        face!("Carlito-Regular.ttf"),
        face!("Carlito-Bold.ttf"),
        face!("Carlito-Italic.ttf"),
        face!("Carlito-BoldItalic.ttf"),
    ],
};
pub const LIBERATION_SANS: BundledFamily = BundledFamily {
    name: "Liberation Sans",
    faces: [
        face!("liberation/LiberationSans-Regular.ttf"),
        face!("liberation/LiberationSans-Bold.ttf"),
        face!("liberation/LiberationSans-Italic.ttf"),
        face!("liberation/LiberationSans-BoldItalic.ttf"),
    ],
};
pub const LIBERATION_SERIF: BundledFamily = BundledFamily {
    name: "Liberation Serif",
    faces: [
        face!("liberation/LiberationSerif-Regular.ttf"),
        face!("liberation/LiberationSerif-Bold.ttf"),
        face!("liberation/LiberationSerif-Italic.ttf"),
        face!("liberation/LiberationSerif-BoldItalic.ttf"),
    ],
};
pub const LIBERATION_MONO: BundledFamily = BundledFamily {
    name: "Liberation Mono",
    faces: [
        face!("liberation/LiberationMono-Regular.ttf"),
        face!("liberation/LiberationMono-Bold.ttf"),
        face!("liberation/LiberationMono-Italic.ttf"),
        face!("liberation/LiberationMono-BoldItalic.ttf"),
    ],
};

pub const NOTO_SANS_ARABIC: BundledFamily = BundledFamily {
    name: "Noto Sans Arabic",
    faces: [
        face!("noto/NotoSansArabic-Regular.ttf"),
        face!("noto/NotoSansArabic-Bold.ttf"),
        face!("noto/NotoSansArabic-Regular.ttf"),
        face!("noto/NotoSansArabic-Bold.ttf"),
    ],
};

pub const NOTO_NASKH_ARABIC: BundledFamily = BundledFamily {
    name: "Noto Naskh Arabic",
    faces: [
        face!("noto/NotoNaskhArabic-Regular.ttf"),
        face!("noto/NotoNaskhArabic-Bold.ttf"),
        face!("noto/NotoNaskhArabic-Regular.ttf"),
        face!("noto/NotoNaskhArabic-Bold.ttf"),
    ],
};

#[cfg(feature = "all-fonts")]
pub const DEFAULT_FAMILY: &BundledFamily = &ROBOTO;

#[cfg(not(feature = "all-fonts"))]
const DEFAULT_FAMILY: &BundledFamily = &CARLITO;

#[cfg(feature = "all-fonts")]
pub const FAMILIES: [&BundledFamily; 8] = [
    &ROBOTO,
    &CALADEA,
    &CARLITO,
    &LIBERATION_SANS,
    &LIBERATION_SERIF,
    &LIBERATION_MONO,
    &NOTO_SANS_ARABIC,
    &NOTO_NASKH_ARABIC,
];

#[cfg(not(feature = "all-fonts"))]
pub const FAMILIES: [&BundledFamily; 1] = [&CARLITO];

fn family_by_name(name: &str) -> &'static BundledFamily {
    FAMILIES
        .iter()
        .copied()
        .find(|f| f.name == name)
        .unwrap_or(DEFAULT_FAMILY)
}

#[must_use]
pub fn face_bytes_for(family: Option<&str>, bold: bool, italic: bool) -> &'static [u8] {
    family
        .and_then(substitute)
        .map_or(DEFAULT_FAMILY, |s| family_by_name(s.family.name))
        .face_bytes(bold, italic)
}

fn face_covers(bytes: &'static [u8], ch: char) -> bool {
    FontRef::new(bytes).is_ok_and(|font| font.charmap().map(ch).is_some())
}

#[must_use]
pub fn coverage_face_bytes(ch: char, bold: bool, italic: bool) -> Option<&'static [u8]> {
    find_registered(ch)
        .or_else(|| {
            FAMILIES
                .iter()
                .map(|family| family.face_bytes(bold, italic))
                .find(|&bytes| face_covers(bytes, ch))
        })
        .or_else(|| crate::fonts::cjk::any_loaded(ch))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub face: Option<&'static [u8]>,
    pub wanted: Option<crate::fonts::cjk::Variant>,
    pub synthetic_bold: bool,
    pub nominal_em: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct TextFaces {
    primary: &'static [u8],
    own: Option<crate::fonts::cjk::Variant>,
    target: crate::fonts::cjk::Variant,
    bold: bool,
    italic: bool,
}

impl TextFaces {
    #[must_use]
    pub fn new(family: Option<&str>, bold: bool, italic: bool, text: &str) -> Self {
        use crate::fonts::cjk::{Style, Variant, east_asian, region_for};
        let own = family
            .and_then(east_asian)
            .map(|(region, style)| Variant::new(region, style, bold));
        let style = own.map_or_else(
            || {
                let serif = family
                    .and_then(crate::fonts::substitution::substitute)
                    .is_some_and(|s| s.family.generic == "serif");
                if serif { Style::Serif } else { Style::Sans }
            },
            |v| v.style,
        );
        let target = Variant::new(region_for(family, text), style, bold);
        Self {
            primary: face_bytes_for(family, bold, italic),
            own,
            target,
            bold,
            italic,
        }
    }

    #[must_use]
    pub fn primary(&self) -> &'static [u8] {
        self.primary
    }

    fn cjk(&self, ch: char, first: crate::fonts::cjk::Variant) -> Option<(&'static [u8], bool)> {
        first
            .chain()
            .into_iter()
            .enumerate()
            .find_map(|(i, v)| crate::fonts::cjk::loaded_face(v, ch).map(|f| (f, i == 0)))
    }

    #[must_use]
    pub fn resolve(&self, ch: char) -> Resolved {
        let (face, wanted, synthetic_bold) = self.pick(ch);
        Resolved {
            face,
            wanted,
            synthetic_bold,
            nominal_em: crate::fonts::cjk::nominal_advance_em(
                ch,
                self.own.map_or(self.target.style, |v| v.style),
            ),
        }
    }

    fn pick(
        &self,
        ch: char,
    ) -> (
        Option<&'static [u8]>,
        Option<crate::fonts::cjk::Variant>,
        bool,
    ) {
        let cjk = crate::fonts::cjk::is_cjk(ch);
        let synth = |v: crate::fonts::cjk::Variant| self.bold && v.weight < 700;
        if let Some(own) = self.own {
            if let Some((face, exact)) = self.cjk(ch, own) {
                return (Some(face), (!exact).then_some(own), synth(own));
            }
            if !cjk {
                let face = covers(self.primary, ch)
                    .then_some(self.primary)
                    .or_else(|| coverage_face_bytes(ch, self.bold, self.italic));
                return (face, Some(own), false);
            }
        } else if covers(self.primary, ch) {
            return (Some(self.primary), None, false);
        }
        if cjk {
            let target = self.own.unwrap_or(self.target);
            if let Some((face, exact)) = self.cjk(ch, target) {
                return (Some(face), (!exact).then_some(target), synth(target));
            }
            let supplied = find_registered(ch);
            return (supplied, Some(target), false);
        }
        #[cfg(feature = "all-fonts")]
        if self.target.style == crate::fonts::cjk::Style::Serif && find_registered(ch).is_none() {
            let naskh = NOTO_NASKH_ARABIC.face_bytes(self.bold, self.italic);
            if covers(naskh, ch) {
                return (Some(naskh), None, false);
            }
        }
        (coverage_face_bytes(ch, self.bold, self.italic), None, false)
    }
}

fn covers(bytes: &'static [u8], ch: char) -> bool {
    face_covers(bytes, ch)
}

fn find_registered(ch: char) -> Option<&'static [u8]> {
    let guard = REGISTERED.read().ok()?;
    guard.iter().copied().find(|&bytes| face_covers(bytes, ch))
}

static REGISTERED: std::sync::RwLock<Vec<&'static [u8]>> = std::sync::RwLock::new(Vec::new());

pub fn register_face(bytes: Vec<u8>) -> bool {
    if skrifa::FontRef::new(&bytes).is_err() {
        return false;
    }
    let Ok(mut guard) = REGISTERED.write() else {
        return false;
    };
    let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    if guard.contains(&leaked) {
        return true;
    }
    guard.push(leaked);
    true
}

#[must_use]
pub fn registered_count() -> usize {
    REGISTERED.read().map_or(0, |g| g.len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingScript {
    pub script: &'static str,
    pub sample: char,
}

pub fn script_of(ch: char) -> &'static str {
    match u32::from(ch) {
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => "Hebrew",
        0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => "Arabic",
        0x0900..=0x097F => "Devanagari",
        0x0980..=0x09FF => "Bengali",
        0x0A80..=0x0AFF => "Gujarati",
        0x0B80..=0x0BFF => "Tamil",
        0x0C00..=0x0C7F => "Telugu",
        0x0D00..=0x0D7F => "Malayalam",
        0x0E00..=0x0E7F => "Thai",
        0x1000..=0x109F => "Burmese",
        0x10A0..=0x10FF => "Georgian",
        0x0530..=0x058F => "Armenian",
        0x1100..=0x11FF | 0xAC00..=0xD7AF => "Korean",
        0x3040..=0x30FF => "Japanese kana",
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF => "CJK",
        0x0400..=0x04FF => "Cyrillic",
        0x0370..=0x03FF => "Greek",
        0x1F300..=0x1FAFF | 0x2600..=0x27BF => "emoji and symbols",
        _ => "other",
    }
}

#[must_use]
pub fn missing_scripts(text: &str) -> Vec<MissingScript> {
    let mut found: Vec<MissingScript> = Vec::new();
    let mut asked: std::collections::HashSet<char> = std::collections::HashSet::new();
    for ch in text.chars() {
        if ch.is_whitespace() || ch.is_control() {
            continue;
        }
        if !asked.insert(ch) {
            continue;
        }
        if coverage_face_bytes(ch, false, false).is_some() {
            continue;
        }
        let script = script_of(ch);
        if !found.iter().any(|m| m.script == script) {
            found.push(MissingScript { script, sample: ch });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_are_valid_truetype() {
        for family in FAMILIES {
            for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                let bytes = family.face_bytes(bold, italic);
                assert!(bytes.len() > 10_000, "{} face truncated", family.name);
                assert_eq!(
                    &bytes[0..4],
                    &[0x00, 0x01, 0x00, 0x00],
                    "{} not sfnt",
                    family.name
                );
            }
        }
    }

    #[cfg(feature = "all-fonts")]
    #[test]
    fn resolves_requested_family_via_substitution() {
        assert_eq!(
            face_bytes_for(Some("Calibri"), false, false),
            CARLITO.face_bytes(false, false)
        );
        assert_eq!(
            face_bytes_for(Some("Arial"), true, false),
            LIBERATION_SANS.face_bytes(true, false)
        );
        assert_eq!(
            face_bytes_for(Some("Times New Roman"), false, true),
            LIBERATION_SERIF.face_bytes(false, true)
        );
        assert_eq!(
            face_bytes_for(None, false, false),
            ROBOTO.face_bytes(false, false)
        );
    }

    #[cfg(not(feature = "all-fonts"))]
    #[test]
    fn a_single_family_build_still_answers_for_every_request() {
        for family in [
            Some("Calibri"),
            Some("Arial"),
            Some("Times New Roman"),
            None,
        ] {
            assert_eq!(
                face_bytes_for(family, false, false),
                CARLITO.face_bytes(false, false),
                "{family:?} falls back to the one bundled family"
            );
        }
        assert!(
            coverage_face_bytes('A', false, false).is_some(),
            "and Latin is still covered, so a thumbnail has text in it"
        );
    }

    #[cfg(feature = "all-fonts")]
    #[test]
    fn coverage_answers_for_common_latin_in_the_requested_weight() {
        for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
            let bytes = coverage_face_bytes('A', bold, italic).expect("some family must cover 'A'");
            assert!(
                face_covers(bytes, 'A'),
                "the face returned for {bold}/{italic} actually covers the character"
            );
        }
    }

    #[test]
    fn coverage_falls_back_when_default_family_lacks_glyph() {
        let ch = '\u{03E2}';
        assert!(
            !face_covers(ROBOTO.face_bytes(false, false), ch),
            "test assumes Roboto lacks U+03E2"
        );
        let bytes =
            coverage_face_bytes(ch, false, false).expect("a bundled family must cover U+03E2");
        assert!(face_covers(bytes, ch));
        assert_ne!(bytes, ROBOTO.face_bytes(false, false));
    }
}

#[cfg(test)]
mod coverage_report_tests {
    use super::*;

    #[test]
    fn latin_is_never_missing() {
        assert_eq!(missing_scripts("Total 1,234.56 (café)"), Vec::new());
    }

    #[test]
    fn an_uncovered_script_is_named_once_with_a_sample() {
        let text = "क क क";
        if coverage_face_bytes('क', false, false).is_some() {
            assert_eq!(
                missing_scripts(text),
                Vec::new(),
                "this build covers Devanagari, so it must not be reported"
            );
            return;
        }
        assert_eq!(
            missing_scripts(text),
            vec![MissingScript {
                script: "Devanagari",
                sample: 'क',
            }]
        );
    }

    #[test]
    fn several_scripts_are_reported_separately_and_latin_is_not() {
        let text = "Total: العربية / ไทย";
        let missing = missing_scripts(text);
        assert!(
            !missing.iter().any(|m| m.script == "other"),
            "these are known blocks, not unrecognised ones: {missing:?}"
        );
        for name in ["Arabic", "Thai"] {
            if coverage_face_bytes(if name == "Arabic" { 'ا' } else { 'ไ' }, false, false).is_none()
            {
                assert!(
                    missing.iter().any(|m| m.script == name),
                    "{name} is uncovered and must be named: {missing:?}"
                );
            }
        }
    }

    #[test]
    fn the_report_agrees_with_what_the_renderer_can_draw() {
        for ch in ['A', 'é', 'א', 'ا', 'क', 'ไ', '中', '€', 'Я'] {
            let drawable = coverage_face_bytes(ch, false, false).is_some();
            let reported = missing_scripts(&ch.to_string()).is_empty();
            assert_eq!(
                drawable, reported,
                "{ch:?}: renderer can draw it = {drawable}, report says fine = {reported}"
            );
        }
    }

    #[test]
    fn blanks_and_control_characters_are_not_reported() {
        assert_eq!(missing_scripts(" \t\n\u{7}"), Vec::new());
    }
}

#[cfg(test)]
mod ingest_tests {
    use super::*;

    #[test]
    fn a_supplied_face_is_searched_before_the_bundled_ones() {
        let before = registered_count();
        assert!(
            register_face(CARLITO.face_bytes(false, false).to_vec()),
            "a real face is accepted"
        );
        assert_eq!(
            registered_count(),
            before + 1,
            "and is remembered for the next render"
        );
        assert!(register_face(CARLITO.face_bytes(false, false).to_vec()));
        assert_eq!(registered_count(), before + 1, "idempotent by content");
    }

    #[test]
    fn bytes_that_are_not_a_face_are_refused_rather_than_stored() {
        assert!(!register_face(
            b"<!doctype html><title>404</title>".to_vec()
        ));
        assert!(!register_face(Vec::new()));
    }
}
