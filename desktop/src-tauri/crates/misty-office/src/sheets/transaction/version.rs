use crate::sheets::model::{ModelError, Workbook};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum VersionKind {
    Autosave,
    Saved,
    Named,
}

impl VersionKind {
    #[must_use]
    pub const fn is_evictable(self) -> bool {
        matches!(self, Self::Autosave)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct VersionId(pub u64);

impl core::fmt::Display for VersionId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: VersionId,
    pub kind: VersionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub captured_at_ms: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub revision: u64,
    pub byte_len: usize,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hidden: bool,
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionSnapshot {
    pub version: Version,
    pub bytes: Vec<u8>,
}

impl VersionSnapshot {
    pub fn workbook(&self) -> Result<Workbook, ModelError> {
        Workbook::from_snapshot(&self.bytes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionPolicy {
    pub max_autosave: usize,
    pub max_bytes: u64,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_autosave: 20,
            max_bytes: 50 << 20,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum VersionError {
    Snapshot(String),
    TooLarge { limit: u64, asked: u64 },
    Full { limit: u64, kept: u64, asked: u64 },
}

impl core::fmt::Display for VersionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Snapshot(why) => {
                write!(f, "[SHEETS-VER-0001] cannot snapshot the workbook: {why}")
            }
            Self::TooLarge { limit, asked } => write!(
                f,
                "[SHEETS-VER-0002] a version of {asked} bytes does not fit a {limit}-byte budget"
            ),
            Self::Full { limit, kept, asked } => write!(
                f,
                "[SHEETS-VER-0003] no room for {asked} bytes: {kept} of the {limit}-byte budget is \
                 held by versions the ring may not evict"
            ),
        }
    }
}

impl std::error::Error for VersionError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub id: VersionId,
    pub stored: bool,
    pub evicted: Vec<VersionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionStore {
    entries: Vec<VersionSnapshot>,
    next_id: u64,
    policy: RetentionPolicy,
}

impl Default for VersionStore {
    fn default() -> Self {
        Self::new()
    }
}

impl VersionStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            next_id: 1,
            policy: RetentionPolicy::default(),
        }
    }

    #[must_use]
    pub fn with_policy(policy: RetentionPolicy) -> Self {
        Self {
            policy,
            ..Self::new()
        }
    }

    pub const fn set_policy(&mut self, policy: RetentionPolicy) {
        self.policy = policy;
    }

    pub fn versions(&self) -> impl Iterator<Item = &Version> {
        self.entries.iter().map(|entry| &entry.version)
    }

    pub fn visible(&self) -> impl Iterator<Item = &Version> {
        self.entries
            .iter()
            .rev()
            .map(|entry| &entry.version)
            .filter(|version| !version.hidden)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.entries
            .iter()
            .map(|entry| entry.version.byte_len as u64)
            .sum()
    }

    #[must_use]
    pub fn get(&self, id: VersionId) -> Option<&VersionSnapshot> {
        self.entries.iter().find(|entry| entry.version.id == id)
    }

    pub fn hide(&mut self, id: VersionId) -> bool {
        self.with_version(id, |version| version.hidden = true)
    }

    pub fn unhide(&mut self, id: VersionId) -> bool {
        self.with_version(id, |version| version.hidden = false)
    }

    pub fn name(&mut self, id: VersionId, name: impl Into<String>) -> bool {
        let name = name.into();
        self.with_version(id, |version| {
            version.name = Some(name);
            version.kind = VersionKind::Named;
        })
    }

    fn with_version(&mut self, id: VersionId, f: impl FnOnce(&mut Version)) -> bool {
        match self.entries.iter_mut().find(|entry| entry.version.id == id) {
            Some(entry) => {
                f(&mut entry.version);
                true
            }
            None => false,
        }
    }

    pub fn capture(
        &mut self,
        workbook: &Workbook,
        kind: VersionKind,
        name: Option<String>,
        captured_at_ms: i64,
        revision: u64,
    ) -> Result<Captured, VersionError> {
        let bytes = workbook
            .to_snapshot()
            .map_err(|error| VersionError::Snapshot(error.to_string()))?;

        if name.is_none()
            && let Some(newest) = self.entries.last()
            && newest.bytes == bytes
        {
            return Ok(Captured {
                id: newest.version.id,
                stored: false,
                evicted: Vec::new(),
            });
        }

        let asked = bytes.len() as u64;
        if asked > self.policy.max_bytes {
            return Err(VersionError::TooLarge {
                limit: self.policy.max_bytes,
                asked,
            });
        }

        let effective = if name.is_some() {
            VersionKind::Named
        } else {
            kind
        };
        let evicted = self.make_room(asked, effective)?;

        let id = VersionId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.entries.push(VersionSnapshot {
            version: Version {
                id,
                kind: effective,
                name,
                captured_at_ms,
                revision,
                byte_len: bytes.len(),
                hidden: false,
            },
            bytes,
        });
        Ok(Captured {
            id,
            stored: true,
            evicted,
        })
    }

    fn make_room(
        &mut self,
        asked: u64,
        incoming: VersionKind,
    ) -> Result<Vec<VersionId>, VersionError> {
        let kept: u64 = self
            .entries
            .iter()
            .filter(|entry| !entry.version.kind.is_evictable())
            .map(|entry| entry.version.byte_len as u64)
            .sum();
        if kept.saturating_add(asked) > self.policy.max_bytes {
            return Err(VersionError::Full {
                limit: self.policy.max_bytes,
                kept,
                asked,
            });
        }

        let mut evicted = Vec::new();
        if incoming.is_evictable() {
            while self.autosave_count().saturating_add(1) > self.policy.max_autosave {
                match self.evict_oldest() {
                    Some(id) => evicted.push(id),
                    None => break,
                }
            }
        }
        while self.total_bytes().saturating_add(asked) > self.policy.max_bytes {
            match self.evict_oldest() {
                Some(id) => evicted.push(id),
                None => break,
            }
        }
        Ok(evicted)
    }

    fn autosave_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.version.kind.is_evictable())
            .count()
    }

    fn evict_oldest(&mut self) -> Option<VersionId> {
        let at = self
            .entries
            .iter()
            .position(|entry| entry.version.kind.is_evictable())?;
        Some(self.entries.remove(at).version.id)
    }
}
