use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelOutcome {
    Mapped,
    Degraded,
    Omitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionOutcome {
    Preserved,
    NotRetained,
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompatibilityEntry {
    pub feature: String,
    pub model: ModelOutcome,
    pub retention: RetentionOutcome,
    pub count: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CompatibilityReport {
    entries: BTreeMap<String, (ModelOutcome, RetentionOutcome, u64)>,
}

pub const MAX_REPORT_FEATURES: usize = 512;

pub const OVERFLOW_FEATURE: &str = "(overflow)";

fn severity(outcome: ModelOutcome) -> u8 {
    match outcome {
        ModelOutcome::Mapped => 0,
        ModelOutcome::Degraded => 1,
        ModelOutcome::Omitted => 2,
    }
}

impl CompatibilityReport {
    pub fn record(&mut self, feature: &str, model: ModelOutcome, retention: RetentionOutcome) {
        self.record_n(feature, model, retention, 1);
    }

    pub fn record_n(
        &mut self,
        feature: &str,
        model: ModelOutcome,
        retention: RetentionOutcome,
        count: u64,
    ) {
        if count == 0 {
            return;
        }
        let key =
            if self.entries.len() >= MAX_REPORT_FEATURES && !self.entries.contains_key(feature) {
                OVERFLOW_FEATURE
            } else {
                feature
            };
        let entry = self
            .entries
            .entry(key.to_owned())
            .or_insert((model, retention, 0));
        if severity(model) > severity(entry.0) {
            entry.0 = model;
            entry.1 = retention;
        }
        entry.2 = entry.2.saturating_add(count);
    }

    pub fn entries(&self) -> Vec<CompatibilityEntry> {
        self.entries
            .iter()
            .map(|(feature, &(model, retention, count))| CompatibilityEntry {
                feature: feature.clone(),
                model,
                retention,
                count,
            })
            .collect()
    }

    pub fn from_entries(entries: impl IntoIterator<Item = CompatibilityEntry>) -> Self {
        let mut report = Self::default();
        for e in entries {
            if e.count == 0 {
                continue;
            }
            if report.entries.len() > MAX_REPORT_FEATURES
                && !report.entries.contains_key(&e.feature)
            {
                report.record_n(OVERFLOW_FEATURE, e.model, e.retention, e.count);
                continue;
            }
            report
                .entries
                .insert(e.feature, (e.model, e.retention, e.count));
        }
        report
    }

    pub fn is_clean(&self) -> bool {
        self.entries
            .values()
            .all(|&(model, _, _)| model == ModelOutcome::Mapped)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod bound_tests {
    use super::*;

    #[test]
    fn from_entries_reproduces_a_capped_report() {
        let mut report = CompatibilityReport::default();
        for i in 0..(MAX_REPORT_FEATURES + 40) {
            report.record(
                &format!("f{i:05}"),
                ModelOutcome::Degraded,
                RetentionOutcome::NotRetained,
            );
        }
        let rebuilt = CompatibilityReport::from_entries(report.entries());
        assert_eq!(rebuilt.entries(), report.entries());
    }

    #[test]
    fn a_flood_of_distinct_features_is_folded_into_one_overflow_entry() {
        let mut report = CompatibilityReport::default();
        for i in 0..MAX_REPORT_FEATURES * 4 {
            report.record(
                &format!("t{i}"),
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }

        let entries = report.entries();
        assert!(
            entries.len() <= MAX_REPORT_FEATURES + 1,
            "the report grew to {} entries",
            entries.len()
        );
        let overflow = entries
            .iter()
            .find(|e| e.feature == OVERFLOW_FEATURE)
            .expect("the excess is counted, not dropped");
        assert_eq!(overflow.count, (MAX_REPORT_FEATURES * 3) as u64);
    }

    #[test]
    fn a_known_feature_still_counts_after_the_cap_is_reached() {
        let mut report = CompatibilityReport::default();
        report.record("f", ModelOutcome::Omitted, RetentionOutcome::NotRetained);
        for i in 0..MAX_REPORT_FEATURES * 2 {
            report.record(
                &format!("t{i}"),
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
        report.record("f", ModelOutcome::Omitted, RetentionOutcome::NotRetained);

        let f = report
            .entries()
            .into_iter()
            .find(|e| e.feature == "f")
            .expect("a named feature keeps its row");
        assert_eq!(f.count, 2, "and keeps counting");
    }
}
