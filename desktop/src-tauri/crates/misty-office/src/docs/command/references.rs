// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::references::{
    BUILT_IN_CAPTION_LABELS, CAPTION_STYLE_NAME, CaptionNumberFormat, CaptionPosition, CaptionSpec,
    REFERENCE_BOOKMARK_PREFIX, ReferenceTo, above_below, caption_paragraph, caption_style,
    reference_field,
};
use crate::docs::edit::refused;
use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{
    EditError, Operation, Pos, Surface, surface_of, visit_paragraphs_all_surfaces,
};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Bookmark, BookmarkId, DefinitionMap, Document, FieldKind, InlineNode, Paragraph,
    Run, RunProperties, StyleId, StyleKind, contained_inlines, contained_inlines_mut,
    inline_block_stories, node_plain_text,
};

pub trait LayoutFacts {
    fn heading_level(&self, paragraph: &Paragraph) -> Option<u8>;

    fn page_label(&self, node: NodeId) -> Option<String>;

    fn whole_pagination(&self) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub operations: Vec<Operation>,
    pub caret: Pos,
}

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

fn display_text(paragraph: &Paragraph) -> String {
    node_plain_text(&paragraph.inlines)
        .trim()
        .replace('\t', " ")
}

#[must_use]
pub fn paragraph_style_named(document: &Document, name: &str) -> Option<StyleId> {
    if name.is_empty() {
        return None;
    }
    document
        .definitions()
        .styles
        .iter()
        .find(|(_, style)| {
            style.kind == StyleKind::Paragraph && style.name.as_deref() == Some(name)
        })
        .map(|(id, _)| *id)
}

mod contents;
pub use contents::*;

#[derive(Clone, Debug)]
pub struct CaptionRecord {
    pub node: NodeId,
    pub order: usize,
    pub label: String,
    pub number: u32,
    pub cached_number: String,
    pub format: CaptionNumberFormat,
    pub text: String,
    pub inlines: Vec<InlineNode>,
}

#[derive(Clone, Debug)]
pub struct TargetRecord {
    pub node: NodeId,
    pub order: usize,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScanRequest<'a> {
    pub interest: &'a [NodeId],
    pub keep_inlines: bool,
}

#[derive(Debug, Default)]
pub struct ReferenceScan {
    pub captions: Vec<CaptionRecord>,
    pub headings: Vec<(u8, NodeId, String)>,
    interest: Vec<InterestRecord>,
    paragraphs: usize,
}

#[derive(Debug)]
pub struct InterestRecord {
    pub node: NodeId,
    pub order: usize,
    pub chapters: [u32; 9],
    pub length: u32,
    pub after_sequence: Option<u32>,
    pub reference_bookmarks: Vec<(BookmarkId, u32, u32)>,
}

impl ReferenceScan {
    #[must_use]
    pub fn caption_labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = BUILT_IN_CAPTION_LABELS
            .iter()
            .map(|label| (*label).to_owned())
            .collect();
        for caption in &self.captions {
            if !labels.iter().any(|known| known == &caption.label) {
                labels.push(caption.label.clone());
            }
        }
        labels.sort();
        labels.dedup();
        labels
    }

    #[must_use]
    pub fn found(&self, node: NodeId) -> Option<&InterestRecord> {
        self.interest.iter().find(|record| record.node == node)
    }

    fn order(&self, node: NodeId) -> usize {
        self.found(node)
            .map_or(self.paragraphs, |record| record.order)
    }

    fn chapter_ordinal(&self, node: NodeId, level: u8) -> u32 {
        let index = usize::from(level.clamp(1, 9)) - 1;
        self.found(node)
            .map_or(0, |record| record.chapters[index])
            .max(1)
    }

    #[must_use]
    pub fn reference_bookmark(&self, node: NodeId, start: u32, end: u32) -> Option<BookmarkId> {
        self.found(node).and_then(|record| {
            record
                .reference_bookmarks
                .iter()
                .find(|(_, from, to)| *from == start && *to == end)
                .map(|(bookmark, _, _)| *bookmark)
        })
    }
}

fn sequence_restart_level(instruction: &str) -> Option<u8> {
    let tokens: Vec<&str> = instruction.split_whitespace().collect();
    let index = tokens.iter().position(|token| *token == "\\s")?;
    tokens.get(index + 1)?.parse::<u8>().ok()
}

