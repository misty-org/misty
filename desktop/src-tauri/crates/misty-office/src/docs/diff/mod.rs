// SPDX-License-Identifier: Apache-2.0

pub mod align;
pub mod compare;
pub mod hash;
pub mod identity;
pub mod inline;
pub mod job;
pub mod projection;
pub mod record;

#[cfg(test)]
mod tests;

pub use compare::MediaDigests;
pub use identity::{CONTENT_IDENTITY_SCHEMA, content_digest, content_digest_hex};
pub use job::{DiffJob, DiffSides, Progress};
pub use record::{
    Confidence, DIFF_SCHEMA, DiffAnchor, DiffChange, DiffFamily, DiffFinding, DiffKind,
    FindingCode, PathSegment, Story, VersionDiff,
};
