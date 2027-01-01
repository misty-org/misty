// SPDX-License-Identifier: Apache-2.0

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::docs::edit::ParagraphIndex;
use crate::docs::edit::refused;
use crate::docs::edit::{
    FormatDelta, Operation, ReviewParagraphState, find_paragraph_any, surface_block_lists,
};
use crate::docs::layout::flow::node_plain_text;
use crate::docs::model::IdGenerator;
use crate::docs::model::NodeId;
use crate::docs::model::v1::*;

#[derive(Clone, Debug)]
pub struct RevisionIdAllocator {
    pub used: BTreeSet<u128>,
    pub next: u128,
}

impl RevisionIdAllocator {
    pub fn from_document(document: &Document) -> Self {
        let mut values = Vec::new();
        collect_review_revision_serial_ids_all(document, &mut values);
        let used = values
            .into_iter()
            .filter_map(|value| value.parse::<u128>().ok())
            .collect::<BTreeSet<_>>();
        let mut next = 0_u128;
        while used.contains(&next) {
            let Some(candidate) = next.checked_add(1) else {
                break;
            };
            next = candidate;
        }
        Self { used, next }
    }

    pub fn allocate(&mut self) -> Result<String, String> {
        let mut candidate = self.next;
        loop {
            if self.used.insert(candidate) {
                self.next = candidate.checked_add(1).unwrap_or(candidate);
                return Ok(candidate.to_string());
            }
            candidate = candidate
                .checked_add(1)
                .ok_or_else(|| "revision id space exhausted".to_owned())?;
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewAnchorJson {
    pub node: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewCommentSummaryJson {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initials: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub resolved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub para_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_para_id: Option<String>,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<ReviewAnchorJson>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRevisionSummaryJson {
    pub id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<String>,
    pub text: String,
    pub anchor: ReviewAnchorJson,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_pair: Option<ReviewMovePairJson>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formatting_delta: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewMovePairJson {
    pub name: String,
    pub from_start: String,
    pub to_start: String,
}

pub fn build_review_comment_summary(
    id: CommentId,
    comment: &Comment,
    anchors: &[(CommentId, NodeId, u32, u32)],
) -> ReviewCommentSummaryJson {
    let mut blocks = Vec::new();
    collect_block_text(&comment.blocks, &mut blocks);
    let anchor = anchors
        .iter()
        .find(|(anchor_id, _, _, _)| *anchor_id == id)
        .map(|(_, node, start, end)| ReviewAnchorJson {
            node: node.to_string(),
            start: *start,
            end: *end,
        });
    ReviewCommentSummaryJson {
        id: id.node_id().to_string(),
        author: comment.author.clone(),
        initials: comment.initials.clone(),
        date: comment.date.clone(),
        resolved: comment.done,
        para_id: comment.para_id.clone(),
        parent_para_id: comment.parent_para_id.clone(),
        text: blocks
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join("\n"),
        anchor,
    }
}

pub fn build_review_comment_summaries(document: &Document) -> Vec<ReviewCommentSummaryJson> {
    let mut anchors = Vec::new();
    collect_review_comment_anchors_all(document, &mut anchors);
    document
        .definitions()
        .comments
        .iter()
        .map(|(id, comment)| build_review_comment_summary(*id, comment, &anchors))
        .collect()
}

pub fn build_review_revision_summaries(document: &Document) -> Vec<ReviewRevisionSummaryJson> {
    let move_pairs = collect_review_move_pairs_all(document);
    let move_links = review_move_links(&move_pairs);
    let mut revisions = Vec::new();
    collect_review_revisions_all(document, &move_links, &mut revisions);
    revisions
        .into_iter()
        .map(|value| {
            serde_json::from_value(value)
                .expect("collect_review_revisions matches ReviewRevisionSummaryJson's schema")
        })
        .collect()
}

pub fn review_ranges_overlap(
    comment_start: u32,
    comment_end: u32,
    revision_start: u32,
    revision_end: u32,
) -> bool {
    if revision_start == revision_end {
        comment_start <= revision_start && revision_start < comment_end
    } else {
        comment_start < revision_end && revision_start < comment_end
    }
}

pub fn next_comment_para_id(
    comments: &DefinitionMap<CommentId, Comment>,
) -> Result<String, String> {
    let used: BTreeSet<u32> = comments
        .iter()
        .filter_map(|(_, comment)| {
            comment
                .para_id
                .as_deref()
                .filter(|value| value.len() == 8)
                .and_then(|value| u32::from_str_radix(value, 16).ok())
        })
        .collect();
    let mut candidate = used
        .iter()
        .next_back()
        .copied()
        .unwrap_or(0)
        .wrapping_add(1);
    if candidate == 0 {
        candidate = 1;
    }
    for _ in 0..=used.len() {
        if !used.contains(&candidate) {
            return Ok(format!("{candidate:08X}"));
        }
        candidate = candidate.wrapping_add(1);
        if candidate == 0 {
            candidate = 1;
        }
    }
    Err("comment paragraph id space exhausted".to_owned())
}

#[derive(Clone, Debug)]
pub struct ReviewMoveRange {
    pub start: NodeId,
    pub end: NodeId,
    pub kind: MoveKind,
    pub name: String,
    pub revisions: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct ReviewMovePair {
    pub from: ReviewMoveRange,
    pub to: ReviewMoveRange,
}

#[derive(Clone, Debug)]
pub struct OpenReviewMoveRange {
    pub start: NodeId,
    pub kind: MoveKind,
    pub move_id: String,
    pub name: String,
    pub revisions: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct ReviewMoveLink {
    pub name: String,
    pub from_start: NodeId,
    pub to_start: NodeId,
}

pub fn collect_review_move_pairs(blocks: &[BlockNode]) -> Vec<ReviewMovePair> {
    let mut ranges = Vec::new();
    collect_review_move_ranges(blocks, &mut ranges);
    let mut by_name: BTreeMap<String, (Vec<ReviewMoveRange>, Vec<ReviewMoveRange>)> =
        BTreeMap::new();
    for range in ranges {
        let entry = by_name.entry(range.name.clone()).or_default();
        match range.kind {
            MoveKind::From => entry.0.push(range),
            MoveKind::To => entry.1.push(range),
        }
    }
    let mut pairs = Vec::new();
    for (_, (mut from, mut to)) in by_name {
        if from.len() == 1 && to.len() == 1 {
            let from = from.remove(0);
            let to = to.remove(0);
            if !from.revisions.is_empty() && !to.revisions.is_empty() {
                pairs.push(ReviewMovePair { from, to });
            }
        }
    }
    pairs
}

pub fn review_move_links(pairs: &[ReviewMovePair]) -> BTreeMap<NodeId, ReviewMoveLink> {
    let mut links = BTreeMap::new();
    for pair in pairs {
        let link = ReviewMoveLink {
            name: pair.from.name.clone(),
            from_start: pair.from.start,
            to_start: pair.to.start,
        };
        for id in pair.from.revisions.iter().chain(pair.to.revisions.iter()) {
            links.insert(*id, link.clone());
        }
    }
    links
}

pub fn collect_review_move_ranges(blocks: &[BlockNode], out: &mut Vec<ReviewMoveRange>) {
    let mut open = Vec::new();
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                collect_review_inline_move_ranges(&paragraph.inlines, &mut open, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_move_ranges(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_move_ranges(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_inline_move_ranges(
    inlines: &[InlineNode],
    open: &mut Vec<OpenReviewMoveRange>,
    out: &mut Vec<ReviewMoveRange>,
) {
    for inline in inlines {
        match inline {
            InlineNode::MoveRangeStart(marker) => open.push(OpenReviewMoveRange {
                start: marker.id,
                kind: marker.kind,
                move_id: marker.move_id.clone(),
                name: marker.name.clone(),
                revisions: Vec::new(),
            }),
            InlineNode::MoveRangeEnd(marker) => {
                if let Some(index) = open
                    .iter()
                    .rposition(|range| range.kind == marker.kind && range.move_id == marker.move_id)
                {
                    let range = open.remove(index);
                    out.push(ReviewMoveRange {
                        start: range.start,
                        end: marker.id,
                        kind: range.kind,
                        name: range.name,
                        revisions: range.revisions,
                    });
                }
            }
            InlineNode::Revision(revision) => {
                let move_kind = match revision.kind {
                    RevisionKind::MoveFrom => Some(MoveKind::From),
                    RevisionKind::MoveTo => Some(MoveKind::To),
                    RevisionKind::Insertion | RevisionKind::Deletion => None,
                };
                if let Some(move_kind) = move_kind
                    && let Some(range) = open.iter_mut().rev().find(|range| range.kind == move_kind)
                {
                    range.revisions.push(revision.id);
                }
                collect_review_inline_move_ranges(&revision.inlines, open, out);
            }
            InlineNode::Hyperlink(link) => {
                collect_review_inline_move_ranges(&link.inlines, open, out);
            }
            InlineNode::Sdt(sdt) => {
                collect_review_inline_move_ranges(&sdt.inlines, open, out);
            }
            _ => {}
        }
    }
}

pub fn collect_review_revisions(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    move_links: &BTreeMap<NodeId, ReviewMoveLink>,
    out: &mut Vec<serde_json::Value>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let format_at = out.len();
                let mut offset = 0;
                collect_review_inline(
                    notes,
                    &paragraph.inlines,
                    paragraph.id,
                    &mut offset,
                    true,
                    move_links,
                    out,
                );
                let properties = &paragraph.properties;
                if let Some(change) = &properties.prop_change {
                    out.insert(
                        format_at,
                        serde_json::json!({
                            "id": paragraph_revision_id(paragraph.id, ParagraphRevisionPart::Format),
                            "kind": "paragraph_format",
                            "author": change.author,
                            "date": change.date,
                            "revisionId": change.revision_id,
                            "text": "",
                            "formattingDelta": paragraph_formatting_delta_json(
                                properties,
                                change.prior.as_ref(),
                            ),
                            "anchor": {
                                "node": paragraph.id.to_string(),
                                "start": 0,
                                "end": offset,
                            },
                        }),
                    );
                }
                if let Some(mark) = &properties.mark_revision {
                    out.push(serde_json::json!({
                        "id": paragraph_revision_id(paragraph.id, ParagraphRevisionPart::Mark),
                        "kind": match mark.kind {
                            crate::docs::model::v1::MarkRevisionKind::Insertion => "paragraph_mark_insertion",
                            crate::docs::model::v1::MarkRevisionKind::Deletion => "paragraph_mark_deletion",
                        },
                        "author": mark.author,
                        "date": mark.date,
                        "revisionId": mark.revision_id,
                        "text": "",
                        "anchor": {
                            "node": paragraph.id.to_string(),
                            "start": offset,
                            "end": offset,
                        },
                    }));
                }
            }
            BlockNode::Table(table) => {
                if let Some(kind) = crate::docs::review::table_review::tracked_table_kind(table) {
                    out.push(crate::docs::review::table_review::table_revision_item(
                        table, kind,
                    ));
                    continue;
                }
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_revisions(notes, &cell.blocks, move_links, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_revisions(notes, &sdt.blocks, move_links, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_comment_anchors(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    out: &mut Vec<(crate::docs::model::v1::CommentId, NodeId, u32, u32)>,
) {
    let mut starts = std::collections::BTreeMap::new();
    collect_review_comment_anchors_inner(notes, blocks, &mut starts, out);
}

pub fn collect_review_comment_anchors_inner(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    starts: &mut std::collections::BTreeMap<crate::docs::model::v1::CommentId, (NodeId, u32, u32)>,
    out: &mut Vec<(crate::docs::model::v1::CommentId, NodeId, u32, u32)>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let para_len = paragraph
                    .inlines
                    .iter()
                    .map(|inline| inline_anchor_len(notes, inline))
                    .sum();
                let mut offset = 0;
                for inline in &paragraph.inlines {
                    collect_review_comment_inline(
                        notes,
                        inline,
                        paragraph.id,
                        para_len,
                        &mut offset,
                        true,
                        starts,
                        out,
                    );
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_comment_anchors_inner(notes, &cell.blocks, starts, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                collect_review_comment_anchors_inner(notes, &sdt.blocks, starts, out);
            }
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn review_paragraph_body(document: &Document, node: NodeId) -> Result<Vec<BlockNode>, String> {
    let paragraph =
        find_paragraph_any(document, node).ok_or_else(|| "paragraph not found".to_owned())?;
    Ok(vec![BlockNode::Paragraph(paragraph.clone())])
}

pub fn collect_changed_review_paragraphs(
    by_id: &ParagraphIndex<'_>,
    blocks: &[BlockNode],
    out: &mut Vec<ReviewParagraphState>,
) -> Result<(), String> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let previous = by_id
                    .paragraph(paragraph.id)
                    .ok_or_else(|| "review command introduced an unknown paragraph".to_owned())?;
                if previous.inlines != paragraph.inlines {
                    out.push(ReviewParagraphState {
                        node: paragraph.id,
                        inlines: paragraph.inlines.clone(),
                    });
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_changed_review_paragraphs(by_id, &cell.blocks, out)?;
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                collect_changed_review_paragraphs(by_id, &sdt.blocks, out)?;
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    Ok(())
}

pub fn review_surfaces(document: &Document) -> Vec<Vec<BlockNode>> {
    surface_block_lists(document)
        .into_iter()
        .map(<[BlockNode]>::to_vec)
        .collect()
}

pub fn update_review_operation_across(
    document: &Document,
    surfaces: &[Vec<BlockNode>],
    comments: Option<DefinitionMap<CommentId, Comment>>,
) -> Result<Operation, String> {
    let mut paragraphs = Vec::new();
    let by_id = ParagraphIndex::build(document);
    for blocks in surfaces {
        collect_changed_review_paragraphs(&by_id, blocks, &mut paragraphs)?;
    }
    if paragraphs.is_empty() && comments.is_none() {
        return Err("review command made no change".to_owned());
    }
    Ok(Operation::UpdateReviewState {
        paragraphs,
        comments,
    })
}

pub fn update_review_operation(
    document: &Document,
    body: &[BlockNode],
    comments: Option<DefinitionMap<CommentId, Comment>>,
) -> Result<Operation, String> {
    let mut paragraphs = Vec::new();
    if let [BlockNode::Paragraph(edited)] = body {
        let previous = crate::docs::edit::find_paragraph_any(document, edited.id)
            .ok_or_else(|| "review command introduced an unknown paragraph".to_owned())?;
        if previous.inlines != edited.inlines {
            paragraphs.push(ReviewParagraphState {
                node: edited.id,
                inlines: edited.inlines.clone(),
            });
        }
    } else {
        let by_id = ParagraphIndex::build(document);
        collect_changed_review_paragraphs(&by_id, body, &mut paragraphs)?;
    }
    if paragraphs.is_empty() && comments.is_none() {
        return Err("review command made no change".to_owned());
    }
    Ok(Operation::UpdateReviewState {
        paragraphs,
        comments,
    })
}

pub fn validate_authored_revision_author(author: Option<&str>) -> Result<(), String> {
    if author.is_some_and(|value| !value.is_empty() && value.len() <= 255) {
        Ok(())
    } else {
        Err(refused!(
            "review.author-required",
            "Set an author name before making suggestions."
        )
        .to_owned())
    }
}

pub fn validate_active_author_name(name: &str) -> Result<(), String> {
    if name.len() <= 255 {
        Ok(())
    } else {
        Err(refused!("review.author-too-long", "That author name is too long.").to_owned())
    }
}

pub const COMMENT_RANGE_REFUSAL: &str =
    "comment range must fall on inline boundaries of editable text";

#[allow(clippy::too_many_arguments)]
pub fn insert_review_comment_markers(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    start: u32,
    end: u32,
    range_start: CommentRangeStart,
    range_end: CommentRangeEnd,
    reference: CommentReference,
    ids: &mut IdGenerator,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                if !review_split_top_level_run(notes, &mut paragraph.inlines, start, ids)
                    || !review_split_top_level_run(notes, &mut paragraph.inlines, end, ids)
                {
                    return false;
                }
                let mut offset = 0;
                let mut start_index = None;
                let mut end_index = None;
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    if offset == start {
                        start_index = Some(index);
                    }
                    if offset == end {
                        end_index = Some(index);
                        break;
                    }
                    offset = offset.saturating_add(inline_anchor_len(notes, inline));
                }
                let Some(start_index) = start_index else {
                    return false;
                };
                let Some(mut end_index) =
                    end_index.or_else(|| (offset == end).then_some(paragraph.inlines.len()))
                else {
                    return false;
                };
                paragraph
                    .inlines
                    .insert(start_index, InlineNode::CommentRangeStart(range_start));
                end_index += 1;
                paragraph
                    .inlines
                    .insert(end_index, InlineNode::CommentRangeEnd(range_end));
                paragraph
                    .inlines
                    .insert(end_index + 1, InlineNode::CommentReference(reference));
                return true;
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if insert_review_comment_markers(
                            notes,
                            &mut cell.blocks,
                            node,
                            start,
                            end,
                            range_start,
                            range_end,
                            reference,
                            ids,
                        ) {
                            return true;
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if insert_review_comment_markers(
                    notes,
                    &mut sdt.blocks,
                    node,
                    start,
                    end,
                    range_start,
                    range_end,
                    reference,
                    ids,
                ) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn insert_comment_markers_at(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    offset: u32,
    markers: &[InlineNode],
    ids: &mut IdGenerator,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                if !review_split_top_level_run(notes, &mut paragraph.inlines, offset, ids) {
                    return false;
                }
                let mut cursor = 0;
                let mut insert_at = None;
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    if cursor == offset {
                        insert_at = Some(index);
                        break;
                    }
                    cursor = cursor.saturating_add(inline_anchor_len(notes, inline));
                }
                let Some(insert_at) =
                    insert_at.or_else(|| (cursor == offset).then_some(paragraph.inlines.len()))
                else {
                    return false;
                };
                for (k, marker) in markers.iter().enumerate() {
                    paragraph.inlines.insert(insert_at + k, marker.clone());
                }
                return true;
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if insert_comment_markers_at(
                            notes,
                            &mut cell.blocks,
                            node,
                            offset,
                            markers,
                            ids,
                        ) {
                            return true;
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if insert_comment_markers_at(notes, &mut sdt.blocks, node, offset, markers, ids) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn insert_review_revision(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    offset: u32,
    revision: Revision,
    ids: &mut IdGenerator,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                if !review_split_top_level_run(notes, &mut paragraph.inlines, offset, ids) {
                    return false;
                }
                let mut cursor = 0;
                for index in 0..=paragraph.inlines.len() {
                    if cursor == offset {
                        paragraph
                            .inlines
                            .insert(index, InlineNode::Revision(Box::new(revision)));
                        return true;
                    }
                    if let Some(inline) = paragraph.inlines.get(index) {
                        cursor = cursor.saturating_add(inline_anchor_len(notes, inline));
                    }
                }
                return false;
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                return table.rows.iter_mut().any(|row| {
                    row.cells.iter_mut().any(|cell| {
                        insert_review_revision(
                            notes,
                            &mut cell.blocks,
                            node,
                            offset,
                            revision.clone(),
                            ids,
                        )
                    })
                });
            }
            BlockNode::Sdt(sdt) => {
                return insert_review_revision(
                    notes,
                    &mut sdt.blocks,
                    node,
                    offset,
                    revision.clone(),
                    ids,
                );
            }
            BlockNode::AltChunk(_) => continue,
        }
    }
    false
}

pub fn extend_authored_insertion_interior(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    offset: u32,
    addition: &[InlineNode],
    author: Option<&str>,
    ids: &mut IdGenerator,
) -> Option<RevisionGroup> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                let mut cursor = 0_u32;
                for inline in &mut paragraph.inlines {
                    let next = cursor.saturating_add(inline_anchor_len(notes, inline));
                    if offset > cursor && offset < next {
                        let InlineNode::Revision(revision) = inline else {
                            return None;
                        };
                        if revision.kind != RevisionKind::Insertion
                            || revision.author.as_deref() != author
                        {
                            return None;
                        }
                        let group = revision.editor_group?;
                        let local = offset - cursor;
                        if splice_addition_into_runs(
                            notes,
                            &mut revision.inlines,
                            local,
                            addition,
                            ids,
                        ) {
                            coalesce_review_runs(&mut revision.inlines);
                            return Some(group);
                        }
                        return None;
                    }
                    cursor = next;
                }
                return None;
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(group) = extend_authored_insertion_interior(
                            &NoteAnchorLengths::default(),
                            &mut cell.blocks,
                            node,
                            offset,
                            addition,
                            author,
                            ids,
                        ) {
                            return Some(group);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(group) = extend_authored_insertion_interior(
                    &NoteAnchorLengths::default(),
                    &mut sdt.blocks,
                    node,
                    offset,
                    addition,
                    author,
                    ids,
                ) {
                    return Some(group);
                }
            }
            BlockNode::AltChunk(_) => continue,
        }
    }
    None
}

pub fn splice_addition_into_runs(
    notes: &NoteAnchorLengths,
    inlines: &mut Vec<InlineNode>,
    local: u32,
    addition: &[InlineNode],
    ids: &mut IdGenerator,
) -> bool {
    let mut cursor = 0_u32;
    for index in 0..inlines.len() {
        let len = inline_anchor_len(notes, &inlines[index]);
        let next = cursor.saturating_add(len);
        if local > cursor && local < next {
            let InlineNode::Run(run) = &inlines[index] else {
                return false;
            };
            let split = (local - cursor) as usize;
            if !run.text.is_char_boundary(split) {
                return false;
            }
            let tail_id = match ids.next_id() {
                Ok(id) => id,
                Err(_) => return false,
            };
            let tail = Run {
                id: tail_id,
                properties: run.properties.clone(),
                text: run.text[split..].to_owned(),
            };
            if let InlineNode::Run(head) = &mut inlines[index] {
                head.text.truncate(split);
            }
            let mut insert_at = index + 1;
            for node in addition.iter().cloned() {
                inlines.insert(insert_at, node);
                insert_at += 1;
            }
            inlines.insert(insert_at, InlineNode::Run(tail));
            return true;
        }
        cursor = next;
    }
    false
}

pub fn extend_review_group_insertion(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    offset: u32,
    group: RevisionGroup,
    addition: Vec<InlineNode>,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                let mut cursor = 0_u32;
                for inline in &mut paragraph.inlines {
                    let next = cursor.saturating_add(inline_anchor_len(notes, inline));
                    if next == offset
                        && let InlineNode::Revision(revision) = inline
                        && revision.kind == RevisionKind::Insertion
                        && revision.editor_group == Some(group)
                    {
                        revision.inlines.extend(addition);
                        coalesce_review_runs(&mut revision.inlines);
                        return true;
                    }
                    cursor = next;
                }
                return false;
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                return table.rows.iter_mut().any(|row| {
                    row.cells.iter_mut().any(|cell| {
                        extend_review_group_insertion(
                            notes,
                            &mut cell.blocks,
                            node,
                            offset,
                            group,
                            addition.clone(),
                        )
                    })
                });
            }
            BlockNode::Sdt(sdt) => {
                return extend_review_group_insertion(
                    notes,
                    &mut sdt.blocks,
                    node,
                    offset,
                    group,
                    addition,
                );
            }
            BlockNode::AltChunk(_) => continue,
        }
    }
    false
}

pub fn enclosing_revision(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    start: u32,
    end: u32,
) -> Option<(usize, u32)> {
    let mut cursor: u32 = 0;
    for (index, inline) in inlines.iter().enumerate() {
        let next = cursor.saturating_add(inline_anchor_len(notes, inline));
        if matches!(inline, InlineNode::Revision(_))
            && start >= cursor
            && end <= next
            && start < end
        {
            return Some((index, cursor));
        }
        cursor = next;
    }
    None
}

pub fn wrap_review_deletion_in_inlines(
    notes: &NoteAnchorLengths,
    inlines: &mut Vec<InlineNode>,
    start: u32,
    end: u32,
    revision: Revision,
    ids: &mut IdGenerator,
) -> bool {
    if let Some((index, base)) = enclosing_revision(notes, inlines, start, end) {
        let InlineNode::Revision(wrapper) = &mut inlines[index] else {
            return false;
        };
        return wrap_review_deletion_in_inlines(
            notes,
            &mut wrapper.inlines,
            start - base,
            end - base,
            revision,
            ids,
        );
    }
    if !review_split_top_level_run(notes, inlines, start, ids)
        || !review_split_top_level_run(notes, inlines, end, ids)
    {
        return false;
    }
    let mut cursor: u32 = 0;
    let mut first = None;
    let mut last = None;
    for (index, inline) in inlines.iter().enumerate() {
        let len = inline_anchor_len(notes, inline);
        if cursor == start && first.is_none() {
            first = Some(index);
        }
        cursor = cursor.saturating_add(len);
        if cursor == end {
            last = Some(index);
            break;
        }
    }
    let (Some(first), Some(last)) = (first, last) else {
        return false;
    };
    let children = inlines.drain(first..=last).collect();
    inlines.insert(
        first,
        InlineNode::Revision(Box::new(Revision {
            inlines: children,
            ..revision
        })),
    );
    true
}

pub fn wrap_review_deletion(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    start: u32,
    end: u32,
    revision: Revision,
    ids: &mut IdGenerator,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                if let Some((index, base)) =
                    enclosing_revision(notes, &paragraph.inlines, start, end)
                {
                    let InlineNode::Revision(wrapper) = &mut paragraph.inlines[index] else {
                        return false;
                    };
                    return wrap_review_deletion_in_inlines(
                        notes,
                        &mut wrapper.inlines,
                        start - base,
                        end - base,
                        revision,
                        ids,
                    );
                }
                if !review_split_top_level_run(notes, &mut paragraph.inlines, start, ids)
                    || !review_split_top_level_run(notes, &mut paragraph.inlines, end, ids)
                {
                    return false;
                }
                let mut cursor = 0_u32;
                let mut first = None;
                let mut last = None;
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    let InlineNode::Run(run) = inline else {
                        cursor = cursor.saturating_add(inline_anchor_len(notes, inline));
                        continue;
                    };
                    if cursor == start {
                        first = Some(index);
                    }
                    cursor = cursor.saturating_add(run.text.len() as u32);
                    if cursor == end {
                        last = Some(index);
                        break;
                    }
                }
                let (Some(first), Some(last)) = (first, last) else {
                    return false;
                };
                let children = paragraph.inlines.drain(first..=last).collect();
                paragraph.inlines.insert(
                    first,
                    InlineNode::Revision(Box::new(Revision {
                        inlines: children,
                        ..revision
                    })),
                );
                return true;
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                return table.rows.iter_mut().any(|row| {
                    row.cells.iter_mut().any(|cell| {
                        wrap_review_deletion(
                            notes,
                            &mut cell.blocks,
                            node,
                            start,
                            end,
                            revision.clone(),
                            ids,
                        )
                    })
                });
            }
            BlockNode::Sdt(sdt) => {
                return wrap_review_deletion(
                    notes,
                    &mut sdt.blocks,
                    node,
                    start,
                    end,
                    revision.clone(),
                    ids,
                );
            }
            BlockNode::AltChunk(_) => continue,
        }
    }
    false
}

pub fn remove_authored_review_insertion(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    start: u32,
    end: u32,
    author: Option<&str>,
) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                let mut cursor = 0_u32;
                let mut edits = Vec::new();
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    let next = cursor.saturating_add(inline_anchor_len(notes, inline));
                    if next > start && cursor < end {
                        let InlineNode::Revision(revision) = inline else {
                            return false;
                        };
                        if revision.kind != RevisionKind::Insertion
                            || revision.author.as_deref() != author
                            || revision.editor_group.is_none()
                        {
                            return false;
                        }
                        let local_start = start.saturating_sub(cursor);
                        let local_end = end.min(next).saturating_sub(cursor);
                        let [InlineNode::Run(run)] = revision.inlines.as_slice() else {
                            return false;
                        };
                        let local_start_usize = local_start as usize;
                        let local_end_usize = local_end as usize;
                        if local_start >= local_end
                            || local_end_usize > run.text.len()
                            || !run.text.is_char_boundary(local_start_usize)
                            || !run.text.is_char_boundary(local_end_usize)
                        {
                            return false;
                        }
                        edits.push((index, local_start_usize, local_end_usize));
                    }
                    cursor = next;
                }
                if edits.is_empty() || cursor < end {
                    return false;
                }
                for (index, local_start, local_end) in edits.into_iter().rev() {
                    let InlineNode::Revision(revision) = &mut paragraph.inlines[index] else {
                        return false;
                    };
                    let [InlineNode::Run(run)] = revision.inlines.as_mut_slice() else {
                        return false;
                    };
                    run.text.replace_range(local_start..local_end, "");
                    if run.text.is_empty() {
                        paragraph.inlines.remove(index);
                    }
                }
                coalesce_review_runs(&mut paragraph.inlines);
                return true;
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                if table.rows.iter_mut().any(|row| {
                    row.cells.iter_mut().any(|cell| {
                        remove_authored_review_insertion(
                            notes,
                            &mut cell.blocks,
                            node,
                            start,
                            end,
                            author,
                        )
                    })
                }) {
                    return true;
                }
            }
            BlockNode::Sdt(sdt) => {
                if remove_authored_review_insertion(
                    notes,
                    &mut sdt.blocks,
                    node,
                    start,
                    end,
                    author,
                ) {
                    return true;
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    false
}

pub fn strip_authored_insertions_in_range(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    start: u32,
    end: u32,
    author: Option<&str>,
) -> Option<u32> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                let mut cursor = 0_u32;
                let mut edits: Vec<(usize, usize, usize)> = Vec::new();
                let mut saw_own = false;
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    let len = inline_anchor_len(notes, inline);
                    let next = cursor.saturating_add(len);
                    if len > 0 && next > start && cursor < end {
                        let overlap_start = start.max(cursor);
                        let overlap_end = end.min(next);
                        match inline {
                            InlineNode::Revision(revision)
                                if revision.kind == RevisionKind::Insertion =>
                            {
                                if revision.author.as_deref() != author
                                    || revision.editor_group.is_none()
                                {
                                    return None;
                                }
                                let [InlineNode::Run(run)] = revision.inlines.as_slice() else {
                                    return None;
                                };
                                let local_start = (overlap_start - cursor) as usize;
                                let local_end = (overlap_end - cursor) as usize;
                                if local_start >= local_end
                                    || local_end > run.text.len()
                                    || !run.text.is_char_boundary(local_start)
                                    || !run.text.is_char_boundary(local_end)
                                {
                                    return None;
                                }
                                edits.push((index, local_start, local_end));
                                saw_own = true;
                            }
                            InlineNode::Run(_) => {}
                            _ => return None,
                        }
                    }
                    cursor = next;
                }
                if !saw_own {
                    return None;
                }
                let mut removed = 0_u32;
                for (index, local_start, local_end) in edits.into_iter().rev() {
                    let InlineNode::Revision(revision) = &mut paragraph.inlines[index] else {
                        return None;
                    };
                    let [InlineNode::Run(run)] = revision.inlines.as_mut_slice() else {
                        return None;
                    };
                    removed = removed.saturating_add((local_end - local_start) as u32);
                    run.text.replace_range(local_start..local_end, "");
                    if run.text.is_empty() {
                        paragraph.inlines.remove(index);
                    }
                }
                coalesce_review_runs(&mut paragraph.inlines);
                return Some(removed);
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(removed) = strip_authored_insertions_in_range(
                            &NoteAnchorLengths::default(),
                            &mut cell.blocks,
                            node,
                            start,
                            end,
                            author,
                        ) {
                            return Some(removed);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(removed) = strip_authored_insertions_in_range(
                    &NoteAnchorLengths::default(),
                    &mut sdt.blocks,
                    node,
                    start,
                    end,
                    author,
                ) {
                    return Some(removed);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn apply_review_format_change(
    notes: &NoteAnchorLengths,
    blocks: &mut [BlockNode],
    node: NodeId,
    start: u32,
    end: u32,
    delta: FormatDelta,
    author: Option<String>,
    date: Option<String>,
    group: RevisionGroup,
    revision_ids: &mut RevisionIdAllocator,
    ids: &mut IdGenerator,
) -> Result<bool, String> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                if !review_split_top_level_run(notes, &mut paragraph.inlines, start, ids)
                    || !review_split_top_level_run(notes, &mut paragraph.inlines, end, ids)
                {
                    return Ok(false);
                }
                let mut cursor = 0_u32;
                let mut selected = Vec::new();
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    let next = cursor.saturating_add(inline_anchor_len(notes, inline));
                    if cursor < end && next > start {
                        let InlineNode::Run(run) = inline else {
                            return Ok(false);
                        };
                        if cursor < start || next > end || run.properties.prop_change.is_some() {
                            return Ok(false);
                        }
                        selected.push(index);
                    }
                    cursor = next;
                }
                if selected.is_empty() || cursor < end {
                    return Ok(false);
                }

                let mut changes = Vec::with_capacity(selected.len());
                for index in selected {
                    let InlineNode::Run(run) = &paragraph.inlines[index] else {
                        return Ok(false);
                    };
                    let mut current = run.properties.clone();
                    current.prop_change = None;
                    let prior = current.clone();
                    apply_review_delta_to_properties(&mut current, &delta);
                    if current != prior {
                        changes.push((index, current, prior));
                    }
                }
                if changes.is_empty() {
                    return Ok(false);
                }

                for (index, mut current, prior) in changes {
                    current.prop_change = Some(Box::new(PropChange {
                        author: author.clone(),
                        date: date.clone(),
                        revision_id: Some(revision_ids.allocate()?),
                        editor_group: Some(group),
                        prior: Box::new(prior.get().clone()),
                    }));
                    let InlineNode::Run(run) = &mut paragraph.inlines[index] else {
                        return Ok(false);
                    };
                    run.properties = current;
                }
                return Ok(true);
            }
            BlockNode::Paragraph(_) => continue,
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if apply_review_format_change(
                            notes,
                            &mut cell.blocks,
                            node,
                            start,
                            end,
                            delta.clone(),
                            author.clone(),
                            date.clone(),
                            group,
                            revision_ids,
                            ids,
                        )? {
                            return Ok(true);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if apply_review_format_change(
                    notes,
                    &mut sdt.blocks,
                    node,
                    start,
                    end,
                    delta.clone(),
                    author.clone(),
                    date.clone(),
                    group,
                    revision_ids,
                    ids,
                )? {
                    return Ok(true);
                }
            }
            BlockNode::AltChunk(_) => continue,
        }
    }
    Ok(false)
}

pub fn apply_review_delta_to_properties(properties: &mut RunProperties, delta: &FormatDelta) {
    delta.apply_to(properties);
}

pub fn apply_review_delta(inlines: &mut [InlineNode], delta: &FormatDelta) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                apply_review_delta_to_properties(&mut run.properties, delta);
            }
            InlineNode::Revision(revision) => apply_review_delta(&mut revision.inlines, delta),
            InlineNode::Hyperlink(link) => apply_review_delta(&mut link.inlines, delta),
            InlineNode::Sdt(sdt) => apply_review_delta(&mut sdt.inlines, delta),
            _ => {}
        }
    }
}