fn sequence_format(instruction: &str) -> CaptionNumberFormat {
    let tokens: Vec<&str> = instruction.split_whitespace().collect();
    let Some(index) = tokens.iter().position(|token| *token == "\\*") else {
        return CaptionNumberFormat::Arabic;
    };
    match tokens.get(index + 1).copied().unwrap_or("") {
        "ROMAN" => CaptionNumberFormat::UpperRoman,
        "roman" => CaptionNumberFormat::LowerRoman,
        "ALPHABETIC" => CaptionNumberFormat::UpperLetter,
        "alphabetic" => CaptionNumberFormat::LowerLetter,
        _ => CaptionNumberFormat::Arabic,
    }
}

fn sequence_cached_number(inlines: &[InlineNode]) -> String {
    fn find(inlines: &[InlineNode]) -> Option<String> {
        for inline in inlines {
            if let InlineNode::Field(field) = inline
                && matches!(field.kind, FieldKind::Seq { .. })
            {
                return Some(node_plain_text(&field.inlines));
            }
            if let Some(nested) = contained_inlines(inline)
                && let Some(found) = find(nested)
            {
                return Some(found);
            }
        }
        None
    }
    find(inlines).unwrap_or_default()
}

fn sequence_of(inlines: &[InlineNode]) -> Option<(String, String)> {
    for inline in inlines {
        if let InlineNode::Field(field) = inline
            && let FieldKind::Seq { name } = &field.kind
        {
            return Some((name.clone(), field.instruction.clone()));
        }
        if let Some(nested) = contained_inlines(inline)
            && let Some(found) = sequence_of(nested)
        {
            return Some(found);
        }
    }
    None
}

fn paragraph_offsets(
    paragraph: &Paragraph,
    bookmarks: &DefinitionMap<BookmarkId, Bookmark>,
) -> (u32, Option<u32>, Vec<(BookmarkId, u32, u32)>) {
    struct Walk<'a> {
        bookmarks: &'a DefinitionMap<BookmarkId, Bookmark>,
        offset: u32,
        after_sequence: Option<u32>,
        open: Vec<(BookmarkId, u32)>,
        extents: Vec<(BookmarkId, u32, u32)>,
    }

    impl Walk<'_> {
        fn inlines(&mut self, inlines: &[InlineNode]) {
            for inline in inlines {
                let own_len = node_plain_text(core::slice::from_ref(inline)).len() as u32;
                match inline {
                    InlineNode::BookmarkStart(marker) => {
                        if self
                            .bookmarks
                            .get(&marker.bookmark)
                            .is_some_and(|b| b.name.starts_with(REFERENCE_BOOKMARK_PREFIX))
                        {
                            self.open.push((marker.bookmark, self.offset));
                        }
                    }
                    InlineNode::BookmarkEnd(marker) => {
                        if let Some(position) = self
                            .open
                            .iter()
                            .position(|(bookmark, _)| *bookmark == marker.bookmark)
                        {
                            let (bookmark, start) = self.open.remove(position);
                            self.extents.push((bookmark, start, self.offset));
                        }
                    }
                    _ => {}
                }
                let sequence = matches!(inline,
                    InlineNode::Field(field) if matches!(field.kind, FieldKind::Seq { .. }));
                if sequence && self.after_sequence.is_none() {
                    self.after_sequence = Some(self.offset.saturating_add(own_len));
                    self.offset = self.offset.saturating_add(own_len);
                    continue;
                }
                match contained_inlines(inline) {
                    Some(_)
                        if matches!(inline, InlineNode::Field(field)
                            if field.form.is_some()) =>
                    {
                        self.offset = self.offset.saturating_add(own_len);
                    }
                    Some(nested) => self.inlines(nested),
                    None => self.offset = self.offset.saturating_add(own_len),
                }
            }
        }
    }

    let mut walk = Walk {
        bookmarks,
        offset: 0,
        after_sequence: None,
        open: Vec::new(),
        extents: Vec::new(),
    };
    walk.inlines(&paragraph.inlines);
    let length = walk.offset;
    for (bookmark, start) in std::mem::take(&mut walk.open) {
        walk.extents.push((bookmark, start, length));
    }
    (length, walk.after_sequence, walk.extents)
}

