#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelOutcome {
    Mapped,
    Degraded,
    Omitted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RetentionOutcome {
    Preserved,
    NotRetained,
    Blocked,
    Rejected,
    NotApplicable,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FeatureLocation {
    pub part_name: Option<String>,
    pub namespace: Option<String>,
    pub local_name: Option<String>,
    pub attribute_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibilityEntry {
    pub feature: String,
    pub occurrences: u32,
    pub location: FeatureLocation,
    pub model_outcome: ModelOutcome,
    pub retention_outcome: RetentionOutcome,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CompatibilityReport {
    pub entries: Vec<CompatibilityEntry>,
}

impl CompatibilityReport {
    pub(crate) fn sort(&mut self) {
        self.entries.sort_by(|left, right| {
            left.feature
                .cmp(&right.feature)
                .then_with(|| left.location.part_name.cmp(&right.location.part_name))
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RepairSeverity {
    Structural,
    ContentDropped,
    BodyLost,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceRepair {
    pub token: String,
    pub summary: String,
    pub severity: RepairSeverity,
    pub part_name: Option<String>,
    pub occurrences: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RecoveryReport {
    pub repairs: Vec<SourceRepair>,
}

impl RecoveryReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.repairs.is_empty()
    }

    #[must_use]
    pub fn severity(&self) -> Option<RepairSeverity> {
        self.repairs.iter().map(|repair| repair.severity).max()
    }
}
