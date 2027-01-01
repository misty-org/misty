use std::cmp::Ordering;

use crate::docs::model::v1::FontDescriptor;
use crate::docs::model::v1::FontFamilyKind;

use crate::docs::layout::fonts::{
    BundledFamily, CALADEA, CARLITO, LIBERATION_MONO, LIBERATION_SANS, LIBERATION_SERIF, ROBOTO,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenericFamily {
    Serif,
    SansSerif,
    Monospace,
}

impl GenericFamily {
    #[must_use]
    pub const fn from_declared(kind: FontFamilyKind) -> Option<Self> {
        match kind {
            FontFamilyKind::Roman => Some(Self::Serif),
            FontFamilyKind::Swiss => Some(Self::SansSerif),
            FontFamilyKind::Modern => Some(Self::Monospace),
            FontFamilyKind::Auto | FontFamilyKind::Script | FontFamilyKind::Decorative => None,
        }
    }

    #[must_use]
    pub const fn bundled(self) -> &'static BundledFamily {
        match self {
            Self::Serif => &LIBERATION_SERIF,
            Self::SansSerif => &LIBERATION_SANS,
            Self::Monospace => &LIBERATION_MONO,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DeclaredFamilies {
    kinds: Vec<(Box<str>, GenericFamily)>,
}

impl DeclaredFamilies {
    #[must_use]
    pub fn from_font_table(table: &[FontDescriptor]) -> Self {
        let mut kinds: Vec<(Box<str>, GenericFamily)> = table
            .iter()
            .filter_map(|font| {
                let generic = GenericFamily::from_declared(font.family?)?;
                let key = font.name.trim().to_ascii_lowercase();
                (!key.is_empty()).then(|| (key.into_boxed_str(), generic))
            })
            .collect();
        kinds.sort_by(|(a, _), (b, _)| a.cmp(b));
        kinds.dedup_by(|(a, _), (b, _)| a == b);
        Self { kinds }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    #[must_use]
    pub fn kind_of(&self, family: &str) -> Option<GenericFamily> {
        self.search(family, &mut 0)
    }

    fn search(&self, family: &str, comparisons: &mut usize) -> Option<GenericFamily> {
        let name = family.trim();
        self.kinds
            .binary_search_by(|(key, _)| {
                *comparisons += 1;
                ascii_lowercase_cmp(key, name)
            })
            .ok()
            .map(|at| self.kinds[at].1)
    }
}

fn ascii_lowercase_cmp(key: &str, request: &str) -> Ordering {
    key.bytes()
        .map(|b| b.to_ascii_lowercase())
        .cmp(request.bytes().map(|b| b.to_ascii_lowercase()))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SubstituteKind {
    Bundled,
    MetricCompatible,
    Generic,
}

#[derive(Clone, Copy, Debug)]
pub struct Substitute {
    pub family: &'static BundledFamily,
    pub kind: SubstituteKind,
}

#[must_use]
pub fn substitute(family: &str, declared: Option<GenericFamily>) -> Option<Substitute> {
    let key = family.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    Some(
        known_family(&key)
            .or_else(|| known_family_variant(&key))
            .unwrap_or_else(|| Substitute {
                family: declared.map_or_else(|| classify_generic(&key), GenericFamily::bundled),
                kind: SubstituteKind::Generic,
            }),
    )
}

fn known_family_variant(key: &str) -> Option<Substitute> {
    let mut base = key;
    while let Some((head, _)) = base.rsplit_once(' ') {
        base = head.trim_end();
        if let Some(known) = known_family(base) {
            return Some(Substitute {
                family: known.family,
                kind: SubstituteKind::Generic,
            });
        }
    }
    None
}

fn known_family(key: &str) -> Option<Substitute> {
    let bundled = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::Bundled,
        })
    };
    let metric = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::MetricCompatible,
        })
    };
    let generic = |family| {
        Some(Substitute {
            family,
            kind: SubstituteKind::Generic,
        })
    };
    match key {
        "roboto" => bundled(&ROBOTO),
        "caladea" => bundled(&CALADEA),
        "carlito" => bundled(&CARLITO),
        "liberation sans" => bundled(&LIBERATION_SANS),
        "liberation serif" => bundled(&LIBERATION_SERIF),
        "liberation mono" => bundled(&LIBERATION_MONO),
        "arial" | "arial narrow" | "arial black" | "helvetica" | "helvetica neue"
        | "nimbus sans" | "nimbus sans l" | "arimo" => metric(&LIBERATION_SANS),
        "times new roman" | "times" | "nimbus roman" | "nimbus roman no9 l" | "tinos" => {
            metric(&LIBERATION_SERIF)
        }
        "courier new" | "courier" | "nimbus mono" | "nimbus mono l" | "cousine" => {
            metric(&LIBERATION_MONO)
        }
        "calibri" => metric(&CARLITO),
        "cambria" => metric(&CALADEA),
        "ubuntu" | "tahoma" | "verdana" | "segoe" | "segoe ui" | "open sans" | "trebuchet ms"
        | "century gothic" | "sans-serif" | "sans serif" => generic(&LIBERATION_SANS),
        "georgia" | "pt serif" | "old standard tt" | "garamond" | "adobe garamond" | "minion"
        | "minion pro" | "book antiqua" | "palatino" | "palatino linotype" | "constantia"
        | "serif" => generic(&LIBERATION_SERIF),
        "consolas" | "menlo" | "monaco" | "sf mono" | "cascadia code" | "cascadia mono"
        | "andale mono" | "lucida console" | "monospace" => generic(&LIBERATION_MONO),
        _ => None,
    }
}

