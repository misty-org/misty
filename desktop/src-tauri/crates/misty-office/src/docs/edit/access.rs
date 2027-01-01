// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::v1::Document;
use serde::{Deserialize, Serialize};

use crate::docs::edit::Operation;
use crate::docs::edit::protection::{is_comment_only, is_review_only, is_tracked_only};

#[derive(
    Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize,
)]
pub struct Capabilities {
    #[serde(default)]
    comment: bool,
    #[serde(default)]
    suggest: bool,
    #[serde(default)]
    review: bool,
    #[serde(default)]
    edit: bool,
    #[serde(default)]
    manage_protection: bool,
    #[serde(default)]
    manage_access: bool,
}

impl Capabilities {
    #[must_use]
    pub const fn viewer() -> Self {
        Self {
            comment: false,
            suggest: false,
            review: false,
            edit: false,
            manage_protection: false,
            manage_access: false,
        }
    }

    #[must_use]
    pub const fn commenter() -> Self {
        Self::viewer().with_comment()
    }

    #[must_use]
    pub const fn suggester() -> Self {
        Self::commenter().with_suggest()
    }

    #[must_use]
    pub const fn reviewer() -> Self {
        Self::commenter().with_review()
    }

    #[must_use]
    pub const fn editor() -> Self {
        Self::suggester()
            .with_review()
            .with_edit()
            .with_manage_access()
    }

    #[must_use]
    pub const fn owner() -> Self {
        Self::editor().with_manage_protection()
    }

    #[must_use]
    pub const fn local() -> Self {
        Self::owner()
    }

    #[must_use]
    pub const fn with_comment(mut self) -> Self {
        self.comment = true;
        self
    }

    #[must_use]
    pub const fn with_suggest(mut self) -> Self {
        self.suggest = true;
        self
    }

    #[must_use]
    pub const fn with_review(mut self) -> Self {
        self.review = true;
        self
    }

    #[must_use]
    pub const fn with_edit(mut self) -> Self {
        self.edit = true;
        self
    }

    #[must_use]
    pub const fn with_manage_protection(mut self) -> Self {
        self.manage_protection = true;
        self
    }

    #[must_use]
    pub const fn with_manage_access(mut self) -> Self {
        self.manage_access = true;
        self
    }

    #[must_use]
    pub const fn may_comment(self) -> bool {
        self.comment
    }

    #[must_use]
    pub const fn may_suggest(self) -> bool {
        self.suggest
    }

    #[must_use]
    pub const fn may_review(self) -> bool {
        self.review
    }

    #[must_use]
    pub const fn may_edit(self) -> bool {
        self.edit
    }

    #[must_use]
    pub const fn may_manage_protection(self) -> bool {
        self.manage_protection
    }

    #[must_use]
    pub const fn may_manage_access(self) -> bool {
        self.manage_access
    }

    #[must_use]
    pub const fn may_write(self) -> bool {
        self.comment || self.suggest || self.review || self.edit || self.manage_protection
    }

    #[must_use]
    const fn intersects(self, other: Self) -> bool {
        (self.comment && other.comment)
            || (self.suggest && other.suggest)
            || (self.review && other.review)
            || (self.edit && other.edit)
            || (self.manage_protection && other.manage_protection)
            || (self.manage_access && other.manage_access)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum AccessRefusal {
    ReadOnly,
    CommentsOnly,
    SuggestionsOnly,
    ReviewOnly,
    NoProtectionChange,
}

impl AccessRefusal {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::ReadOnly => crate::refused!(
                "session.read-only-access",
                "You have read-only access to this document."
            ),
            Self::CommentsOnly => crate::refused!(
                "session.comments-only-access",
                "You can add comments to this document, but not change it."
            ),
            Self::SuggestionsOnly => crate::refused!(
                "session.suggestions-only-access",
                "You can comment and suggest changes to this document, but not change it \
                 directly."
            ),
            Self::ReviewOnly => crate::refused!(
                "session.review-only-access",
                "You can accept or reject other people's changes and add comments, but not \
                 change this document yourself."
            ),
            Self::NoProtectionChange => crate::refused!(
                "session.no-protection-change",
                "You are not allowed to change how this document is protected."
            ),
        }
    }
}

#[must_use]
pub const fn admitted_by(op: &Operation) -> Capabilities {
    match op {
        Operation::SetDocumentProtection { .. } => Capabilities::viewer().with_manage_protection(),
        Operation::UpdateReviewState { .. } => Capabilities::viewer()
            .with_comment()
            .with_suggest()
            .with_review()
            .with_edit(),
        Operation::SetParagraphProperties { .. }
        | Operation::SplitParagraph { .. }
        | Operation::SetAbstractNumbering { .. }
        | Operation::SetNumberingInstance { .. } => {
            Capabilities::viewer().with_suggest().with_edit()
        }
        Operation::InsertTable { .. } | Operation::InsertBlocks { .. } => {
            Capabilities::viewer().with_suggest().with_edit()
        }
        Operation::ReplaceTable { .. } => Capabilities::viewer()
            .with_suggest()
            .with_review()
            .with_edit(),
        Operation::DeleteTable { .. } => Capabilities::viewer().with_review().with_edit(),
        _ => Capabilities::viewer().with_edit(),
    }
}

pub fn refuse_if_not_permitted(
    document: Option<&Document>,
    ops: &[Operation],
    capabilities: Capabilities,
) -> Result<(), AccessRefusal> {
    for op in ops {
        if !capabilities.intersects(admitted_by(op)) {
            return Err(refusal_for(capabilities, op));
        }
        if capabilities.may_edit()
            || !matches!(
                op,
                Operation::UpdateReviewState { .. }
                    | Operation::SetParagraphProperties { .. }
                    | Operation::SplitParagraph { .. }
                    | Operation::SetAbstractNumbering { .. }
                    | Operation::SetNumberingInstance { .. }
                    | Operation::InsertTable { .. }
                    | Operation::InsertBlocks { .. }
                    | Operation::ReplaceTable { .. }
                    | Operation::DeleteTable { .. }
            )
        {
            continue;
        }
        let Some(document) = document else {
            continue;
        };
        let permitted = (capabilities.may_suggest() && is_tracked_only(document, op))
            || (capabilities.may_review() && is_review_only(document, op))
            || (capabilities.may_comment() && is_comment_only(document, op));
        if !permitted {
            return Err(refusal_for(capabilities, op));
        }
    }
    Ok(())
}

fn refusal_for(capabilities: Capabilities, op: &Operation) -> AccessRefusal {
    if matches!(op, Operation::SetDocumentProtection { .. })
        && !capabilities.may_manage_protection()
    {
        return AccessRefusal::NoProtectionChange;
    }
    if capabilities.may_suggest() {
        AccessRefusal::SuggestionsOnly
    } else if capabilities.may_review() {
        AccessRefusal::ReviewOnly
    } else if capabilities.may_comment() {
        AccessRefusal::CommentsOnly
    } else {
        AccessRefusal::ReadOnly
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
