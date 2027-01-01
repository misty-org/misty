use std::collections::{BTreeMap, BTreeSet};

use crate::docs::diff::identity::content_digest_hex;
use crate::docs::diff::projection::{block_at_path, block_text};
use crate::docs::diff::record::{
    DIFF_SCHEMA, DiffChange, DiffFamily, DiffKind, Story, VersionDiff,
};
use crate::docs::diff::{DiffJob, DiffSides, MediaDigests, Progress};
use crate::docs::edit::ParagraphIndex;
use crate::docs::edit::Pos;
use crate::docs::edit::refused;
use crate::docs::io::{DetectionRequest, FormatSelection, builtin_registry_with_limits};
use crate::docs::layout::flow::append_node_plain_text;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{BlockNode, Document, InlineNode, ReviewProjection, RevisionKind};
#[cfg(test)]
use crate::docs::model::v1::{Run, RunProperties};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{
    EditResult, HistoryKind, NoteAnchorLengths, WasmDocument, collect_paragraph_revisions_all,
    collect_review_format_ids_all, collect_review_revision_ids_all, inline_anchor_len, to_js,
    update_review_operation_across, validate_authored_revision_author, viewer_limits,
    viewer_text_limits,
};

pub const DEFAULT_DIFF_SLICE: u32 = 4_000;

#[wasm_bindgen(js_name = defaultDiffSlice)]
#[must_use]
pub fn default_diff_slice() -> u32 {
    DEFAULT_DIFF_SLICE
}

const PHASE_PARSING: &str = "parsing";
const PHASE_WORKING: &str = "working";
const PHASE_COMPLETE: &str = "complete";
const PHASE_CANCELLED: &str = "cancelled";

#[wasm_bindgen]
#[derive(Debug)]
pub struct WasmVersionDiff {
    left_bytes: Vec<u8>,
    right_bytes: Vec<u8>,
    left: Option<Side>,
    right: Option<Side>,
    job: DiffJob,
    result: Option<String>,
    diff: Option<VersionDiff>,
    cancelled: bool,
    total_blocks: u32,
    projected: u64,
}

#[derive(Debug)]
struct Side {
    document: Document,
    digests: MediaDigests,
    blocks: u32,
}

#[wasm_bindgen(js_name = beginVersionDiff)]
#[must_use]
pub fn begin_version_diff(left: Vec<u8>, right: Vec<u8>) -> WasmVersionDiff {
    WasmVersionDiff {
        left_bytes: left,
        right_bytes: right,
        left: None,
        right: None,
        job: DiffJob::new(),
        result: None,
        diff: None,
        cancelled: false,
        total_blocks: 0,
        projected: 0,
    }
}

#[wasm_bindgen(js_name = diffVersions)]
pub fn diff_versions(left: &[u8], right: &[u8]) -> Result<String, JsValue> {
    diff_versions_inner(left, right).map_err(to_js)
}

pub(crate) fn diff_versions_inner(left: &[u8], right: &[u8]) -> Result<String, String> {
    let left = import_for_diff(left)?;
    let right = import_for_diff(right)?;
    let diff = DiffJob::run(DiffSides {
        left: &left.document,
        right: &right.document,
        left_digests: Some(&left.digests),
        right_digests: Some(&right.digests),
    })
    .ok_or_else(|| "diff cancelled".to_owned())?;
    diff.to_json()
        .map_err(|error| format!("serialize diff: {error}"))
}

#[wasm_bindgen]
impl WasmVersionDiff {
    pub fn step(&mut self, budget: u32) -> Result<String, JsValue> {
        self.step_inner(budget).map_err(to_js)
    }

    #[must_use]
    pub fn result(&mut self) -> Option<String> {
        self.result.take()
    }

    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.job.cancel();
        self.result = None;
        self.diff = None;
        self.left_bytes = Vec::new();
        self.right_bytes = Vec::new();
    }

    #[wasm_bindgen(js_name = blocksProjected)]
    #[must_use]
    pub fn blocks_projected(&self) -> f64 {
        self.projected as f64
    }

    #[wasm_bindgen(js_name = blocksTotal)]
    #[must_use]
    pub fn blocks_total(&self) -> f64 {
        f64::from(self.total_blocks)
    }
}