#[must_use]
pub fn renumbered(
    inlines: &[InlineNode],
    number: &str,
    ids: MintId<'_>,
) -> Option<Vec<InlineNode>> {
    fn rewrite(inlines: &mut [InlineNode], number: &str, ids: MintId<'_>) -> Option<bool> {
        for inline in inlines {
            if let InlineNode::Field(field) = inline
                && matches!(field.kind, FieldKind::Seq { .. })
            {
                if node_plain_text(&field.inlines) == number {
                    return Some(false);
                }
                let first = match field.inlines.first() {
                    Some(InlineNode::Run(run)) => Some((run.id, run.properties.clone())),
                    _ => None,
                };
                let (id, properties) = match first {
                    Some(pair) => pair,
                    None => (ids()?, RunProperties::default().into()),
                };
                field.inlines = vec![InlineNode::Run(Run {
                    id,
                    properties,
                    text: number.to_owned(),
                })];
                return Some(true);
            }
            if let Some(nested) = contained_inlines_mut(inline)
                && let Some(changed) = rewrite(nested, number, ids)
            {
                return Some(changed);
            }
        }
        None
    }

    let mut out = inlines.to_vec();
    match rewrite(&mut out, number, ids) {
        Some(true) => Some(out),
        Some(false) | None => None,
    }
}

#[must_use]
pub fn caption_target_refusal(document: &Document, target: NodeId) -> Option<&'static str> {
    match surface_of(document, target) {
        Some(Surface::Body) => None,
        Some(_) => Some(
            "a caption can only be inserted in the document body, not in a header, footer or note",
        ),
        None => Some("the caption's target is not in the document"),
    }
}

#[must_use]
pub fn locate_block(document: &Document, node: NodeId) -> Option<(Option<NodeId>, usize)> {
    fn search(
        blocks: &[BlockNode],
        container: Option<NodeId>,
        node: NodeId,
    ) -> Option<(Option<NodeId>, usize)> {
        for (index, block) in blocks.iter().enumerate() {
            let named = match block {
                BlockNode::Paragraph(paragraph) => {
                    paragraph.id == node || inlines_hold(&paragraph.inlines, node)
                }
                BlockNode::Table(table) => table.id == node,
                BlockNode::Sdt(sdt) => sdt.id == node,
                BlockNode::AltChunk(chunk) => chunk.id == node,
            };
            if named {
                return Some((container, index));
            }
        }
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            if let Some(found) = search(&cell.blocks, Some(cell.id), node) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = search(&sdt.blocks, Some(sdt.id), node) {
                        return Some(found);
                    }
                }
                BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
            }
        }
        None
    }
    search(document.body(), None, node)
}

fn inlines_hold(inlines: &[InlineNode], id: NodeId) -> bool {
    if inlines.iter().any(|inline| inline.id() == id) {
        return true;
    }
    for inline in inlines {
        if let Some(nested) = contained_inlines(inline)
            && inlines_hold(nested, id)
        {
            return true;
        }
    }
    let mut found = false;
    inline_block_stories(inlines, &mut |blocks| {
        found = found || blocks_hold(blocks, id);
    });
    found
}

fn blocks_hold(blocks: &[BlockNode], id: NodeId) -> bool {
    blocks.iter().any(|block| match block {
        BlockNode::Paragraph(paragraph) => {
            paragraph.id == id || inlines_hold(&paragraph.inlines, id)
        }
        BlockNode::Table(table) => {
            table.id == id
                || table.rows.iter().any(|row| {
                    row.cells
                        .iter()
                        .any(|cell| cell.id == id || blocks_hold(&cell.blocks, id))
                })
        }
        BlockNode::Sdt(sdt) => sdt.id == id || blocks_hold(&sdt.blocks, id),
        BlockNode::AltChunk(chunk) => chunk.id == id,
    })
}

