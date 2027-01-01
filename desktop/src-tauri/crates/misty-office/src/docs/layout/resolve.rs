use std::collections::BTreeMap;

use skrifa_docs::{FontRef, MetadataProvider};

use crate::docs::layout::font_substitution::GenericFamily;
use crate::docs::layout::fonts::{self, BundledFamily, DEFAULT_FAMILY};
use crate::docs::layout::text::FontId;

const MAX_REPORT_ENTRIES: usize = 4_096;

#[derive(Clone, Copy, Debug)]
pub struct FaceRequest<'a> {
    pub family: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub declared: Option<GenericFamily>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Disposition {
    Exact,
    MetricCompatible,
    Fallback,
}

impl Disposition {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Disposition::Exact => "exact",
            Disposition::MetricCompatible => "metric-compatible",
            Disposition::Fallback => "fallback",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FaceMatch {
    pub face: FontId,
    pub family: &'static str,
    pub disposition: Disposition,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FontResolver {
    _private: (),
}

impl FontResolver {
    #[must_use]
    pub const fn new() -> Self {
        Self { _private: () }
    }

    #[must_use]
    pub fn resolve(&self, request: &FaceRequest<'_>) -> FaceMatch {
        let (family, disposition) = substitute(request.family, request.declared);
        FaceMatch {
            face: family.face_id(request.bold, request.italic),
            family: family.name,
            disposition,
        }
    }

    pub fn record_coverage(&self, face: FontId, text: &str, report: &mut FontResolutionReport) {
        let bytes = fonts::face_bytes(face);
        let Ok(font) = FontRef::new(bytes) else {
            return;
        };
        let charmap = font.charmap();
        for ch in text.chars() {
            if ch.is_control() || ch.is_whitespace() {
                continue;
            }
            if charmap.map(ch).is_none()
                && let Some(fallback) = cover_fallback(face, ch)
            {
                report.note_coverage_fallback(ch, face, fallback);
            }
        }
    }
}

#[must_use]
pub fn covers(face: FontId, ch: char) -> bool {
    FontRef::new(fonts::face_bytes(face))
        .map(|font| font.charmap().map(ch).is_some())
        .unwrap_or(false)
}

#[must_use]
pub fn cover_fallback(primary: FontId, ch: char) -> Option<FontId> {
    let offset = primary.0 % 4;
    for family in fonts::FAMILIES {
        let candidate = family.face_id(offset & 1 == 1, offset & 2 == 2);
        if candidate != primary && covers(candidate, ch) {
            return Some(candidate);
        }
    }
    None
}

fn substitute(
    family: &str,
    declared: Option<GenericFamily>,
) -> (&'static BundledFamily, Disposition) {
    match crate::docs::layout::font_substitution::substitute(family, declared) {
        Some(sub) => (sub.family, disposition(sub.kind)),
        None => (DEFAULT_FAMILY, Disposition::Fallback),
    }
}

fn disposition(kind: crate::docs::layout::font_substitution::SubstituteKind) -> Disposition {
    use crate::docs::layout::font_substitution::SubstituteKind;
    match kind {
        SubstituteKind::Bundled => Disposition::Exact,
        SubstituteKind::MetricCompatible => Disposition::MetricCompatible,
        SubstituteKind::Generic => Disposition::Fallback,
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubstitutionRecord {
    pub requested: String,
    pub resolved_family: &'static str,
    pub disposition: Disposition,
    pub occurrences: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CoverageRecord {
    pub codepoint: u32,
    pub from: FontId,
    pub to: FontId,
    pub occurrences: u32,
}

#[derive(Clone, Debug, Default)]
pub struct FontResolutionReport {
    substitutions: BTreeMap<String, SubstitutionRecord>,
    coverage: BTreeMap<u32, CoverageRecord>,
}

impl FontResolutionReport {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn note_resolution(&mut self, requested: &str, outcome: &FaceMatch) {
        if outcome.disposition == Disposition::Exact {
            return;
        }
        let key = requested.trim().to_ascii_lowercase();
        if let Some(record) = self.substitutions.get_mut(&key) {
            record.occurrences = record.occurrences.saturating_add(1);
        } else if self.substitutions.len() < MAX_REPORT_ENTRIES {
            self.substitutions.insert(
                key,
                SubstitutionRecord {
                    requested: requested.trim().to_owned(),
                    resolved_family: outcome.family,
                    disposition: outcome.disposition,
                    occurrences: 1,
                },
            );
        }
    }

    pub fn note_coverage_fallback(&mut self, ch: char, from: FontId, to: FontId) {
        let codepoint = ch as u32;
        if let Some(record) = self.coverage.get_mut(&codepoint) {
            record.occurrences = record.occurrences.saturating_add(1);
        } else if self.coverage.len() < MAX_REPORT_ENTRIES {
            self.coverage.insert(
                codepoint,
                CoverageRecord {
                    codepoint,
                    from,
                    to,
                    occurrences: 1,
                },
            );
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.substitutions.is_empty() && self.coverage.is_empty()
    }

    pub fn substitutions(&self) -> impl Iterator<Item = &SubstitutionRecord> {
        self.substitutions.values()
    }

    pub fn coverage_fallbacks(&self) -> impl Iterator<Item = &CoverageRecord> {
        self.coverage.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::layout::fonts::ROBOTO;
    use crate::docs::layout::fonts::{
        CALADEA, CARLITO, LIBERATION_MONO, LIBERATION_SANS, LIBERATION_SERIF,
    };

    #[test]
    fn cambria_resolves_to_the_caladea_face_metric_compatible() {
        let resolver = FontResolver::new();
        let m = resolver.resolve(&FaceRequest {
            family: "Cambria",
            bold: false,
            italic: false,
            declared: None,
        });
        assert_eq!(m.family, "Caladea");
        assert_eq!(m.face, CALADEA.face_id(false, false));
        assert_eq!(m.disposition, Disposition::MetricCompatible);
    }

    #[test]
    fn cambria_substitution_preserves_the_bold_italic_face() {
        let resolver = FontResolver::new();
        let m = resolver.resolve(&FaceRequest {
            family: "cambria",
            bold: true,
            italic: true,
            declared: None,
        });
        assert_eq!(m.face, CALADEA.face_id(true, true));
    }

    #[test]
    fn calibri_resolves_to_the_carlito_face_metric_compatible() {
        let resolver = FontResolver::new();
        let mut report = FontResolutionReport::new();
        let m = resolver.resolve(&FaceRequest {
            family: "Calibri",
            bold: false,
            italic: false,
            declared: None,
        });
        assert_eq!(m.family, "Carlito");
        assert_eq!(m.face, CARLITO.face_id(false, false));
        assert_eq!(m.disposition, Disposition::MetricCompatible);
        report.note_resolution("Calibri", &m);
        let subs: Vec<_> = report.substitutions().collect();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].requested, "Calibri");
        assert_eq!(subs[0].resolved_family, "Carlito");
        assert_eq!(subs[0].disposition, Disposition::MetricCompatible);
    }

    #[test]
    fn calibri_substitution_preserves_the_bold_italic_face() {
        let resolver = FontResolver::new();
        let m = resolver.resolve(&FaceRequest {
            family: "calibri",
            bold: true,
            italic: true,
            declared: None,
        });
        assert_eq!(m.face, CARLITO.face_id(true, true));
    }

    #[test]
    fn an_unknown_family_falls_back_and_is_reported_as_substituted() {
        let resolver = FontResolver::new();
        let mut report = FontResolutionReport::new();
        let m = resolver.resolve(&FaceRequest {
            family: "Totally Made Up Font",
            bold: false,
            italic: false,
            declared: None,
        });
        assert_eq!(m.family, "Liberation Sans");
        assert_eq!(m.disposition, Disposition::Fallback);
        report.note_resolution("Totally Made Up Font", &m);
        report.note_resolution("Totally Made Up Font", &m);
        let subs: Vec<_> = report.substitutions().collect();
        assert_eq!(subs.len(), 1, "the same family aggregates");
        assert_eq!(subs[0].occurrences, 2);
    }

    #[test]
    fn arial_resolves_to_liberation_sans_metric_compatible() {
        let resolver = FontResolver::new();
        for (family, expected, base) in [
            ("Arial", "Liberation Sans", LIBERATION_SANS),
            ("Helvetica", "Liberation Sans", LIBERATION_SANS),
            ("Times New Roman", "Liberation Serif", LIBERATION_SERIF),
            ("Courier New", "Liberation Mono", LIBERATION_MONO),
        ] {
            let m = resolver.resolve(&FaceRequest {
                family,
                bold: true,
                italic: false,
                declared: None,
            });
            assert_eq!(m.family, expected, "{family}");
            assert_eq!(m.disposition, Disposition::MetricCompatible, "{family}");
            assert_eq!(m.face, base.face_id(true, false), "{family} bold face");
        }
    }

    #[test]
    fn exact_matches_are_not_reported() {
        let resolver = FontResolver::new();
        let mut report = FontResolutionReport::new();
        let m = resolver.resolve(&FaceRequest {
            family: "Roboto",
            bold: false,
            italic: false,
            declared: None,
        });
        assert_eq!(m.disposition, Disposition::Exact);
        report.note_resolution("Roboto", &m);
        assert!(report.is_empty());
    }

    #[test]
    fn resolution_is_case_and_whitespace_insensitive() {
        let resolver = FontResolver::new();
        let a = resolver.resolve(&FaceRequest {
            family: "  CAMBRIA  ",
            bold: false,
            italic: false,
            declared: None,
        });
        assert_eq!(a.family, "Caladea");
        assert_eq!(a.disposition, Disposition::MetricCompatible);
    }

    #[test]
    fn coverage_fallback_triggers_and_is_reported() {
        let resolver = FontResolver::new();
        let zhe = 'Ж';
        let caladea = CALADEA.face_id(false, false);
        let roboto = ROBOTO.face_id(false, false);
        assert!(!covers(caladea, zhe), "Caladea lacks Cyrillic Zhe");
        assert!(covers(roboto, zhe), "Roboto covers Cyrillic Zhe");
        assert_eq!(cover_fallback(caladea, zhe), Some(roboto));

        let mut report = FontResolutionReport::new();
        resolver.record_coverage(caladea, "abcЖ", &mut report);
        let gaps: Vec<_> = report.coverage_fallbacks().collect();
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].codepoint, zhe as u32);
        assert_eq!(gaps[0].from, caladea);
        assert_eq!(gaps[0].to, roboto);
    }

    #[test]
    fn coverage_fallback_preserves_the_styled_face() {
        let bold_italic_caladea = CALADEA.face_id(true, true);
        let fallback = cover_fallback(bold_italic_caladea, 'Ж');
        assert_eq!(fallback, Some(ROBOTO.face_id(true, true)));
    }

    #[test]
    fn latin_text_over_a_covering_face_reports_no_coverage_gap() {
        let resolver = FontResolver::new();
        let mut report = FontResolutionReport::new();
        resolver.record_coverage(ROBOTO.face_id(false, false), "Hello, world!", &mut report);
        assert!(report.coverage_fallbacks().next().is_none());
    }
}
