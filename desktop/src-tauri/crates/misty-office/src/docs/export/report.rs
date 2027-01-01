use std::collections::BTreeMap;

pub use crate::docs::import::{Disposition, FeatureLocation, ModelOutcome, RetentionOutcome};

const MAX_REPORT_FINDINGS: usize = 4_096;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibilityEntry {
    pub feature: String,
    pub occurrences: u32,
    pub location: FeatureLocation,
    pub disposition: Disposition,
}

impl CompatibilityEntry {
    #[must_use]
    pub const fn model_outcome(&self) -> ModelOutcome {
        self.disposition.model_outcome()
    }

    #[must_use]
    pub const fn retention_outcome(&self) -> RetentionOutcome {
        self.disposition.retention_outcome()
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CompatibilityReport {
    pub entries: Vec<CompatibilityEntry>,
}

impl CompatibilityReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocxExport {
    pub bytes: Vec<u8>,
    pub report: CompatibilityReport,
}

#[derive(Debug, Default)]
pub(crate) struct Reporter {
    counts: BTreeMap<(String, FeatureLocation), (u32, Disposition)>,
    overflow: u32,
}

impl Reporter {
    pub(crate) fn record_part(
        &mut self,
        feature: &'static str,
        part_name: &str,
        disposition: Disposition,
    ) {
        self.insert(
            feature,
            FeatureLocation {
                part_name: Some(part_name.to_owned()),
                element: None,
                attribute: None,
            },
            disposition,
        );
    }

    pub(crate) fn record_construct(
        &mut self,
        feature: &'static str,
        part_name: &str,
        element: &'static str,
        attribute: Option<&'static str>,
        disposition: Disposition,
    ) {
        self.insert(
            feature,
            FeatureLocation {
                part_name: Some(part_name.to_owned()),
                element: Some(element.to_owned()),
                attribute: attribute.map(str::to_owned),
            },
            disposition,
        );
    }

    pub(crate) fn record_import_finding(
        &mut self,
        feature: &str,
        location: FeatureLocation,
        disposition: Disposition,
        occurrences: u32,
    ) {
        self.insert_counted(feature, location, disposition, occurrences);
    }

    fn insert(&mut self, feature: &str, location: FeatureLocation, disposition: Disposition) {
        self.insert_counted(feature, location, disposition, 1);
    }

    fn insert_counted(
        &mut self,
        feature: &str,
        location: FeatureLocation,
        disposition: Disposition,
        occurrences: u32,
    ) {
        let key = (feature.to_owned(), location);
        if let Some((count, _)) = self.counts.get_mut(&key) {
            *count = count.saturating_add(occurrences);
        } else if self.counts.len() < MAX_REPORT_FINDINGS {
            self.counts.insert(key, (occurrences, disposition));
        } else {
            self.overflow = self.overflow.saturating_add(occurrences);
        }
    }

    pub(crate) fn finish(self) -> CompatibilityReport {
        let mut entries: Vec<CompatibilityEntry> = self
            .counts
            .into_iter()
            .map(
                |((feature, location), (occurrences, disposition))| CompatibilityEntry {
                    feature,
                    occurrences,
                    location,
                    disposition,
                },
            )
            .collect();
        if self.overflow != 0 {
            entries.push(CompatibilityEntry {
                feature: "docx.export.report.overflow".to_owned(),
                occurrences: self.overflow,
                location: FeatureLocation::default(),
                disposition: Disposition::OmittedNotRetained,
            });
        }
        CompatibilityReport { entries }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_aggregate_by_feature_and_part() {
        let mut reporter = Reporter::default();
        reporter.record_part(
            "docx.export.media.missing_bytes",
            "word/media/image1.png",
            Disposition::OmittedNotRetained,
        );
        reporter.record_part(
            "docx.export.media.missing_bytes",
            "word/media/image1.png",
            Disposition::OmittedNotRetained,
        );
        reporter.record_part(
            "docx.export.media.missing_bytes",
            "word/media/image2.png",
            Disposition::OmittedNotRetained,
        );
        let report = reporter.finish();
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.entries[0].occurrences, 2);
        assert_eq!(
            report.entries[0].location.part_name.as_deref(),
            Some("word/media/image1.png")
        );
        assert_eq!(report.entries[1].occurrences, 1);
    }

    #[test]
    fn a_reporter_that_recorded_nothing_produces_an_empty_report() {
        assert!(Reporter::default().finish().is_empty());
    }
}