#[must_use]
pub fn scan(
    document: &Document,
    facts: &impl LayoutFacts,
    request: ScanRequest<'_>,
) -> ReferenceScan {
    let bookmarks = &document.definitions().bookmarks;
    let mut scan = ReferenceScan::default();
    let mut counters: Vec<(String, u32, Option<u8>)> = Vec::new();
    let mut chapters = [0u32; 9];
    let mut order = 0usize;
    visit_paragraphs_all_surfaces(document, &mut |paragraph| {
        if let Some(level) = facts.heading_level(paragraph) {
            let index = usize::from(level.clamp(1, 9)) - 1;
            chapters[index] = chapters[index].saturating_add(1);
            for deeper in chapters.iter_mut().skip(index + 1) {
                *deeper = 0;
            }
            for (_, count, restart) in &mut counters {
                if *restart == Some(level) {
                    *count = 0;
                }
            }
            let trimmed = display_text(paragraph);
            if !trimmed.is_empty() {
                scan.headings.push((level, paragraph.id, trimmed));
            }
        }
        if request.interest.contains(&paragraph.id) {
            let (length, after_sequence, reference_bookmarks) =
                paragraph_offsets(paragraph, bookmarks);
            scan.interest.push(InterestRecord {
                node: paragraph.id,
                order,
                chapters,
                length,
                after_sequence,
                reference_bookmarks,
            });
        }
        if let Some((label, instruction)) = sequence_of(&paragraph.inlines) {
            let restart = sequence_restart_level(&instruction);
            let entry = if let Some(index) = counters.iter().position(|(name, _, _)| *name == label)
            {
                &mut counters[index]
            } else {
                counters.push((label.clone(), 0, restart));
                counters.last_mut().expect("just pushed")
            };
            entry.1 = entry.1.saturating_add(1);
            scan.captions.push(CaptionRecord {
                node: paragraph.id,
                order,
                label,
                number: entry.1,
                cached_number: sequence_cached_number(&paragraph.inlines),
                format: sequence_format(&instruction),
                text: display_text(paragraph),
                inlines: if request.keep_inlines {
                    paragraph.inlines.clone()
                } else {
                    Vec::new()
                },
            });
        }
        order += 1;
    });
    scan.paragraphs = order;
    scan
}

#[must_use]
pub fn bookmark_targets(document: &Document) -> Vec<TargetRecord> {
    fn collect(
        inlines: &[InlineNode],
        bookmarks: &DefinitionMap<BookmarkId, Bookmark>,
        node: NodeId,
        order: usize,
        rows: &mut Vec<TargetRecord>,
    ) {
        for inline in inlines {
            if let InlineNode::BookmarkStart(marker) = inline
                && let Some(bookmark) = bookmarks.get(&marker.bookmark)
                && !bookmark.name.starts_with('_')
            {
                rows.push(TargetRecord {
                    node,
                    order,
                    text: bookmark.name.clone(),
                });
            }
            if let Some(nested) = contained_inlines(inline) {
                collect(nested, bookmarks, node, order, rows);
            }
        }
    }

    let mut rows = Vec::new();
    let bookmarks = &document.definitions().bookmarks;
    let mut order = 0usize;
    visit_paragraphs_all_surfaces(document, &mut |paragraph| {
        collect(
            &paragraph.inlines,
            bookmarks,
            paragraph.id,
            order,
            &mut rows,
        );
        order += 1;
    });
    rows
}

#[must_use]
pub fn note_targets(document: &Document, footnotes: bool) -> Vec<TargetRecord> {
    let definitions = document.definitions();
    let notes = if footnotes {
        &definitions.footnotes
    } else {
        &definitions.endnotes
    };
    notes
        .iter()
        .enumerate()
        .filter_map(|(order, (_, note))| {
            let first = note.blocks.iter().find_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            })?;
            Some(TargetRecord {
                node: first.id,
                order,
                text: display_text(first),
            })
        })
        .collect()
}

fn paragraph_text_of(document: &Document, node: NodeId) -> Option<String> {
    let mut found = None;
    visit_paragraphs_all_surfaces(document, &mut |paragraph| {
        if paragraph.id == node && found.is_none() {
            found = Some(display_text(paragraph));
        }
    });
    found
}

fn fresh_reference_bookmark_name(document: &Document) -> String {
    let highest = document
        .definitions()
        .bookmarks
        .iter()
        .filter_map(|(_, bookmark)| {
            bookmark
                .name
                .strip_prefix(REFERENCE_BOOKMARK_PREFIX)
                .and_then(|digits| digits.parse::<u64>().ok())
        })
        .max()
        .unwrap_or(100_000_000);
    format!("{REFERENCE_BOOKMARK_PREFIX}{}", highest + 1)
}

