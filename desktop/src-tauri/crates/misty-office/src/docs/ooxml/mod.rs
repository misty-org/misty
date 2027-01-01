// SPDX-License-Identifier: Apache-2.0

mod contenttypes;
mod discovery;
mod error;
mod package;
mod path;
mod recover;
mod relationships;

#[cfg(test)]
mod tests;

pub use crate::docs::package::{CancellationToken, PackageEntry, PackageLimits, PartCompression};
pub use error::PackageError;
pub use package::{DocxPackage, PartManifestEntry, SourcePackageSnapshot};
pub use recover::{PackageRepair, repair_archive};
pub use relationships::{DocumentRelationship, TargetMode};
