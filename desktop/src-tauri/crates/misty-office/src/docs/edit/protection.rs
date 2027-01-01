// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, DocumentProtectionEdit, InlineNode, MarkRevisionKind, ParagraphProperties,
    Revision, RevisionKind, Table,
};

use crate::docs::edit::Operation;
use crate::docs::edit::access::Capabilities;
use crate::docs::edit::containers::{InlineDescent, inline_descent};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum ProtectionRefusal {
    ReadOnly,
    CommentsOnly,
    TrackedChangesOnly,
    FormattingRestricted,
    StyleLocked,
}

impl ProtectionRefusal {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::ReadOnly => crate::refused!(
                "document.protected-read-only",
                "This document is protected against changes."
            ),
            Self::CommentsOnly => crate::refused!(
                "document.protected-comments-only",
                "This document is protected: only comments can be added."
            ),
            Self::TrackedChangesOnly => crate::refused!(
                "document.protected-tracked-changes-only",
                "This document is protected: changes must be tracked, and tracked changes \
                 cannot be accepted or rejected."
            ),
            Self::FormattingRestricted => crate::refused!(
                "document.protected-formatting",
                "This document is protected: its formatting can only be changed by applying \
                 one of its styles."
            ),
            Self::StyleLocked => crate::refused!(
                "document.protected-style-locked",
                "This document is protected and that style is locked, so it cannot be applied."
            ),
        }
    }
}

pub fn refuse_if_protected(
    document: &Document,
    ops: &[Operation],
    capabilities: Capabilities,
) -> Result<(), ProtectionRefusal> {
    let Some(protection) = document.definitions().settings.document_protection.as_ref() else {
        return Ok(());
    };
    if !protection.enforcement {
        return Ok(());
    }
    let level = protection.edit;
    for op in ops {
        if exempt_from_protection(op, capabilities) {
            continue;
        }
        match level {
            DocumentProtectionEdit::None | DocumentProtectionEdit::Forms => {}
            DocumentProtectionEdit::ReadOnly => return Err(ProtectionRefusal::ReadOnly),
            DocumentProtectionEdit::Comments => {
                if !is_comment_only(document, op) {
                    return Err(ProtectionRefusal::CommentsOnly);
                }
            }
            DocumentProtectionEdit::TrackedChanges => {
                if !is_tracked_only(document, op) {
                    return Err(ProtectionRefusal::TrackedChangesOnly);
                }
            }
        }
        if protection.formatting {
            refuse_if_formatting_locked(document, op)?;
        }
    }
    Ok(())
}

fn refuse_if_formatting_locked(
    document: &Document,
    op: &Operation,
) -> Result<(), ProtectionRefusal> {
    match op {
        Operation::FormatText { .. } | Operation::ClearFormatting { .. } => {
            Err(ProtectionRefusal::FormattingRestricted)
        }
        Operation::SetParagraphProperties { node, properties } => {
            let Some(current) = current_properties(document, *node) else {
                return Err(ProtectionRefusal::FormattingRestricted);
            };
            if without_style(current) != without_style(properties) {
                return Err(ProtectionRefusal::FormattingRestricted);
            }
            match properties.style_ref {
                Some(style) if document.definitions().style_locked(style) => {
                    Err(ProtectionRefusal::StyleLocked)
                }
                _ => Ok(()),
            }
        }
        Operation::SetStyleDefinition { id, .. } => {
            if document.definitions().style_locked(*id) {
                Err(ProtectionRefusal::StyleLocked)
            } else {
                Err(ProtectionRefusal::FormattingRestricted)
            }
        }
        Operation::SetAbstractNumbering { .. }
        | Operation::SetNumberingInstance { .. }
        | Operation::SetTableProperties { .. }
        | Operation::SetTableCellProperties { .. }
        | Operation::SetShapeFill { .. }
        | Operation::SetShapeStroke { .. } => Err(ProtectionRefusal::FormattingRestricted),
        Operation::InsertText { .. }
        | Operation::DeleteText { .. }
        | Operation::SplitParagraph { .. }
        | Operation::JoinParagraphs { .. }
        | Operation::SetHyperlink { .. }
        | Operation::SetInlines { .. }
        | Operation::InsertRow { .. }
        | Operation::DeleteRow { .. }
        | Operation::InsertColumn { .. }
        | Operation::DeleteColumn { .. }
        | Operation::DeleteTable { .. }
        | Operation::InsertTable { .. }
        | Operation::InsertBlocks { .. }
        | Operation::DeleteBlocks { .. }
        | Operation::SetExtent { .. }
        | Operation::SetGroupGeometry { .. }
        | Operation::SetAnchor { .. }
        | Operation::SetImageCrop { .. }
        | Operation::SetObjectDescr { .. }
        | Operation::DeleteObject { .. }
        | Operation::InsertObjectNode { .. }
        | Operation::InsertInlineObject { .. }
        | Operation::RemoveInlineObject { .. }
        | Operation::ReplaceTable { .. }
        | Operation::SetCoreProperties { .. }
        | Operation::UpdateReviewState { .. }
        | Operation::SetSectionGeometry { .. }
        | Operation::SpliceSectionBoundary { .. }
        | Operation::SetMediaReference { .. }
        | Operation::SetChartDefinition { .. }
        | Operation::SetDocumentProtection { .. }
        | Operation::CreateBookmark { .. }
        | Operation::DeleteBookmark { .. }
        | Operation::RenameBookmark { .. }
        | Operation::InsertField { .. }
        | Operation::RemoveField { .. }
        | Operation::InsertFieldRange { .. }
        | Operation::RemoveFieldRange { .. }
        | Operation::InsertNote { .. }
        | Operation::RemoveNote { .. }
        | Operation::CreateHeaderFooterBody { .. }
        | Operation::RemoveHeaderFooterBody { .. }
        | Operation::SetSectionRunningRef { .. }
        | Operation::SetSectionTitlePage { .. }
        | Operation::SetSectionWatermark { .. }
        | Operation::SetSectionLineNumbering { .. }
        | Operation::SetSectionPageBorders { .. }
        | Operation::SetNoteProperties { .. }
        | Operation::SetSectionPageNumbering { .. }
        | Operation::SetSectionVerticalAlignment { .. }
        | Operation::SetEvenAndOddHeaders { .. }
        | Operation::SetTextBoxBody { .. }
        | Operation::SetObjectLocks { .. }
        | Operation::SetDocumentBackground { .. }
        | Operation::SetMirroredMargins { .. }
        | Operation::SetDefaultTabStop { .. }
        | Operation::RestoreDefaultTabStop { .. }
        | Operation::SetTrackRevisions { .. }
        | Operation::SetSectionFormProtection { .. } => Ok(()),
    }
}

fn current_properties(document: &Document, node: NodeId) -> Option<&ParagraphProperties> {
    crate::docs::edit::find_paragraph_any(document, node).map(|paragraph| &*paragraph.properties)
}

fn without_style(properties: &ParagraphProperties) -> ParagraphProperties {
    let mut projected = properties.clone();
    projected.style_ref = None;
    projected
}

#[must_use]
pub const fn exempt_from_protection(op: &Operation, capabilities: Capabilities) -> bool {
    matches!(op, Operation::SetDocumentProtection { .. }) && capabilities.may_manage_protection()
}

#[must_use]
pub fn forms(document: &Document) -> bool {
    document
        .definitions()
        .settings
        .document_protection
        .as_ref()
        .is_some_and(|protection| {
            protection.enforcement && protection.edit == DocumentProtectionEdit::Forms
        })
}

