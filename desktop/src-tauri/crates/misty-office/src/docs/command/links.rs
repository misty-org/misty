// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos, Range};
use crate::docs::model::v1::{BookmarkId, ExternalTarget, HyperlinkTarget, InternalTarget};

fn next(ids: MintId<'_>) -> Result<crate::docs::model::NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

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

pub fn set_hyperlink(
    node: crate::docs::model::NodeId,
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

#[must_use]
pub fn remove_hyperlink(node: crate::docs::model::NodeId, start: u32, end: u32) -> Vec<Operation> {
    vec![Operation::SetHyperlink {
        range: Range {
            start: Pos::new(node, start),
            end: Pos::new(node, end),
        },
        id: node,
        target: None,
        tooltip: None,
    }]
}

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

#[must_use]
pub fn rename_bookmark(bookmark: BookmarkId, name: String) -> Vec<Operation> {
    vec![Operation::RenameBookmark { bookmark, name }]
}

#[must_use]
pub fn delete_bookmark(bookmark: BookmarkId) -> Vec<Operation> {
    vec![Operation::DeleteBookmark { bookmark }]
}
