use std::collections::BTreeMap;

use crate::docs::rtf::limits::enforce;
use crate::docs::rtf::{RtfError, RtfLimits};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RtfModelOutcome {
    Mapped,
    Degraded,
    Omitted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RtfRetentionOutcome {
    Preserved,
    NotRetained,
    NotApplicable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RtfCompatibilityEntry {
    pub feature: String,
    pub control_word: Option<String>,
    pub occurrences: u32,
    pub model_outcome: RtfModelOutcome,
    pub retention_outcome: RtfRetentionOutcome,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RtfCompatibilityReport {
    pub entries: Vec<RtfCompatibilityEntry>,
}

impl RtfCompatibilityReport {
    #[must_use]
    pub fn has(&self, feature: &str) -> bool {
        self.entries.iter().any(|entry| entry.feature == feature)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Losses {
    entries: BTreeMap<(&'static str, Option<String>), (u32, RtfModelOutcome, RtfRetentionOutcome)>,
}

impl Losses {
    pub(crate) fn record(
        &mut self,
        feature: &'static str,
        model: RtfModelOutcome,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        self.record_named(feature, None, model, limits)
    }

    pub(crate) fn record_named(
        &mut self,
        feature: &'static str,
        control_word: Option<&str>,
        model: RtfModelOutcome,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        let key = (feature, control_word.map(str::to_owned));
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.0 = entry.0.saturating_add(1);
            return Ok(());
        }
        enforce("rtf_findings", self.entries.len() + 1, limits.max_findings)?;
        let retention = match model {
            RtfModelOutcome::Mapped => RtfRetentionOutcome::NotApplicable,
            RtfModelOutcome::Degraded | RtfModelOutcome::Omitted => {
                RtfRetentionOutcome::NotRetained
            }
        };
        self.entries.insert(key, (1, model, retention));
        Ok(())
    }

    pub(crate) fn finish(self) -> RtfCompatibilityReport {
        RtfCompatibilityReport {
            entries: self
                .entries
                .into_iter()
                .map(
                    |((feature, control_word), (occurrences, model, retention))| {
                        RtfCompatibilityEntry {
                            feature: feature.to_owned(),
                            control_word,
                            occurrences,
                            model_outcome: model,
                            retention_outcome: retention,
                        }
                    },
                )
                .collect(),
        }
    }
}
