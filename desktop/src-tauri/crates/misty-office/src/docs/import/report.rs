use std::collections::BTreeMap;

const MAX_REPORT_FEATURES: usize = 4_096;

pub const RSID_CLASS_FEATURE: &str = "docx.rsid";

pub const WATERMARK_CLASS_FEATURE: &str = "docx.watermark";

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ModelOutcome {
    Mapped,
    Degraded,
    Omitted,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RetentionOutcome {
    Preserved,
    NotRetained,
    Blocked,
    Rejected,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Disposition {
    MappedComplete,
    MappedPreserved,
    DegradedPreserved,
    DegradedNotRetained,
    DegradedBlocked,
    OmittedPreserved,
    OmittedNotRetained,
    OmittedBlocked,
    OmittedRejected,
}

impl Disposition {
    #[must_use]
    pub const fn model_outcome(self) -> ModelOutcome {
        match self {
            Self::MappedComplete | Self::MappedPreserved => ModelOutcome::Mapped,
            Self::DegradedPreserved | Self::DegradedNotRetained | Self::DegradedBlocked => {
                ModelOutcome::Degraded
            }
            Self::OmittedPreserved
            | Self::OmittedNotRetained
            | Self::OmittedBlocked
            | Self::OmittedRejected => ModelOutcome::Omitted,
        }
    }

    #[must_use]
    pub const fn retention_outcome(self) -> RetentionOutcome {
        match self {
            Self::MappedComplete => RetentionOutcome::NotApplicable,
            Self::MappedPreserved | Self::DegradedPreserved | Self::OmittedPreserved => {
                RetentionOutcome::Preserved
            }
            Self::DegradedNotRetained | Self::OmittedNotRetained => RetentionOutcome::NotRetained,
            Self::DegradedBlocked | Self::OmittedBlocked => RetentionOutcome::Blocked,
            Self::OmittedRejected => RetentionOutcome::Rejected,
        }
    }

    #[must_use]
    pub const fn claims_preservation(self) -> bool {
        matches!(self.retention_outcome(), RetentionOutcome::Preserved)
    }
}

#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct FeatureLocation {
    pub part_name: Option<String>,
    pub element: Option<String>,
    pub attribute: Option<String>,
}

impl FeatureLocation {
    fn element(local: &[u8]) -> Self {
        Self {
            part_name: None,
            element: Some(String::from_utf8_lossy(local).into_owned()),
            attribute: None,
        }
    }

    fn attribute(element: &[u8], attribute: &[u8]) -> Self {
        Self {
            part_name: None,
            element: Some(String::from_utf8_lossy(element).into_owned()),
            attribute: Some(String::from_utf8_lossy(attribute).into_owned()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct LedgerId(u32);

impl LedgerId {
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreservationKind {
    SourceSnapshot,
    OpaquePart,
    ModelSubtree,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LedgerRecord {
    pub id: LedgerId,
    pub kind: PreservationKind,
    pub covers: Option<String>,
    pub retained_bytes: usize,
}

impl LedgerRecord {
    #[must_use]
    pub const fn retains_something(&self) -> bool {
        self.retained_bytes > 0 || matches!(self.kind, PreservationKind::OpaquePart)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PreservationLedger {
    records: Vec<LedgerRecord>,
    snapshot: Option<LedgerId>,
}

impl PreservationLedger {
    pub(crate) fn with_source_snapshot(retained_bytes: usize) -> Self {
        let mut ledger = Self::default();
        let id = ledger.push(PreservationKind::SourceSnapshot, None, retained_bytes);
        ledger.snapshot = Some(id);
        ledger
    }

    #[must_use]
    pub fn source_snapshot(&self) -> Option<LedgerId> {
        self.snapshot
    }

    #[must_use]
    pub fn records(&self) -> &[LedgerRecord] {
        &self.records
    }

    #[must_use]
    pub fn get(&self, id: LedgerId) -> Option<&LedgerRecord> {
        self.records
            .get(usize::try_from(id.0).unwrap_or(usize::MAX))
    }

    pub(crate) fn restate_source_snapshot(&mut self, retained_bytes: usize) {
        if let Some(id) = self.snapshot
            && let Ok(index) = usize::try_from(id.0)
            && let Some(record) = self.records.get_mut(index)
        {
            record.retained_bytes = retained_bytes;
        }
    }

    pub(crate) fn record_opaque_part(
        &mut self,
        part_name: &str,
        retained_bytes: usize,
    ) -> LedgerId {
        self.push(
            PreservationKind::OpaquePart,
            Some(part_name.to_owned()),
            retained_bytes,
        )
    }

    #[must_use]
    pub(crate) fn opaque_part_record(&self, part_name: &str) -> Option<LedgerId> {
        self.records
            .iter()
            .find(|record| {
                record.kind == PreservationKind::OpaquePart
                    && record.covers.as_deref() == Some(part_name)
            })
            .map(|record| record.id)
    }

    pub(crate) fn record_model_subtree(&mut self, covers: &str, retained_bytes: usize) -> LedgerId {
        self.push(
            PreservationKind::ModelSubtree,
            Some(covers.to_owned()),
            retained_bytes,
        )
    }

    fn push(
        &mut self,
        kind: PreservationKind,
        covers: Option<String>,
        retained_bytes: usize,
    ) -> LedgerId {
        let id = LedgerId(u32::try_from(self.records.len()).unwrap_or(u32::MAX));
        self.records.push(LedgerRecord {
            id,
            kind,
            covers,
            retained_bytes,
        });
        id
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DispositionViolation {
    PreservedWithoutRecord {
        feature: String,
    },
    RecordMissing {
        feature: String,
        ledger_id: LedgerId,
    },
    RecordRetainsNothing {
        feature: String,
        ledger_id: LedgerId,
    },
    RecordWithoutPreservation {
        feature: String,
    },
}

impl std::fmt::Display for DispositionViolation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PreservedWithoutRecord { feature } => write!(
                formatter,
                "{feature} is reported preserved with no preservation-ledger record"
            ),
            Self::RecordMissing { feature, ledger_id } => write!(
                formatter,
                "{feature} references preservation-ledger record {} which does not exist",
                ledger_id.get()
            ),
            Self::RecordRetainsNothing { feature, ledger_id } => write!(
                formatter,
                "{feature} references preservation-ledger record {} which retains no bytes",
                ledger_id.get()
            ),
            Self::RecordWithoutPreservation { feature } => write!(
                formatter,
                "{feature} references a preservation-ledger record without claiming preserved"
            ),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PartDisposition {
    pub part_name: String,
    pub content_type: Option<String>,
    pub kind: Option<&'static str>,
}

pub(crate) type WholePartDisposition = (PartDisposition, Disposition, Option<LedgerId>);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibilityEntry {
    pub feature: String,
    pub occurrences: u32,
    pub location: FeatureLocation,
    pub disposition: Disposition,
    pub ledger_id: Option<LedgerId>,
    pub part: Option<PartDisposition>,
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

    pub fn validate(&self, ledger: &PreservationLedger) -> Result<(), DispositionViolation> {
        for entry in &self.entries {
            match (entry.disposition.claims_preservation(), entry.ledger_id) {
                (true, None) => {
                    return Err(DispositionViolation::PreservedWithoutRecord {
                        feature: entry.feature.clone(),
                    });
                }
                (false, Some(_)) => {
                    return Err(DispositionViolation::RecordWithoutPreservation {
                        feature: entry.feature.clone(),
                    });
                }
                (true, Some(ledger_id)) => match ledger.get(ledger_id) {
                    None => {
                        return Err(DispositionViolation::RecordMissing {
                            feature: entry.feature.clone(),
                            ledger_id,
                        });
                    }
                    Some(record) if !record.retains_something() => {
                        return Err(DispositionViolation::RecordRetainsNothing {
                            feature: entry.feature.clone(),
                            ledger_id,
                        });
                    }
                    Some(_) => {}
                },
                (false, None) => {}
            }
        }
        Ok(())
    }

    pub fn held_only_by_source_snapshot<'a>(
        &'a self,
        ledger: &PreservationLedger,
    ) -> impl Iterator<Item = &'a CompatibilityEntry> + 'a {
        let snapshot = ledger.source_snapshot();
        self.entries
            .iter()
            .filter(move |entry| snapshot.is_some() && entry.ledger_id == snapshot)
    }

    pub(crate) fn merge(&mut self, other: Self) {
        for entry in other.entries {
            match self.entries.iter_mut().find(|existing| {
                existing.feature == entry.feature
                    && existing.disposition == entry.disposition
                    && existing.location.part_name == entry.location.part_name
            }) {
                Some(existing) => {
                    existing.occurrences = existing.occurrences.saturating_add(entry.occurrences);
                }
                None => self.entries.push(entry),
            }
        }
        self.sort();
    }

    fn sort(&mut self) {
        self.entries.sort_by(|left, right| {
            left.feature
                .cmp(&right.feature)
                .then_with(|| left.disposition.cmp(&right.disposition))
                .then_with(|| left.location.part_name.cmp(&right.location.part_name))
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Finding {
    Omitted,
    Degraded,
    Invalid,
    RetainedInModel(usize),
    DegradedRetainedInModel(usize),
}

impl Finding {
    fn key(self) -> FindingKey {
        match self {
            Self::Omitted => FindingKey::Omitted,
            Self::Degraded => FindingKey::Degraded,
            Self::Invalid => FindingKey::Invalid,
            Self::RetainedInModel(_) => FindingKey::RetainedInModel,
            Self::DegradedRetainedInModel(_) => FindingKey::DegradedRetainedInModel,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum FindingKey {
    Omitted,
    Degraded,
    Invalid,
    RetainedInModel,
    DegradedRetainedInModel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SourceRetention {
    Snapshot,
    Regenerated,
}

impl SourceRetention {
    fn resolve(self, finding: Finding) -> Disposition {
        match (self, finding) {
            (Self::Snapshot, Finding::Degraded | Finding::DegradedRetainedInModel(_)) => {
                Disposition::DegradedPreserved
            }
            (Self::Regenerated, Finding::DegradedRetainedInModel(_)) => {
                Disposition::DegradedPreserved
            }
            (Self::Snapshot, _) => Disposition::OmittedPreserved,
            (Self::Regenerated, Finding::Omitted) => Disposition::OmittedNotRetained,
            (Self::Regenerated, Finding::Degraded) => Disposition::DegradedNotRetained,
            (Self::Regenerated, Finding::Invalid) => Disposition::OmittedRejected,
            (Self::Regenerated, Finding::RetainedInModel(_)) => Disposition::OmittedPreserved,
        }
    }
}

fn is_revision_save_id_element(local: &[u8]) -> bool {
    matches!(local, b"rsid" | b"rsids" | b"rsidRoot")
}

pub(crate) fn is_revision_save_id_attribute(local: &[u8]) -> bool {
    local.starts_with(b"rsid")
}

#[derive(Debug)]
struct Pending {
    occurrences: u32,
    location: FeatureLocation,
    retained_bytes: usize,
}

#[derive(Debug)]
pub(crate) struct Reporter {
    findings: BTreeMap<(String, FindingKey, Option<String>), Pending>,
    retention: SourceRetention,
    part: Option<String>,
    overflow: u32,
    recovering: bool,
    retained_parts: Vec<(String, LedgerId)>,
    repairs: Vec<crate::docs::import::recovery::Repair>,
}

const MAX_RECOVERY_REPAIRS: usize = 4_096;

impl Reporter {
    pub(crate) fn new(retention: SourceRetention) -> Self {
        Self {
            findings: BTreeMap::new(),
            retention,
            part: None,
            overflow: 0,
            retained_parts: Vec::new(),
            recovering: false,
            repairs: Vec::new(),
        }
    }

    pub(crate) fn retain_part(&mut self, part: &str, record: LedgerId) {
        self.retained_parts.push((part.to_owned(), record));
    }

    pub(crate) fn recovering(retention: SourceRetention) -> Self {
        Self {
            recovering: true,
            ..Self::new(retention)
        }
    }

    pub(crate) fn set_part(&mut self, part: Option<&str>) {
        self.part = part.map(str::to_owned);
    }

    pub(crate) const fn may_recover(&self) -> bool {
        self.recovering
    }

    pub(crate) fn repair(&mut self, repair: crate::docs::import::recovery::Repair) {
        if !self.recovering {
            return;
        }
        if self.repairs.len() < MAX_RECOVERY_REPAIRS {
            self.repairs.push(repair);
        }
    }

    pub(crate) fn repair_all(
        &mut self,
        repairs: impl IntoIterator<Item = crate::docs::import::recovery::Repair>,
    ) {
        for repair in repairs {
            self.repair(repair);
        }
    }

    pub(crate) fn take_repairs(&mut self) -> Vec<crate::docs::import::recovery::Repair> {
        std::mem::take(&mut self.repairs)
    }

    pub(crate) fn report(&mut self, local: &[u8]) {
        if is_revision_save_id_element(local) {
            self.report_rsid();
            return;
        }
        if crate::docs::import::noop::carries_no_meaning(local) {
            return;
        }
        let feature = String::from_utf8_lossy(local).into_owned();
        self.insert(feature, FeatureLocation::element(local), Finding::Omitted);
    }

    pub(crate) fn report_element(
        &mut self,
        local: &[u8],
        element: &quick_xml::events::BytesStart<'_>,
        self_closing: bool,
    ) {
        if crate::docs::import::noop::carries_no_meaning_when(local, element, self_closing) {
            return;
        }
        self.report(local);
    }

    pub(crate) fn report_invalid(&mut self, local: &[u8]) {
        let feature = String::from_utf8_lossy(local).into_owned();
        self.insert(feature, FeatureLocation::element(local), Finding::Invalid);
    }

    pub(crate) fn report_attribute(&mut self, element: &[u8], attribute: &[u8]) {
        let feature = format!(
            "{}/@{}",
            String::from_utf8_lossy(element),
            String::from_utf8_lossy(attribute)
        );
        self.insert(
            feature,
            FeatureLocation::attribute(element, attribute),
            Finding::Degraded,
        );
    }

    pub(crate) fn report_retained_in_model(&mut self, local: &[u8], retained_bytes: usize) {
        let feature = String::from_utf8_lossy(local).into_owned();
        self.insert(
            feature,
            FeatureLocation::element(local),
            Finding::RetainedInModel(retained_bytes),
        );
    }

    pub(crate) fn report_shown_approximately(
        &mut self,
        local: &[u8],
        retained_bytes: Option<usize>,
    ) {
        let feature = String::from_utf8_lossy(local).into_owned();
        let finding = retained_bytes.map_or(Finding::Degraded, Finding::DegradedRetainedInModel);
        self.insert(feature, FeatureLocation::element(local), finding);
    }

    pub(crate) fn report_rsid(&mut self) {
        self.insert_unlocated(
            RSID_CLASS_FEATURE.to_owned(),
            FeatureLocation::default(),
            Finding::Omitted,
        );
    }

    pub(crate) fn report_watermark(&mut self, reason: &str) {
        self.insert(
            WATERMARK_CLASS_FEATURE.to_owned(),
            FeatureLocation {
                part_name: None,
                element: Some("shape".to_owned()),
                attribute: Some(reason.to_owned()),
            },
            Finding::Degraded,
        );
    }

    pub(crate) fn report_class(&mut self, feature: &str, element: &[u8]) {
        self.insert(
            feature.to_owned(),
            FeatureLocation::element(element),
            Finding::Omitted,
        );
    }

    fn insert(&mut self, feature: String, mut location: FeatureLocation, finding: Finding) {
        if location.part_name.is_none() {
            location.part_name.clone_from(&self.part);
        }
        self.insert_unlocated(feature, location, finding);
    }

    fn insert_unlocated(&mut self, feature: String, location: FeatureLocation, finding: Finding) {
        let retained_bytes = match finding {
            Finding::RetainedInModel(bytes) | Finding::DegradedRetainedInModel(bytes) => bytes,
            _ => 0,
        };
        let key = (feature, finding.key(), location.part_name.clone());
        if let Some(pending) = self.findings.get_mut(&key) {
            pending.occurrences = pending.occurrences.saturating_add(1);
            pending.retained_bytes = pending.retained_bytes.saturating_add(retained_bytes);
        } else if self.findings.len() < MAX_REPORT_FEATURES {
            self.findings.insert(
                key,
                Pending {
                    occurrences: 1,
                    location,
                    retained_bytes,
                },
            );
        } else {
            self.overflow = self.overflow.saturating_add(1);
        }
    }

    pub(crate) fn into_report(self, ledger: &mut PreservationLedger) -> CompatibilityReport {
        let retention = self.retention;
        let snapshot = ledger.source_snapshot();
        let mut entries: Vec<CompatibilityEntry> = Vec::with_capacity(self.findings.len());
        for ((feature, key, part), pending) in self.findings {
            let finding = match key {
                FindingKey::Omitted => Finding::Omitted,
                FindingKey::Degraded => Finding::Degraded,
                FindingKey::Invalid => Finding::Invalid,
                FindingKey::RetainedInModel => Finding::RetainedInModel(pending.retained_bytes),
                FindingKey::DegradedRetainedInModel => {
                    Finding::DegradedRetainedInModel(pending.retained_bytes)
                }
            };
            if let Some(record) = part.as_deref().and_then(|part| {
                self.retained_parts
                    .iter()
                    .find(|(retained, _)| retained == part)
                    .map(|(_, record)| *record)
            }) {
                entries.push(CompatibilityEntry {
                    feature,
                    occurrences: pending.occurrences,
                    location: pending.location,
                    disposition: SourceRetention::Snapshot.resolve(finding),
                    ledger_id: Some(record),
                    part: None,
                });
                continue;
            }
            let disposition = retention.resolve(finding);
            let ledger_id = if disposition.claims_preservation() {
                match (retention, key) {
                    (_, FindingKey::RetainedInModel | FindingKey::DegradedRetainedInModel) => {
                        Some(ledger.record_model_subtree(&feature, pending.retained_bytes))
                    }
                    (SourceRetention::Snapshot, _) => snapshot,
                    (SourceRetention::Regenerated, _) => None,
                }
            } else {
                None
            };
            entries.push(CompatibilityEntry {
                feature,
                occurrences: pending.occurrences,
                location: pending.location,
                disposition,
                ledger_id,
                part: None,
            });
        }
        if self.overflow > 0 {
            let disposition = retention.resolve(Finding::Omitted);
            entries.push(CompatibilityEntry {
                feature: "(overflow)".to_owned(),
                occurrences: self.overflow,
                location: FeatureLocation::default(),
                disposition,
                ledger_id: disposition
                    .claims_preservation()
                    .then_some(snapshot)
                    .flatten(),
                part: None,
            });
        }
        let mut report = CompatibilityReport { entries };
        report.sort();
        report
    }
}

impl CompatibilityReport {
    pub(crate) fn add_part_dispositions(
        &mut self,
        parts: impl IntoIterator<Item = WholePartDisposition>,
    ) {
        for (part, disposition, ledger_id) in parts {
            self.entries.push(CompatibilityEntry {
                feature: part
                    .kind
                    .map_or_else(|| part.part_name.clone(), str::to_owned),
                occurrences: 1,
                location: FeatureLocation {
                    part_name: Some(part.part_name.clone()),
                    element: None,
                    attribute: None,
                },
                disposition,
                ledger_id,
                part: Some(part),
            });
        }
        self.sort();
    }
}

impl CompatibilityReport {
    pub(crate) fn add_chart_constructs(
        &mut self,
        constructs: impl IntoIterator<Item = (PartDisposition, String, Disposition, Option<LedgerId>)>,
    ) {
        for (part, construct, disposition, ledger_id) in constructs {
            self.entries.push(CompatibilityEntry {
                feature: format!("chart.{construct}"),
                occurrences: 1,
                location: FeatureLocation {
                    part_name: Some(part.part_name.clone()),
                    element: Some(construct),
                    attribute: None,
                },
                disposition,
                ledger_id,
                part: Some(part),
            });
        }
        self.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_disposition_is_one_of_the_nine_legal_pairs() {
        let legal = [
            (ModelOutcome::Mapped, RetentionOutcome::NotApplicable),
            (ModelOutcome::Mapped, RetentionOutcome::Preserved),
            (ModelOutcome::Degraded, RetentionOutcome::Preserved),
            (ModelOutcome::Degraded, RetentionOutcome::NotRetained),
            (ModelOutcome::Degraded, RetentionOutcome::Blocked),
            (ModelOutcome::Omitted, RetentionOutcome::Preserved),
            (ModelOutcome::Omitted, RetentionOutcome::NotRetained),
            (ModelOutcome::Omitted, RetentionOutcome::Blocked),
            (ModelOutcome::Omitted, RetentionOutcome::Rejected),
        ];
        let mut projected: Vec<(ModelOutcome, RetentionOutcome)> = Vec::new();
        for &disposition in ALL_DISPOSITIONS {
            let pair = (disposition.model_outcome(), disposition.retention_outcome());
            assert!(
                legal.contains(&pair),
                "{disposition:?} projects onto {pair:?}, which doc 35 does not admit"
            );
            assert!(
                !projected.contains(&pair),
                "{disposition:?} duplicates the pair {pair:?} of an earlier variant"
            );
            projected.push(pair);
        }
        assert_eq!(
            projected.len(),
            legal.len(),
            "every legal pair must be reachable through exactly one Disposition"
        );
    }

    const ALL_DISPOSITIONS: &[Disposition] = &[
        Disposition::MappedComplete,
        Disposition::MappedPreserved,
        Disposition::DegradedPreserved,
        Disposition::DegradedNotRetained,
        Disposition::DegradedBlocked,
        Disposition::OmittedPreserved,
        Disposition::OmittedNotRetained,
        Disposition::OmittedBlocked,
        Disposition::OmittedRejected,
    ];

    #[test]
    fn claims_preservation_matches_the_retention_axis() {
        for &disposition in ALL_DISPOSITIONS {
            assert_eq!(
                disposition.claims_preservation(),
                disposition.retention_outcome() == RetentionOutcome::Preserved,
                "{disposition:?}"
            );
        }
    }

    #[test]
    fn a_reporter_that_recorded_nothing_produces_an_empty_report() {
        let mut ledger = PreservationLedger::default();
        assert!(
            Reporter::new(SourceRetention::Regenerated)
                .into_report(&mut ledger)
                .is_empty()
        );
    }

    #[test]
    fn one_semantic_report_carries_four_different_retention_outcomes() {
        let mut reporter = Reporter::new(SourceRetention::Regenerated);
        reporter.report(b"unmapped");
        reporter.report_invalid(b"commentEx");
        reporter.report_attribute(b"theme", b"name");
        reporter.report_retained_in_model(b"oMath", 64);
        let mut ledger = PreservationLedger::default();
        let report = reporter.into_report(&mut ledger);
        let outcomes: Vec<(&str, ModelOutcome, RetentionOutcome)> = report
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.feature.as_str(),
                    entry.model_outcome(),
                    entry.retention_outcome(),
                )
            })
            .collect();
        assert_eq!(
            outcomes,
            vec![
                (
                    "commentEx",
                    ModelOutcome::Omitted,
                    RetentionOutcome::Rejected
                ),
                ("oMath", ModelOutcome::Omitted, RetentionOutcome::Preserved),
                (
                    "theme/@name",
                    ModelOutcome::Degraded,
                    RetentionOutcome::NotRetained
                ),
                (
                    "unmapped",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained
                ),
            ]
        );
        report.validate(&ledger).expect("the report is legal");
    }

    #[test]
    fn validation_refuses_preserved_without_a_ledger_record() {
        let report = CompatibilityReport {
            entries: vec![CompatibilityEntry {
                feature: "tblStyle".to_owned(),
                occurrences: 1,
                location: FeatureLocation::element(b"tblStyle"),
                disposition: Disposition::OmittedPreserved,
                ledger_id: None,
                part: None,
            }],
        };
        assert_eq!(
            report.validate(&PreservationLedger::default()),
            Err(DispositionViolation::PreservedWithoutRecord {
                feature: "tblStyle".to_owned()
            })
        );
    }

    #[test]
    fn validation_refuses_a_ledger_record_that_retains_nothing() {
        let ledger = PreservationLedger::with_source_snapshot(0);
        let ledger_id = ledger.source_snapshot().expect("a snapshot record");
        let report = CompatibilityReport {
            entries: vec![CompatibilityEntry {
                feature: "tblStyle".to_owned(),
                occurrences: 1,
                location: FeatureLocation::element(b"tblStyle"),
                disposition: Disposition::OmittedPreserved,
                ledger_id: Some(ledger_id),
                part: None,
            }],
        };
        assert_eq!(
            report.validate(&ledger),
            Err(DispositionViolation::RecordRetainsNothing {
                feature: "tblStyle".to_owned(),
                ledger_id
            })
        );
    }

    #[test]
    fn validation_refuses_a_dangling_ledger_reference() {
        let report = CompatibilityReport {
            entries: vec![CompatibilityEntry {
                feature: "tblStyle".to_owned(),
                occurrences: 1,
                location: FeatureLocation::element(b"tblStyle"),
                disposition: Disposition::OmittedPreserved,
                ledger_id: Some(LedgerId(7)),
                part: None,
            }],
        };
        assert_eq!(
            report.validate(&PreservationLedger::default()),
            Err(DispositionViolation::RecordMissing {
                feature: "tblStyle".to_owned(),
                ledger_id: LedgerId(7)
            })
        );
    }

    #[test]
    fn validation_refuses_a_record_reference_without_a_preservation_claim() {
        let ledger = PreservationLedger::with_source_snapshot(16);
        let report = CompatibilityReport {
            entries: vec![CompatibilityEntry {
                feature: "tblStyle".to_owned(),
                occurrences: 1,
                location: FeatureLocation::element(b"tblStyle"),
                disposition: Disposition::OmittedNotRetained,
                ledger_id: ledger.source_snapshot(),
                part: None,
            }],
        };
        assert_eq!(
            report.validate(&ledger),
            Err(DispositionViolation::RecordWithoutPreservation {
                feature: "tblStyle".to_owned()
            })
        );
    }

    #[test]
    fn a_feature_with_two_dispositions_stays_two_entries() {
        let mut reporter = Reporter::new(SourceRetention::Regenerated);
        reporter.report(b"commentEx");
        reporter.report_invalid(b"commentEx");
        reporter.report_invalid(b"commentEx");
        let mut ledger = PreservationLedger::default();
        let report = reporter.into_report(&mut ledger);
        assert_eq!(report.entries.len(), 2);
        assert_eq!(report.entries[0].occurrences, 1);
        assert_eq!(
            report.entries[0].retention_outcome(),
            RetentionOutcome::NotRetained
        );
        assert_eq!(report.entries[1].occurrences, 2);
        assert_eq!(
            report.entries[1].retention_outcome(),
            RetentionOutcome::Rejected
        );
    }

    #[test]
    fn the_rsid_class_is_a_single_counted_entry() {
        let mut reporter = Reporter::new(SourceRetention::Regenerated);
        for _ in 0..1_000 {
            reporter.report_rsid();
        }
        let mut ledger = PreservationLedger::default();
        let report = reporter.into_report(&mut ledger);
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].feature, RSID_CLASS_FEATURE);
        assert_eq!(report.entries[0].occurrences, 1_000);
    }
}
