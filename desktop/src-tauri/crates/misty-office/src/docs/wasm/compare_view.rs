use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::docs::diff::identity::content_digest_hex;
use crate::docs::diff::projection::{block_at_path, insertion_point_at_path};
use crate::docs::diff::record::{DiffChange, DiffFamily, DiffKind, Story};
use crate::docs::edit::Operation;
use crate::docs::edit::Pos;
use crate::docs::edit::refused;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, InlineNode, Paragraph, ParagraphProperties, Revision, RevisionKind,
    RunProperties, StyleId, StyleKind,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::diff::{WasmVersionDiff, classify_change};
use crate::docs::wasm::{
    HistoryKind, NoteAnchorLengths, WasmDocument, to_js, validate_authored_revision_author,
};

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct ComparisonView {
    revision: u32,
    restored: u32,
    anchors: BTreeMap<String, String>,
    placed: BTreeMap<String, String>,
    order: Vec<String>,
    unmarked: Vec<&'static str>,
}

struct Restore {
    container: Option<NodeId>,
    index: u32,
    order: usize,
    change: String,
    block: BlockNode,
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = showComparison)]
    pub fn show_comparison(
        &mut self,
        comparison: &WasmVersionDiff,
        author: &str,
        date: Option<String>,
    ) -> Result<String, JsValue> {
        self.show_comparison_inner(comparison, author, date)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn show_comparison_inner(
        &mut self,
        comparison: &WasmVersionDiff,
        author: &str,
        date: Option<String>,
    ) -> Result<String, String> {
        let Some((left, right, diff)) = comparison.finished() else {
            return Err(refused!(
                "compare.view-unfinished",
                "The comparison has not finished, so there is nothing to show yet."
            )
            .to_owned());
        };
        validate_authored_revision_author(Some(author))?;
        if content_digest_hex(&self.document) != content_digest_hex(right) {
            return Err(refused!(
                "compare.view-mismatch",
                "This document is not the newer side of the comparison, so its changes \
                 cannot be shown on it."
            )
            .to_owned());
        }

        let notes = NoteAnchorLengths::of(&self.document);
        let mut loss: BTreeSet<&'static str> = BTreeSet::new();
        if !diff.complete {
            loss.insert("incompleteComparison");
        }
        let mut view = ComparisonView::default();
        let mut edits = Vec::new();
        let mut restores: Vec<Restore> = Vec::new();
        let styles = StyleNames::of(left, &self.document);
        for (order, change) in diff.changes.iter().enumerate() {
            if let Some(anchor) = change.right.as_ref()
                && anchor.story == Story::Body
                && let Some(BlockNode::Paragraph(paragraph)) =
                    block_at_path(&self.document, &anchor.story, &anchor.path)
            {
                view.anchors
                    .insert(change.id.clone(), paragraph.id.to_string());
            }
            let kind = match (change.family, change.kind) {
                (_, DiffKind::MoveFrom) => RevisionKind::MoveFrom,
                (DiffFamily::Block, DiffKind::Deletion) => RevisionKind::Deletion,
                _ => {
                    if let Some(edit) =
                        classify_change(&self.document, &notes, change, Some(left), &mut loss)
                    {
                        edits.push(edit);
                    }
                    continue;
                }
            };
            match self.plan_restore(left, &styles, change, kind, author, &date, &mut loss)? {
                Some((container, index, block)) => restores.push(Restore {
                    container,
                    index,
                    order,
                    change: change.id.clone(),
                    block,
                }),
                None => continue,
            }
        }

        let caret = edits.first().map_or_else(
            || Pos::new(self.document.id(), 0),
            |edit| Pos::new(edit.node, edit.start),
        );
        let mut ops: Vec<Operation> = Vec::new();
        if let Some(operation) =
            self.comparison_review_operation(&notes, edits, author, &date, &mut loss)?
        {
            ops.push(operation);
        }
        restores.sort_by(|a, b| {
            (a.container, std::cmp::Reverse(a.index), a.order).cmp(&(
                b.container,
                std::cmp::Reverse(b.index),
                b.order,
            ))
        });
        let mut pending: Option<(Option<NodeId>, u32, Vec<BlockNode>)> = None;
        for restore in restores {
            if let BlockNode::Paragraph(paragraph) = &restore.block {
                view.placed.insert(restore.change, paragraph.id.to_string());
            }
            view.restored = view.restored.saturating_add(1);
            match pending.as_mut() {
                Some((container, index, blocks))
                    if *container == restore.container && *index == restore.index =>
                {
                    blocks.push(restore.block);
                }
                _ => {
                    if let Some((container, index, blocks)) = pending.take() {
                        ops.push(Operation::InsertBlocks {
                            container,
                            index,
                            blocks,
                        });
                    }
                    pending = Some((restore.container, restore.index, vec![restore.block]));
                }
            }
        }
        if let Some((container, index, blocks)) = pending {
            ops.push(Operation::InsertBlocks {
                container,
                index,
                blocks,
            });
        }

        if !ops.is_empty() {
            self.apply_action_caret_as(ops, caret, HistoryKind::Review)?;
        }
        view.revision = self.revision;
        view.unmarked = loss.into_iter().collect();
        let named: BTreeSet<&str> = view
            .anchors
            .values()
            .chain(view.placed.values())
            .map(String::as_str)
            .collect();
        let mut order = Vec::new();
        paragraphs_in_order(self.document.body(), &named, &mut order);
        view.order = order;
        serde_json::to_string(&view).map_err(|error| format!("serialize view: {error}"))
    }

    #[allow(clippy::too_many_arguments)]
    fn plan_restore(
        &mut self,
        left: &Document,
        styles: &StyleNames,
        change: &DiffChange,
        kind: RevisionKind,
        author: &str,
        date: &Option<String>,
        loss: &mut BTreeSet<&'static str>,
    ) -> Result<Option<(Option<NodeId>, u32, BlockNode)>, String> {
        let (Some(source), Some(place)) = (change.left.as_ref(), change.place.as_ref()) else {
            loss.insert(if kind == RevisionKind::MoveFrom {
                "trackedMove"
            } else {
                "blockDeletion"
            });
            return Ok(None);
        };
        if place.story != Story::Body || source.story != Story::Body {
            loss.insert("otherStory");
            return Ok(None);
        }
        let Some(BlockNode::Paragraph(paragraph)) =
            block_at_path(left, &source.story, &source.path)
        else {
            loss.insert("blockDeletion");
            return Ok(None);
        };
        let Some(point) = insertion_point_at_path(&self.document, &place.story, &place.path) else {
            loss.insert("unresolvedAnchor");
            return Ok(None);
        };
        let mut objects = false;
        let inlines = self.restored_inlines(&paragraph.inlines, styles, &mut objects)?;
        if objects {
            loss.insert("removedObject");
        }
        if inlines.is_empty() {
            return Ok(None);
        }
        let revision = Revision {
            id: self.fresh_node_id()?,
            kind,
            author: Some(author.to_owned()),
            date: date.clone(),
            revision_id: Some(self.revision_ids.allocate()?),
            editor_group: None,
            inlines,
        };
        let mut properties: ParagraphProperties = (*paragraph.properties).clone();
        properties.style_ref = properties.style_ref.and_then(|id| styles.map(id));
        properties.numbering = None;
        properties.prop_change = None;
        properties.mark_revision = None;
        let block = BlockNode::Paragraph(Paragraph {
            id: self.fresh_node_id()?,
            properties: properties.into(),
            inlines: vec![InlineNode::Revision(Box::new(revision))],
        });
        Ok(Some((point.container, point.index, block)))
    }

    fn restored_inlines(
        &mut self,
        inlines: &[InlineNode],
        styles: &StyleNames,
        objects: &mut bool,
    ) -> Result<Vec<InlineNode>, String> {
        let mut out = Vec::new();
        for inline in inlines {
            match inline {
                InlineNode::Run(run) => {
                    let mut run = run.clone();
                    run.id = self.fresh_node_id()?;
                    let mut properties: RunProperties = (*run.properties).clone();
                    properties.style_ref = properties.style_ref.and_then(|id| styles.map(id));
                    properties.prop_change = None;
                    run.properties = properties.into();
                    out.push(InlineNode::Run(run));
                }
                InlineNode::Tab(tab) => {
                    let mut tab = tab.clone();
                    tab.id = self.fresh_node_id()?;
                    out.push(InlineNode::Tab(tab));
                }
                InlineNode::Break(item) => {
                    let mut item = item.clone();
                    item.id = self.fresh_node_id()?;
                    out.push(InlineNode::Break(item));
                }
                InlineNode::Hyperlink(link) => {
                    out.extend(self.restored_inlines(&link.inlines, styles, objects)?);
                }
                InlineNode::Sdt(sdt) => {
                    out.extend(self.restored_inlines(&sdt.inlines, styles, objects)?);
                }
                InlineNode::Revision(revision) => {
                    out.extend(self.restored_inlines(&revision.inlines, styles, objects)?);
                }
                InlineNode::BookmarkStart(_)
                | InlineNode::BookmarkEnd(_)
                | InlineNode::CommentRangeStart(_)
                | InlineNode::CommentRangeEnd(_)
                | InlineNode::FieldRangeStart(_)
                | InlineNode::FieldRangeEnd(_)
                | InlineNode::MoveRangeStart(_)
                | InlineNode::MoveRangeEnd(_) => {}
                _ => *objects = true,
            }
        }
        Ok(out)
    }

    fn fresh_node_id(&mut self) -> Result<NodeId, String> {
        self.edit_ids
            .next_id()
            .map_err(|_| "id space exhausted".to_owned())
    }
}