pub fn remove_review_comment_markers(blocks: &mut [BlockNode], comment: CommentId) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                paragraph.inlines.retain(|inline| {
                    !matches!(inline,
                        InlineNode::CommentReference(reference) if reference.comment == comment
                    ) && !matches!(inline,
                        InlineNode::CommentRangeStart(marker) if marker.comment == comment
                    ) && !matches!(inline,
                        InlineNode::CommentRangeEnd(marker) if marker.comment == comment
                    )
                });
                coalesce_review_runs(&mut paragraph.inlines);
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        remove_review_comment_markers(&mut cell.blocks, comment);
                    }
                }
            }
            BlockNode::Sdt(sdt) => remove_review_comment_markers(&mut sdt.blocks, comment),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn remove_review_move_markers(blocks: &mut [BlockNode], markers: &BTreeSet<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                remove_review_inline_move_markers(&mut paragraph.inlines, markers);
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        remove_review_move_markers(&mut cell.blocks, markers);
                    }
                }
            }
            BlockNode::Sdt(sdt) => remove_review_move_markers(&mut sdt.blocks, markers),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn remove_review_inline_move_markers(
    inlines: &mut Vec<InlineNode>,
    markers: &BTreeSet<NodeId>,
) {
    inlines.retain(|inline| {
        !matches!(inline, InlineNode::MoveRangeStart(marker) if markers.contains(&marker.id))
            && !matches!(inline, InlineNode::MoveRangeEnd(marker) if markers.contains(&marker.id))
    });
    for inline in inlines {
        match inline {
            InlineNode::Revision(revision) => {
                remove_review_inline_move_markers(&mut revision.inlines, markers);
            }
            InlineNode::Hyperlink(link) => {
                remove_review_inline_move_markers(&mut link.inlines, markers);
            }
            InlineNode::Sdt(sdt) => {
                remove_review_inline_move_markers(&mut sdt.inlines, markers);
            }
            _ => {}
        }
    }
}