pub fn insert_caption(
    document: &Document,
    facts: &impl LayoutFacts,
    target: NodeId,
    spec: CaptionSpec,
    ids: MintId<'_>,
) -> Result<Placed, String> {
    if spec.label.trim().is_empty() {
        return Err(refused!(
            "caption.label-required",
            "Choose a caption label, such as Figure or Table."
        )
        .to_owned());
    }
    if let Some(chapter) = spec.chapter
        && !(1..=9).contains(&chapter.heading_level)
    {
        return Err(refused!(
            "caption.chapter-level-out-of-range",
            "A chapter heading level has to be between 1 and 9."
        )
        .to_owned());
    }
    let spec = CaptionSpec {
        label: spec.label.trim().to_owned(),
        ..spec
    };
    let label = spec.label.as_str();
    if let Some(refusal) = caption_target_refusal(document, target) {
        return Err(refusal.to_owned());
    }
    let scan = scan(
        document,
        facts,
        ScanRequest {
            interest: &[target],
            keep_inlines: true,
        },
    );
    let (container, index) = locate_block(document, target).ok_or_else(|| {
        refused!(
            "caption.body-only",
            "A caption attaches to something in the document body, not in a header, footer or \
             note."
        )
        .to_owned()
    })?;

    let target_order = scan.order(target);
    let insert_after = spec.position == CaptionPosition::Below;
    let precedes = |caption: &CaptionRecord| {
        if insert_after {
            caption.order <= target_order
        } else {
            caption.order < target_order
        }
    };
    let number = 1 + scan
        .captions
        .iter()
        .filter(|caption| caption.label == label && precedes(caption))
        .count() as u32;
    let chapter_number = spec
        .chapter
        .map(|chapter| {
            scan.chapter_ordinal(target, chapter.heading_level)
                .to_string()
        })
        .unwrap_or_default();

    let mut operations = Vec::new();
    let style = match paragraph_style_named(document, CAPTION_STYLE_NAME) {
        Some(existing) => Some(existing),
        None => {
            let id = StyleId::new(next(ids)?);
            let default = document
                .definitions()
                .styles
                .iter()
                .find(|(_, style)| style.is_default)
                .map(|(id, _)| *id);
            operations.push(Operation::SetStyleDefinition {
                id,
                style: Some(Box::new(caption_style(default))),
            });
            Some(id)
        }
    };

    let paragraph_id = next(ids)?;
    let paragraph = caption_paragraph(
        paragraph_id,
        style,
        &spec,
        &spec.number_format.render(number),
        &chapter_number,
        &mut || ids().ok_or(EditError::IdExhausted),
    )
    .map_err(|error| format!("{error:?}"))?;
    let insert_index = if insert_after { index + 1 } else { index };
    operations.push(Operation::InsertBlocks {
        container,
        index: insert_index as u32,
        blocks: vec![BlockNode::Paragraph(paragraph)],
    });

    let mut running = number;
    for caption in &scan.captions {
        if caption.label != label || precedes(caption) {
            continue;
        }
        running += 1;
        let rendered = caption.format.render(running);
        if let Some(inlines) = renumbered(&caption.inlines, &rendered, ids) {
            operations.push(Operation::SetInlines {
                node: caption.node,
                inlines,
            });
        }
    }
    Ok(Placed {
        operations,
        caret: Pos::new(paragraph_id, 0),
    })
}