fn paragraphs_in_order(blocks: &[BlockNode], named: &BTreeSet<&str>, out: &mut Vec<String>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let id = paragraph.id.to_string();
                if named.contains(id.as_str()) {
                    out.push(id);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        paragraphs_in_order(&cell.blocks, named, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => paragraphs_in_order(&sdt.blocks, named, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

struct StyleNames {
    to_newer: BTreeMap<StyleId, StyleId>,
}

impl StyleNames {
    fn of(older: &Document, newer: &Document) -> Self {
        let mut by_name: Vec<(StyleKind, &str, StyleId)> = Vec::new();
        for (id, style) in newer.definitions().styles.iter() {
            if let Some(name) = style.name.as_deref() {
                by_name.push((style.kind, name, *id));
            }
        }
        let mut to_newer = BTreeMap::new();
        for (id, style) in older.definitions().styles.iter() {
            let Some(name) = style.name.as_deref() else {
                continue;
            };
            if let Some((_, _, newer_id)) = by_name
                .iter()
                .find(|(kind, candidate, _)| *kind == style.kind && *candidate == name)
            {
                to_newer.insert(*id, *newer_id);
            }
        }
        Self { to_newer }
    }

    fn map(&self, older: StyleId) -> Option<StyleId> {
        self.to_newer.get(&older).copied()
    }
}