pub fn decide_review_revision(blocks: &mut [BlockNode], id: NodeId, accept: bool) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if decide_review_inline(&mut paragraph.inlines, id, accept) {
                    return true;
                }
            }
            BlockNode::Table(table) => {
                if table.rows.iter_mut().any(|row| {
                    row.cells
                        .iter_mut()
                        .any(|cell| decide_review_revision(&mut cell.blocks, id, accept))
                }) {
                    return true;
                }
            }
            BlockNode::Sdt(sdt) => {
                if decide_review_revision(&mut sdt.blocks, id, accept) {
                    return true;
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    false
}

pub fn decide_all_review_revisions(blocks: &mut [BlockNode], accept: bool) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                decide_all_review_inlines(&mut paragraph.inlines, accept);
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        decide_all_review_revisions(&mut cell.blocks, accept);
                    }
                }
            }
            BlockNode::Sdt(sdt) => decide_all_review_revisions(&mut sdt.blocks, accept),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn decide_all_review_inlines(inlines: &mut Vec<InlineNode>, accept: bool) {
    let mut index = 0;
    while index < inlines.len() {
        match &mut inlines[index] {
            InlineNode::Run(run) => {
                if let Some(change) = run.properties.prop_change.take()
                    && !accept
                {
                    let mut prior = *change.prior;
                    prior.prop_change = None;
                    run.properties = prior.into();
                }
                index += 1;
            }
            InlineNode::Revision(revision) => {
                decide_all_review_inlines(&mut revision.inlines, accept);
                let keep = matches!(
                    revision.kind,
                    RevisionKind::Insertion | RevisionKind::MoveTo
                ) == accept;
                let replacement = if keep {
                    revision.inlines.clone()
                } else {
                    Vec::new()
                };
                let replacement_len = replacement.len();
                inlines.splice(index..=index, replacement);
                index = index.saturating_add(replacement_len);
            }
            InlineNode::Hyperlink(link) => {
                decide_all_review_inlines(&mut link.inlines, accept);
                index += 1;
            }
            InlineNode::Sdt(sdt) => {
                decide_all_review_inlines(&mut sdt.inlines, accept);
                index += 1;
            }
            _ => index += 1,
        }
    }
    coalesce_review_runs(inlines);
}

