// SPDX-License-Identifier: Apache-2.0

mod error;
mod ids;
mod snapshot;

pub mod v1;

pub use error::ModelError;
pub use ids::{IdGenerator, IdSpace, NodeId};
pub use snapshot::{SnapshotError, SnapshotLimits};

pub(crate) use snapshot::enforce_limit;

#[must_use]
pub fn strip_xml_forbidden(text: &str) -> std::borrow::Cow<'_, str> {
    #[inline]
    const fn permitted(c: char) -> bool {
        matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && c != '\u{fffe}' && c != '\u{ffff}')
    }
    if text.chars().all(permitted) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(text.chars().filter(|c| permitted(*c)).collect())
}

#[cfg(test)]
mod tests;