pub fn update_caption_numbers(
    document: &Document,
    facts: &impl LayoutFacts,
    ids: MintId<'_>,
) -> Result<Placed, String> {
    let scan = scan(
        document,
        facts,
        ScanRequest {
            interest: &[],
            keep_inlines: true,
        },
    );
    let mut operations = Vec::new();
    for caption in &scan.captions {
        let correct = caption.format.render(caption.number);
        if let Some(inlines) = renumbered(&caption.inlines, &correct, ids) {
            operations.push(Operation::SetInlines {
                node: caption.node,
                inlines,
            });
        }
    }
    let Some(first) = scan.captions.first().map(|caption| caption.node) else {
        return Err(
            refused!("caption.none", "This document has no captions to update.").to_owned(),
        );
    };
    if operations.is_empty() {
        return Err("every caption already shows the right number".to_owned());
    }
    Ok(Placed {
        operations,
        caret: Pos::new(first, 0),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn insert_cross_reference(
    document: &Document,
    facts: &impl LayoutFacts,
    caret: Pos,
    target: NodeId,
    to: ReferenceTo,
    hyperlink: bool,
    include_above_below: bool,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let missing = || {
        refused!(
            "crossref.target-missing",
            "The thing this cross-reference points at is no longer in the document."
        )
        .to_owned()
    };
    let scan = scan(
        document,
        facts,
        ScanRequest {
            interest: &[target, caret.node],
            keep_inlines: false,
        },
    );
    let offsets = scan.found(target).ok_or_else(missing)?;
    let length = offsets.length;
    let after_sequence = offsets.after_sequence;
    let text = paragraph_text_of(document, target).ok_or_else(missing)?;

    let (start, end) = match (to, after_sequence) {
        (ReferenceTo::LabelAndNumber, Some(boundary)) => (0, boundary),
        (ReferenceTo::CaptionTextOnly, Some(boundary)) => (boundary, length),
        _ => (0, length),
    };
    let result_text_from_range = || {
        text.get(start as usize..end as usize)
            .unwrap_or(&text)
            .trim()
            .replace('\t', " ")
    };

    let mut operations = Vec::new();
    let (bookmark_name, bookmark_id) = match scan.reference_bookmark(target, start, end) {
        Some(existing) => (
            document
                .definitions()
                .bookmarks
                .get(&existing)
                .map(|bookmark| bookmark.name.clone())
                .unwrap_or_default(),
            Some(existing),
        ),
        None => (fresh_reference_bookmark_name(document), None),
    };
    if bookmark_id.is_none() {
        let bookmark = BookmarkId::new(next(ids)?);
        let start_id = next(ids)?;
        let end_id = next(ids)?;
        operations.push(Operation::CreateBookmark {
            bookmark,
            name: bookmark_name.clone(),
            start: Pos::new(target, start),
            start_id,
            end: Pos::new(target, end),
            end_id,
        });
    }

    let result_text = match to {
        ReferenceTo::PageNumber => facts.page_label(target),
        ReferenceTo::AboveBelow => {
            Some(above_below(scan.order(target), scan.order(caret.node)).to_owned())
        }
        _ => Some(result_text_from_range()),
    }
    .unwrap_or_default();

    let field_id = next(ids)?;
    let result_id = next(ids)?;
    let field = reference_field(
        field_id,
        result_id,
        to,
        &bookmark_name,
        hyperlink,
        &result_text,
    )
    .map_err(|error| format!("{error:?}"))?;
    operations.push(Operation::InsertField {
        at: caret,
        field: Box::new(field),
    });

    if include_above_below && to != ReferenceTo::AboveBelow {
        let word = above_below(scan.order(target), scan.order(caret.node));
        let space_field = next(ids)?;
        let space_result = next(ids)?;
        let above = reference_field(
            space_field,
            space_result,
            ReferenceTo::AboveBelow,
            &bookmark_name,
            hyperlink,
            word,
        )
        .map_err(|error| format!("{error:?}"))?;
        let after_reference = caret.offset.saturating_add(result_text.len() as u32);
        operations.push(Operation::InsertText {
            at: Pos::new(caret.node, after_reference),
            text: " ".to_owned(),
        });
        operations.push(Operation::InsertField {
            at: Pos::new(caret.node, after_reference.saturating_add(1)),
            field: Box::new(above),
        });
    }
    Ok(operations)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn toc_levels_are_read_out_of_the_instruction() {
        assert_eq!(toc_levels_of(r#" TOC \o "1-5" \h "#), 5);
        assert_eq!(toc_levels_of(r#" TOC \o "1-99" \h "#), MAX_TOC_LEVEL);
        assert_eq!(toc_levels_of(" TOC \\h "), DEFAULT_TOC_LEVEL);
        assert_eq!(toc_levels_of(""), DEFAULT_TOC_LEVEL);
        assert_eq!(toc_level(0), DEFAULT_TOC_LEVEL);
        assert_eq!(toc_level(40), MAX_TOC_LEVEL);
    }
}