impl WasmVersionDiff {
    pub(crate) fn finished(&self) -> Option<(&Document, &Document, &VersionDiff)> {
        Some((
            &self.left.as_ref()?.document,
            &self.right.as_ref()?.document,
            self.diff.as_ref()?,
        ))
    }

    pub(crate) fn step_inner(&mut self, budget: u32) -> Result<String, String> {
        if self.cancelled {
            return Ok(PHASE_CANCELLED.to_owned());
        }
        if self.result.is_some() {
            return Ok(PHASE_COMPLETE.to_owned());
        }
        if self.left.is_none() {
            let bytes = std::mem::take(&mut self.left_bytes);
            let side = import_for_diff(&bytes)?;
            self.left = Some(side);
            return Ok(PHASE_PARSING.to_owned());
        }
        if self.right.is_none() {
            let bytes = std::mem::take(&mut self.right_bytes);
            let side = import_for_diff(&bytes)?;
            self.total_blocks = self
                .left
                .as_ref()
                .map_or(0, |left| left.blocks)
                .saturating_add(side.blocks);
            self.right = Some(side);
            return Ok(PHASE_PARSING.to_owned());
        }
        let (Some(left), Some(right)) = (self.left.as_ref(), self.right.as_ref()) else {
            return Err("diff sides are not both parsed".to_owned());
        };
        let progress = self.job.step(
            DiffSides {
                left: &left.document,
                right: &right.document,
                left_digests: Some(&left.digests),
                right_digests: Some(&right.digests),
            },
            budget.max(1) as usize,
        );
        match progress {
            Progress::Working { done, .. } => {
                self.projected = done;
                Ok(PHASE_WORKING.to_owned())
            }
            Progress::Cancelled => {
                self.cancelled = true;
                Ok(PHASE_CANCELLED.to_owned())
            }
            Progress::Complete => {
                self.projected = u64::from(self.total_blocks);
                let diff = self
                    .job
                    .take()
                    .ok_or_else(|| "the completed diff produced no sidecar".to_owned())?;
                self.result = Some(
                    diff.to_json()
                        .map_err(|error| format!("serialize diff: {error}"))?,
                );
                self.diff = Some(diff);
                Ok(PHASE_COMPLETE.to_owned())
            }
        }
    }
}

fn import_for_diff(bytes: &[u8]) -> Result<Side, String> {
    if let Some(refusal) = crate::docs::wasm::viewer_admission_error(bytes) {
        return Err(refusal);
    }
    let registry = builtin_registry_with_limits(viewer_limits(), viewer_text_limits());
    let imported = registry
        .import(
            DetectionRequest {
                bytes,
                selection: FormatSelection::Auto,
                file_name_hint: None,
                mime_hint: None,
            },
            true,
        )
        .map_err(|error| format!("import version: {error}"))?;
    let digests = imported
        .resources
        .as_map()
        .iter()
        .map(|(part, bytes)| {
            let mut hasher = crate::docs::diff::hash::ContentHasher::new();
            hasher.write(bytes);
            (part.clone(), hasher.finish())
        })
        .collect();
    let blocks = count_projectable_blocks(&imported.document);
    Ok(Side {
        document: imported.document,
        digests,
        blocks,
    })
}

fn count_projectable_blocks(document: &Document) -> u32 {
    let mut total = count_blocks(document.body());
    let definitions = document.definitions();
    for (_, header) in definitions.headers.iter() {
        total = total.saturating_add(count_blocks(&header.blocks));
    }
    for (_, footer) in definitions.footers.iter() {
        total = total.saturating_add(count_blocks(&footer.blocks));
    }
    for (_, note) in definitions
        .footnotes
        .iter()
        .chain(definitions.endnotes.iter())
    {
        total = total.saturating_add(count_blocks(&note.blocks));
    }
    for (_, comment) in definitions.comments.iter() {
        total = total.saturating_add(count_blocks(&comment.blocks));
    }
    total
}

