use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::docs::diff::hash::ContentHasher;

pub const DIFF_SCHEMA: u32 = 1;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Story {
    Body,
    Header { section: u32, page: String },
    Footer { section: u32, page: String },
    Footnote { index: u32 },
    Endnote { index: u32 },
    Comment { id: String },
    Definitions,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PathSegment {
    Block { index: u32 },
    Row { index: u32 },
    Cell { index: u32 },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffAnchor {
    pub story: Story,
    pub path: Vec<PathSegment>,
    pub node: Option<String>,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffFamily {
    Block,
    Text,
    Formatting,
    Style,
    Table,
    Object,
    Section,
    Definition,
    Resource,
    Comment,
    Review,
    Metadata,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Insertion,
    Deletion,
    MoveFrom,
    MoveTo,
    Formatting,
    Property,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Exact,
    Heuristic,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffChange {
    pub id: String,
    pub family: DiffFamily,
    pub kind: DiffKind,
    pub left: Option<DiffAnchor>,
    pub right: Option<DiffAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_with: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<DiffAnchor>,
    pub confidence: Confidence,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Ord, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    NotCompared,
    AmbiguousMatch,
    MissingResource,
    Truncated,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffFinding {
    pub code: FindingCode,
    pub construct: String,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideSummary {
    pub blocks: u32,
    pub stories: u32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffDiagnostics {
    pub blocks_visited: u64,
    pub comparisons: u64,
    pub value_hashes: u64,
    pub steps: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionDiff {
    pub schema: u32,
    pub left: SideSummary,
    pub right: SideSummary,
    pub changes: Vec<DiffChange>,
    pub findings: Vec<DiffFinding>,
    pub kind_counts: Vec<(DiffKind, u32)>,
    pub family_counts: Vec<(DiffFamily, u32)>,
    pub complete: bool,
    pub diagnostics: DiffDiagnostics,
}

impl VersionDiff {
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ChangeSpec {
    pub family: Option<DiffFamily>,
    pub kind: Option<DiffKind>,
    pub left: Option<DiffAnchor>,
    pub right: Option<DiffAnchor>,
    pub left_text: Option<String>,
    pub right_text: Option<String>,
    pub fields: Vec<String>,
    pub heuristic: bool,
}

impl ChangeSpec {
    #[must_use]
    pub fn build(self) -> DiffChange {
        let family = self.family.unwrap_or(DiffFamily::Block);
        let kind = self.kind.unwrap_or(DiffKind::Property);
        let mut hasher = ContentHasher::new();
        hasher.write_str(&format!("{family:?}/{kind:?}"));
        for anchor in [self.left.as_ref(), self.right.as_ref()] {
            match anchor {
                Some(anchor) => {
                    hasher.write_str(&format!("{:?}", anchor.story));
                    hasher.write_str(&format!("{:?}", anchor.path));
                    hasher.write_str(anchor.node.as_deref().unwrap_or(""));
                    hasher.write_u64(u64::from(anchor.start));
                    hasher.write_u64(u64::from(anchor.end));
                }
                None => hasher.write_tag(0),
            }
        }
        for field in &self.fields {
            hasher.write_str(field);
        }
        DiffChange {
            id: format!("{:032x}", hasher.finish()),
            family,
            kind,
            left: self.left,
            right: self.right,
            left_text: self.left_text,
            right_text: self.right_text,
            fields: self.fields,
            paired_with: None,
            place: None,
            confidence: if self.heuristic {
                Confidence::Heuristic
            } else {
                Confidence::Exact
            },
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct FindingSet {
    counts: BTreeMap<(FindingCode, String), u32>,
}

impl FindingSet {
    pub fn note(&mut self, code: FindingCode, construct: &str) {
        *self.counts.entry((code, construct.to_owned())).or_insert(0) += 1;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    #[must_use]
    pub fn into_vec(self) -> Vec<DiffFinding> {
        self.counts
            .into_iter()
            .map(|((code, construct), count)| DiffFinding {
                code,
                construct,
                count,
            })
            .collect()
    }
}

#[must_use]
pub fn excerpt(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_owned();
    out.push('\u{2026}');
    out
}