pub(crate) fn is_comment_only(document: &Document, op: &Operation) -> bool {
    match op {
        Operation::UpdateReviewState { paragraphs, .. } => paragraphs.iter().all(|state| {
            current_inlines(document, state.node).is_some_and(|current| {
                let held = without_comment_markers(current);
                rejoin_split_runs(without_comment_markers(&state.inlines), &held) == held
            })
        }),
        Operation::InsertText { .. }
        | Operation::DeleteText { .. }
        | Operation::SplitParagraph { .. }
        | Operation::JoinParagraphs { .. }
        | Operation::FormatText { .. }
        | Operation::ClearFormatting { .. }
        | Operation::SetHyperlink { .. }
        | Operation::SetInlines { .. }
        | Operation::SetParagraphProperties { .. }
        | Operation::InsertRow { .. }
        | Operation::DeleteRow { .. }
        | Operation::InsertColumn { .. }
        | Operation::DeleteColumn { .. }
        | Operation::DeleteTable { .. }
        | Operation::InsertTable { .. }
        | Operation::InsertBlocks { .. }
        | Operation::DeleteBlocks { .. }
        | Operation::SetExtent { .. }
        | Operation::SetGroupGeometry { .. }
        | Operation::SetAnchor { .. }
        | Operation::SetImageCrop { .. }
        | Operation::SetObjectDescr { .. }
        | Operation::DeleteObject { .. }
        | Operation::InsertObjectNode { .. }
        | Operation::InsertInlineObject { .. }
        | Operation::RemoveInlineObject { .. }
        | Operation::SetTableCellProperties { .. }
        | Operation::SetTableProperties { .. }
        | Operation::ReplaceTable { .. }
        | Operation::SetCoreProperties { .. }
        | Operation::SetSectionGeometry { .. }
        | Operation::SpliceSectionBoundary { .. }
        | Operation::SetStyleDefinition { .. }
        | Operation::SetAbstractNumbering { .. }
        | Operation::SetNumberingInstance { .. }
        | Operation::SetMediaReference { .. }
        | Operation::SetChartDefinition { .. }
        | Operation::SetDocumentProtection { .. }
        | Operation::CreateBookmark { .. }
        | Operation::DeleteBookmark { .. }
        | Operation::RenameBookmark { .. }
        | Operation::InsertField { .. }
        | Operation::RemoveField { .. }
        | Operation::InsertFieldRange { .. }
        | Operation::RemoveFieldRange { .. }
        | Operation::InsertNote { .. }
        | Operation::RemoveNote { .. }
        | Operation::CreateHeaderFooterBody { .. }
        | Operation::RemoveHeaderFooterBody { .. }
        | Operation::SetSectionRunningRef { .. }
        | Operation::SetSectionTitlePage { .. }
        | Operation::SetSectionWatermark { .. }
        | Operation::SetSectionLineNumbering { .. }
        | Operation::SetSectionPageBorders { .. }
        | Operation::SetNoteProperties { .. }
        | Operation::SetSectionPageNumbering { .. }
        | Operation::SetSectionVerticalAlignment { .. }
        | Operation::SetEvenAndOddHeaders { .. }
        | Operation::SetShapeFill { .. }
        | Operation::SetShapeStroke { .. }
        | Operation::SetTextBoxBody { .. }
        | Operation::SetObjectLocks { .. }
        | Operation::SetDocumentBackground { .. }
        | Operation::SetMirroredMargins { .. }
        | Operation::SetDefaultTabStop { .. }
        | Operation::RestoreDefaultTabStop { .. }
        | Operation::SetTrackRevisions { .. }
        | Operation::SetSectionFormProtection { .. } => false,
    }
}

pub(crate) fn is_tracked_only(document: &Document, op: &Operation) -> bool {
    match op {
        Operation::SetTrackRevisions { enabled } => *enabled,
        Operation::UpdateReviewState { paragraphs, .. } => paragraphs.iter().all(|state| {
            current_inlines(document, state.node).is_some_and(|current| {
                let held = before_projection(current);
                rejoin_split_runs(before_projection(&state.inlines), &held) == held
                    && revision_ids(current)
                        .into_iter()
                        .all(|id| revision_ids(&state.inlines).contains(&id))
                    && format_changed_runs(current)
                        .into_iter()
                        .all(|id| format_changed_runs(&state.inlines).contains(&id))
            })
        }),
        Operation::SetParagraphProperties { node, properties } => {
            current_properties(document, *node).is_some_and(|current| {
                (properties.mark_revision == current.mark_revision
                    || (current.mark_revision.is_none()
                        && properties
                            .mark_revision
                            .as_ref()
                            .is_some_and(|mark| mark.kind == MarkRevisionKind::Deletion)))
                    && paragraph_before(properties) == paragraph_before(current)
                    && current.prop_change.as_ref().is_none_or(|held| {
                        properties.prop_change.as_ref().is_some_and(|proposed| {
                            proposed.author == held.author
                                && proposed.revision_id == held.revision_id
                        })
                    })
            })
        }
        Operation::SplitParagraph {
            at,
            properties: Some(split),
            ..
        } => {
            let inserted = split.leading.mark_revision.as_ref().is_some_and(|mark| {
                mark.kind == crate::docs::model::v1::MarkRevisionKind::Insertion
            });
            inserted
                && current_properties(document, at.node).is_some_and(|current| {
                    let mut leading = split.leading.clone();
                    leading.mark_revision = current.mark_revision.clone();
                    let mut trailing = split.trailing.clone();
                    trailing.style_ref = current.style_ref;
                    leading == *current && trailing == *current
                })
        }
        Operation::SetAbstractNumbering {
            id,
            definition: Some(_),
        } => !document.definitions().abstract_numbering.contains_key(id),
        Operation::SetNumberingInstance {
            id,
            instance: Some(_),
        } => !document.definitions().numbering.contains_key(id),
        Operation::InsertTable { table, .. } => is_inserted_table(table),
        Operation::InsertBlocks { blocks, .. } => {
            !blocks.is_empty()
                && blocks.iter().all(|block| match block {
                    BlockNode::Paragraph(paragraph) => {
                        paragraph
                            .properties
                            .mark_revision
                            .as_ref()
                            .is_some_and(|mark| mark.kind == MarkRevisionKind::Insertion)
                            && before_projection(&paragraph.inlines).is_empty()
                    }
                    BlockNode::Table(table) => is_inserted_table(table),
                    BlockNode::Sdt(_) | BlockNode::AltChunk(_) => false,
                })
        }
        Operation::ReplaceTable { table, replacement } => {
            crate::docs::edit::find_table(document, *table)
                .is_some_and(|current| is_tracked_table_deletion(current, replacement))
        }
        other => is_comment_only(document, other),
    }
}

fn rows_marked(table: &Table, kind: MarkRevisionKind) -> bool {
    !table.rows.is_empty()
        && table.rows.iter().all(|row| {
            row.properties
                .row_revision
                .as_ref()
                .is_some_and(|mark| mark.kind == kind)
        })
}

fn is_inserted_table(table: &Table) -> bool {
    fn content_inserted(blocks: &[BlockNode]) -> bool {
        blocks.iter().all(|block| match block {
            BlockNode::Paragraph(paragraph) => before_projection(&paragraph.inlines).is_empty(),
            BlockNode::Table(table) => is_inserted_table(table),
            BlockNode::Sdt(_) | BlockNode::AltChunk(_) => false,
        })
    }
    rows_marked(table, MarkRevisionKind::Insertion)
        && table
            .rows
            .iter()
            .all(|row| row.cells.iter().all(|cell| content_inserted(&cell.blocks)))
}

fn is_tracked_table_deletion(current: &Table, proposed: &Table) -> bool {
    if current
        .rows
        .iter()
        .any(|row| row.properties.row_revision.is_some())
        || !rows_marked(proposed, MarkRevisionKind::Deletion)
        || current.rows.len() != proposed.rows.len()
        || current.id != proposed.id
        || current.grid != proposed.grid
        || current.properties != proposed.properties
    {
        return false;
    }
    current.rows.iter().zip(&proposed.rows).all(|(held, next)| {
        let mut unmarked = next.properties.clone();
        unmarked.row_revision = None;
        held.id == next.id
            && unmarked == held.properties
            && held.cells.len() == next.cells.len()
            && held.cells.iter().zip(&next.cells).all(|(a, b)| {
                a.id == b.id
                    && a.properties == b.properties
                    && a.blocks.len() == b.blocks.len()
                    && a.blocks.iter().zip(&b.blocks).all(|pair| match pair {
                        (BlockNode::Paragraph(a), BlockNode::Paragraph(b)) => {
                            let original = before_projection(&a.inlines);
                            a.id == b.id
                                && a.properties == b.properties
                                && rejoin_split_runs(before_projection(&b.inlines), &original)
                                    == original
                                && revision_ids(&a.inlines)
                                    .into_iter()
                                    .all(|id| revision_ids(&b.inlines).contains(&id))
                        }
                        (a, b) => a == b,
                    })
            })
    })
}