fn count_blocks(blocks: &[BlockNode]) -> u32 {
    let mut total = 0u32;
    for block in blocks {
        total = total.saturating_add(1);
        match block {
            BlockNode::Table(table) => {
                for row in &table.rows {
                    total = total.saturating_add(1);
                    for cell in &row.cells {
                        total = total
                            .saturating_add(1)
                            .saturating_add(count_blocks(&cell.blocks));
                    }
                }
            }
            BlockNode::Sdt(sdt) => total = total.saturating_add(count_blocks(&sdt.blocks)),
            BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
        }
    }
    total
}

const VERBATIM_TEXT_BYTES: usize = crate::docs::diff::job::EXCERPT_BYTES;

#[derive(Clone, Debug)]
pub(crate) struct ComparisonEdit {
    pub(crate) node: NodeId,
    pub(crate) start: u32,
    end: u32,
    marked: Option<RevisionKind>,
    removed: Option<String>,
}

fn unapplied(loss: &mut BTreeSet<&'static str>, key: &'static str) -> Option<ComparisonEdit> {
    loss.insert(key);
    None
}

const fn family_loss_key(family: DiffFamily) -> &'static str {
    match family {
        DiffFamily::Block => "block",
        DiffFamily::Text => "text",
        DiffFamily::Formatting => "formatting",
        DiffFamily::Style => "style",
        DiffFamily::Table => "table",
        DiffFamily::Object => "object",
        DiffFamily::Section => "section",
        DiffFamily::Definition => "definition",
        DiffFamily::Resource => "resource",
        DiffFamily::Comment => "comment",
        DiffFamily::Review => "review",
        DiffFamily::Metadata => "metadata",
    }
}

fn inline_plain_len(inline: &InlineNode) -> u32 {
    let mut text = String::new();
    append_node_plain_text(
        std::slice::from_ref(inline),
        ReviewProjection::FinalWithMarkup,
        &mut text,
    );
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}

fn plain_offset_to_anchor_offset(
    notes: &NoteAnchorLengths,
    inlines: &[InlineNode],
    target: u32,
) -> Option<u32> {
    let mut plain = 0_u32;
    let mut anchor = 0_u32;
    for inline in inlines {
        if plain == target {
            return Some(anchor);
        }
        let plain_len = inline_plain_len(inline);
        let anchor_len = inline_anchor_len(notes, inline);
        if target < plain.saturating_add(plain_len) {
            let inner = target - plain;
            return match inline {
                InlineNode::Run(_) | InlineNode::Symbol(_) if plain_len == anchor_len => {
                    Some(anchor.saturating_add(inner))
                }
                InlineNode::Hyperlink(link) => {
                    plain_offset_to_anchor_offset(notes, &link.inlines, inner)
                        .map(|within| anchor.saturating_add(within))
                }
                InlineNode::Sdt(sdt) => plain_offset_to_anchor_offset(notes, &sdt.inlines, inner)
                    .map(|within| anchor.saturating_add(within)),
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    plain_offset_to_anchor_offset(notes, &revision.inlines, inner)
                        .map(|within| anchor.saturating_add(within))
                }
                _ => None,
            };
        }
        plain = plain.saturating_add(plain_len);
        anchor = anchor.saturating_add(anchor_len);
    }
    (plain == target).then_some(anchor)
}

fn verbatim_removed_text(change: &DiffChange) -> Option<String> {
    let text = change.left_text.as_ref()?;
    let left = change.left.as_ref()?;
    let span = usize::try_from(left.end.saturating_sub(left.start)).unwrap_or(usize::MAX);
    (text.len() == span && span <= VERBATIM_TEXT_BYTES).then(|| text.clone())
}

fn removed_text(change: &DiffChange, left: Option<&Document>) -> Option<String> {
    let Some(document) = left else {
        return verbatim_removed_text(change);
    };
    let anchor = change.left.as_ref()?;
    let text = block_text(block_at_path(document, &anchor.story, &anchor.path)?)?;
    text.get(anchor.start as usize..anchor.end as usize)
        .filter(|removed| !removed.is_empty())
        .map(str::to_owned)
}

