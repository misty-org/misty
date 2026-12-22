// SPDX-License-Identifier: Apache-2.0

//! Hyperlink and bookmark lowerings the editor and agents share (`docs/181`
//! §4.2, step 4).
//!
//! The editor's `setHyperlink`, `removeHyperlink`, `createBookmark`,
//! `renameBookmark` and `deleteBookmark` resolve the caret or selection and
//! call these; an agent resolves a quote anchor and calls the same functions.
//! Every one is O(1) in document size except [`bookmark_named`], which is
//! O(bookmarks).

use misty_docs_edit::table_structure::MintId;
use misty_docs_edit::{Operation, Pos, Range};
use misty_docs_model::v1::{BookmarkId, Document, ExternalTarget, HyperlinkTarget, InternalTarget};

fn next(ids: MintId<'_>) -> Result<misty_docs_model::NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

/// The model target of an editor target string: `#name` is an internal link to
/// the bookmark `name`; anything else is an external URL kept as written.
/// O(target).
#[must_use]
pub fn target(target: &str) -> HyperlinkTarget {
    match target.strip_prefix('#') {
        Some(anchor) => HyperlinkTarget::Internal(InternalTarget {
            anchor: anchor.to_owned(),
        }),
        None => HyperlinkTarget::External(ExternalTarget {
            url: target.to_owned(),
            anchor: None,
        }),
    }
}

/// Links `[start, end)` of paragraph `node` to `target` (see [`target`]), with
/// an optional tooltip. One `SetHyperlink`; the engine refuses an empty or
/// cross-run-boundary range it cannot wrap. O(1).
///
/// # Errors
/// When ids run out.
pub fn set_hyperlink(
    node: misty_docs_model::NodeId,
    start: u32,
    end: u32,
    to: &str,
    tooltip: Option<String>,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    link_range(
        Range {
            start: Pos::new(node, start),
            end: Pos::new(node, end),
        },
        to,
        tooltip,
        ids,
    )
}

/// [`set_hyperlink`] over a model range (rich paste links each pasted run's
/// range this way). O(1).
///
/// # Errors
/// When ids run out.
pub fn link_range(
    range: Range,
    to: &str,
    tooltip: Option<String>,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let id = next(ids)?;
    Ok(vec![Operation::SetHyperlink {
        range,
        id,
        target: Some(target(to)),
        tooltip,
    }])
}

/// Removes the hyperlink occupying exactly `[start, end)` of `node`, keeping
/// its text and formatting. O(1).
#[must_use]
pub fn remove_hyperlink(node: misty_docs_model::NodeId, start: u32, end: u32) -> Vec<Operation> {
    vec![Operation::SetHyperlink {
        range: Range {
            start: Pos::new(node, start),
            end: Pos::new(node, end),
        },
        // Unused when `target` is `None`; the editor has always passed the node.
        id: node,
        target: None,
        tooltip: None,
    }]
}

/// Creates the bookmark `name` from `start` to `end` (which may be in two
/// paragraphs): a fresh bookmark id and its two marker ids. O(1); the engine
/// refuses an empty or over-long name and endpoints that do not resolve.
///
/// # Errors
/// When ids run out.
pub fn create_bookmark(
    name: String,
    start: Pos,
    end: Pos,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let bookmark = BookmarkId::new(next(ids)?);
    let start_id = next(ids)?;
    let end_id = next(ids)?;
    Ok(vec![Operation::CreateBookmark {
        bookmark,
        name,
        start,
        start_id,
        end,
        end_id,
    }])
}

/// Renames `bookmark` to `name`. O(1).
#[must_use]
pub fn rename_bookmark(bookmark: BookmarkId, name: String) -> Vec<Operation> {
    vec![Operation::RenameBookmark { bookmark, name }]
}

/// Deletes `bookmark`, its definition and both markers. O(1).
#[must_use]
pub fn delete_bookmark(bookmark: BookmarkId) -> Vec<Operation> {
    vec![Operation::DeleteBookmark { bookmark }]
}