fn is_table_decision(document: &Document, op: &Operation) -> bool {
    match op {
        Operation::DeleteTable { table } => crate::docs::edit::find_table(document, *table)
            .is_some_and(|t| {
                rows_marked(t, MarkRevisionKind::Insertion)
                    || rows_marked(t, MarkRevisionKind::Deletion)
            }),
        Operation::ReplaceTable { table, replacement } => {
            crate::docs::edit::find_table(document, *table).is_some_and(|current| {
                (rows_marked(current, MarkRevisionKind::Insertion)
                    || rows_marked(current, MarkRevisionKind::Deletion))
                    && current.rows.len() == replacement.rows.len()
                    && replacement
                        .rows
                        .iter()
                        .all(|row| row.properties.row_revision.is_none())
                    && current.rows.iter().zip(&replacement.rows).all(|(a, b)| {
                        a.cells.len() == b.cells.len()
                            && a.cells.iter().zip(&b.cells).all(|(a, b)| {
                                a.blocks.len() == b.blocks.len()
                                    && a.blocks.iter().zip(&b.blocks).all(|pair| match pair {
                                        (BlockNode::Paragraph(a), BlockNode::Paragraph(b)) => {
                                            let held = revision_ids(&a.inlines);
                                            revision_ids(&b.inlines)
                                                .iter()
                                                .all(|id| held.contains(id))
                                                && (after_projection(&a.inlines)
                                                    == after_projection(&b.inlines)
                                                    || before_projection(&a.inlines)
                                                        == before_projection(&b.inlines))
                                        }
                                        (a, b) => a == b,
                                    })
                            })
                    })
            })
        }
        _ => false,
    }
}

fn paragraph_before(properties: &ParagraphProperties) -> ParagraphProperties {
    let mut before = properties
        .prop_change
        .as_ref()
        .map_or_else(|| properties.clone(), |change| (*change.prior).clone());
    before.prop_change = None;
    before.mark_revision = None;
    before
}

fn current_inlines(document: &Document, node: NodeId) -> Option<&[InlineNode]> {
    crate::docs::edit::find_paragraph_any(document, node)
        .map(|paragraph| paragraph.inlines.as_slice())
}

fn without_comment_markers(inlines: &[InlineNode]) -> Vec<InlineNode> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_) => {}
            other => out.push(map_children(other, without_comment_markers)),
        }
    }
    out
}

fn before_projection(inlines: &[InlineNode]) -> Vec<InlineNode> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            InlineNode::Run(run) if run.properties.prop_change.is_some() => {
                let mut before = run.clone();
                let mut prior = run.properties.prop_change.as_ref().map_or_else(
                    || (*run.properties).clone(),
                    |change| (*change.prior).clone(),
                );
                prior.prop_change = None;
                before.properties = prior.into();
                out.push(InlineNode::Run(before));
            }
            InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_) => {}
            InlineNode::Revision(revision) => match revision.kind {
                RevisionKind::Insertion | RevisionKind::MoveTo => {}
                RevisionKind::Deletion | RevisionKind::MoveFrom => {
                    out.extend(before_projection(&revision.inlines));
                }
            },
            other => out.push(map_children(other, before_projection)),
        }
    }
    out
}

fn after_projection(inlines: &[InlineNode]) -> Vec<InlineNode> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_) => {}
            InlineNode::Revision(revision) => match revision.kind {
                RevisionKind::Insertion | RevisionKind::MoveTo => {
                    out.extend(after_projection(&revision.inlines));
                }
                RevisionKind::Deletion | RevisionKind::MoveFrom => {}
            },
            other => out.push(map_children(other, after_projection)),
        }
    }
    out
}

pub(crate) fn is_review_only(document: &Document, op: &Operation) -> bool {
    let Operation::UpdateReviewState { paragraphs, .. } = op else {
        return is_table_decision(document, op);
    };
    let mut resolved_any = false;
    for state in paragraphs {
        let Some(current) = current_inlines(document, state.node) else {
            return false;
        };
        let held = revision_ids(current);
        let proposed = revision_ids(&state.inlines);
        if proposed.iter().any(|id| !held.contains(id)) {
            return false;
        }
        let accepted_only = after_projection(current) == after_projection(&state.inlines);
        let rejected_only = before_projection(current) == before_projection(&state.inlines);
        if !accepted_only && !rejected_only {
            return false;
        }
        resolved_any |= held.iter().any(|id| !proposed.contains(id));
    }
    resolved_any
}

fn format_changed_runs(inlines: &[InlineNode]) -> Vec<NodeId> {
    fn collect(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
        for inline in inlines {
            if let InlineNode::Run(run) = inline
                && run.properties.prop_change.is_some()
            {
                out.push(run.id);
            }
            if let Some(children) = children_of(inline) {
                collect(children, out);
            }
        }
    }
    let mut out = Vec::new();
    collect(inlines, &mut out);
    out
}

fn revision_ids(inlines: &[InlineNode]) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_revision_ids(inlines, &mut out);
    out
}

fn collect_revision_ids(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
    for inline in inlines {
        if let InlineNode::Revision(revision) = inline {
            out.push(revision.id);
        }
        if let Some(children) = children_of(inline) {
            collect_revision_ids(children, out);
        }
    }
}

fn rejoin_split_runs(proposed: Vec<InlineNode>, held: &[InlineNode]) -> Vec<InlineNode> {
    fn run_ids(inlines: &[InlineNode], out: &mut std::collections::BTreeSet<NodeId>) {
        for inline in inlines {
            if let InlineNode::Run(run) = inline {
                out.insert(run.id);
            }
            if let Some(children) = children_of(inline) {
                run_ids(children, out);
            }
        }
    }
    fn rejoin(
        inlines: Vec<InlineNode>,
        held: &std::collections::BTreeSet<NodeId>,
    ) -> Vec<InlineNode> {
        let mut out: Vec<InlineNode> = Vec::with_capacity(inlines.len());
        for inline in inlines {
            let inline = match inline {
                InlineNode::Hyperlink(mut node) => {
                    node.inlines = rejoin(std::mem::take(&mut node.inlines), held);
                    InlineNode::Hyperlink(node)
                }
                InlineNode::Field(mut node) => {
                    node.inlines = rejoin(std::mem::take(&mut node.inlines), held);
                    InlineNode::Field(node)
                }
                InlineNode::Revision(mut node) => {
                    node.inlines = rejoin(std::mem::take(&mut node.inlines), held);
                    InlineNode::Revision(node)
                }
                InlineNode::Sdt(mut node) => {
                    node.inlines = rejoin(std::mem::take(&mut node.inlines), held);
                    InlineNode::Sdt(node)
                }
                other => other,
            };
            if let InlineNode::Run(run) = &inline
                && !held.contains(&run.id)
                && let Some(InlineNode::Run(previous)) = out.last_mut()
                && previous.properties == run.properties
            {
                previous.text.push_str(&run.text);
                continue;
            }
            out.push(inline);
        }
        out
    }
    let mut ids = std::collections::BTreeSet::new();
    run_ids(held, &mut ids);
    rejoin(proposed, &ids)
}

fn children_of(inline: &InlineNode) -> Option<&[InlineNode]> {
    match inline_descent(inline) {
        InlineDescent::Inlines(children) => Some(children),
        InlineDescent::Blocks(_) | InlineDescent::Group(_) | InlineDescent::Leaf => None,
    }
}