pub(crate) fn classify_change(
    document: &Document,
    notes: &NoteAnchorLengths,
    change: &DiffChange,
    left: Option<&Document>,
    loss: &mut BTreeSet<&'static str>,
) -> Option<ComparisonEdit> {
    let marked = match (change.family, change.kind) {
        (DiffFamily::Text, DiffKind::Insertion) | (DiffFamily::Block, DiffKind::Insertion) => {
            Some(RevisionKind::Insertion)
        }
        (DiffFamily::Block, DiffKind::MoveTo) => Some(RevisionKind::MoveTo),
        (DiffFamily::Text, DiffKind::Deletion) => None,
        (DiffFamily::Block, DiffKind::Deletion) => return unapplied(loss, "blockDeletion"),
        (_, DiffKind::MoveFrom) => return unapplied(loss, "trackedMove"),
        (family, _) => return unapplied(loss, family_loss_key(family)),
    };

    let Some(right) = change.right.as_ref() else {
        return unapplied(loss, "unresolvedAnchor");
    };
    if right.story != Story::Body {
        return unapplied(loss, "otherStory");
    }
    let Some(block) = block_at_path(document, &right.story, &right.path) else {
        return unapplied(loss, "unresolvedAnchor");
    };
    let BlockNode::Paragraph(paragraph) = block else {
        return unapplied(loss, "nonParagraphBlock");
    };
    let plain = block_text(block).unwrap_or_default();

    let (plain_start, plain_end) = if change.family == DiffFamily::Block {
        (0, u32::try_from(plain.len()).unwrap_or(u32::MAX))
    } else {
        (right.start, right.end)
    };
    if plain_start > plain_end || plain_end as usize > plain.len() {
        return unapplied(loss, "unresolvedAnchor");
    }
    let Some(start) = plain_offset_to_anchor_offset(notes, &paragraph.inlines, plain_start) else {
        return unapplied(loss, "offsetSpace");
    };
    let end = if plain_end == plain_start {
        start
    } else {
        match plain_offset_to_anchor_offset(notes, &paragraph.inlines, plain_end) {
            Some(end) => end,
            None => return unapplied(loss, "offsetSpace"),
        }
    };

    let removed = removed_text(change, left);
    if removed.is_none() && change.left_text.is_some() {
        loss.insert("truncatedText");
    }
    let marked = match marked {
        Some(kind) if end > start => Some(kind),
        Some(_) => {
            loss.insert("insertionNotText");
            None
        }
        None => None,
    };
    if marked.is_none() && removed.is_none() {
        return None;
    }
    Some(ComparisonEdit {
        node: paragraph.id,
        start,
        end,
        marked,
        removed,
    })
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = contentDigest)]
    #[must_use]
    pub fn content_digest(&self) -> String {
        content_digest_hex(&self.document)
    }

    #[wasm_bindgen(js_name = applyDiffAsRevisions)]
    pub fn apply_diff_as_revisions(
        &mut self,
        sidecar: &str,
        author: &str,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.apply_diff_as_revisions_inner(sidecar, author, date)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn apply_diff_as_revisions_inner(
        &mut self,
        sidecar: &str,
        author: &str,
        date: Option<String>,
    ) -> Result<EditResult, String> {
        let diff: VersionDiff = serde_json::from_str(sidecar).map_err(|error| {
            crate::docs::edit::refusal::marked(
                "compare.sidecar-unreadable",
                &format!("This comparison could not be read ({error})."),
            )
        })?;
        if diff.schema != DIFF_SCHEMA {
            return Err(crate::docs::edit::refusal::marked(
                "compare.schema-unsupported",
                &format!(
                    "This comparison was made by a different version of the editor (format {}; this one reads {DIFF_SCHEMA}).",
                    diff.schema
                ),
            ));
        }
        validate_authored_revision_author(Some(author))?;
        let mut existing = Vec::new();
        collect_review_revision_ids_all(&self.document, &mut existing);
        let mut existing_formats = Vec::new();
        collect_review_format_ids_all(&self.document, &mut existing_formats);
        let existing_paragraphs = collect_paragraph_revisions_all(&self.document);
        if !existing.is_empty() || !existing_formats.is_empty() || !existing_paragraphs.is_empty() {
            return Err(refused!(
                "compare.document-has-revisions",
                "This document already has tracked changes. Accept or reject them first — \
                 a comparison records its own tracked changes, and merging the two would \
                 decide someone else's suggestions for them."
            )
            .to_string());
        }

        let notes = NoteAnchorLengths::of(&self.document);
        let mut loss: BTreeSet<&'static str> = BTreeSet::new();
        if !diff.complete {
            loss.insert("incompleteComparison");
        }
        let mut edits: Vec<ComparisonEdit> = Vec::new();
        for change in &diff.changes {
            if let Some(edit) = classify_change(&self.document, &notes, change, None, &mut loss) {
                edits.push(edit);
            }
        }
        let caret = edits.first().map_or_else(
            || Pos::new(self.document.id(), 0),
            |edit| Pos::new(edit.node, edit.start),
        );
        let operation =
            match self.comparison_review_operation(&notes, edits, author, &date, &mut loss)? {
                Some(operation) => operation,
                None => {
                    return Ok(EditResult {
                        node: caret.node.to_string(),
                        offset: caret.offset,
                        revision: self.revision,
                        page_count: self.page_count(),
                        dirty: Vec::new(),
                        paste_loss: loss.into_iter().map(str::to_owned).collect(),
                        placed_object: String::new(),
                        anchor: None,
                    });
                }
            };
        let mut result = self.apply_action_caret_as(vec![operation], caret, HistoryKind::Review)?;
        result.paste_loss = loss.into_iter().map(str::to_owned).collect();
        Ok(result)
    }

    pub(crate) fn comparison_review_operation(
        &mut self,
        notes: &NoteAnchorLengths,
        edits: Vec<ComparisonEdit>,
        author: &str,
        date: &Option<String>,
        loss: &mut BTreeSet<&'static str>,
    ) -> Result<Option<crate::docs::edit::Operation>, String> {
        let mut by_node: BTreeMap<NodeId, Vec<ComparisonEdit>> = BTreeMap::new();
        for edit in edits {
            by_node.entry(edit.node).or_default().push(edit);
        }
        let mut planned: Vec<(Vec<ComparisonEdit>, Vec<BlockNode>)> = Vec::new();
        {
            let by_id = ParagraphIndex::build(&self.document);
            for (node, mut group) in by_node {
                let Some(paragraph) = by_id.paragraph(node) else {
                    loss.insert("unresolvedAnchor");
                    continue;
                };
                group.sort_by_key(|edit| std::cmp::Reverse(edit.start));
                planned.push((group, vec![BlockNode::Paragraph(paragraph.clone())]));
            }
        }
        let mut bodies: Vec<Vec<BlockNode>> = Vec::new();
        for (group, mut body) in planned {
            for edit in group {
                self.apply_comparison_edit(notes, &mut body, &edit, author, date, loss)?;
            }
            bodies.push(body);
        }

        Ok(update_review_operation_across(&self.document, &bodies, None).ok())
    }

    fn apply_comparison_edit(
        &mut self,
        notes: &NoteAnchorLengths,
        body: &mut [BlockNode],
        edit: &ComparisonEdit,
        author: &str,
        date: &Option<String>,
        loss: &mut BTreeSet<&'static str>,
    ) -> Result<(), String> {
        if let Some(code) = crate::docs::review::lower::record_compared_change(
            &mut crate::docs::review::ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            notes,
            body,
            edit.node,
            edit.start,
            edit.end,
            edit.marked,
            edit.removed.clone(),
            author,
            date,
        )? {
            loss.insert(code);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_and_compare(older: &[u8], live: &[u8]) -> (crate::docs::wasm::WasmDocument, String) {
        let document = crate::docs::wasm::open_document(live).expect("the live document opens");
        let sidecar = diff_versions_inner(older, live).expect("both sides open");
        (document, sidecar)
    }

    fn original_text(document: &crate::docs::wasm::WasmDocument) -> String {
        let mut text = String::new();
        for block in document.document.body() {
            if let BlockNode::Paragraph(paragraph) = block {
                append_node_plain_text(&paragraph.inlines, ReviewProjection::Original, &mut text);
            }
        }
        text
    }

    #[test]
    fn a_diff_offset_is_translated_into_the_review_offset_space() {
        let run = |id: u128, text: &str| {
            InlineNode::Run(Run {
                id: crate::docs::model::NodeId::new(id).expect("a non-zero id"),
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })
        };
        let tab = InlineNode::Tab(crate::docs::model::v1::Tab {
            id: crate::docs::model::NodeId::new(2).expect("a non-zero id"),
        });
        let notes = NoteAnchorLengths::default();
        let tabbed = vec![run(1, "ab"), tab, run(3, "cd")];
        assert_eq!(
            crate::docs::wasm::inlines_anchor_len(&notes, &tabbed),
            5,
            "a tab is one position in the anchor space, as in plain text"
        );
        for offset in 0..=5 {
            assert_eq!(
                plain_offset_to_anchor_offset(&notes, &tabbed, offset),
                Some(offset),
                "a tab maps straight through"
            );
        }
        let inlines = vec![
            run(1, "ab"),
            InlineNode::NoBreakHyphen(crate::docs::model::v1::NoBreakHyphen {
                id: crate::docs::model::NodeId::new(4).expect("a non-zero id"),
            }),
            run(3, "cd"),
        ];
        let mut plain = String::new();
        append_node_plain_text(&inlines, ReviewProjection::FinalWithMarkup, &mut plain);
        assert_eq!(
            plain, "abcd",
            "the precondition: the hyphen is no byte of plain text"
        );
        assert_eq!(
            crate::docs::wasm::inlines_anchor_len(&notes, &inlines),
            7,
            "and three of the anchor space, so the two spaces really do differ here"
        );

        for (diff_offset, review_offset) in [(0, 0), (2, 2), (3, 6), (4, 7)] {
            assert_eq!(
                plain_offset_to_anchor_offset(&notes, &inlines, diff_offset),
                Some(review_offset),
                "plain offset {diff_offset} is review offset {review_offset}"
            );
        }
    }

    #[test]
    fn a_truncated_removal_is_reported_rather_than_invented() {
        let common = "the quick brown fox jumps over the lazy dog ".repeat(8);
        let removed = "x".repeat(300);
        let older = format!("alpha\n{common}{removed}").into_bytes();
        let live = format!("alpha\n{common}").into_bytes();
        let (mut document, sidecar) = open_and_compare(&older, &live);
        let parsed: serde_json::Value = serde_json::from_str(&sidecar).expect("valid JSON");
        let changes = parsed["changes"].as_array().expect("an array");
        assert!(
            changes.iter().any(|change| {
                change["family"] == "text"
                    && change["leftText"]
                        .as_str()
                        .is_some_and(|text| text.ends_with('\u{2026}'))
            }),
            "the precondition: the comparison really did truncate the removed text, \
             so this guard can fail: {changes:?}"
        );

        let result = document
            .apply_diff_as_revisions_inner(&sidecar, "Compared document", None)
            .expect("the comparison is applied as far as it can be");
        let listed = document.list_revisions();
        assert!(
            !listed.contains('\u{2026}'),
            "no tracked change carries the excerpt's ellipsis, i.e. nothing was \
             invented: {listed}"
        );
        let rejected = original_text(&document);
        assert!(
            !rejected.contains('\u{2026}'),
            "nor would rejecting every change write it into the document: {rejected}"
        );
        assert!(
            result.paste_loss().contains(&"truncatedText".to_owned()),
            "and the removal that could not be applied is reported: {:?}",
            result.paste_loss()
        );
    }
}