fn classify_generic(key: &str) -> &'static BundledFamily {
    if key.contains("mono") {
        &LIBERATION_MONO
    } else if key.contains("sans") {
        &LIBERATION_SANS
    } else if key.contains("serif") {
        &LIBERATION_SERIF
    } else {
        &LIBERATION_SANS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(name: &str) -> (&'static str, SubstituteKind) {
        let s = substitute(name, None).expect("a named family always substitutes");
        (s.family.name, s.kind)
    }

    fn declared(name: &str, kind: GenericFamily) -> (&'static str, SubstituteKind) {
        let s = substitute(name, Some(kind)).expect("a named family always substitutes");
        (s.family.name, s.kind)
    }

    fn font(name: &str, family: Option<FontFamilyKind>) -> FontDescriptor {
        FontDescriptor {
            name: name.to_owned(),
            alt_name: None,
            panose1: None,
            charset: None,
            family,
            pitch: None,
            sig: crate::docs::model::v1::FontSig::default(),
            not_true_type: false,
            embedded: crate::docs::model::v1::EmbeddedFontSet::default(),
        }
    }

    #[test]
    fn arial_and_helvetica_map_to_liberation_sans_metric_compatible() {
        assert_eq!(
            sub("Arial"),
            ("Liberation Sans", SubstituteKind::MetricCompatible)
        );
        assert_eq!(
            sub("Helvetica"),
            ("Liberation Sans", SubstituteKind::MetricCompatible)
        );
        assert_eq!(sub("Arial Narrow").0, "Liberation Sans");
    }

    #[test]
    fn times_maps_to_liberation_serif_metric_compatible() {
        assert_eq!(
            sub("Times New Roman"),
            ("Liberation Serif", SubstituteKind::MetricCompatible)
        );
        assert_eq!(sub("Times").0, "Liberation Serif");
    }

    #[test]
    fn courier_maps_to_liberation_mono_metric_compatible() {
        assert_eq!(
            sub("Courier New"),
            ("Liberation Mono", SubstituteKind::MetricCompatible)
        );
        assert_eq!(sub("Courier").0, "Liberation Mono");
    }

    #[test]
    fn calibri_and_cambria_keep_their_bundled_partners() {
        assert_eq!(
            sub("Calibri"),
            ("Carlito", SubstituteKind::MetricCompatible)
        );
        assert_eq!(
            sub("Cambria"),
            ("Caladea", SubstituteKind::MetricCompatible)
        );
    }

    #[test]
    fn bundled_families_requested_by_name_are_used_directly() {
        assert_eq!(sub("Roboto"), ("Roboto", SubstituteKind::Bundled));
        assert_eq!(
            sub("Liberation Sans"),
            ("Liberation Sans", SubstituteKind::Bundled)
        );
        assert_eq!(sub("Liberation Serif").1, SubstituteKind::Bundled);
    }

    #[test]
    fn unknown_sans_defaults_to_liberation_sans() {
        assert_eq!(sub("Ubuntu"), ("Liberation Sans", SubstituteKind::Generic));
        assert_eq!(
            sub("Totally Made Up Font"),
            ("Liberation Sans", SubstituteKind::Generic)
        );
    }

    #[test]
    fn known_serif_names_map_to_liberation_serif() {
        assert_eq!(sub("PT Serif").0, "Liberation Serif");
        assert_eq!(sub("Old Standard TT").0, "Liberation Serif");
        assert_eq!(sub("Georgia").0, "Liberation Serif");
    }

    #[test]
    fn unknown_serif_by_substring_maps_to_liberation_serif() {
        assert_eq!(sub("DejaVu Serif").0, "Liberation Serif");
        assert_eq!(sub("Some Unlisted Serif").0, "Liberation Serif");
    }

    #[test]
    fn unknown_mono_by_substring_maps_to_liberation_mono() {
        assert_eq!(sub("Cascadia Mono").0, "Liberation Mono");
        assert_eq!(sub("PT Sans Mono").0, "Liberation Mono");
        assert_eq!(sub("Fira Code Mono").0, "Liberation Mono");
    }

    #[test]
    fn css_generic_families_map_to_their_liberation_face() {
        assert_eq!(sub("serif").0, "Liberation Serif");
        assert_eq!(sub("sans-serif").0, "Liberation Sans");
        assert_eq!(sub("monospace").0, "Liberation Mono");
    }

    #[test]
    fn matching_is_case_and_whitespace_insensitive() {
        assert_eq!(sub("  ARIAL  ").0, "Liberation Sans");
        assert_eq!(sub("times new roman").0, "Liberation Serif");
    }

    #[test]
    fn a_blank_name_has_no_substitute() {
        assert!(substitute("", None).is_none());
        assert!(substitute("   ", None).is_none());
        assert!(substitute("  ", Some(GenericFamily::Serif)).is_none());
    }

    #[test]
    fn a_declared_roman_face_is_serif_even_when_its_name_says_nothing() {
        assert_eq!(sub("Bookman Old Style").0, "Liberation Sans");
        assert_eq!(
            declared("Bookman Old Style", GenericFamily::Serif),
            ("Liberation Serif", SubstituteKind::Generic)
        );
        assert_eq!(
            declared("Bookman Old Style", GenericFamily::Monospace).0,
            "Liberation Mono"
        );
        assert_eq!(
            declared("Bookman Old Style", GenericFamily::SansSerif).0,
            "Liberation Sans"
        );
    }

    #[test]
    fn a_metric_partner_outranks_the_declared_class() {
        assert_eq!(
            declared("Calibri", GenericFamily::SansSerif),
            ("Carlito", SubstituteKind::MetricCompatible)
        );
        assert_eq!(
            declared("Times New Roman", GenericFamily::SansSerif),
            ("Liberation Serif", SubstituteKind::MetricCompatible)
        );
    }

    #[test]
    fn the_declared_class_outranks_the_name_substring() {
        assert_eq!(sub("Unlisted Serif").0, "Liberation Serif");
        assert_eq!(
            declared("Unlisted Serif", GenericFamily::SansSerif).0,
            "Liberation Sans"
        );
    }

    #[test]
    fn a_named_variant_follows_its_family_rather_than_the_declared_class() {
        assert_eq!(
            declared("Calibri Light", GenericFamily::Serif),
            ("Carlito", SubstituteKind::Generic),
            "a Calibri variant follows Calibri, not the document's `roman` class"
        );
        assert_eq!(declared("Cambria Math", GenericFamily::Serif).0, "Caladea");
        assert_eq!(
            declared("Arial Nova", GenericFamily::Serif).0,
            "Liberation Sans"
        );
        assert_eq!(
            declared("Times New Roman PS MT", GenericFamily::SansSerif).0,
            "Liberation Serif"
        );
        assert_eq!(
            declared("Courier New Bold", GenericFamily::Serif).0,
            "Liberation Mono"
        );

        assert_eq!(sub("Calibri Light").1, SubstituteKind::Generic);
        assert_eq!(
            sub("Calibri").1,
            SubstituteKind::MetricCompatible,
            "the base name keeps its stronger claim"
        );

        assert_eq!(sub("Arial Narrow").1, SubstituteKind::MetricCompatible);
        assert_eq!(sub("Calibrious").0, "Liberation Sans");
    }

    #[test]
    fn only_the_three_metric_classes_are_read_off_a_declaration() {
        assert_eq!(
            GenericFamily::from_declared(FontFamilyKind::Roman),
            Some(GenericFamily::Serif)
        );
        assert_eq!(
            GenericFamily::from_declared(FontFamilyKind::Swiss),
            Some(GenericFamily::SansSerif)
        );
        assert_eq!(
            GenericFamily::from_declared(FontFamilyKind::Modern),
            Some(GenericFamily::Monospace)
        );
        for kind in [
            FontFamilyKind::Auto,
            FontFamilyKind::Script,
            FontFamilyKind::Decorative,
        ] {
            assert_eq!(GenericFamily::from_declared(kind), None, "{kind:?}");
        }
    }

    #[test]
    fn the_font_table_index_is_case_insensitive_and_skips_classless_faces() {
        let table = [
            font("Bookman Old Style", Some(FontFamilyKind::Roman)),
            font("Some Display", Some(FontFamilyKind::Decorative)),
            font("Unclassified", None),
            font("Fixed Face", Some(FontFamilyKind::Modern)),
        ];
        let index = DeclaredFamilies::from_font_table(&table);
        assert!(!index.is_empty());
        assert_eq!(
            index.kind_of("bookman old style"),
            Some(GenericFamily::Serif)
        );
        assert_eq!(
            index.kind_of("  BOOKMAN OLD STYLE "),
            Some(GenericFamily::Serif)
        );
        assert_eq!(index.kind_of("Fixed Face"), Some(GenericFamily::Monospace));
        assert_eq!(index.kind_of("Some Display"), None);
        assert_eq!(index.kind_of("Unclassified"), None);
        assert_eq!(index.kind_of("Never Declared"), None);
        assert!(DeclaredFamilies::default().is_empty());
        assert_eq!(DeclaredFamilies::default().kind_of("anything"), None);
    }

    #[test]
    fn doubling_the_font_table_costs_one_more_comparison_not_twice_as_many() {
        fn comparisons(entries: usize) -> usize {
            let table: Vec<_> = (0..entries)
                .map(|i| font(&format!("Face {i:06}"), Some(FontFamilyKind::Roman)))
                .collect();
            let index = DeclaredFamilies::from_font_table(&table);
            let mut worst = 0;
            for i in 0..entries {
                let mut count = 0;
                assert!(
                    index.search(&format!("Face {i:06}"), &mut count).is_some(),
                    "entry {i} of {entries} must be found"
                );
                worst = worst.max(count);
            }
            let mut miss = 0;
            assert!(index.search("Absent Face", &mut miss).is_none());
            worst.max(miss)
        }

        let small = comparisons(64);
        let double = comparisons(128);
        assert_eq!(
            double,
            small + 1,
            "doubling a {small}-comparison table must cost exactly one more \
             comparison ({small} -> {double}); a per-run linear scan over the font \
             table would cost tens and would scale with the document"
        );
        assert!(
            double <= 8,
            "{double} comparisons over 128 entries is not a binary search"
        );
    }

    #[test]
    fn the_font_table_index_binary_search_finds_every_entry() {
        let names = [
            "Zapfino",
            "alpha",
            "Beta",
            "gamma face",
            "AAA",
            "m",
            "Bookman Old Style",
            "zz",
        ];
        let table: Vec<_> = names
            .iter()
            .map(|name| font(name, Some(FontFamilyKind::Roman)))
            .collect();
        let index = DeclaredFamilies::from_font_table(&table);
        for name in names {
            assert_eq!(
                index.kind_of(name),
                Some(GenericFamily::Serif),
                "{name} must be found"
            );
            assert_eq!(
                index.kind_of(&name.to_ascii_uppercase()),
                Some(GenericFamily::Serif)
            );
        }
    }
}