pub fn find_review_revision_anchor(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    id: NodeId,
) -> Option<(NodeId, u32, u32, RevisionKind)> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0;
                if let Some(anchor) = find_review_inline_anchor(
                    notes,
                    &paragraph.inlines,
                    paragraph.id,
                    id,
                    &mut offset,
                    true,
                ) {
                    return Some(anchor);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(anchor) = find_review_revision_anchor(notes, &cell.blocks, id) {
                            return Some(anchor);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(anchor) = find_review_revision_anchor(notes, &sdt.blocks, id) {
                    return Some(anchor);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

pub fn find_review_inline_anchor(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    node: NodeId,
    id: NodeId,
    offset: &mut u32,
    projected: bool,
) -> Option<(NodeId, u32, u32, RevisionKind)> {
    for inline in inlines {
        match inline {
            InlineNode::Revision(revision) => {
                let start = *offset;
                let visible = projected
                    && revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup);
                let end = if visible {
                    start.saturating_add(projected_revision_len(notes, revision))
                } else {
                    start
                };
                if revision.id == id {
                    return Some((node, start, end, revision.kind));
                }
                if visible {
                    if let Some(anchor) =
                        find_review_inline_anchor(notes, &revision.inlines, node, id, offset, true)
                    {
                        return Some(anchor);
                    }
                } else {
                    let mut hidden_offset = start;
                    if let Some(anchor) = find_review_inline_anchor(
                        notes,
                        &revision.inlines,
                        node,
                        id,
                        &mut hidden_offset,
                        false,
                    ) {
                        return Some(anchor);
                    }
                }
                *offset = end;
            }
            InlineNode::Hyperlink(link) => {
                if let Some(anchor) =
                    find_review_inline_anchor(notes, &link.inlines, node, id, offset, projected)
                {
                    return Some(anchor);
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(anchor) =
                    find_review_inline_anchor(notes, &sdt.inlines, node, id, offset, projected)
                {
                    return Some(anchor);
                }
            }
            _ if projected => {
                *offset = offset.saturating_add(inline_anchor_len(notes, inline));
            }
            _ => {}
        }
    }
    None
}

pub fn collect_review_revision_ids(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => collect_review_inline_ids(&paragraph.inlines, out),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_revision_ids(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_revision_ids(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_revision_serial_ids(blocks: &[BlockNode], out: &mut Vec<String>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let properties = &paragraph.properties;
                if let Some(id) = properties
                    .mark_revision
                    .as_ref()
                    .and_then(|mark| mark.revision_id.as_ref())
                {
                    out.push(id.clone());
                }
                if let Some(id) = properties
                    .prop_change
                    .as_ref()
                    .and_then(|change| change.revision_id.as_ref())
                {
                    out.push(id.clone());
                }
                collect_review_inline_serial_ids(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_revision_serial_ids(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                collect_review_revision_serial_ids(&sdt.blocks, out);
            }
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_editor_group_ids(blocks: &[BlockNode], out: &mut BTreeSet<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                collect_review_inline_editor_group_ids(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_editor_group_ids(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_editor_group_ids(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_inline_editor_group_ids(inlines: &[InlineNode], out: &mut BTreeSet<NodeId>) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                if let Some(group) = run
                    .properties
                    .prop_change
                    .as_ref()
                    .and_then(|change| change.editor_group)
                {
                    out.insert(group.id);
                }
            }
            InlineNode::Revision(revision) => {
                if let Some(group) = revision.editor_group {
                    out.insert(group.id);
                }
                collect_review_inline_editor_group_ids(&revision.inlines, out);
            }
            InlineNode::Hyperlink(link) => {
                collect_review_inline_editor_group_ids(&link.inlines, out);
            }
            InlineNode::Sdt(sdt) => {
                collect_review_inline_editor_group_ids(&sdt.inlines, out);
            }
            _ => {}
        }
    }
}

pub fn collect_review_inline_serial_ids(inlines: &[InlineNode], out: &mut Vec<String>) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                if let Some(id) = run
                    .properties
                    .prop_change
                    .as_ref()
                    .and_then(|change| change.revision_id.as_ref())
                {
                    out.push(id.clone());
                }
            }
            InlineNode::Revision(revision) => {
                if let Some(id) = &revision.revision_id {
                    out.push(id.clone());
                }
                collect_review_inline_serial_ids(&revision.inlines, out);
            }
            InlineNode::Hyperlink(link) => {
                collect_review_inline_serial_ids(&link.inlines, out);
            }
            InlineNode::Sdt(sdt) => {
                collect_review_inline_serial_ids(&sdt.inlines, out);
            }
            _ => {}
        }
    }
}

pub fn find_review_revision(blocks: &[BlockNode], id: NodeId) -> Option<&Revision> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(revision) = find_review_inline_revision(&paragraph.inlines, id) {
                    return Some(revision);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(revision) = find_review_revision(&cell.blocks, id) {
                            return Some(revision);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(revision) = find_review_revision(&sdt.blocks, id) {
                    return Some(revision);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

pub fn find_review_inline_revision(inlines: &[InlineNode], id: NodeId) -> Option<&Revision> {
    for inline in inlines {
        match inline {
            InlineNode::Revision(revision) => {
                if revision.id == id {
                    return Some(revision);
                }
                if let Some(found) = find_review_inline_revision(&revision.inlines, id) {
                    return Some(found);
                }
            }
            InlineNode::Hyperlink(link) => {
                if let Some(found) = find_review_inline_revision(&link.inlines, id) {
                    return Some(found);
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(found) = find_review_inline_revision(&sdt.inlines, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn find_review_format_change(
    blocks: &[BlockNode],
    run_id: NodeId,
) -> Option<&PropChange<RunProperties>> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(change) = find_review_inline_format_change(&paragraph.inlines, run_id) {
                    return Some(change);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(change) = find_review_format_change(&cell.blocks, run_id) {
                            return Some(change);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(change) = find_review_format_change(&sdt.blocks, run_id) {
                    return Some(change);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

pub fn find_review_inline_format_change(
    inlines: &[InlineNode],
    run_id: NodeId,
) -> Option<&PropChange<RunProperties>> {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) if run.id == run_id => {
                if let Some(change) = &run.properties.prop_change {
                    return Some(change);
                }
            }
            InlineNode::Revision(revision) => {
                if let Some(change) = find_review_inline_format_change(&revision.inlines, run_id) {
                    return Some(change);
                }
            }
            InlineNode::Hyperlink(link) => {
                if let Some(change) = find_review_inline_format_change(&link.inlines, run_id) {
                    return Some(change);
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(change) = find_review_inline_format_change(&sdt.inlines, run_id) {
                    return Some(change);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn find_review_format_anchor(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    run_id: NodeId,
) -> Option<(NodeId, u32, u32)> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0;
                if let Some(anchor) = find_review_inline_format_anchor(
                    notes,
                    &paragraph.inlines,
                    paragraph.id,
                    run_id,
                    &mut offset,
                    true,
                ) {
                    return Some(anchor);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(anchor) = find_review_format_anchor(notes, &cell.blocks, run_id)
                        {
                            return Some(anchor);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(anchor) = find_review_format_anchor(notes, &sdt.blocks, run_id) {
                    return Some(anchor);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

pub fn find_review_inline_format_anchor(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    node: NodeId,
    run_id: NodeId,
    offset: &mut u32,
    projected: bool,
) -> Option<(NodeId, u32, u32)> {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                let start = *offset;
                let end = if projected {
                    start.saturating_add(run.text.len() as u32)
                } else {
                    start
                };
                if run.id == run_id && run.properties.prop_change.is_some() {
                    return Some((node, start, end));
                }
                *offset = end;
            }
            InlineNode::Revision(revision) => {
                let visible = projected
                    && revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup);
                if visible {
                    if let Some(anchor) = find_review_inline_format_anchor(
                        notes,
                        &revision.inlines,
                        node,
                        run_id,
                        offset,
                        true,
                    ) {
                        return Some(anchor);
                    }
                } else {
                    let mut hidden_offset = *offset;
                    if let Some(anchor) = find_review_inline_format_anchor(
                        notes,
                        &revision.inlines,
                        node,
                        run_id,
                        &mut hidden_offset,
                        false,
                    ) {
                        return Some(anchor);
                    }
                }
            }
            InlineNode::Hyperlink(link) => {
                if let Some(anchor) = find_review_inline_format_anchor(
                    notes,
                    &link.inlines,
                    node,
                    run_id,
                    offset,
                    projected,
                ) {
                    return Some(anchor);
                }
            }
            InlineNode::Sdt(sdt) => {
                if let Some(anchor) = find_review_inline_format_anchor(
                    notes,
                    &sdt.inlines,
                    node,
                    run_id,
                    offset,
                    projected,
                ) {
                    return Some(anchor);
                }
            }
            _ if projected => {
                *offset = offset.saturating_add(inline_anchor_len(notes, inline));
            }
            _ => {}
        }
    }
    None
}

pub fn decide_review_format_change(blocks: &mut [BlockNode], run_id: NodeId, accept: bool) -> bool {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if decide_review_inline_format_change(&mut paragraph.inlines, run_id, accept) {
                    coalesce_review_runs(&mut paragraph.inlines);
                    return true;
                }
            }
            BlockNode::Table(table) => {
                if table.rows.iter_mut().any(|row| {
                    row.cells
                        .iter_mut()
                        .any(|cell| decide_review_format_change(&mut cell.blocks, run_id, accept))
                }) {
                    return true;
                }
            }
            BlockNode::Sdt(sdt) => {
                if decide_review_format_change(&mut sdt.blocks, run_id, accept) {
                    return true;
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    false
}

pub fn decide_review_inline_format_change(
    inlines: &mut [InlineNode],
    run_id: NodeId,
    accept: bool,
) -> bool {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) if run.id == run_id => {
                let Some(change) = run.properties.prop_change.take() else {
                    return false;
                };
                if !accept {
                    let mut prior = *change.prior;
                    prior.prop_change = None;
                    run.properties = prior.into();
                }
                return true;
            }
            InlineNode::Revision(revision) => {
                if decide_review_inline_format_change(&mut revision.inlines, run_id, accept) {
                    return true;
                }
            }
            InlineNode::Hyperlink(link) => {
                if decide_review_inline_format_change(&mut link.inlines, run_id, accept) {
                    return true;
                }
            }
            InlineNode::Sdt(sdt) => {
                if decide_review_inline_format_change(&mut sdt.inlines, run_id, accept) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

pub fn collect_review_format_ids(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                collect_review_inline_format_ids(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_format_ids(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_format_ids(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn collect_review_inline_format_ids(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) if run.properties.prop_change.is_some() => out.push(run.id),
            InlineNode::Revision(revision) => {
                collect_review_inline_format_ids(&revision.inlines, out);
            }
            InlineNode::Hyperlink(link) => collect_review_inline_format_ids(&link.inlines, out),
            InlineNode::Sdt(sdt) => collect_review_inline_format_ids(&sdt.inlines, out),
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct ReviewGroupMember {
    pub target: ReviewDecisionTarget,
    pub group: RevisionGroup,
    pub node: NodeId,
    pub start: u32,
    pub end: u32,
    pub kind: ReviewMemberKind,
    pub author: Option<String>,
    pub date: Option<String>,
    pub revision_id: Option<String>,
    pub text: String,
    pub top_level_index: Option<usize>,
    pub prior_is_nested: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewMemberKind {
    Revision(RevisionKind),
    Formatting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReviewDecisionTarget {
    Revision(NodeId),
    RunFormatting(NodeId),
}

#[derive(Clone, Debug)]
pub struct ValidatedReviewGroup {
    pub nodes: Vec<NodeId>,
    pub node: NodeId,
    pub start: u32,
    pub targets: Vec<ReviewDecisionTarget>,
}

pub fn validate_review_group(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    group_id: NodeId,
) -> Result<ValidatedReviewGroup, String> {
    let mut members = Vec::new();
    collect_review_group_members(notes, blocks, group_id, &mut members);
    if members.is_empty() {
        return Err("revision group not found".to_owned());
    }
    let group = members[0].group;
    let across_paragraphs = group.kind == RevisionGroupKind::Formatting
        && members
            .iter()
            .all(|member| member.kind == ReviewMemberKind::Formatting);
    if members.iter().any(|member| {
        member.group != group
            || (!across_paragraphs && member.node != members[0].node)
            || member.top_level_index.is_none()
            || member.end < member.start
            || (member.end == member.start
                && !matches!(
                    member.kind,
                    ReviewMemberKind::Revision(RevisionKind::Deletion | RevisionKind::MoveFrom)
                ))
            || member.author.as_deref().is_none_or(str::is_empty)
            || member.author != members[0].author
            || member.date != members[0].date
            || member.prior_is_nested
            || !member
                .revision_id
                .as_deref()
                .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
    }) {
        return Err("revision group metadata or placement is inconsistent".to_owned());
    }
    if !across_paragraphs {
        members.sort_by_key(|member| member.top_level_index);
    }
    if members.windows(2).any(|pair| {
        pair[0].node == pair[1].node
            && pair[1].top_level_index.expect("checked top-level")
                != pair[0].top_level_index.expect("checked top-level") + 1
    }) {
        return Err("revision group members are not contiguous".to_owned());
    }

    let insertions = members
        .iter()
        .filter(|member| member.kind == ReviewMemberKind::Revision(RevisionKind::Insertion))
        .count();
    let deletions = members
        .iter()
        .filter(|member| member.kind == ReviewMemberKind::Revision(RevisionKind::Deletion))
        .count();
    let formatting = members
        .iter()
        .filter(|member| member.kind == ReviewMemberKind::Formatting)
        .count();
    match group.kind {
        RevisionGroupKind::Typing if members.len() == 1 && insertions == 1 && formatting == 0 => {}
        RevisionGroupKind::Replacement
            if members.len() == 2 && insertions == 1 && deletions == 1 && formatting == 0 => {}
        RevisionGroupKind::Formatting if formatting == members.len() && !members.is_empty() => {}
        RevisionGroupKind::Formatting
            if formatting == 0
                && members.len() == 2
                && insertions == 1
                && deletions == 1
                && members
                    .iter()
                    .find(|member| {
                        member.kind == ReviewMemberKind::Revision(RevisionKind::Insertion)
                    })
                    .map(|member| &member.text)
                    == members
                        .iter()
                        .find(|member| {
                            member.kind == ReviewMemberKind::Revision(RevisionKind::Deletion)
                        })
                        .map(|member| &member.text) => {}
        _ => return Err("revision group has an invalid member composition".to_owned()),
    }

    let mut nodes = Vec::new();
    for member in &members {
        if !nodes.contains(&member.node) {
            nodes.push(member.node);
        }
    }
    Ok(ValidatedReviewGroup {
        nodes,
        node: members[0].node,
        start: members.iter().map(|member| member.start).min().unwrap_or(0),
        targets: members.into_iter().map(|member| member.target).collect(),
    })
}

pub fn collect_review_group_members(
    notes: &NoteAnchorLengths,
    blocks: &[BlockNode],
    group_id: NodeId,
    out: &mut Vec<ReviewGroupMember>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0_u32;
                for (index, inline) in paragraph.inlines.iter().enumerate() {
                    collect_review_group_inline(
                        notes,
                        inline,
                        paragraph.id,
                        &mut offset,
                        true,
                        group_id,
                        Some(index),
                        out,
                    );
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_review_group_members(notes, &cell.blocks, group_id, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_review_group_members(notes, &sdt.blocks, group_id, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn collect_review_group_inline(
    notes: &NoteAnchorLengths,
    inline: &InlineNode,
    node: NodeId,
    offset: &mut u32,
    projected: bool,
    group_id: NodeId,
    top_level_index: Option<usize>,
    out: &mut Vec<ReviewGroupMember>,
) {
    match inline {
        InlineNode::Revision(revision) => {
            let start = *offset;
            let visible = projected
                && revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup);
            let end = if visible {
                start.saturating_add(projected_revision_len(notes, revision))
            } else {
                start
            };
            if let Some(group) = revision.editor_group
                && group.id == group_id
            {
                out.push(ReviewGroupMember {
                    target: ReviewDecisionTarget::Revision(revision.id),
                    group,
                    node,
                    start,
                    end,
                    kind: ReviewMemberKind::Revision(revision.kind),
                    author: revision.author.clone(),
                    date: revision.date.clone(),
                    revision_id: revision.revision_id.clone(),
                    text: node_plain_text(&revision.inlines),
                    top_level_index,
                    prior_is_nested: false,
                });
            }
            if visible {
                for child in &revision.inlines {
                    collect_review_group_inline(
                        notes, child, node, offset, true, group_id, None, out,
                    );
                }
            } else {
                let mut hidden_offset = start;
                for child in &revision.inlines {
                    collect_review_group_inline(
                        notes,
                        child,
                        node,
                        &mut hidden_offset,
                        false,
                        group_id,
                        None,
                        out,
                    );
                }
            }
            *offset = end;
        }
        InlineNode::Run(run) => {
            let start = *offset;
            let end = if projected {
                start.saturating_add(run.text.len() as u32)
            } else {
                start
            };
            if let Some(change) = &run.properties.prop_change
                && let Some(group) = change.editor_group
                && group.id == group_id
            {
                out.push(ReviewGroupMember {
                    target: ReviewDecisionTarget::RunFormatting(run.id),
                    group,
                    node,
                    start,
                    end,
                    kind: ReviewMemberKind::Formatting,
                    author: change.author.clone(),
                    date: change.date.clone(),
                    revision_id: change.revision_id.clone(),
                    text: run.text.clone(),
                    top_level_index,
                    prior_is_nested: change.prior.prop_change.is_some(),
                });
            }
            *offset = end;
        }
        InlineNode::Hyperlink(link) => {
            for child in &link.inlines {
                collect_review_group_inline(
                    notes, child, node, offset, projected, group_id, None, out,
                );
            }
        }
        InlineNode::Sdt(sdt) => {
            for child in &sdt.inlines {
                collect_review_group_inline(
                    notes, child, node, offset, projected, group_id, None, out,
                );
            }
        }
        _ if projected => {
            *offset = offset.saturating_add(inline_anchor_len(notes, inline));
        }
        _ => {}
    }
}

pub fn collect_review_inline_ids(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
    for inline in inlines {
        match inline {
            InlineNode::Revision(revision) => {
                out.push(revision.id);
                collect_review_inline_ids(&revision.inlines, out);
            }
            InlineNode::Hyperlink(link) => collect_review_inline_ids(&link.inlines, out),
            InlineNode::Sdt(sdt) => collect_review_inline_ids(&sdt.inlines, out),
            _ => {}
        }
    }
}

pub fn decide_review_inline(inlines: &mut Vec<InlineNode>, id: NodeId, accept: bool) -> bool {
    for index in 0..inlines.len() {
        if let InlineNode::Revision(revision) = &inlines[index]
            && revision.id == id
        {
            let keep = matches!(
                revision.kind,
                RevisionKind::Insertion | RevisionKind::MoveTo
            ) == accept;
            let replacement = if keep {
                revision.inlines.clone()
            } else {
                Vec::new()
            };
            inlines.splice(index..=index, replacement);
            coalesce_review_runs(inlines);
            return true;
        }
        let nested = match &mut inlines[index] {
            InlineNode::Hyperlink(link) => decide_review_inline(&mut link.inlines, id, accept),
            InlineNode::Revision(revision) => {
                decide_review_inline(&mut revision.inlines, id, accept)
            }
            InlineNode::Sdt(sdt) => decide_review_inline(&mut sdt.inlines, id, accept),
            _ => false,
        };
        if nested {
            return true;
        }
    }
    false
}

pub fn coalesce_review_runs(inlines: &mut Vec<InlineNode>) {
    let mut index = 0;
    while index + 1 < inlines.len() {
        let mergeable = matches!(
            (&inlines[index], &inlines[index + 1]),
            (InlineNode::Run(left), InlineNode::Run(right))
                if left.properties == right.properties
        );
        if mergeable {
            let InlineNode::Run(next) = inlines.remove(index + 1) else {
                unreachable!("the adjacent inline was matched as a run");
            };
            if let InlineNode::Run(current) = &mut inlines[index] {
                current.text.push_str(&next.text);
            }
        } else {
            index += 1;
        }
    }
}

pub fn split_revision_wrapper(
    notes: &NoteAnchorLengths,
    inlines: &mut Vec<InlineNode>,
    index: usize,
    local: u32,
    ids: &mut IdGenerator,
) -> bool {
    {
        let InlineNode::Revision(revision) = &mut inlines[index] else {
            return false;
        };
        if !review_split_top_level_run(notes, &mut revision.inlines, local, ids) {
            return false;
        }
    }
    let (cut, len) = {
        let InlineNode::Revision(revision) = &inlines[index] else {
            return false;
        };
        let mut cursor: u32 = 0;
        let mut cut = None;
        for i in 0..=revision.inlines.len() {
            if cursor == local {
                cut = Some(i);
                break;
            }
            if let Some(inline) = revision.inlines.get(i) {
                cursor = cursor.saturating_add(inline_anchor_len(notes, inline));
            }
        }
        match cut {
            Some(cut) => (cut, revision.inlines.len()),
            None => return false,
        }
    };
    if cut == 0 || cut == len {
        return true;
    }
    let Ok(new_id) = ids.next_id() else {
        return false;
    };
    let right = {
        let InlineNode::Revision(revision) = &mut inlines[index] else {
            return false;
        };
        let tail = revision.inlines.split_off(cut);
        let mut right = revision.clone();
        right.id = new_id;
        right.inlines = tail;
        right.editor_group = None;
        revision.editor_group = None;
        right
    };
    inlines.insert(index + 1, InlineNode::Revision(right));
    true
}

pub fn review_split_top_level_run(
    notes: &NoteAnchorLengths,
    inlines: &mut Vec<InlineNode>,
    offset: u32,
    ids: &mut IdGenerator,
) -> bool {
    let mut cursor: u32 = 0;
    for index in 0..inlines.len() {
        let next = cursor.saturating_add(inline_anchor_len(notes, &inlines[index]));
        if offset == cursor || offset == next {
            return true;
        }
        if offset > cursor
            && offset < next
            && let InlineNode::Run(run) = &inlines[index]
        {
            let split = (offset - cursor) as usize;
            if !run.text.is_char_boundary(split) {
                return false;
            }
            let mut right = run.clone();
            right.id = match ids.next_id() {
                Ok(id) => id,
                Err(_) => return false,
            };
            right.text = run.text[split..].to_owned();
            if right.text.is_empty() {
                return false;
            }
            inlines[index] = InlineNode::Run(Run {
                text: run.text[..split].to_owned(),
                ..run.clone()
            });
            inlines.insert(index + 1, InlineNode::Run(right));
            return true;
        }
        if offset > cursor && offset < next {
            if matches!(inlines[index], InlineNode::Revision(_)) {
                return split_revision_wrapper(notes, inlines, index, offset - cursor, ids);
            }
            return false;
        }
        cursor = next;
    }
    offset == cursor
}

#[allow(clippy::too_many_arguments)]
pub fn collect_review_comment_inline(
    notes: &NoteAnchorLengths,
    inline: &InlineNode,
    node: NodeId,
    para_len: u32,
    offset: &mut u32,
    projected: bool,
    starts: &mut std::collections::BTreeMap<crate::docs::model::v1::CommentId, (NodeId, u32, u32)>,
    out: &mut Vec<(crate::docs::model::v1::CommentId, NodeId, u32, u32)>,
) {
    match inline {
        InlineNode::CommentRangeStart(marker) => {
            starts.insert(marker.comment, (node, *offset, para_len));
        }
        InlineNode::CommentRangeEnd(marker) => {
            if let Some((start_node, start, start_para_len)) = starts.remove(&marker.comment) {
                if start_node == node {
                    out.push((marker.comment, node, start, *offset));
                } else {
                    out.push((marker.comment, start_node, start, start_para_len));
                }
            }
        }
        InlineNode::Hyperlink(link) => {
            for child in &link.inlines {
                collect_review_comment_inline(
                    notes, child, node, para_len, offset, projected, starts, out,
                );
            }
        }
        InlineNode::Revision(revision) => {
            let child_projected = projected
                && revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup);
            for child in &revision.inlines {
                collect_review_comment_inline(
                    notes,
                    child,
                    node,
                    para_len,
                    offset,
                    child_projected,
                    starts,
                    out,
                );
            }
        }
        InlineNode::Sdt(sdt) => {
            for child in &sdt.inlines {
                collect_review_comment_inline(
                    notes, child, node, para_len, offset, projected, starts, out,
                );
            }
        }
        _ if projected => {
            *offset = offset.saturating_add(inline_anchor_len(notes, inline));
        }
        _ => {}
    }
}

#[derive(Debug)]
pub struct ReviewSegment {
    pub len: u32,
    pub in_editing_space: bool,
}

pub fn review_segments(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    deleted: bool,
    out: &mut Vec<ReviewSegment>,
) {
    for inline in inlines {
        match inline {
            InlineNode::Revision(revision) => {
                let contributes = revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup);
                review_segments(notes, &revision.inlines, !contributes, out);
            }
            InlineNode::Hyperlink(link) => review_segments(notes, &link.inlines, deleted, out),
            InlineNode::Field(field) => review_segments(notes, &field.inlines, deleted, out),
            InlineNode::Sdt(sdt) => review_segments(notes, &sdt.inlines, deleted, out),
            other => {
                let len = inline_anchor_len(notes, other);
                if len > 0 {
                    out.push(ReviewSegment {
                        len,
                        in_editing_space: !deleted,
                    });
                }
            }
        }
    }
}

pub fn editing_to_markup_offset(segments: &[ReviewSegment], editing_offset: u32) -> u32 {
    let mut edit_pos = 0u32;
    let mut markup_pos = 0u32;
    for segment in segments {
        if segment.in_editing_space {
            if edit_pos + segment.len >= editing_offset {
                return markup_pos + (editing_offset - edit_pos);
            }
            edit_pos += segment.len;
        }
        markup_pos += segment.len;
    }
    markup_pos
}

pub fn markup_to_editing_offset(segments: &[ReviewSegment], markup_offset: u32) -> u32 {
    let mut edit_pos = 0u32;
    let mut markup_pos = 0u32;
    for segment in segments {
        if markup_pos + segment.len >= markup_offset {
            return if segment.in_editing_space {
                edit_pos + (markup_offset - markup_pos)
            } else {
                edit_pos
            };
        }
        markup_pos += segment.len;
        if segment.in_editing_space {
            edit_pos += segment.len;
        }
    }
    edit_pos
}

pub fn projected_revision_len(notes: &NoteAnchorLengths, revision: &Revision) -> u32 {
    if revision
        .kind
        .contributes_to(ReviewProjection::FinalWithMarkup)
    {
        inlines_anchor_len(notes, &revision.inlines)
    } else {
        0
    }
}

pub fn collect_review_inline(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    node: NodeId,
    offset: &mut u32,
    projected: bool,
    move_links: &BTreeMap<NodeId, ReviewMoveLink>,
    out: &mut Vec<serde_json::Value>,
) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) if run.properties.prop_change.is_some() => {
                let start = *offset;
                let end = if projected {
                    start.saturating_add(run.text.len() as u32)
                } else {
                    start
                };
                let change = run
                    .properties
                    .prop_change
                    .as_ref()
                    .expect("matched property change");
                out.push(serde_json::json!({
                    "id": run.id.to_string(),
                    "kind": "formatting",
                    "author": change.author,
                    "date": change.date,
                    "groupId": change.editor_group.map(|group| group.id.to_string()),
                    "groupKind": change.editor_group.map(|_| "formatting"),
                    "revisionId": change.revision_id,
                    "text": run.text,
                    "formattingDelta": formatting_delta_json(
                        &run.properties,
                        change.prior.as_ref(),
                    ),
                    "anchor": {
                        "node": node.to_string(),
                        "start": start,
                        "end": end,
                    },
                }));
                *offset = end;
            }
            InlineNode::Revision(revision) => {
                let start = *offset;
                let visible = projected
                    && revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup);
                let end = if visible {
                    start.saturating_add(projected_revision_len(notes, revision))
                } else {
                    start
                };
                let kind = match revision.kind {
                    RevisionKind::Insertion => "insertion",
                    RevisionKind::Deletion => "deletion",
                    RevisionKind::MoveFrom => "move_from",
                    RevisionKind::MoveTo => "move_to",
                };
                let group_id = revision.editor_group.map(|group| group.id.to_string());
                let group_kind = revision.editor_group.map(|group| match group.kind {
                    RevisionGroupKind::Typing => "typing",
                    RevisionGroupKind::Replacement => "replacement",
                    RevisionGroupKind::Formatting => "formatting",
                });
                let mut item = serde_json::json!({
                    "id": revision.id.to_string(),
                    "kind": kind,
                    "author": revision.author,
                    "date": revision.date,
                    "groupId": group_id,
                    "groupKind": group_kind,
                    "revisionId": revision.revision_id,
                    "text": node_plain_text(&revision.inlines),
                    "anchor": {
                        "node": node.to_string(),
                        "start": start,
                        "end": end,
                    },
                });
                if let Some(link) = move_links.get(&revision.id) {
                    item["movePair"] = serde_json::json!({
                        "name": link.name,
                        "fromStart": link.from_start.to_string(),
                        "toStart": link.to_start.to_string(),
                    });
                }
                out.push(item);
                if visible {
                    collect_review_inline(
                        notes,
                        &revision.inlines,
                        node,
                        offset,
                        true,
                        move_links,
                        out,
                    );
                } else {
                    let mut hidden_offset = start;
                    collect_review_inline(
                        notes,
                        &revision.inlines,
                        node,
                        &mut hidden_offset,
                        false,
                        move_links,
                        out,
                    );
                }
                *offset = end;
            }
            InlineNode::Hyperlink(link) => {
                collect_review_inline(
                    notes,
                    &link.inlines,
                    node,
                    offset,
                    projected,
                    move_links,
                    out,
                );
            }
            InlineNode::Sdt(sdt) => {
                collect_review_inline(
                    notes,
                    &sdt.inlines,
                    node,
                    offset,
                    projected,
                    move_links,
                    out,
                );
            }
            _ if projected => {
                *offset = offset.saturating_add(inline_anchor_len(notes, inline));
            }
            _ => {}
        }
    }
}

pub fn paragraph_decision_ops(
    document: &Document,
    revisions: &[ParagraphRevisionEntry],
    accept: bool,
) -> Vec<Operation> {
    let mut property_ops = Vec::new();
    let mut merges: Vec<(NodeId, NodeId)> = Vec::new();
    let mut decided: BTreeMap<NodeId, ParagraphProperties> = BTreeMap::new();
    for entry in revisions {
        let (properties, stays_separate) = decide_paragraph_properties(&entry.properties, accept);
        let next = (!stays_separate)
            .then(|| adjacent_next_paragraph(document, entry.node))
            .flatten();
        match next {
            Some(next) => merges.push((entry.node, next)),
            None => {
                let mut properties = properties;
                properties.mark_revision = None;
                decided.insert(entry.node, properties.clone());
                property_ops.push(Operation::SetParagraphProperties {
                    node: entry.node,
                    properties: Box::new(properties),
                });
            }
        }
    }
    let mut ops = property_ops;
    let by_id = ParagraphIndex::build(document);
    for (first, second) in merges.into_iter().rev() {
        let survivor = decided
            .get(&second)
            .cloned()
            .or_else(|| by_id.properties(second));
        let Some(survivor) = survivor else { continue };
        decided.insert(first, survivor.clone());
        ops.push(Operation::JoinParagraphs {
            first,
            second,
            properties: Some(Box::new(survivor)),
        });
    }
    ops
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParagraphRevisionPart {
    Mark,
    Format,
}

pub fn paragraph_revision_id(paragraph: NodeId, part: ParagraphRevisionPart) -> String {
    match part {
        ParagraphRevisionPart::Mark => format!("{paragraph}:mark"),
        ParagraphRevisionPart::Format => format!("{paragraph}:format"),
    }
}

pub fn parse_paragraph_revision_id(id: &str) -> Option<(&str, ParagraphRevisionPart)> {
    let (paragraph, part) = id.rsplit_once(':')?;
    match part {
        "mark" => Some((paragraph, ParagraphRevisionPart::Mark)),
        "format" => Some((paragraph, ParagraphRevisionPart::Format)),
        _ => None,
    }
}

pub fn paragraph_base(properties: &ParagraphProperties) -> ParagraphProperties {
    let mut base = properties.clone();
    base.mark_run = None;
    base.mark_revision = None;
    base.section_break = None;
    base.prop_change = None;
    base
}

pub fn paragraph_properties_before_change(
    current: &ParagraphProperties,
    prior: &ParagraphProperties,
) -> ParagraphProperties {
    let mut restored = prior.clone();
    restored.mark_run = current.mark_run.clone();
    restored.mark_revision = current.mark_revision.clone();
    restored.section_break = current.section_break;
    restored.prop_change = None;
    restored
}

pub fn adjacent_next_paragraph(document: &Document, id: NodeId) -> Option<NodeId> {
    fn walk(blocks: &[BlockNode], id: NodeId) -> Option<Option<NodeId>> {
        for (index, block) in blocks.iter().enumerate() {
            match block {
                BlockNode::Paragraph(paragraph) if paragraph.id == id => {
                    return Some(match blocks.get(index + 1) {
                        Some(BlockNode::Paragraph(next)) => Some(next.id),
                        _ => None,
                    });
                }
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            if let Some(found) = walk(&cell.blocks, id) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = walk(&sdt.blocks, id) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| walk(blocks, id))
        .flatten()
}

#[derive(Debug)]
pub struct ParagraphRevisionEntry {
    pub node: NodeId,
    pub properties: ParagraphProperties,
}

pub fn collect_paragraph_revisions_all(document: &Document) -> Vec<ParagraphRevisionEntry> {
    fn walk(blocks: &[BlockNode], out: &mut Vec<ParagraphRevisionEntry>) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => {
                    let properties = &paragraph.properties;
                    if properties.mark_revision.is_some() || properties.prop_change.is_some() {
                        out.push(ParagraphRevisionEntry {
                            node: paragraph.id,
                            properties: properties.get().clone(),
                        });
                    }
                }
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => walk(&sdt.blocks, out),
                BlockNode::AltChunk(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    for blocks in surface_block_lists(document) {
        walk(blocks, &mut out);
    }
    out
}

pub fn decide_paragraph_properties(
    properties: &ParagraphProperties,
    accept: bool,
) -> (ParagraphProperties, bool) {
    let mut decided = match &properties.prop_change {
        Some(change) if !accept => {
            paragraph_properties_before_change(properties, change.prior.as_ref())
        }
        _ => {
            let mut kept = properties.clone();
            kept.prop_change = None;
            kept
        }
    };
    let stays_separate = match &properties.mark_revision {
        Some(mark) => {
            matches!(
                mark.kind,
                crate::docs::model::v1::MarkRevisionKind::Insertion
            ) == accept
        }
        None => true,
    };
    if stays_separate {
        decided.mark_revision = None;
    }
    (decided, stays_separate)
}

pub fn paragraph_formatting_delta_json(
    current: &ParagraphProperties,
    prior: &ParagraphProperties,
) -> serde_json::Value {
    let mut changes = Vec::new();
    let mut push = |property: &str, before: serde_json::Value, after: serde_json::Value| {
        if before != after {
            changes.push(serde_json::json!({
                "property": property,
                "before": before,
                "after": after,
            }));
        }
    };
    let value = |v: serde_json::Result<serde_json::Value>| v.unwrap_or(serde_json::Value::Null);
    push(
        "style",
        value(serde_json::to_value(prior.style_ref)),
        value(serde_json::to_value(current.style_ref)),
    );
    push(
        "alignment",
        value(serde_json::to_value(prior.alignment)),
        value(serde_json::to_value(current.alignment)),
    );
    push(
        "numbering",
        value(serde_json::to_value(prior.numbering)),
        value(serde_json::to_value(current.numbering)),
    );
    push(
        "indentation",
        value(serde_json::to_value(prior.indentation)),
        value(serde_json::to_value(current.indentation)),
    );
    push(
        "spacing",
        value(serde_json::to_value(prior.spacing)),
        value(serde_json::to_value(current.spacing)),
    );
    push(
        "keepNext",
        serde_json::json!(prior.keep_next),
        serde_json::json!(current.keep_next),
    );
    push(
        "keepLines",
        serde_json::json!(prior.keep_lines),
        serde_json::json!(current.keep_lines),
    );
    push(
        "pageBreakBefore",
        serde_json::json!(prior.page_break_before),
        serde_json::json!(current.page_break_before),
    );
    push(
        "widowControl",
        value(serde_json::to_value(prior.widow_control)),
        value(serde_json::to_value(current.widow_control)),
    );
    push(
        "outlineLevel",
        value(serde_json::to_value(prior.outline_level)),
        value(serde_json::to_value(current.outline_level)),
    );
    push(
        "contextualSpacing",
        serde_json::json!(prior.contextual_spacing),
        serde_json::json!(current.contextual_spacing),
    );
    push(
        "borders",
        value(serde_json::to_value(&prior.borders)),
        value(serde_json::to_value(&current.borders)),
    );
    push(
        "shading",
        value(serde_json::to_value(prior.shading)),
        value(serde_json::to_value(current.shading)),
    );
    push(
        "tabs",
        value(serde_json::to_value(&prior.tabs)),
        value(serde_json::to_value(&current.tabs)),
    );
    push(
        "bidi",
        value(serde_json::to_value(prior.bidi)),
        value(serde_json::to_value(current.bidi)),
    );
    serde_json::Value::Array(changes)
}

pub fn formatting_delta_json(current: &RunProperties, prior: &RunProperties) -> serde_json::Value {
    let mut changes = Vec::new();
    let mut push = |property: &str, before: serde_json::Value, after: serde_json::Value| {
        if before != after {
            changes.push(serde_json::json!({
                "property": property,
                "before": before,
                "after": after,
            }));
        }
    };
    push(
        "bold",
        serde_json::json!(prior.bold),
        serde_json::json!(current.bold),
    );
    push(
        "rtl",
        serde_json::json!(prior.rtl),
        serde_json::json!(current.rtl),
    );
    push(
        "italic",
        serde_json::json!(prior.italic),
        serde_json::json!(current.italic),
    );
    push(
        "underline",
        serde_json::json!(prior.underline),
        serde_json::json!(current.underline),
    );
    push(
        "strike",
        serde_json::json!(prior.strike),
        serde_json::json!(current.strike),
    );
    push(
        "font",
        serde_json::to_value(&prior.font_ref).unwrap_or(serde_json::Value::Null),
        serde_json::to_value(&current.font_ref).unwrap_or(serde_json::Value::Null),
    );
    push(
        "sizeHalfPoints",
        serde_json::json!(prior.size_half_points),
        serde_json::json!(current.size_half_points),
    );
    push(
        "color",
        serde_json::to_value(prior.color).unwrap_or(serde_json::Value::Null),
        serde_json::to_value(current.color).unwrap_or(serde_json::Value::Null),
    );
    push(
        "highlight",
        serde_json::to_value(prior.highlight).unwrap_or(serde_json::Value::Null),
        serde_json::to_value(current.highlight).unwrap_or(serde_json::Value::Null),
    );
    push(
        "verticalAlignment",
        serde_json::to_value(prior.vertical_alignment).unwrap_or(serde_json::Value::Null),
        serde_json::to_value(current.vertical_alignment).unwrap_or(serde_json::Value::Null),
    );
    append_review_changes(&mut changes, current, prior);
    serde_json::Value::Array(changes)
}

#[derive(Clone, Debug, Default)]
pub struct NoteAnchorLengths {
    pub footnotes: HashMap<NoteId, String>,
    pub endnotes: HashMap<NoteId, String>,
}

pub const ORPHANED_NOTE_LABEL: &str = "?";

impl NoteAnchorLengths {
    pub fn of(document: &Document) -> Self {
        fn index(
            notes: &crate::docs::model::v1::DefinitionMap<NoteId, crate::docs::model::v1::Note>,
        ) -> HashMap<NoteId, String> {
            notes
                .iter()
                .enumerate()
                .map(|(index, (id, _))| (*id, (index + 1).to_string()))
                .collect()
        }
        Self {
            footnotes: index(&document.definitions().footnotes),
            endnotes: index(&document.definitions().endnotes),
        }
    }

    pub fn label_of(&self, reference: &crate::docs::model::v1::NoteReference) -> &str {
        let table = match reference.kind {
            NoteKind::Footnote => &self.footnotes,
            NoteKind::Endnote => &self.endnotes,
        };
        table
            .get(&reference.note)
            .map_or(ORPHANED_NOTE_LABEL, String::as_str)
    }

    pub fn len_of(&self, reference: &crate::docs::model::v1::NoteReference) -> u32 {
        self.label_of(reference).len() as u32
    }
}

pub fn inline_anchor_len(notes: &NoteAnchorLengths, inline: &InlineNode) -> u32 {
    match inline {
        InlineNode::Run(run) => run.text.len() as u32,
        InlineNode::Tab(_) => 1,
        InlineNode::PositionalTab(_) | InlineNode::HorizontalRule(_) => 0,
        InlineNode::Break(_) => 1,
        InlineNode::Symbol(symbol) => {
            char::from_u32(symbol.char).map_or(0, |ch| ch.len_utf8() as u32)
        }
        InlineNode::Hyperlink(link) => inlines_anchor_len(notes, &link.inlines),
        InlineNode::Revision(revision)
            if revision
                .kind
                .contributes_to(ReviewProjection::FinalWithMarkup) =>
        {
            inlines_anchor_len(notes, &revision.inlines)
        }
        InlineNode::Revision(_) => 0,
        InlineNode::Sdt(sdt) => inlines_anchor_len(notes, &sdt.inlines),
        InlineNode::Field(field) => field_anchor_len(field),
        InlineNode::NoteReference(reference) => notes.len_of(reference),
        InlineNode::Math(math) => {
            if math.text.is_empty() {
                "[equation]".len() as u32
            } else {
                math.text.len().saturating_add(2) as u32
            }
        }
        InlineNode::NoBreakHyphen(_) => '\u{2011}'.len_utf8() as u32,
        InlineNode::SoftHyphen(_) => '\u{00ad}'.len_utf8() as u32,
        InlineNode::EmbeddedObject(object) => {
            if object.preview.is_some() {
                0
            } else {
                match &object.kind {
                    crate::docs::model::v1::EmbeddedKind::Chart => "[chart]".len() as u32,
                    crate::docs::model::v1::EmbeddedKind::Diagram => "[diagram]".len() as u32,
                    crate::docs::model::v1::EmbeddedKind::OleObject
                    | crate::docs::model::v1::EmbeddedKind::Other(_) => "[object]".len() as u32,
                }
            }
        }
        InlineNode::NoteNumberMark(_) => 0,
        InlineNode::Drawing(_)
        | InlineNode::AnchoredDrawing(_)
        | InlineNode::TextBox(_)
        | InlineNode::Group(_)
        | InlineNode::CommentReference(_)
        | InlineNode::CommentRangeStart(_)
        | InlineNode::CommentRangeEnd(_)
        | InlineNode::BookmarkStart(_)
        | InlineNode::BookmarkEnd(_)
        | InlineNode::FieldRangeStart(_)
        | InlineNode::FieldRangeEnd(_)
        | InlineNode::MoveRangeStart(_)
        | InlineNode::MoveRangeEnd(_) => 0,
    }
}

pub fn inlines_anchor_len(notes: &NoteAnchorLengths, inlines: &[InlineNode]) -> u32 {
    inlines.iter().fold(0u32, |total, inline| {
        total.saturating_add(inline_anchor_len(notes, inline))
    })
}

pub fn field_anchor_len(field: &crate::docs::model::v1::Field) -> u32 {
    if let Some(form) = field.form.as_ref()
        && let FormFieldKind::CheckBox(checkbox) = &form.kind
    {
        return checkbox.glyph().len_utf8() as u32;
    }
    let cached = field.inlines.iter().fold(0u32, |total, inline| {
        let len = match inline {
            InlineNode::Run(run) => run.text.len() as u32,
            InlineNode::Tab(_) => 1,
            _ => 0,
        };
        total.saturating_add(len)
    });
    if cached > 0 {
        return cached;
    }
    matches!(
        field
            .instruction
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_uppercase()
            .as_str(),
        "PAGE" | "NUMPAGES"
    ) as u32
}

pub fn collect_review_comment_anchors_all(
    document: &Document,
    out: &mut Vec<(crate::docs::model::v1::CommentId, NodeId, u32, u32)>,
) {
    let notes = NoteAnchorLengths::of(document);
    for blocks in surface_block_lists(document) {
        collect_review_comment_anchors(&notes, blocks, out);
    }
}

pub fn collect_review_revisions_all(
    document: &Document,
    move_links: &BTreeMap<NodeId, ReviewMoveLink>,
    out: &mut Vec<serde_json::Value>,
) {
    let notes = NoteAnchorLengths::of(document);
    for blocks in surface_block_lists(document) {
        collect_review_revisions(&notes, blocks, move_links, out);
    }
}

pub fn collect_review_move_pairs_all(document: &Document) -> Vec<ReviewMovePair> {
    let mut out = Vec::new();
    for blocks in surface_block_lists(document) {
        out.extend(collect_review_move_pairs(blocks));
    }
    out
}

pub fn find_review_revision_anchor_all(
    document: &Document,
    id: NodeId,
) -> Option<(NodeId, u32, u32, RevisionKind)> {
    let notes = NoteAnchorLengths::of(document);
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| find_review_revision_anchor(&notes, blocks, id))
}

pub fn find_review_format_anchor_all(
    document: &Document,
    run_id: NodeId,
) -> Option<(NodeId, u32, u32)> {
    let notes = NoteAnchorLengths::of(document);
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| find_review_format_anchor(&notes, blocks, run_id))
}

pub fn collect_review_revision_serial_ids_all(document: &Document, out: &mut Vec<String>) {
    for blocks in surface_block_lists(document) {
        collect_review_revision_serial_ids(blocks, out);
    }
}

pub fn collect_review_revision_ids_all(document: &Document, out: &mut Vec<NodeId>) {
    for blocks in surface_block_lists(document) {
        collect_review_revision_ids(blocks, out);
    }
}

pub fn collect_review_format_ids_all(document: &Document, out: &mut Vec<NodeId>) {
    for blocks in surface_block_lists(document) {
        collect_review_format_ids(blocks, out);
    }
}

#[derive(Debug)]
pub enum InlineDescent<'a> {
    Inlines(&'a [InlineNode]),
    Blocks(&'a [BlockNode]),
    Group(&'a [GroupChild]),
    Leaf,
}

pub fn inline_descent(inline: &InlineNode) -> InlineDescent<'_> {
    match inline {
        InlineNode::Hyperlink(link) => InlineDescent::Inlines(&link.inlines),
        InlineNode::Field(field) => InlineDescent::Inlines(&field.inlines),
        InlineNode::Revision(revision) => InlineDescent::Inlines(&revision.inlines),
        InlineNode::Sdt(sdt) => InlineDescent::Inlines(&sdt.inlines),
        InlineNode::TextBox(text_box) => InlineDescent::Blocks(&text_box.blocks),
        InlineNode::Group(group) => InlineDescent::Group(&group.children),
        InlineNode::Run(_)
        | InlineNode::Tab(_)
        | InlineNode::PositionalTab(_)
        | InlineNode::Break(_)
        | InlineNode::Symbol(_)
        | InlineNode::Drawing(_)
        | InlineNode::AnchoredDrawing(_)
        | InlineNode::EmbeddedObject(_)
        | InlineNode::NoteReference(_)
        | InlineNode::NoteNumberMark(_)
        | InlineNode::Math(_)
        | InlineNode::HorizontalRule(_)
        | InlineNode::NoBreakHyphen(_)
        | InlineNode::SoftHyphen(_)
        | InlineNode::CommentReference(_)
        | InlineNode::CommentRangeStart(_)
        | InlineNode::CommentRangeEnd(_)
        | InlineNode::BookmarkStart(_)
        | InlineNode::BookmarkEnd(_)
        | InlineNode::FieldRangeStart(_)
        | InlineNode::FieldRangeEnd(_)
        | InlineNode::MoveRangeStart(_)
        | InlineNode::MoveRangeEnd(_) => InlineDescent::Leaf,
    }
}

pub fn contained_inlines(inline: &InlineNode) -> Option<&[InlineNode]> {
    match inline_descent(inline) {
        InlineDescent::Inlines(inlines) => Some(inlines),
        InlineDescent::Blocks(_) | InlineDescent::Group(_) | InlineDescent::Leaf => None,
    }
}

pub fn contained_inlines_mut(inline: &mut InlineNode) -> Option<&mut Vec<InlineNode>> {
    match inline {
        InlineNode::Hyperlink(link) => Some(&mut link.inlines),
        InlineNode::Field(field) => Some(&mut field.inlines),
        InlineNode::Revision(revision) => Some(&mut revision.inlines),
        InlineNode::Sdt(sdt) => Some(&mut sdt.inlines),
        InlineNode::TextBox(_)
        | InlineNode::Group(_)
        | InlineNode::Run(_)
        | InlineNode::Tab(_)
        | InlineNode::PositionalTab(_)
        | InlineNode::Break(_)
        | InlineNode::Symbol(_)
        | InlineNode::Drawing(_)
        | InlineNode::AnchoredDrawing(_)
        | InlineNode::EmbeddedObject(_)
        | InlineNode::NoteReference(_)
        | InlineNode::NoteNumberMark(_)
        | InlineNode::Math(_)
        | InlineNode::HorizontalRule(_)
        | InlineNode::NoBreakHyphen(_)
        | InlineNode::SoftHyphen(_)
        | InlineNode::CommentReference(_)
        | InlineNode::CommentRangeStart(_)
        | InlineNode::CommentRangeEnd(_)
        | InlineNode::BookmarkStart(_)
        | InlineNode::BookmarkEnd(_)
        | InlineNode::FieldRangeStart(_)
        | InlineNode::FieldRangeEnd(_)
        | InlineNode::MoveRangeStart(_)
        | InlineNode::MoveRangeEnd(_) => None,
    }
}

pub use crate::docs::edit::visit_paragraphs_all_surfaces;
pub use crate::docs::model::v1::{
    group_block_stories, inline_block_stories, visit_paragraphs, visit_text_box_paragraphs,
};

pub fn collect_block_text(blocks: &[BlockNode], out: &mut Vec<(NodeId, String)>) {
    visit_paragraphs(blocks, &mut |paragraph| {
        out.push((paragraph.id, node_plain_text(&paragraph.inlines)));
    });
}

pub fn character_values(props: &RunProperties) -> serde_json::Map<String, serde_json::Value> {
    serde_json::json!({
        "allCaps":props.all_caps,"smallCaps":props.small_caps,"doubleStrike":props.double_strike,
        "outline":props.outline,"shadow":props.shadow,"emboss":props.emboss,"imprint":props.imprint,
        "emphasis":props.emphasis,"border":props.border,"characterSpacingTwips":props.character_spacing_twips,
        "characterScalePercent":props.character_scale_percent,"positionHalfPoints":props.position_half_points,
        "kerningHalfPoints":props.kerning_half_points,"ligatures":props.ligatures,
        "language":props.language.as_ref().and_then(|language| language.value.as_deref()),
    }).as_object().expect("character projection is an object").clone()
}

pub fn append_review_changes(
    changes: &mut Vec<serde_json::Value>,
    current: &RunProperties,
    prior: &RunProperties,
) {
    let before = character_values(prior);
    for (property, after) in character_values(current) {
        if before[&property] != after {
            changes.push(
                serde_json::json!({"property":property,"before":before[&property],"after":after}),
            );
        }
    }
}