fn map_children(inline: &InlineNode, project: fn(&[InlineNode]) -> Vec<InlineNode>) -> InlineNode {
    match inline {
        InlineNode::Hyperlink(node) => {
            let mut copy = node.clone();
            copy.inlines = project(&node.inlines);
            InlineNode::Hyperlink(copy)
        }
        InlineNode::Field(node) => {
            let mut copy = node.clone();
            copy.inlines = project(&node.inlines);
            InlineNode::Field(copy)
        }
        InlineNode::Revision(node) => {
            let projected = project(&node.inlines);
            InlineNode::Revision(Box::new(Revision {
                inlines: projected,
                ..(**node).clone()
            }))
        }
        InlineNode::Sdt(node) => {
            let mut copy = node.clone();
            copy.inlines = project(&node.inlines);
            InlineNode::Sdt(copy)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::docs::model::IdGenerator;
    use crate::docs::model::v1::{
        BlockNode, CommentId, CommentRangeEnd, CommentRangeStart, Definitions, DocumentProtection,
        Paragraph, ParagraphProperties, Run, RunProperties,
    };

    use crate::docs::model::v1::{LatentStyles, StyleId};

    use crate::docs::edit::{Pos, Range, ReviewParagraphState};

    fn n(counter: u64) -> NodeId {
        NodeId::from_parts(7, counter).expect("a node id")
    }

    fn run(id: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: n(id),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn protected(edit: DocumentProtectionEdit, enforcement: bool) -> Document {
        let mut ids = IdGenerator::new(1);
        let document_id = ids.next_id().expect("an id");
        let mut definitions = Definitions::default();
        definitions.settings.document_protection = Some(DocumentProtection {
            edit,
            enforcement,
            formatting: false,
            password: None,
        });
        Document::new(
            document_id,
            vec![BlockNode::Paragraph(Paragraph {
                id: n(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(11, "abcdefgh")],
            })],
            definitions,
        )
        .expect("a valid document")
    }

    fn typing() -> Operation {
        Operation::InsertText {
            at: Pos::new(n(10), 0),
            text: "x".to_owned(),
        }
    }

    fn deleting() -> Operation {
        Operation::DeleteText {
            range: Range {
                start: Pos::new(n(10), 0),
                end: Pos::new(n(10), 1),
            },
        }
    }

    fn review(inlines: Vec<InlineNode>) -> Operation {
        Operation::UpdateReviewState {
            paragraphs: vec![ReviewParagraphState {
                node: n(10),
                inlines,
            }],
            comments: None,
        }
    }

    fn comment_range(id: u64, comment: u64) -> InlineNode {
        InlineNode::CommentRangeStart(CommentRangeStart {
            id: n(id),
            comment: CommentId::new(n(comment)),
        })
    }

    fn revision(id: u64, kind: RevisionKind, inlines: Vec<InlineNode>) -> InlineNode {
        InlineNode::Revision(Box::new(Revision {
            id: n(id),
            kind,
            author: Some("Reviewer".to_owned()),
            date: None,
            revision_id: None,
            editor_group: None,
            inlines,
        }))
    }

    #[test]
    fn a_read_only_document_refuses_every_operation_including_a_comment() {
        let document = protected(DocumentProtectionEdit::ReadOnly, true);
        for op in [typing(), deleting(), review(vec![run(11, "abcdefgh")])] {
            assert_eq!(
                refuse_if_protected(&document, std::slice::from_ref(&op), Capabilities::local()),
                Err(ProtectionRefusal::ReadOnly),
                "a read-only document accepted {op:?}"
            );
        }
    }

    #[test]
    fn a_restriction_that_is_not_enforced_does_not_apply() {
        let document = protected(DocumentProtectionEdit::ReadOnly, false);
        assert_eq!(
            refuse_if_protected(&document, &[typing()], Capabilities::local()),
            Ok(())
        );
    }

    #[test]
    fn a_comments_only_document_takes_a_comment_anchor_and_refuses_a_keystroke() {
        let document = protected(DocumentProtectionEdit::Comments, true);

        let anchored = review(vec![
            comment_range(20, 21),
            run(11, "abcdefgh"),
            InlineNode::CommentRangeEnd(CommentRangeEnd {
                id: n(22),
                comment: CommentId::new(n(21)),
            }),
        ]);
        assert_eq!(
            refuse_if_protected(&document, &[anchored], Capabilities::local()),
            Ok(()),
            "a comment anchor must be accepted, or the level allows nothing it exists for"
        );

        let suggested = review(vec![
            revision(30, RevisionKind::Insertion, vec![run(31, "x")]),
            run(11, "abcdefgh"),
        ]);
        assert_eq!(
            refuse_if_protected(&document, &[suggested], Capabilities::local()),
            Err(ProtectionRefusal::CommentsOnly),
            "a tracked insertion is not a comment"
        );
        assert_eq!(
            refuse_if_protected(&document, &[typing()], Capabilities::local()),
            Err(ProtectionRefusal::CommentsOnly)
        );
    }

    #[test]
    fn a_comment_on_a_paragraph_that_is_not_there_is_refused_rather_than_waved_through() {
        let document = protected(DocumentProtectionEdit::Comments, true);
        let elsewhere = Operation::UpdateReviewState {
            paragraphs: vec![ReviewParagraphState {
                node: n(9_999),
                inlines: vec![run(11, "abcdefgh")],
            }],
            comments: None,
        };
        assert_eq!(
            refuse_if_protected(&document, &[elsewhere], Capabilities::local()),
            Err(ProtectionRefusal::CommentsOnly)
        );
    }

    #[test]
    fn tracked_changes_takes_a_suggestion_and_refuses_every_review_decision() {
        let plain = protected(DocumentProtectionEdit::TrackedChanges, true);

        let insert = review(vec![
            revision(30, RevisionKind::Insertion, vec![run(31, "x")]),
            run(11, "abcdefgh"),
        ]);
        assert_eq!(
            refuse_if_protected(&plain, &[insert], Capabilities::local()),
            Ok(()),
            "a tracked insertion must be accepted, or the level allows no editing at all"
        );

        let delete = review(vec![revision(
            40,
            RevisionKind::Deletion,
            vec![run(11, "abcdefgh")],
        )]);
        assert_eq!(
            refuse_if_protected(&plain, &[delete], Capabilities::local()),
            Ok(())
        );

        let untracked = review(vec![run(50, "x"), run(11, "abcdefgh")]);
        assert_eq!(
            refuse_if_protected(&plain, &[untracked], Capabilities::local()),
            Err(ProtectionRefusal::TrackedChangesOnly),
            "an untracked edit is what this level exists to prevent"
        );
        assert_eq!(
            refuse_if_protected(&plain, &[typing()], Capabilities::local()),
            Err(ProtectionRefusal::TrackedChangesOnly)
        );

        let mut suggested = protected(DocumentProtectionEdit::TrackedChanges, true);
        if let Some(BlockNode::Paragraph(paragraph)) = suggested.body_mut().first_mut() {
            paragraph.inlines = vec![
                revision(30, RevisionKind::Insertion, vec![run(31, "x")]),
                run(11, "abcdefgh"),
            ];
        }

        let accepted = review(vec![run(31, "x"), run(11, "abcdefgh")]);
        assert_eq!(
            refuse_if_protected(&suggested, &[accepted], Capabilities::local()),
            Err(ProtectionRefusal::TrackedChangesOnly),
            "accepting a tracked change is a review decision, not a tracked edit"
        );

        let rejected = review(vec![run(11, "abcdefgh")]);
        assert_eq!(
            refuse_if_protected(&suggested, &[rejected], Capabilities::local()),
            Err(ProtectionRefusal::TrackedChangesOnly),
            "rejecting restores the before-state, so ONLY the lost revision id catches it — \
             the projection alone would have let it through"
        );
    }

    #[test]
    fn tracked_changes_allows_a_comment_because_word_does() {
        let document = protected(DocumentProtectionEdit::TrackedChanges, true);
        let anchored = review(vec![comment_range(20, 21), run(11, "abcdefgh")]);
        assert_eq!(
            refuse_if_protected(&document, &[anchored], Capabilities::local()),
            Ok(())
        );
    }

    #[test]
    fn a_batch_is_refused_on_its_worst_operation_not_its_first() {
        let document = protected(DocumentProtectionEdit::Comments, true);
        let ops = vec![
            review(vec![comment_range(20, 21), run(11, "abcdefgh")]),
            typing(),
        ];
        assert_eq!(
            refuse_if_protected(&document, &ops, Capabilities::local()),
            Err(ProtectionRefusal::CommentsOnly),
            "a batch whose first operation is allowed must still be judged whole"
        );
    }

    #[test]
    fn an_unprotected_document_is_never_charged_for_the_check() {
        let mut ids = IdGenerator::new(1);
        let document_id = ids.next_id().expect("an id");
        let document = Document::new(
            document_id,
            vec![BlockNode::Paragraph(Paragraph {
                id: n(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(11, "abcdefgh")],
            })],
            Definitions::default(),
        )
        .expect("a valid document");
        crate::docs::edit::reset_block_visits();
        assert_eq!(
            refuse_if_protected(&document, &[typing()], Capabilities::local()),
            Ok(())
        );
        assert_eq!(
            crate::docs::edit::block_visits(),
            0,
            "an unprotected document must cost no document walk on the keystroke path"
        );
    }

    #[test]
    fn the_rebuilt_wrappers_are_exactly_the_inline_container_set() {
        let wrappers: Vec<InlineNode> = vec![
            InlineNode::Hyperlink(Box::new(crate::docs::model::v1::Hyperlink {
                id: n(60),
                target: crate::docs::model::v1::HyperlinkTarget::Internal(
                    crate::docs::model::v1::InternalTarget {
                        anchor: "anchor".to_owned(),
                    },
                ),
                tooltip: None,
                inlines: vec![run(61, "a")],
                history: false,
            })),
            revision(62, RevisionKind::Insertion, vec![run(63, "a")]),
        ];
        for wrapper in &wrappers {
            assert!(
                children_of(wrapper).is_some(),
                "{wrapper:?} is an inline container the projections must descend"
            );
            let with_marker = map_children(wrapper, |_| vec![comment_range(70, 71)]);
            assert_eq!(
                children_of(&with_marker).map(<[InlineNode]>::to_vec),
                Some(vec![comment_range(70, 71)]),
                "{wrapper:?} was cloned instead of projected"
            );
        }
        let leaf = run(80, "a");
        assert!(children_of(&leaf).is_none());
        assert_eq!(map_children(&leaf, |_| Vec::new()), leaf);
    }

    #[test]
    fn every_refusal_carries_a_distinct_routing_code() {
        let codes: Vec<&str> = [
            ProtectionRefusal::ReadOnly,
            ProtectionRefusal::CommentsOnly,
            ProtectionRefusal::TrackedChangesOnly,
        ]
        .into_iter()
        .map(|refusal| {
            refusal
                .reason()
                .rsplit(crate::docs::edit::refusal::CODE_SEPARATOR)
                .next()
                .expect("a code")
        })
        .collect();
        let unique: std::collections::BTreeSet<&str> = codes.iter().copied().collect();
        assert_eq!(
            unique.len(),
            codes.len(),
            "duplicate routing codes: {codes:?}"
        );
        assert!(
            codes
                .iter()
                .all(|code| code.starts_with("document.protected-")),
            "the codes must share the family prefix a host routes on: {codes:?}"
        );
    }

    #[test]
    fn the_operation_that_changes_protection_is_never_refused_by_the_protection_it_changes() {
        for level in [
            DocumentProtectionEdit::ReadOnly,
            DocumentProtectionEdit::Comments,
            DocumentProtectionEdit::TrackedChanges,
            DocumentProtectionEdit::Forms,
        ] {
            let document = protected(level, true);
            if level != DocumentProtectionEdit::Forms {
                assert!(
                    refuse_if_protected(&document, &[typing()], Capabilities::local()).is_err(),
                    "the fixture at {level:?} does not actually restrict editing, so this \
                     guard would pass for the wrong reason"
                );
            }

            assert_eq!(
                refuse_if_protected(&document, &[lift()], Capabilities::local()),
                Ok(()),
                "a {level:?} document refused the operation that LIFTS it: the restriction \
                 is a one-way door and the feature is worse than absent"
            );
            assert_eq!(
                refuse_if_protected(
                    &document,
                    &[impose(DocumentProtectionEdit::ReadOnly)],
                    Capabilities::local()
                ),
                Ok(()),
                "a {level:?} document refused the operation that CHANGES it"
            );
            assert_eq!(
                refuse_if_protected(
                    &document,
                    &[impose(DocumentProtectionEdit::Comments), lift()],
                    Capabilities::local()
                ),
                Ok(()),
                "a {level:?} document refused a BATCH of protection changes"
            );
        }
    }

    #[test]
    fn a_batch_may_not_lift_a_restriction_and_then_edit_under_the_lift() {
        let document = protected(DocumentProtectionEdit::ReadOnly, true);
        assert_eq!(
            refuse_if_protected(&document, &[lift(), typing()], Capabilities::local()),
            Err(ProtectionRefusal::ReadOnly),
            "a batch smuggled a keystroke in behind its own unlock"
        );
        assert_eq!(
            refuse_if_protected(&document, &[typing(), lift()], Capabilities::local()),
            Err(ProtectionRefusal::ReadOnly),
            "a batch smuggled a keystroke in ahead of its own unlock"
        );
    }

    #[test]
    fn only_the_protection_operation_itself_is_exempt() {
        assert!(exempt_from_protection(&lift(), Capabilities::local()));
        assert!(exempt_from_protection(
            &impose(DocumentProtectionEdit::ReadOnly),
            Capabilities::local()
        ));
        for op in [typing(), deleting(), review(vec![run(11, "abcdefgh")])] {
            assert!(
                !exempt_from_protection(&op, Capabilities::local()),
                "an ordinary operation is exempt from every restriction: {op:?}"
            );
        }
    }

    #[test]
    fn an_unenforced_restriction_is_a_different_value_from_no_restriction() {
        let unenforced = protected(DocumentProtectionEdit::ReadOnly, false);
        assert!(
            unenforced
                .definitions()
                .settings
                .document_protection
                .is_some(),
            "an unenforced restriction must still be present, so export writes it back"
        );
        assert_eq!(
            refuse_if_protected(&unenforced, &[typing()], Capabilities::local()),
            Ok(())
        );
    }

    #[test]
    fn one_operation_is_an_accept_on_one_document_and_a_reject_on_another() {
        let holds_an_insertion = vec![
            run(11, "abc"),
            revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
        ];
        let holds_a_deletion = vec![
            run(11, "abc"),
            revision(40, RevisionKind::Deletion, vec![run(31, "xyz")]),
        ];
        let decided_away = vec![run(11, "abc")];
        let decided_plain = vec![run(11, "abc"), run(31, "xyz")];

        const ACCEPTED: (bool, bool) = (true, false);
        const REJECTED: (bool, bool) = (false, true);

        for (what, held, proposed, direction) in [
            (
                "rejecting an insertion",
                &holds_an_insertion,
                &decided_away,
                REJECTED,
            ),
            (
                "accepting a deletion",
                &holds_a_deletion,
                &decided_away,
                ACCEPTED,
            ),
            (
                "accepting an insertion",
                &holds_an_insertion,
                &decided_plain,
                ACCEPTED,
            ),
            (
                "rejecting a deletion",
                &holds_a_deletion,
                &decided_plain,
                REJECTED,
            ),
        ] {
            let document = holding(held.clone());
            let op = review(proposed.clone());
            assert!(
                is_review_only(&document, &op),
                "{what} is not a review decision"
            );
            assert_eq!(
                (
                    after_projection(held) == after_projection(proposed),
                    before_projection(held) == before_projection(proposed),
                ),
                direction,
                "{what} was recognised by the wrong half: the two projections are what make \
                 one operation mean opposite things on two documents, so a rule keyed on the \
                 operation's shape would answer both cells the same way"
            );
        }

        let split_suggestion = review(vec![
            run(11, "a"),
            revision(41, RevisionKind::Insertion, vec![run(42, "X")]),
            run(43, "bc"),
        ]);
        assert!(
            is_tracked_only(&holding(vec![run(11, "abc")]), &split_suggestion),
            "a suggestion that splits a run was refused as an untracked edit"
        );
        let split_comment = review(vec![
            run(11, "a"),
            InlineNode::CommentRangeStart(crate::docs::model::v1::CommentRangeStart {
                id: NodeId::from_parts(1, 60).expect("id"),
                comment: crate::docs::model::v1::CommentId::new(
                    NodeId::from_parts(1, 61).expect("id"),
                ),
            }),
            run(43, "bc"),
        ]);
        assert!(
            is_comment_only(&holding(vec![run(11, "abc")]), &split_comment),
            "a comment anchored mid-run was refused as an edit"
        );
        let smuggled = review(vec![
            run(11, "a"),
            revision(41, RevisionKind::Insertion, vec![run(42, "X")]),
            run(43, "bZ"),
        ]);
        assert!(!is_tracked_only(&holding(vec![run(11, "abc")]), &smuggled));

        let reminted = review(vec![run(11, "abc"), run(999, "xyz")]);
        assert!(
            !is_review_only(&holding(holds_an_insertion.clone()), &reminted),
            "a decision that re-minted the accepted run's id was admitted, so the identity the \
             rest of the engine anchors comments, carets and revisions to is not preserved \
             across an accept"
        );

        let plain = holding(vec![run(11, "abc")]);
        assert!(
            is_tracked_only(
                &plain,
                &review(vec![revision(
                    40,
                    RevisionKind::Deletion,
                    vec![run(11, "abc")]
                )])
            ),
            "a tracked deletion that keeps the run's identity is a suggestion"
        );
        assert!(
            !is_tracked_only(
                &plain,
                &review(vec![revision(
                    40,
                    RevisionKind::Deletion,
                    vec![run(999, "abc")]
                )])
            ),
            "`is_tracked_only` compares ids, so `is_review_only` doing the \
             same is one convention rather than two"
        );
    }

    #[test]
    fn an_edit_smuggled_beside_a_decision_is_refused_and_the_bare_decision_is_admitted() {
        let held = vec![
            run(11, "abc"),
            revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
        ];
        let document = holding(held);

        for (what, op) in [
            ("accepting it", review(vec![run(11, "abc"), run(31, "xyz")])),
            ("rejecting it", review(vec![run(11, "abc")])),
        ] {
            assert!(
                is_review_only(&document, &op),
                "{what} must be admitted, or this guard cannot tell a smuggled edit from a \
                 decision"
            );
        }

        for (what, op) in [
            (
                "a character typed into the plain text beside an accept",
                review(vec![run(11, "abcQ"), run(31, "xyz")]),
            ),
            (
                "a character typed into the plain text beside a reject",
                review(vec![run(11, "abcQ")]),
            ),
            (
                "a brand-new untracked run beside an accept",
                review(vec![run(11, "abc"), run(31, "xyz"), run(50, "!")]),
            ),
            (
                "a character typed into the text being accepted",
                review(vec![run(11, "abc"), run(31, "xyzQ")]),
            ),
        ] {
            assert!(
                !is_review_only(&document, &op),
                "{what} was admitted as a review decision: an untracked edit must move BOTH \
                 projections, which is the only reason this class is exact"
            );
        }
    }

    #[test]
    fn a_reviewer_authors_nothing_and_a_suggester_decides_nothing() {
        let plain = holding(vec![run(11, "abcdefgh")]);
        for (what, op) in [
            (
                "a proposed insertion",
                review(vec![
                    revision(30, RevisionKind::Insertion, vec![run(31, "x")]),
                    run(11, "abcdefgh"),
                ]),
            ),
            (
                "a proposed deletion",
                review(vec![revision(
                    40,
                    RevisionKind::Deletion,
                    vec![run(11, "abcdefgh")],
                )]),
            ),
        ] {
            assert!(
                is_tracked_only(&plain, &op),
                "{what} must be a suggestion, or this guard measures the wrong thing"
            );
            assert!(
                !is_review_only(&plain, &op),
                "{what} reached `review`: a reviewer resolves what it did not author, so a \
                 preset that grants `review` and not `suggest` would be handing over the wider \
                 right by the back door"
            );
        }

        let holds_an_insertion = vec![
            run(11, "abc"),
            revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
        ];
        let holds_a_deletion = vec![
            run(11, "abc"),
            revision(40, RevisionKind::Deletion, vec![run(31, "xyz")]),
        ];
        for (what, held, proposed) in [
            (
                "accepting an insertion",
                &holds_an_insertion,
                vec![run(11, "abc"), run(31, "xyz")],
            ),
            (
                "rejecting an insertion",
                &holds_an_insertion,
                vec![run(11, "abc")],
            ),
            (
                "accepting a deletion",
                &holds_a_deletion,
                vec![run(11, "abc")],
            ),
            (
                "rejecting a deletion",
                &holds_a_deletion,
                vec![run(11, "abc"), run(31, "xyz")],
            ),
        ] {
            let document = holding(held.clone());
            let op = review(proposed);
            assert!(is_review_only(&document, &op), "{what} is not a decision");
            assert!(
                !is_tracked_only(&document, &op),
                "{what} reached `suggest`: the tracked-changes class must not be able to \
                 resolve somebody else's suggestion, which is the whole reason `review` had to \
                 become a positive rule"
            );
        }

        let document = holding(holds_an_insertion);
        for (what, proposed) in [
            (
                "rejecting a suggestion while authoring a new tracked insertion",
                vec![
                    run(11, "abc"),
                    revision(50, RevisionKind::Insertion, vec![run(51, "!")]),
                ],
            ),
            (
                "rejecting a suggestion while authoring a new tracked deletion",
                vec![revision(50, RevisionKind::Deletion, vec![run(11, "abc")])],
            ),
        ] {
            assert_eq!(
                before_projection(&[
                    run(11, "abc"),
                    revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
                ]),
                before_projection(&proposed),
                "{what} must leave the before-projection untouched, or this case does not reach \
                 the id clause at all"
            );
            assert!(
                !is_review_only(&document, &review(proposed)),
                "{what} was admitted: a reviewer authored a suggestion of their own, which the \
                 projections cannot see and only the vanished-and-appeared id ledger can"
            );
        }
    }

    #[test]
    fn opposite_decisions_collide_in_one_paragraph_and_do_not_across_two() {
        let holds_both = vec![
            revision(30, RevisionKind::Insertion, vec![run(31, "ins")]),
            run(11, "abc"),
            revision(40, RevisionKind::Deletion, vec![run(41, "del")]),
        ];
        let document = holding(holds_both);

        let accept_the_insertion = review(vec![
            run(31, "ins"),
            run(11, "abc"),
            revision(40, RevisionKind::Deletion, vec![run(41, "del")]),
        ]);
        let reject_the_deletion = review(vec![
            revision(30, RevisionKind::Insertion, vec![run(31, "ins")]),
            run(11, "abc"),
            run(41, "del"),
        ]);
        assert!(
            is_review_only(&document, &accept_the_insertion),
            "accepting one of two revisions and leaving the other alone must be admitted"
        );
        assert!(
            is_review_only(&document, &reject_the_deletion),
            "rejecting one of two revisions and leaving the other alone must be admitted"
        );

        let collided = review(vec![run(31, "ins"), run(11, "abc"), run(41, "del")]);
        assert!(
            !is_review_only(&document, &collided),
            "one paragraph accepting one revision and rejecting another in a single operation \
             satisfies neither projection, and the refusal is the documented narrowing: no Word \
             or Docs gesture produces it, and a client that batched two opposite decisions into \
             one paragraph's rewrite can split them"
        );

        let split = holding_two(
            vec![
                revision(30, RevisionKind::Insertion, vec![run(31, "ins")]),
                run(11, "abc"),
            ],
            vec![
                run(12, "def"),
                revision(40, RevisionKind::Deletion, vec![run(41, "del")]),
            ],
        );
        let across = Operation::UpdateReviewState {
            paragraphs: vec![
                ReviewParagraphState {
                    node: n(10),
                    inlines: vec![run(31, "ins"), run(11, "abc")],
                },
                ReviewParagraphState {
                    node: n(20),
                    inlines: vec![run(12, "def"), run(41, "del")],
                },
            ],
            comments: None,
        };
        assert!(
            is_review_only(&split, &across),
            "two DIFFERENT paragraphs deciding in opposite directions in one operation must be \
             admitted — accept-all over a document holding both kinds is exactly this shape"
        );
    }

    #[test]
    fn a_comment_marker_change_is_comment_s_business_and_is_unreachable_through_review() {
        let held = vec![
            run(11, "abc"),
            revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
        ];
        let document = holding(held.clone());
        let anchored = vec![
            comment_range(20, 21),
            run(11, "abc"),
            revision(30, RevisionKind::Insertion, vec![run(31, "xyz")]),
            InlineNode::CommentRangeEnd(CommentRangeEnd {
                id: n(22),
                comment: CommentId::new(n(21)),
            }),
        ];

        assert_eq!(
            before_projection(&held),
            before_projection(&anchored),
            "the before-projection must be unchanged, or this guard is not about `resolved_any`"
        );
        assert_eq!(
            after_projection(&held),
            after_projection(&anchored),
            "the after-projection must be unchanged, or this guard is not about `resolved_any`"
        );
        assert_eq!(
            revision_ids(&held),
            revision_ids(&anchored),
            "no revision may appear or disappear, or this guard is not about `resolved_any`"
        );

        assert!(
            !is_review_only(&document, &review(anchored.clone())),
            "moving a comment marker was admitted as a review decision"
        );
        assert!(
            is_comment_only(&document, &review(anchored)),
            "and it must still be a comment, or the gesture is refused to everybody"
        );

        let unchanged = review(held);
        assert!(
            !is_review_only(&document, &unchanged),
            "an operation that resolves nothing is not a review decision"
        );
        assert!(is_comment_only(&document, &unchanged));
    }

    fn holding(inlines: Vec<InlineNode>) -> Document {
        document_of(vec![block(10, inlines)])
    }

    fn holding_two(first: Vec<InlineNode>, second: Vec<InlineNode>) -> Document {
        document_of(vec![block(10, first), block(20, second)])
    }

    fn block(id: u64, inlines: Vec<InlineNode>) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: n(id),
            properties: ParagraphProperties::default().into(),
            inlines,
        })
    }

    fn document_of(body: Vec<BlockNode>) -> Document {
        let mut ids = IdGenerator::new(1);
        let document_id = ids.next_id().expect("an id");
        Document::new(document_id, body, Definitions::default()).expect("a valid document")
    }

    fn lift() -> Operation {
        Operation::SetDocumentProtection { protection: None }
    }

    fn impose(edit: DocumentProtectionEdit) -> Operation {
        Operation::SetDocumentProtection {
            protection: Some(DocumentProtection {
                edit,
                enforcement: true,
                formatting: false,
                password: None,
            }),
        }
    }

    fn styled() -> StyleId {
        StyleId::new(n(40))
    }

    fn formatting_restricted(
        edit: DocumentProtectionEdit,
        enforcement: bool,
        locked: bool,
        default_locked_state: Option<bool>,
    ) -> Document {
        let mut ids = IdGenerator::new(1);
        let document_id = ids.next_id().expect("an id");
        let mut definitions = Definitions::default();
        definitions.settings.document_protection = Some(DocumentProtection {
            edit,
            enforcement,
            formatting: true,
            password: None,
        });
        let mut style = crate::docs::edit::references::caption_style(None);
        style.locked = locked;
        definitions.styles.insert(styled(), style);
        if default_locked_state.is_some() {
            definitions.latent_styles = Some(LatentStyles {
                default_locked_state,
                ..LatentStyles::default()
            });
        }
        Document::new(
            document_id,
            vec![BlockNode::Paragraph(Paragraph {
                id: n(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(11, "abcdefgh")],
            })],
            definitions,
        )
        .expect("a valid document")
    }

    fn embolden() -> Operation {
        Operation::FormatText {
            range: Range {
                start: Pos::new(n(10), 0),
                end: Pos::new(n(10), 4),
            },
            delta: crate::docs::edit::FormatDelta {
                bold: Some(true),
                ..crate::docs::edit::FormatDelta::default()
            },
        }
    }

    fn set_properties(properties: ParagraphProperties) -> Operation {
        Operation::SetParagraphProperties {
            node: n(10),
            properties: Box::new(properties),
        }
    }

    #[test]
    fn page_setup_commands_follow_the_existing_formatting_policy_and_refuse_read_only() {
        let formatting =
            formatting_restricted(DocumentProtectionEdit::None, true, false, Some(false));
        let read_only = protected(DocumentProtectionEdit::ReadOnly, true);
        for operation in [
            Operation::SetDocumentBackground { color: None },
            Operation::SetMirroredMargins { enabled: true },
        ] {
            assert_eq!(
                refuse_if_protected(
                    &formatting,
                    std::slice::from_ref(&operation),
                    Capabilities::local()
                ),
                Ok(()),
            );
            assert!(refuse_if_protected(&read_only, &[operation], Capabilities::local()).is_err());
        }
    }

    #[test]
    fn a_formatting_restriction_refuses_direct_formatting_and_takes_an_unlocked_style() {
        let document =
            formatting_restricted(DocumentProtectionEdit::None, true, false, Some(false));

        assert_eq!(
            refuse_if_protected(&document, &[embolden()], Capabilities::local()),
            Err(ProtectionRefusal::FormattingRestricted),
            "direct formatting is the one gesture `w:formatting` names"
        );

        let apply_style = set_properties(ParagraphProperties {
            style_ref: Some(styled()),
            ..ParagraphProperties::default()
        });
        assert_eq!(
            refuse_if_protected(&document, &[apply_style], Capabilities::local()),
            Ok(()),
            "applying an UNLOCKED style is what \"only allow formatting with unlocked \
             styles\" permits; refusing it would make the restriction a read-only one"
        );

        let style_and_more = set_properties(ParagraphProperties {
            style_ref: Some(styled()),
            keep_lines: Some(true),
            ..ParagraphProperties::default()
        });
        assert_eq!(
            refuse_if_protected(&document, &[style_and_more], Capabilities::local()),
            Err(ProtectionRefusal::FormattingRestricted),
            "a style change smuggling direct paragraph formatting beside it is still direct \
             formatting"
        );
    }

    #[test]
    fn a_locked_style_cannot_be_applied_and_the_refusal_says_which_problem_it_is() {
        let document = formatting_restricted(DocumentProtectionEdit::None, true, true, None);
        let apply_style = set_properties(ParagraphProperties {
            style_ref: Some(styled()),
            ..ParagraphProperties::default()
        });
        assert_eq!(
            refuse_if_protected(&document, &[apply_style], Capabilities::local()),
            Err(ProtectionRefusal::StyleLocked)
        );
        assert_ne!(
            ProtectionRefusal::StyleLocked.reason(),
            ProtectionRefusal::FormattingRestricted.reason(),
            "two problems with two remedies may not share one sentence"
        );

        assert_eq!(
            refuse_if_protected(
                &document,
                &[set_properties(ParagraphProperties::default())],
                Capabilities::local()
            ),
            Ok(())
        );
    }

    #[test]
    fn a_style_the_table_does_not_define_inherits_the_declared_latent_default() {
        let absent = StyleId::new(n(41));
        let apply = || {
            set_properties(ParagraphProperties {
                style_ref: Some(absent),
                ..ParagraphProperties::default()
            })
        };

        let locked_by_default =
            formatting_restricted(DocumentProtectionEdit::None, true, false, Some(true));
        assert_eq!(
            refuse_if_protected(&locked_by_default, &[apply()], Capabilities::local()),
            Err(ProtectionRefusal::StyleLocked)
        );

        let unlocked_by_default =
            formatting_restricted(DocumentProtectionEdit::None, true, false, Some(false));
        assert_eq!(
            refuse_if_protected(&unlocked_by_default, &[apply()], Capabilities::local()),
            Ok(())
        );

        let silent = formatting_restricted(DocumentProtectionEdit::None, true, false, None);
        assert_eq!(
            refuse_if_protected(&silent, &[apply()], Capabilities::local()),
            Ok(())
        );
    }

    #[test]
    fn the_two_axes_are_independent_so_a_content_edit_survives_a_formatting_restriction() {
        let document = formatting_restricted(DocumentProtectionEdit::None, true, true, Some(true));
        for op in [typing(), deleting()] {
            assert_eq!(
                refuse_if_protected(&document, std::slice::from_ref(&op), Capabilities::local()),
                Ok(()),
                "a formatting restriction refused the content edit {op:?}, which is the \
                 other axis"
            );
        }
    }

    #[test]
    fn a_formatting_restriction_that_is_not_enforced_does_not_apply() {
        let document = formatting_restricted(DocumentProtectionEdit::None, false, true, Some(true));
        assert_eq!(
            refuse_if_protected(&document, &[embolden()], Capabilities::local()),
            Ok(())
        );
    }

    #[test]
    fn redefining_a_style_is_refused_even_when_the_style_is_not_locked() {
        let document =
            formatting_restricted(DocumentProtectionEdit::None, true, false, Some(false));
        let mut redefined = crate::docs::edit::references::caption_style(None);
        redefined.run = Some(RunProperties {
            bold: Some(false),
            ..RunProperties::default()
        });
        let op = Operation::SetStyleDefinition {
            id: styled(),
            style: Some(Box::new(redefined)),
        };
        assert_eq!(
            refuse_if_protected(&document, &[op], Capabilities::local()),
            Err(ProtectionRefusal::FormattingRestricted)
        );

        let locked = formatting_restricted(DocumentProtectionEdit::None, true, true, None);
        assert_eq!(
            refuse_if_protected(
                &locked,
                &[Operation::SetStyleDefinition {
                    id: styled(),
                    style: None,
                }],
                Capabilities::local()
            ),
            Err(ProtectionRefusal::StyleLocked)
        );
    }

    #[test]
    fn the_editing_level_outranks_the_formatting_axis_on_a_document_carrying_both() {
        let document =
            formatting_restricted(DocumentProtectionEdit::ReadOnly, true, false, Some(false));
        assert_eq!(
            refuse_if_protected(&document, &[embolden()], Capabilities::local()),
            Err(ProtectionRefusal::ReadOnly)
        );
    }

    #[test]
    fn lifting_a_formatting_restriction_is_not_refused_by_the_restriction_it_lifts() {
        let document = formatting_restricted(DocumentProtectionEdit::None, true, true, Some(true));
        assert_eq!(
            refuse_if_protected(&document, &[lift()], Capabilities::local()),
            Ok(())
        );
        assert_eq!(
            refuse_if_protected(&document, &[lift()], Capabilities::owner()),
            Ok(())
        );
        assert_eq!(
            refuse_if_protected(&document, &[lift()], Capabilities::viewer()),
            Ok(()),
            "the policy axis must not be the thing that refuses a viewer"
        );
        assert!(
            crate::docs::edit::access::refuse_if_not_permitted(
                Some(&document),
                &[lift()],
                Capabilities::viewer()
            )
            .is_err(),
            "a viewer must still be refused — by the grant, which is the outer gate"
        );
    }

    #[test]
    fn every_protection_refusal_carries_a_distinct_routable_code_and_sentence() {
        let all = [
            ProtectionRefusal::ReadOnly,
            ProtectionRefusal::CommentsOnly,
            ProtectionRefusal::TrackedChangesOnly,
            ProtectionRefusal::FormattingRestricted,
            ProtectionRefusal::StyleLocked,
        ];
        let mut seen = std::collections::BTreeSet::new();
        for refusal in all {
            let reason = refusal.reason();
            assert!(
                seen.insert(reason),
                "{refusal:?} reuses another refusal's sentence: {reason}"
            );
            assert!(
                reason.contains("protected"),
                "{refusal:?} does not name the document's protection: {reason}"
            );
            for forbidden in ["secure", "encrypt", "password", "safe"] {
                assert!(
                    !reason.to_ascii_lowercase().contains(forbidden),
                    "{refusal:?} claims {forbidden:?}, which this protection is not: {reason}"
                );
            }
        }
    }

    use crate::docs::model::v1::{
        AbstractNumbering, AbstractNumberingId, Alignment, MarkRevision, MarkRevisionKind,
        NumberingInstance, NumberingInstanceId, PropChange,
    };

    fn change<P>(prior: P, author: &str) -> Option<Box<PropChange<P>>> {
        Some(Box::new(PropChange {
            author: Some(author.to_owned()),
            date: None,
            revision_id: Some("1".to_owned()),
            editor_group: None,
            prior: Box::new(prior),
        }))
    }

    fn bold_run(id: u64, text: &str, tracked_by: Option<&str>) -> InlineNode {
        let mut properties = RunProperties {
            bold: Some(true),
            ..RunProperties::default()
        };
        if let Some(author) = tracked_by {
            properties.prop_change = change(RunProperties::default(), author);
        }
        InlineNode::Run(Run {
            id: n(id),
            properties: properties.into(),
            text: text.to_owned(),
        })
    }

    fn centred(tracked_by: Option<&str>) -> ParagraphProperties {
        ParagraphProperties {
            alignment: Some(Alignment::Center),
            prop_change: tracked_by
                .and_then(|author| change(ParagraphProperties::default(), author)),
            ..ParagraphProperties::default()
        }
    }

    #[test]
    fn a_tracked_format_change_is_a_suggestion_and_an_untracked_one_is_not() {
        let document = holding(vec![run(1, "abcdefgh")]);
        let tracked = review(vec![bold_run(1, "abcdefgh", Some("Ada"))]);
        let untracked = review(vec![bold_run(1, "abcdefgh", None)]);
        assert!(
            is_tracked_only(&document, &tracked),
            "bold recorded over its prior"
        );
        assert!(
            !is_tracked_only(&document, &untracked),
            "bold with no rPrChange is an edit"
        );
    }

    #[test]
    fn a_suggester_cannot_drop_someone_elses_format_change() {
        let document = holding(vec![bold_run(1, "abcdefgh", Some("Ada"))]);
        let dropped = review(vec![run(1, "abcdefgh")]);
        assert!(!is_tracked_only(&document, &dropped));
    }

    #[test]
    fn a_tracked_paragraph_change_is_a_suggestion_and_must_record_the_real_prior() {
        let document = holding(vec![run(1, "abcdefgh")]);
        assert!(is_tracked_only(
            &document,
            &set_properties(centred(Some("Ada")))
        ));
        assert!(
            !is_tracked_only(&document, &set_properties(centred(None))),
            "centring with no pPrChange is an edit"
        );
        let mut lying = centred(Some("Ada"));
        if let Some(change) = lying.prop_change.as_mut() {
            change.prior.alignment = Some(Alignment::End);
        }
        assert!(
            !is_tracked_only(&document, &set_properties(lying)),
            "a prior the paragraph never had would make rejecting it an edit"
        );
    }

    #[test]
    fn a_suggester_extends_a_pending_paragraph_change_but_never_reattributes_it() {
        let mut document = holding(vec![run(1, "abcdefgh")]);
        if let Some(paragraph) = document.paragraph_mut(n(10)) {
            paragraph.properties = centred(Some("Ada")).into();
        }
        let mut justified = centred(Some("Ada"));
        justified.alignment = Some(Alignment::Justify);
        assert!(is_tracked_only(
            &document,
            &set_properties(justified.clone())
        ));
        if let Some(change) = justified.prop_change.as_mut() {
            change.author = Some("Grace".to_owned());
        }
        assert!(!is_tracked_only(&document, &set_properties(justified)));
        assert!(
            !is_tracked_only(&document, &set_properties(ParagraphProperties::default())),
            "dropping the pending change is a rejection"
        );
    }

    #[test]
    fn a_tracked_split_is_a_suggestion_and_an_untracked_one_is_not() {
        let document = holding(vec![run(1, "abcdefgh")]);
        let split = |mark: Option<MarkRevisionKind>, trailing: ParagraphProperties| {
            let leading = ParagraphProperties {
                mark_revision: mark.map(|kind| {
                    Box::new(MarkRevision {
                        kind,
                        author: Some("Ada".to_owned()),
                        date: None,
                        revision_id: Some("2".to_owned()),
                    })
                }),
                ..ParagraphProperties::default()
            };
            Operation::SplitParagraph {
                at: Pos::new(n(10), 4),
                new_id: n(11),
                properties: Some(Box::new(crate::docs::edit::SplitProperties {
                    leading,
                    trailing,
                })),
            }
        };
        let plain = ParagraphProperties::default;
        assert!(is_tracked_only(
            &document,
            &split(Some(MarkRevisionKind::Insertion), plain())
        ));
        assert!(
            !is_tracked_only(&document, &split(None, plain())),
            "Enter, untracked"
        );
        assert!(
            !is_tracked_only(&document, &split(Some(MarkRevisionKind::Deletion), plain())),
            "a deleted mark is not an inserted one"
        );
        assert!(
            !is_tracked_only(
                &document,
                &split(Some(MarkRevisionKind::Insertion), centred(None))
            ),
            "the trailing half may not be reformatted under cover of the split"
        );
    }

    #[test]
    fn a_suggester_may_add_a_numbering_definition_but_not_replace_one() {
        let abstract_id = AbstractNumberingId::new(n(50));
        let definition = AbstractNumbering {
            levels: Vec::new(),
            multi_level_type: None,
            num_style_link: None,
            style_link: None,
        };
        let add = Operation::SetAbstractNumbering {
            id: abstract_id,
            definition: Some(Box::new(definition.clone())),
        };
        let mut document = holding(vec![run(1, "abcdefgh")]);
        assert!(is_tracked_only(&document, &add));
        let instance_id = NumberingInstanceId::new(n(51));
        let instance = Operation::SetNumberingInstance {
            id: instance_id,
            instance: Some(Box::new(NumberingInstance {
                abstract_ref: abstract_id,
                overrides: Vec::new(),
            })),
        };
        assert!(is_tracked_only(&document, &instance));
        document
            .definitions_mut()
            .abstract_numbering
            .insert(abstract_id, definition);
        assert!(
            !is_tracked_only(&document, &add),
            "replacing a definition is formatting"
        );
        let remove = Operation::SetAbstractNumbering {
            id: abstract_id,
            definition: None,
        };
        assert!(!is_tracked_only(&document, &remove));
    }
}
