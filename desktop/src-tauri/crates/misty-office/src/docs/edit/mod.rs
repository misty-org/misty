// SPDX-License-Identifier: Apache-2.0

// Exported macros live at the top of the crate; this keeps it beside the rest of editing.
pub use crate::refused;

use crate::docs::model::NodeId;
use serde::{Deserialize, Serialize};

use crate::docs::model::v1::DocumentProtection;
use crate::docs::model::v1::FieldUpdateState;
use crate::docs::model::v1::FormFieldKind;
use crate::docs::model::v1::LineNumbering;
use crate::docs::model::v1::NoteProperties;
use crate::docs::model::v1::PageBorders;
use crate::docs::model::v1::PageNumbering;
use crate::docs::model::v1::PageVerticalAlignment;
use crate::docs::model::v1::PaginatedField;
use crate::docs::model::v1::SectionBoundary;
use crate::docs::model::v1::TextBoxBodyProperties;
use crate::docs::model::v1::Watermark;
use crate::docs::model::v1::{AbstractNumbering, AbstractNumberingId};
use crate::docs::model::v1::{
    BlockNode, Color, Comment, CommentId, CoreProperties, DefinitionMap, Document, DrawingAnchor,
    Extent, FontName, FontRef, GridColumn, GroupTransform, HighlightColor, Hyperlink,
    HyperlinkTarget, InlineNode, PageMargins, PageOrientation, PageSize, Paragraph,
    ParagraphProperties, ReviewProjection, RgbColor, Run, RunProperties, SectionColumns, SectionId,
    Style, StyleId, Table, TableCell, TableCellProperties, TableProperties, TableRow,
    UnderlineStyle, VerticalAlignment,
};
use crate::docs::model::v1::{Bookmark, BookmarkEnd, BookmarkId, BookmarkStart};
use crate::docs::model::v1::{Chart, ChartId};
use crate::docs::model::v1::{CropRect, MAX_DESCR_BYTES};
use crate::docs::model::v1::{Field, FieldKind};
use crate::docs::model::v1::{FieldRange, FieldRangeId};
use crate::docs::model::v1::{Fill, GroupChild, GroupPicture, GroupShape, ShapeStroke};
use crate::docs::model::v1::{HeaderFooter, HeaderFooterId, HeaderFooterKind, HeaderFooterRef};
use crate::docs::model::v1::{MediaId, MediaReference};
use crate::docs::model::v1::{Note, NoteId, NoteKind, NoteReference};
use crate::docs::model::v1::{NumberingInstance, NumberingInstanceId};
use crate::docs::model::v1::{ObjectLocks, ObjectName};
use std::cell::Cell;
use std::collections::HashMap;
use std::collections::HashSet;

pub mod character;
pub mod references;
pub use character::CharacterFormatDelta;

pub mod clone;

pub mod breaks;

pub mod refusal;

pub mod table_structure;

pub mod mint;

pub mod protection;

pub mod access;

pub mod authorship;

pub use mint::{Mint, MintedIds};

mod containers;

use containers::{
    InlineDescent, InlineDescentMut, contained_inlines, contained_inlines_mut,
    find_in_group_block_stories, find_in_group_block_stories_mut, inline_descent,
    inline_descent_mut,
};

std::thread_local! {
    static DOCUMENT_SCANS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

fn note_document_scan() {
    DOCUMENT_SCANS.with(|count| count.set(count.get().saturating_add(1)));
}

#[must_use]
pub fn document_scans() -> usize {
    DOCUMENT_SCANS.with(core::cell::Cell::get)
}

pub fn reset_document_scans() {
    DOCUMENT_SCANS.with(|count| count.set(0));
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, Eq, PartialEq)]
pub struct FormatDelta {
    pub bold: Option<bool>,
    pub rtl: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub underline_color: Option<Option<RgbColor>>,
    pub underline_style: Option<Option<UnderlineStyle>>,
    pub strike: Option<bool>,
    pub color: Option<RgbColor>,
    pub highlight: Option<HighlightColor>,
    pub size_half_points: Option<u32>,
    pub vertical_alignment: Option<VerticalAlignment>,
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<Box<CharacterFormatDelta>>,
}

impl FormatDelta {
    pub fn apply_to(&self, props: &mut RunProperties) {
        if let Some(character) = &self.character {
            character.apply_to(props);
        }
        if let Some(rtl) = self.rtl {
            props.rtl = Some(rtl);
        }
        if let Some(b) = self.bold {
            props.bold = Some(b);
        }
        if let Some(i) = self.italic {
            props.italic = Some(i);
        }
        if let Some(u) = self.underline {
            props.underline = Some(u);
        }
        if let Some(color) = self.underline_color {
            props.underline_color = color;
        }
        if let Some(style) = self.underline_style {
            props.underline_style = style;
        }
        if let Some(s) = self.strike {
            props.strike = Some(s);
        }
        if let Some(c) = self.color {
            props.color = Some(Color::Rgb(c));
        }
        if let Some(h) = self.highlight {
            props.highlight = Some(h);
        }
        if let Some(sz) = self.size_half_points {
            props.size_half_points = Some(sz);
        }
        if let Some(v) = self.vertical_alignment {
            props.vertical_alignment = Some(v);
        }
        if let Some(family) = &self.font {
            let font = FontRef::Named(FontName {
                name: family.clone(),
            });
            props.font_ref = Some(font.clone());
            props.font_ref_h_ansi = Some(font);
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pos {
    pub node: NodeId,
    pub offset: u32,
}

impl Pos {
    #[must_use]
    pub const fn new(node: NodeId, offset: u32) -> Self {
        Self { node, offset }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Range {
    pub start: Pos,
    pub end: Pos,
}

#[derive(Deserialize, Serialize, Clone, Debug, Eq, PartialEq)]
pub struct ReviewParagraphState {
    pub node: NodeId,
    pub inlines: Vec<InlineNode>,
}

#[derive(Deserialize, Serialize, Clone, Debug, Eq, PartialEq)]
pub enum CommonField {
    Page,
    NumPages,
    Date {
        format: Option<String>,
        result: String,
    },
    Time {
        format: Option<String>,
        result: String,
    },
    FileName {
        result: String,
    },
    Author {
        result: String,
    },
}

impl CommonField {
    #[must_use]
    pub fn instruction(&self) -> String {
        let with_picture = |keyword: &str, format: &Option<String>| match format {
            Some(picture) => format!("{keyword} \\@ \"{picture}\""),
            None => keyword.to_owned(),
        };
        match self {
            CommonField::Page => "PAGE \\* MERGEFORMAT".to_owned(),
            CommonField::NumPages => "NUMPAGES \\* MERGEFORMAT".to_owned(),
            CommonField::Date { format, .. } => with_picture("DATE", format),
            CommonField::Time { format, .. } => with_picture("TIME", format),
            CommonField::FileName { .. } => "FILENAME \\* MERGEFORMAT".to_owned(),
            CommonField::Author { .. } => "AUTHOR \\* MERGEFORMAT".to_owned(),
        }
    }

    fn result_text(&self) -> &str {
        match self {
            CommonField::Page | CommonField::NumPages => "1",
            CommonField::Date { result, .. }
            | CommonField::Time { result, .. }
            | CommonField::FileName { result }
            | CommonField::Author { result } => result,
        }
    }

    #[must_use]
    pub fn build(&self, id: NodeId, result_id: NodeId) -> Field {
        let instruction = self.instruction();
        let kind = FieldKind::parse(&instruction);
        let text = self.result_text();
        let inlines = if text.is_empty() {
            Vec::new()
        } else {
            vec![InlineNode::Run(Run {
                id: result_id,
                properties: RunProperties::default().into(),
                text: text.to_owned(),
            })]
        };
        Field {
            id,
            instruction,
            kind,
            inlines,
            form: None,
            update: FieldUpdateState::default(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Eq, PartialEq)]
pub struct SplitProperties {
    pub leading: ParagraphProperties,
    pub trailing: ParagraphProperties,
}

#[derive(Deserialize, Serialize, Clone, Debug, Eq, PartialEq)]
pub enum Operation {
    InsertText {
        at: Pos,
        text: String,
    },
    DeleteText {
        range: Range,
    },
    SplitParagraph {
        at: Pos,
        new_id: NodeId,
        properties: Option<Box<SplitProperties>>,
    },
    JoinParagraphs {
        first: NodeId,
        second: NodeId,
        properties: Option<Box<ParagraphProperties>>,
    },
    FormatText {
        range: Range,
        delta: FormatDelta,
    },
    ClearFormatting {
        range: Range,
    },
    SetHyperlink {
        range: Range,
        id: NodeId,
        target: Option<HyperlinkTarget>,
        tooltip: Option<String>,
    },
    SetInlines {
        node: NodeId,
        inlines: Vec<InlineNode>,
    },
    SetParagraphProperties {
        node: NodeId,
        properties: Box<ParagraphProperties>,
    },
    InsertRow {
        table: NodeId,
        index: u32,
        row: Box<TableRow>,
    },
    DeleteRow {
        table: NodeId,
        index: u32,
    },
    InsertColumn {
        table: NodeId,
        index: u32,
        width: Option<i32>,
        cells: Vec<TableCell>,
    },
    DeleteColumn {
        table: NodeId,
        index: u32,
    },
    DeleteTable {
        table: NodeId,
    },
    InsertTable {
        container: Option<NodeId>,
        index: u32,
        table: Box<Table>,
    },
    InsertBlocks {
        container: Option<NodeId>,
        index: u32,
        blocks: Vec<BlockNode>,
    },
    DeleteBlocks {
        container: Option<NodeId>,
        index: u32,
        count: u32,
    },
    SetExtent {
        object: NodeId,
        extent: Option<Extent>,
    },
    SetGroupGeometry {
        object: NodeId,
        extent: Extent,
        transform: GroupTransform,
    },
    SetAnchor {
        object: NodeId,
        anchor: Box<DrawingAnchor>,
    },
    SetImageCrop {
        object: NodeId,
        crop: Option<CropRect>,
    },
    SetObjectDescr {
        object: NodeId,
        descr: Option<String>,
    },
    DeleteObject {
        object: NodeId,
    },
    InsertObjectNode {
        owner: NodeId,
        index: u32,
        node: Box<InlineNode>,
    },
    InsertInlineObject {
        at: Pos,
        node: Box<InlineNode>,
    },
    RemoveInlineObject {
        object: NodeId,
    },
    SetTableCellProperties {
        cell: NodeId,
        properties: Box<TableCellProperties>,
    },
    SetTableProperties {
        table: NodeId,
        properties: Box<TableProperties>,
    },
    ReplaceTable {
        table: NodeId,
        replacement: Box<Table>,
    },
    SetCoreProperties {
        properties: Box<CoreProperties>,
    },
    UpdateReviewState {
        paragraphs: Vec<ReviewParagraphState>,
        comments: Option<DefinitionMap<CommentId, Comment>>,
    },
    SetSectionGeometry {
        section: SectionId,
        page_size: PageSize,
        page_margins: PageMargins,
        orientation: Option<PageOrientation>,
        columns: SectionColumns,
    },
    SpliceSectionBoundary {
        at: Option<SectionId>,
        boundary: Option<Box<SectionBoundary>>,
    },
    SetStyleDefinition {
        id: StyleId,
        style: Option<Box<Style>>,
    },
    SetAbstractNumbering {
        id: AbstractNumberingId,
        definition: Option<Box<AbstractNumbering>>,
    },
    SetNumberingInstance {
        id: NumberingInstanceId,
        instance: Option<Box<NumberingInstance>>,
    },
    SetMediaReference {
        id: MediaId,
        reference: Option<Box<MediaReference>>,
    },
    SetChartDefinition {
        id: ChartId,
        chart: Option<Box<Chart>>,
    },
    SetDocumentProtection {
        protection: Option<DocumentProtection>,
    },
    CreateBookmark {
        bookmark: BookmarkId,
        name: String,
        start: Pos,
        start_id: NodeId,
        end: Pos,
        end_id: NodeId,
    },
    DeleteBookmark {
        bookmark: BookmarkId,
    },
    RenameBookmark {
        bookmark: BookmarkId,
        name: String,
    },
    InsertField {
        at: Pos,
        field: Box<Field>,
    },
    RemoveField {
        field: NodeId,
    },
    InsertFieldRange {
        field: FieldRangeId,
        definition: Box<FieldRange>,
        index: u32,
        blocks: Vec<BlockNode>,
    },
    RemoveFieldRange {
        field: FieldRangeId,
    },
    InsertNote {
        kind: NoteKind,
        note: NoteId,
        at: Pos,
        reference_id: NodeId,
        blocks: Vec<BlockNode>,
    },
    RemoveNote {
        kind: NoteKind,
        note: NoteId,
        reference_id: NodeId,
    },
    CreateHeaderFooterBody {
        region: RunningRegion,
        id: HeaderFooterId,
        blocks: Vec<BlockNode>,
    },
    RemoveHeaderFooterBody {
        region: RunningRegion,
        id: HeaderFooterId,
    },
    SetSectionRunningRef {
        section: SectionId,
        region: RunningRegion,
        kind: HeaderFooterKind,
        reference: Option<HeaderFooterId>,
    },
    SetSectionTitlePage {
        section: SectionId,
        title_page: Option<bool>,
    },
    SetSectionWatermark {
        section: SectionId,
        watermark: Option<Box<Watermark>>,
    },
    SetSectionLineNumbering {
        section: SectionId,
        line_numbering: LineNumbering,
    },
    SetSectionPageBorders {
        section: SectionId,
        page_borders: Box<PageBorders>,
    },
    SetNoteProperties {
        section: Option<SectionId>,
        kind: NoteKind,
        properties: Box<NoteProperties>,
    },
    SetSectionPageNumbering {
        section: SectionId,
        page_numbering: PageNumbering,
    },
    SetSectionVerticalAlignment {
        section: SectionId,
        vertical_alignment: Option<PageVerticalAlignment>,
    },
    SetEvenAndOddHeaders {
        enabled: bool,
    },
    SetShapeFill {
        shape: NodeId,
        fill: Option<Fill>,
    },
    SetShapeStroke {
        shape: NodeId,
        stroke: Option<ShapeStroke>,
    },
    SetTextBoxBody {
        object: NodeId,
        properties: TextBoxBodyProperties,
    },
    SetObjectLocks {
        object: NodeId,
        locks: ObjectLocks,
    },
    SetDocumentBackground {
        color: Option<RgbColor>,
    },
    SetMirroredMargins {
        enabled: bool,
    },
    SetDefaultTabStop {
        position_twips: i32,
    },
    RestoreDefaultTabStop {
        position_twips: Option<i32>,
    },
    SetTrackRevisions {
        enabled: bool,
    },
    SetSectionFormProtection {
        section: SectionId,
        protected: Option<bool>,
    },
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunningRegion {
    Header,
    Footer,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditError {
    NodeNotFound,
    OffsetOutOfRange,
    NotCharBoundary,
    EmptyEdit,
    CrossParagraph,
    Unsupported,
    IdExhausted,
    ValueTooLarge,
    InvalidName,
    BookmarkNotFound,
    InvalidField,
    FieldNotFound,
    FieldResult(FieldRefusal),
    SplitsFieldRange,
}

impl EditError {
    #[must_use]
    pub const fn reason(self) -> Option<&'static str> {
        match self {
            Self::FieldResult(refusal) => Some(refusal.reason()),
            Self::SplitsFieldRange => Some(refused!(
                "field.range-split",
                "That would delete one end of a table of contents or another field that \
                 spans paragraphs and leave the other end behind — select the whole field \
                 to delete it."
            )),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldRefusal {
    PageNumberIsCalculated,
    PageCountIsCalculated,
    FieldCannotBeSplit,
    PartialResultNotEditable,
}

impl FieldRefusal {
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::PageNumberIsCalculated => {
                refused!(
                    "field.page-number-calculated",
                    "The page number is calculated as the document is laid out — select \
                     the whole number and type over it to replace the field with fixed text."
                )
            }
            Self::PageCountIsCalculated => {
                refused!(
                    "field.page-count-calculated",
                    "The total page count is calculated from the document — select the \
                     whole number and type over it to replace the field with fixed text."
                )
            }
            Self::FieldCannotBeSplit => {
                refused!(
                    "field.result-cannot-split",
                    "A field's result cannot be split across two paragraphs — put the \
                     paragraph break before or after the field."
                )
            }
            Self::PartialResultNotEditable => {
                refused!(
                    "field.partial-result",
                    "Only part of a field's result is selected — select the whole field \
                     to replace it."
                )
            }
        }
    }
}

fn opaque_field_containing(inlines: &[InlineNode], offset: u32) -> Option<&Field> {
    let mut cum = 0u32;
    for inline in inlines {
        let start = cum;
        cum = start.saturating_add(inline_text_len(inline));
        if let InlineNode::Field(field) = inline
            && !field_result_is_editable(field)
            && offset > start
            && offset < cum
        {
            return Some(field);
        }
    }
    None
}

fn field_result_refusal(field: &Field) -> FieldRefusal {
    match PaginatedField::parse(&field.instruction) {
        Some(PaginatedField::PageNumber) => FieldRefusal::PageNumberIsCalculated,
        Some(PaginatedField::PageCount) => FieldRefusal::PageCountIsCalculated,
        None => FieldRefusal::PartialResultNotEditable,
    }
}

pub fn apply(doc: &mut Document, mint: Mint, op: &Operation) -> Result<Operation, EditError> {
    let mut minted = mint.ids();
    let ids: &mut dyn RunIds = &mut minted;
    match op {
        Operation::InsertText { at, text } => {
            let text = &crate::docs::model::strip_xml_forbidden(text);
            if text.is_empty() {
                return Err(EditError::EmptyEdit);
            }
            let para = doc.paragraph_mut(at.node).ok_or(EditError::NodeNotFound)?;
            if at.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            insert_text(&mut para.inlines, at.offset, text, ids)?;
            let end = Pos::new(at.node, at.offset + text.len() as u32);
            Ok(Operation::DeleteText {
                range: Range { start: *at, end },
            })
        }
        Operation::DeleteText { range } => {
            if range.start.node != range.end.node {
                return Err(EditError::CrossParagraph);
            }
            if range.end.offset <= range.start.offset {
                return Err(EditError::EmptyEdit);
            }
            let para = doc
                .paragraph_mut(range.start.node)
                .ok_or(EditError::NodeNotFound)?;
            if range.end.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            if let Some(removed) =
                delete_text(&mut para.inlines, range.start.offset, range.end.offset)?
            {
                return Ok(Operation::InsertText {
                    at: range.start,
                    text: removed,
                });
            }
            let old = para.inlines.clone();
            let mut next = old.clone();
            ensure_run_boundary(&mut next, range.end.offset, ids)?;
            ensure_run_boundary(&mut next, range.start.offset, ids)?;
            remove_covered_range(&mut next, range.start.offset, range.end.offset)?;
            coalesce_adjacent_runs(&mut next);
            para.inlines = next;
            Ok(Operation::SetInlines {
                node: range.start.node,
                inlines: old,
            })
        }
        Operation::SplitParagraph {
            at,
            new_id,
            properties,
        } => {
            let original = find_paragraph_any(doc, at.node)
                .ok_or(EditError::NodeNotFound)?
                .properties
                .clone();
            let next_style = if properties.is_some() {
                None
            } else {
                find_paragraph_any(doc, at.node).and_then(|para| {
                    if at.offset != paragraph_text_len(para) {
                        return None;
                    }
                    let current = para.properties.style_ref?;
                    let next = doc.definitions().styles.get(&current)?.next?;
                    (next != current).then_some(next)
                })
            };
            if !split_paragraph(
                blocks_owning_mut(doc, at.node)?,
                at.node,
                at.offset,
                *new_id,
                ids,
            )? {
                return Err(EditError::NodeNotFound);
            }
            match properties {
                Some(both) => {
                    if let Some(para) = doc.paragraph_mut(at.node) {
                        para.properties = both.leading.clone().into();
                    }
                    if let Some(para) = doc.paragraph_mut(*new_id) {
                        para.properties = both.trailing.clone().into();
                    }
                }
                None => {
                    if let Some(para) = doc.paragraph_mut(at.node) {
                        para.properties.mark_revision = None;
                    }
                    if let Some(next) = next_style
                        && let Some(para) = doc.paragraph_mut(*new_id)
                    {
                        para.properties.style_ref = Some(next);
                    }
                }
            }
            Ok(Operation::JoinParagraphs {
                first: at.node,
                second: *new_id,
                properties: Some(Box::new(original.get().clone())),
            })
        }
        Operation::JoinParagraphs {
            first,
            second,
            properties,
        } => {
            let first_before = find_paragraph_any(doc, *first)
                .ok_or(EditError::NodeNotFound)?
                .properties
                .clone();
            let second_before = find_paragraph_any(doc, *second)
                .ok_or(EditError::Unsupported)?
                .properties
                .clone();
            match join_paragraphs(blocks_owning_mut(doc, *first)?, *first, *second)? {
                Some(split_at) => {
                    if let Some(merged) = properties
                        && let Some(para) = doc.paragraph_mut(*first)
                    {
                        para.properties = merged.as_ref().clone().into();
                    }
                    Ok(Operation::SplitParagraph {
                        at: Pos::new(*first, split_at),
                        new_id: *second,
                        properties: Some(Box::new(SplitProperties {
                            leading: first_before.get().clone(),
                            trailing: second_before.get().clone(),
                        })),
                    })
                }
                None => Err(EditError::NodeNotFound),
            }
        }
        Operation::FormatText { range, delta } => {
            if range.start.node != range.end.node {
                return Err(EditError::CrossParagraph);
            }
            if range.end.offset <= range.start.offset {
                return Err(EditError::EmptyEdit);
            }
            let node = range.start.node;
            let para = doc.paragraph_mut(node).ok_or(EditError::NodeNotFound)?;
            if range.end.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            let old = para.inlines.clone();
            ensure_run_boundary(&mut para.inlines, range.end.offset, ids)?;
            ensure_run_boundary(&mut para.inlines, range.start.offset, ids)?;
            let covered = covered_run_paths(&para.inlines, range.start.offset, range.end.offset);
            for path in covered {
                if let Some(run) = run_at_path_mut(&mut para.inlines, &path) {
                    delta.apply_to(&mut run.properties);
                }
            }
            coalesce_adjacent_runs(&mut para.inlines);
            Ok(Operation::SetInlines { node, inlines: old })
        }
        Operation::ClearFormatting { range } => {
            if range.start.node != range.end.node {
                return Err(EditError::CrossParagraph);
            }
            if range.end.offset <= range.start.offset {
                return Err(EditError::EmptyEdit);
            }
            let node = range.start.node;
            let para = doc.paragraph_mut(node).ok_or(EditError::NodeNotFound)?;
            if range.end.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            let old = para.inlines.clone();
            reject_partial_atomic(&para.inlines, range.start.offset, range.end.offset)?;
            ensure_run_boundary(&mut para.inlines, range.end.offset, ids)?;
            ensure_run_boundary(&mut para.inlines, range.start.offset, ids)?;
            let covered = covered_run_paths(&para.inlines, range.start.offset, range.end.offset);
            if covered.is_empty() {
                return Err(EditError::Unsupported);
            }
            for path in covered {
                if let Some(run) = run_at_path_mut(&mut para.inlines, &path) {
                    run.properties = RunProperties::default().into();
                }
            }
            coalesce_adjacent_runs(&mut para.inlines);
            Ok(Operation::SetInlines { node, inlines: old })
        }
        Operation::SetHyperlink {
            range,
            id,
            target,
            tooltip,
        } => {
            if range.start.node != range.end.node {
                return Err(EditError::CrossParagraph);
            }
            if range.end.offset <= range.start.offset {
                return Err(EditError::EmptyEdit);
            }
            if !valid_hyperlink_values(target.as_ref(), tooltip.as_deref()) {
                return Err(EditError::Unsupported);
            }
            let node = range.start.node;
            let para = doc.paragraph_mut(node).ok_or(EditError::NodeNotFound)?;
            if range.end.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            let old = para.inlines.clone();

            if let Some(index) =
                exact_hyperlink_index(&para.inlines, range.start.offset, range.end.offset)
            {
                if let Some(target) = target {
                    let InlineNode::Hyperlink(link) = &mut para.inlines[index] else {
                        unreachable!("exact_hyperlink_index only returns hyperlinks");
                    };
                    link.target = target.clone();
                    link.tooltip = tooltip.clone();
                } else {
                    let InlineNode::Hyperlink(link) = para.inlines.remove(index) else {
                        unreachable!("exact_hyperlink_index only returns hyperlinks");
                    };
                    para.inlines.splice(index..index, link.inlines);
                    coalesce_adjacent_runs(&mut para.inlines);
                }
                return Ok(Operation::SetInlines { node, inlines: old });
            }

            let Some(target) = target else {
                return Err(EditError::Unsupported);
            };
            let mut next_inlines = para.inlines.clone();
            ensure_run_boundary(&mut next_inlines, range.end.offset, ids)?;
            ensure_run_boundary(&mut next_inlines, range.start.offset, ids)?;
            let covered =
                covered_top_level_indices(&next_inlines, range.start.offset, range.end.offset)?;
            if covered.is_empty()
                || covered
                    .iter()
                    .any(|index| !matches!(next_inlines[*index], InlineNode::Run(_)))
            {
                return Err(EditError::Unsupported);
            }
            let first = covered[0];
            let last = *covered.last().expect("covered is non-empty");
            let mut children: Vec<InlineNode> = next_inlines.drain(first..=last).collect();
            for child in &mut children {
                if let InlineNode::Run(run) = child {
                    run.properties.underline.get_or_insert(true);
                    run.properties.color.get_or_insert(Color::Rgb(RgbColor {
                        r: 0x05,
                        g: 0x63,
                        b: 0xc1,
                    }));
                }
            }
            next_inlines.insert(
                first,
                InlineNode::Hyperlink(Box::new(Hyperlink {
                    id: *id,
                    target: target.clone(),
                    tooltip: tooltip.clone(),
                    inlines: children,
                    history: false,
                })),
            );
            para.inlines = next_inlines;
            Ok(Operation::SetInlines { node, inlines: old })
        }
        Operation::SetInlines { node, inlines } => {
            let para = doc.paragraph_mut(*node).ok_or(EditError::NodeNotFound)?;
            if !replacement_keeps_field_ranges_whole(&para.inlines, inlines) {
                return Err(EditError::SplitsFieldRange);
            }
            let previous = std::mem::replace(&mut para.inlines, inlines.clone());
            Ok(Operation::SetInlines {
                node: *node,
                inlines: previous,
            })
        }
        Operation::SetParagraphProperties { node, properties } => {
            let para = doc.paragraph_mut(*node).ok_or(EditError::NodeNotFound)?;
            let previous = std::mem::replace(&mut para.properties, (**properties).clone().into());
            Ok(Operation::SetParagraphProperties {
                node: *node,
                properties: Box::new(previous.get().clone()),
            })
        }
        Operation::InsertRow { table, index, row } => {
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            let idx = *index as usize;
            if idx > t.rows.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            t.rows.insert(idx, (**row).clone());
            Ok(Operation::DeleteRow {
                table: *table,
                index: *index,
            })
        }
        Operation::DeleteRow { table, index } => {
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            let idx = *index as usize;
            if idx >= t.rows.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            if t.rows.len() == 1 {
                return Err(EditError::Unsupported);
            }
            let removed = t.rows.remove(idx);
            Ok(Operation::InsertRow {
                table: *table,
                index: *index,
                row: Box::new(removed),
            })
        }
        Operation::InsertColumn {
            table,
            index,
            width,
            cells,
        } => {
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            ensure_regular_table(t)?;
            let idx = *index as usize;
            if idx > t.grid.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            if cells.len() != t.rows.len() {
                return Err(EditError::Unsupported);
            }
            t.grid.insert(
                idx,
                GridColumn {
                    width_twips: *width,
                },
            );
            for (row, cell) in t.rows.iter_mut().zip(cells.iter()) {
                row.cells.insert(idx, cell.clone());
            }
            Ok(Operation::DeleteColumn {
                table: *table,
                index: *index,
            })
        }
        Operation::DeleteColumn { table, index } => {
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            ensure_regular_table(t)?;
            let idx = *index as usize;
            if idx >= t.grid.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            if t.grid.len() == 1 {
                return Err(EditError::Unsupported);
            }
            let width = t.grid.remove(idx).width_twips;
            let cells: Vec<TableCell> =
                t.rows.iter_mut().map(|row| row.cells.remove(idx)).collect();
            Ok(Operation::InsertColumn {
                table: *table,
                index: *index,
                width,
                cells,
            })
        }
        Operation::DeleteTable { table } => {
            let (container, index, removed) =
                remove_table(blocks_owning_mut(doc, *table)?, None, *table)?;
            Ok(Operation::InsertTable {
                container,
                index,
                table: Box::new(removed),
            })
        }
        Operation::InsertTable {
            container,
            index,
            table,
        } => {
            let blocks = match container {
                None => doc.body_mut(),
                Some(id) => {
                    find_container_blocks_mut(doc.body_mut(), *id).ok_or(EditError::NodeNotFound)?
                }
            };
            let idx = *index as usize;
            if idx > blocks.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            blocks.insert(idx, BlockNode::Table(Box::new((**table).clone())));
            Ok(Operation::DeleteTable { table: table.id })
        }
        Operation::InsertBlocks {
            container,
            index,
            blocks: to_insert,
        } => {
            if to_insert.is_empty() {
                return Err(EditError::EmptyEdit);
            }
            let blocks = match container {
                None => doc.body_mut(),
                Some(id) => {
                    find_container_blocks_mut(doc.body_mut(), *id).ok_or(EditError::NodeNotFound)?
                }
            };
            let idx = *index as usize;
            if idx > blocks.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            let mut inserted = Vec::new();
            push_block_field_range_markers(to_insert, &mut inserted);
            let lands_whole = inserted.is_empty()
                || (blocks_hold_whole_field_ranges(to_insert)
                    && blocks_hold_whole_field_ranges(&blocks[..idx]));
            if !lands_whole {
                return Err(EditError::SplitsFieldRange);
            }
            for (offset, block) in to_insert.iter().enumerate() {
                blocks.insert(idx + offset, block.clone());
            }
            if container.is_none() {
                for offset in 0..to_insert.len() {
                    doc.hint_body_block(idx + offset);
                }
            }
            Ok(Operation::DeleteBlocks {
                container: *container,
                index: *index,
                count: to_insert.len() as u32,
            })
        }
        Operation::DeleteBlocks {
            container,
            index,
            count,
        } => {
            let blocks = match container {
                None => doc.body_mut(),
                Some(id) => {
                    find_container_blocks_mut(doc.body_mut(), *id).ok_or(EditError::NodeNotFound)?
                }
            };
            let idx = *index as usize;
            let count = *count as usize;
            if count == 0 {
                return Err(EditError::EmptyEdit);
            }
            if idx + count > blocks.len() {
                return Err(EditError::OffsetOutOfRange);
            }
            if container.is_some() && count >= blocks.len() {
                return Err(EditError::Unsupported);
            }
            if !blocks_hold_whole_field_ranges(&blocks[idx..idx + count]) {
                return Err(EditError::SplitsFieldRange);
            }
            let removed: Vec<BlockNode> = blocks
                .splice(idx..idx + count, std::iter::empty())
                .collect();
            Ok(Operation::InsertBlocks {
                container: *container,
                index: *index,
                blocks: removed,
            })
        }
        Operation::SetExtent { object, extent } => {
            let previous =
                on_owning_surface_mut(doc, |blocks| set_object_extent(blocks, *object, *extent))
                    .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::SetExtent {
                object: *object,
                extent: previous,
            })
        }
        Operation::SetGroupGeometry {
            object,
            extent,
            transform,
        } => {
            let (previous_extent, previous_transform) = on_owning_surface_mut(doc, |blocks| {
                set_group_geometry(blocks, *object, *extent, *transform)
            })
            .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::SetGroupGeometry {
                object: *object,
                extent: previous_extent,
                transform: previous_transform,
            })
        }
        Operation::SetAnchor { object, anchor } => {
            let previous =
                on_owning_surface_mut(doc, |blocks| set_object_anchor(blocks, *object, anchor))
                    .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::SetAnchor {
                object: *object,
                anchor: Box::new(previous),
            })
        }
        Operation::SetImageCrop { object, crop } => {
            let crop = crop.map(CropRect::clamped).filter(|c| !c.is_identity());
            let previous =
                on_owning_surface_mut(doc, |blocks| set_object_crop(blocks, *object, crop))
                    .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::SetImageCrop {
                object: *object,
                crop: previous,
            })
        }
        Operation::SetObjectDescr { object, descr } => {
            if let Some(text) = descr
                && (text.is_empty() || text.len() > MAX_DESCR_BYTES)
            {
                return Err(EditError::ValueTooLarge);
            }
            let previous =
                on_owning_surface_mut(doc, |blocks| set_object_descr(blocks, *object, descr))
                    .ok_or(EditError::NodeNotFound)?;
            if let Err(_err) = doc.validate() {
                on_owning_surface_mut(doc, |blocks| set_object_descr(blocks, *object, &previous));
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetObjectDescr {
                object: *object,
                descr: previous,
            })
        }
        Operation::DeleteObject { object } => {
            let (owner, index, node) =
                on_owning_surface_mut(doc, |blocks| remove_object(blocks, *object))
                    .ok_or(EditError::NodeNotFound)?;
            if let Err(_err) = doc.validate() {
                on_owning_surface_mut(doc, |blocks| {
                    try_insert_object(blocks, owner, index, &node)
                        .ok()
                        .filter(|inserted| *inserted)
                });
                return Err(EditError::Unsupported);
            }
            Ok(Operation::InsertObjectNode {
                owner,
                index,
                node: Box::new(node),
            })
        }
        Operation::InsertObjectNode { owner, index, node } => {
            let mut failure = None;
            let inserted = on_owning_surface_mut(doc, |blocks| {
                match try_insert_object(blocks, *owner, *index, node) {
                    Ok(true) => Some(()),
                    Ok(false) => None,
                    Err(err) => {
                        failure = Some(err);
                        Some(())
                    }
                }
            });
            if let Some(err) = failure {
                return Err(err);
            }
            if inserted.is_none() {
                return Err(EditError::NodeNotFound);
            }
            Ok(Operation::DeleteObject { object: node.id() })
        }
        Operation::SetTableCellProperties { cell, properties } => {
            let c = find_cell_mut(blocks_owning_mut(doc, *cell)?, *cell)
                .ok_or(EditError::NodeNotFound)?;
            let previous = std::mem::replace(&mut c.properties, (**properties).clone());
            Ok(Operation::SetTableCellProperties {
                cell: *cell,
                properties: Box::new(previous),
            })
        }
        Operation::SetTableProperties { table, properties } => {
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            let previous = std::mem::replace(&mut t.properties, (**properties).clone());
            Ok(Operation::SetTableProperties {
                table: *table,
                properties: Box::new(previous),
            })
        }
        Operation::ReplaceTable { table, replacement } => {
            if replacement.id != *table {
                return Err(EditError::Unsupported);
            }
            let t = doc.table_mut(*table).ok_or(EditError::NodeNotFound)?;
            let previous = std::mem::replace(t, (**replacement).clone());
            Ok(Operation::ReplaceTable {
                table: *table,
                replacement: Box::new(previous),
            })
        }
        Operation::SetCoreProperties { properties } => {
            let slot = doc.properties_mut();
            let previous = std::mem::replace(&mut slot.core, (**properties).clone());
            if let Err(_err) = doc.validate() {
                doc.properties_mut().core = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetCoreProperties {
                properties: Box::new(previous),
            })
        }
        Operation::UpdateReviewState {
            paragraphs,
            comments,
        } => {
            if paragraphs.is_empty() && comments.is_none() {
                return Err(EditError::EmptyEdit);
            }
            if paragraphs.len() > 1 {
                let by_id = ParagraphIndex::build(doc);
                let mut seen: HashSet<NodeId> = HashSet::with_capacity(paragraphs.len());
                for paragraph in paragraphs {
                    if !seen.insert(paragraph.node) || by_id.paragraph(paragraph.node).is_none() {
                        return Err(EditError::NodeNotFound);
                    }
                }
            }

            if comments.is_none() {
                for replacement in paragraphs {
                    doc.validate_paragraph_inlines(replacement.node, &replacement.inlines)
                        .map_err(|_| EditError::ValueTooLarge)?;
                }
            }

            let previous_paragraphs = swap_paragraph_inlines(doc, paragraphs)?;
            let previous_comments = comments.as_ref().map(|replacement| {
                std::mem::replace(&mut doc.definitions_mut().comments, replacement.clone())
            });
            if previous_comments.is_some() && doc.validate().is_err() {
                for previous in &previous_paragraphs {
                    let paragraph = doc
                        .paragraph_mut(previous.node)
                        .expect("review paragraph was prevalidated");
                    paragraph.inlines = previous.inlines.clone();
                }
                if let Some(previous) = previous_comments {
                    doc.definitions_mut().comments = previous;
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::UpdateReviewState {
                paragraphs: previous_paragraphs,
                comments: previous_comments,
            })
        }
        Operation::SetSectionGeometry {
            section,
            page_size,
            page_margins,
            orientation,
            columns,
        } => {
            let s = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|s| s.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = (
                s.page_size,
                s.page_margins,
                s.orientation,
                s.columns.clone(),
            );
            s.page_size = *page_size;
            s.page_margins = *page_margins;
            s.orientation = *orientation;
            s.columns = columns.clone();
            if doc.validate().is_err() {
                let s = doc
                    .definitions_mut()
                    .sections
                    .iter_mut()
                    .find(|s| s.id == *section)
                    .expect("the section we just found still exists");
                (s.page_size, s.page_margins, s.orientation, s.columns) = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetSectionGeometry {
                section: *section,
                page_size: previous.0,
                page_margins: previous.1,
                orientation: previous.2,
                columns: previous.3,
            })
        }
        Operation::SpliceSectionBoundary { at, boundary } => {
            let sections = &mut doc.definitions_mut().sections;
            let position = match at {
                Some(id) => Some(
                    sections
                        .iter()
                        .position(|candidate| candidate.id == *id)
                        .ok_or(EditError::NodeNotFound)?,
                ),
                None => None,
            };
            match boundary {
                Some(boundary) => {
                    if sections.iter().any(|candidate| candidate.id == boundary.id) {
                        return Err(EditError::Unsupported);
                    }
                    let index = position.unwrap_or(sections.len());
                    sections.insert(index, (**boundary).clone());
                    if doc.validate().is_err() {
                        doc.definitions_mut().sections.remove(index);
                        return Err(EditError::Unsupported);
                    }
                    Ok(Operation::SpliceSectionBoundary {
                        at: Some(boundary.id),
                        boundary: None,
                    })
                }
                None => {
                    let index = position.ok_or(EditError::Unsupported)?;
                    let removed = sections.remove(index);
                    let follower = doc
                        .definitions()
                        .sections
                        .get(index)
                        .map(|candidate| candidate.id);
                    if doc.validate().is_err() {
                        doc.definitions_mut().sections.insert(index, removed);
                        return Err(EditError::Unsupported);
                    }
                    Ok(Operation::SpliceSectionBoundary {
                        at: follower,
                        boundary: Some(Box::new(removed)),
                    })
                }
            }
        }
        Operation::SetStyleDefinition { id, style } => {
            let styles = &mut doc.definitions_mut().styles;
            let previous = match style {
                Some(style) => styles.insert(*id, (**style).clone()),
                None => styles.remove(id),
            };
            if doc.validate().is_err() {
                let styles = &mut doc.definitions_mut().styles;
                match &previous {
                    Some(prev) => {
                        styles.insert(*id, prev.clone());
                    }
                    None => {
                        styles.remove(id);
                    }
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetStyleDefinition {
                id: *id,
                style: previous.map(Box::new),
            })
        }
        Operation::SetAbstractNumbering { id, definition } => {
            let table = &mut doc.definitions_mut().abstract_numbering;
            let previous = match definition {
                Some(definition) => table.insert(*id, (**definition).clone()),
                None => table.remove(id),
            };
            if doc.validate().is_err() {
                let table = &mut doc.definitions_mut().abstract_numbering;
                match &previous {
                    Some(prev) => {
                        table.insert(*id, prev.clone());
                    }
                    None => {
                        table.remove(id);
                    }
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetAbstractNumbering {
                id: *id,
                definition: previous.map(Box::new),
            })
        }
        Operation::SetNumberingInstance { id, instance } => {
            let table = &mut doc.definitions_mut().numbering;
            let previous = match instance {
                Some(instance) => table.insert(*id, (**instance).clone()),
                None => table.remove(id),
            };
            if doc.validate().is_err() {
                let table = &mut doc.definitions_mut().numbering;
                match &previous {
                    Some(prev) => {
                        table.insert(*id, prev.clone());
                    }
                    None => {
                        table.remove(id);
                    }
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetNumberingInstance {
                id: *id,
                instance: previous.map(Box::new),
            })
        }
        Operation::SetMediaReference { id, reference } => {
            let table = &mut doc.definitions_mut().media;
            let previous = match reference {
                Some(reference) => table.insert(*id, (**reference).clone()),
                None => table.remove(id),
            };
            if doc.validate().is_err() {
                let table = &mut doc.definitions_mut().media;
                match &previous {
                    Some(prev) => {
                        table.insert(*id, prev.clone());
                    }
                    None => {
                        table.remove(id);
                    }
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetMediaReference {
                id: *id,
                reference: previous.map(Box::new),
            })
        }
        Operation::SetChartDefinition { id, chart } => {
            let table = &mut doc.definitions_mut().charts;
            let previous = match chart {
                Some(chart) => table.insert(*id, (**chart).clone()),
                None => table.remove(id),
            };
            if doc.validate().is_err() {
                let table = &mut doc.definitions_mut().charts;
                match &previous {
                    Some(prev) => {
                        table.insert(*id, prev.clone());
                    }
                    None => {
                        table.remove(id);
                    }
                }
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetChartDefinition {
                id: *id,
                chart: previous.map(Box::new),
            })
        }
        Operation::SetDocumentProtection { protection } => {
            let slot = &mut doc.definitions_mut().settings.document_protection;
            let previous = match protection {
                Some(protection) => slot.replace(protection.clone()),
                None => slot.take(),
            };
            Ok(Operation::SetDocumentProtection {
                protection: previous,
            })
        }
        Operation::CreateBookmark {
            bookmark,
            name,
            start,
            start_id,
            end,
            end_id,
        } => {
            if !valid_bookmark_name(name) {
                return Err(EditError::InvalidName);
            }
            let bookmark_node = bookmark.node_id();
            if start_id == end_id
                || bookmark_node == *start_id
                || bookmark_node == *end_id
                || doc.definitions().bookmarks.contains_key(bookmark)
            {
                return Err(EditError::InvalidName);
            }
            if start.node == end.node && end.offset < start.offset {
                return Err(EditError::EmptyEdit);
            }
            let start_marker = InlineNode::BookmarkStart(BookmarkStart {
                id: *start_id,
                bookmark: *bookmark,
            });
            let end_marker = InlineNode::BookmarkEnd(BookmarkEnd {
                id: *end_id,
                bookmark: *bookmark,
            });
            let start_snapshot = find_paragraph_any(doc, start.node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            let end_snapshot = if end.node != start.node {
                Some(
                    find_paragraph_any(doc, end.node)
                        .ok_or(EditError::NodeNotFound)?
                        .inlines
                        .clone(),
                )
            } else {
                None
            };

            doc.definitions_mut()
                .bookmarks
                .insert(*bookmark, Bookmark { name: name.clone() });

            let insertion = insert_bookmark_pair(
                blocks_owning_mut(doc, start.node)?,
                *start,
                start_marker,
                *end,
                end_marker,
                ids,
            );
            let outcome =
                insertion.and_then(|()| doc.validate().map_err(|_| EditError::InvalidName));
            if let Err(err) = outcome {
                if let Some(para) = find_paragraph_any_mut(doc, start.node) {
                    para.inlines = start_snapshot;
                }
                if let Some(end_snapshot) = end_snapshot
                    && let Some(para) = find_paragraph_any_mut(doc, end.node)
                {
                    para.inlines = end_snapshot;
                }
                doc.definitions_mut().bookmarks.remove(bookmark);
                return Err(err);
            }
            Ok(Operation::DeleteBookmark {
                bookmark: *bookmark,
            })
        }
        Operation::DeleteBookmark { bookmark } => {
            let name = doc
                .definitions()
                .bookmarks
                .get(bookmark)
                .ok_or(EditError::BookmarkNotFound)?
                .name
                .clone();
            let (start_site, end_site) = surface_block_lists(doc)
                .into_iter()
                .find_map(|blocks| locate_bookmark_markers(blocks, *bookmark))
                .ok_or(EditError::BookmarkNotFound)?;

            let start_snapshot = find_paragraph_any(doc, start_site.node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            let end_snapshot = if end_site.node != start_site.node {
                Some(
                    find_paragraph_any(doc, end_site.node)
                        .ok_or(EditError::NodeNotFound)?
                        .inlines
                        .clone(),
                )
            } else {
                None
            };

            if let Some(para) = find_paragraph_any_mut(doc, start_site.node) {
                remove_marker_by_id(&mut para.inlines, start_site.marker);
            }
            if let Some(para) = find_paragraph_any_mut(doc, end_site.node) {
                remove_marker_by_id(&mut para.inlines, end_site.marker);
            }
            if let Some(para) = find_paragraph_any_mut(doc, start_site.node) {
                coalesce_adjacent_runs(&mut para.inlines);
            }
            if end_site.node != start_site.node
                && let Some(para) = find_paragraph_any_mut(doc, end_site.node)
            {
                coalesce_adjacent_runs(&mut para.inlines);
            }
            let removed = doc.definitions_mut().bookmarks.remove(bookmark);

            if doc.validate().is_err() {
                if let Some(para) = find_paragraph_any_mut(doc, start_site.node) {
                    para.inlines = start_snapshot;
                }
                if let Some(end_snapshot) = end_snapshot
                    && let Some(para) = find_paragraph_any_mut(doc, end_site.node)
                {
                    para.inlines = end_snapshot;
                }
                if let Some(removed) = removed {
                    doc.definitions_mut().bookmarks.insert(*bookmark, removed);
                }
                return Err(EditError::InvalidName);
            }
            Ok(Operation::CreateBookmark {
                bookmark: *bookmark,
                name,
                start: Pos::new(start_site.node, start_site.offset),
                start_id: start_site.marker,
                end: Pos::new(end_site.node, end_site.offset),
                end_id: end_site.marker,
            })
        }
        Operation::RenameBookmark { bookmark, name } => {
            if !valid_bookmark_name(name) {
                return Err(EditError::InvalidName);
            }
            let previous = doc
                .definitions()
                .bookmarks
                .get(bookmark)
                .ok_or(EditError::BookmarkNotFound)?
                .name
                .clone();
            doc.definitions_mut()
                .bookmarks
                .insert(*bookmark, Bookmark { name: name.clone() });
            Ok(Operation::RenameBookmark {
                bookmark: *bookmark,
                name: previous,
            })
        }
        Operation::InsertField { at, field } => {
            let snapshot = find_paragraph_any(doc, at.node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            let insertion = insert_field_at(
                blocks_owning_mut(doc, at.node)?,
                *at,
                (**field).clone(),
                ids,
            );
            let outcome =
                insertion.and_then(|()| doc.validate().map_err(|_| EditError::InvalidField));
            if let Err(err) = outcome {
                if let Some(para) = doc.paragraph_mut(at.node) {
                    para.inlines = snapshot;
                }
                return Err(err);
            }
            Ok(Operation::RemoveField { field: field.id })
        }
        Operation::InsertInlineObject { at, node } => {
            let snapshot = find_paragraph_any(doc, at.node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            let insertion = blocks_owning_mut(doc, at.node)
                .and_then(|blocks| insert_inline_object_at(blocks, *at, (**node).clone(), ids));
            let outcome =
                insertion.and_then(|()| doc.validate().map_err(|_| EditError::Unsupported));
            if let Err(err) = outcome {
                if let Some(para) = doc.paragraph_mut(at.node) {
                    para.inlines = snapshot;
                }
                return Err(err);
            }
            Ok(Operation::RemoveInlineObject { object: node.id() })
        }
        Operation::RemoveInlineObject { object } => {
            let (node, offset, removed) = surface_block_lists(doc)
                .into_iter()
                .find_map(|blocks| locate_inline_object(blocks, *object))
                .map(|(node, offset, removed)| (node, offset, removed.clone()))
                .ok_or(EditError::NodeNotFound)?;
            let snapshot = find_paragraph_any(doc, node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            if let Some(para) = doc.paragraph_mut(node) {
                para.inlines
                    .retain(|i| !(is_removable_inline_node(i) && i.id() == *object));
                coalesce_adjacent_runs(&mut para.inlines);
            }
            if doc.validate().is_err() {
                if let Some(para) = doc.paragraph_mut(node) {
                    para.inlines = snapshot;
                }
                return Err(EditError::Unsupported);
            }
            Ok(Operation::InsertInlineObject {
                at: Pos::new(node, offset),
                node: Box::new(removed),
            })
        }
        Operation::RemoveField { field } => {
            let (node, offset, removed) = surface_block_lists(doc)
                .into_iter()
                .find_map(|blocks| locate_field(blocks, *field))
                .ok_or(EditError::FieldNotFound)?;
            let snapshot = find_paragraph_any(doc, node)
                .ok_or(EditError::NodeNotFound)?
                .inlines
                .clone();
            if let Some(para) = doc.paragraph_mut(node) {
                remove_field_by_id(&mut para.inlines, *field);
                coalesce_adjacent_runs(&mut para.inlines);
            }
            if doc.validate().is_err() {
                if let Some(para) = doc.paragraph_mut(node) {
                    para.inlines = snapshot;
                }
                return Err(EditError::InvalidField);
            }
            Ok(Operation::InsertField {
                at: Pos::new(node, offset),
                field: Box::new(removed),
            })
        }
        Operation::InsertFieldRange {
            field,
            definition,
            index,
            blocks: to_insert,
        } => {
            if to_insert.is_empty() {
                return Err(EditError::EmptyEdit);
            }
            if doc.definitions().field_ranges.contains_key(field) {
                return Err(EditError::InvalidField);
            }
            let idx = *index as usize;
            if idx > doc.body().len() {
                return Err(EditError::OffsetOutOfRange);
            }
            doc.definitions_mut()
                .field_ranges
                .insert(*field, (**definition).clone());
            let body = doc.body_mut();
            for (offset, block) in to_insert.iter().enumerate() {
                body.insert(idx + offset, block.clone());
            }
            if doc.validate().is_err() {
                let body = doc.body_mut();
                body.splice(idx..idx + to_insert.len(), std::iter::empty());
                doc.definitions_mut().field_ranges.remove(field);
                return Err(EditError::InvalidField);
            }
            Ok(Operation::RemoveFieldRange { field: *field })
        }
        Operation::RemoveFieldRange { field } => {
            let definition = doc
                .definitions()
                .field_ranges
                .get(field)
                .ok_or(EditError::FieldNotFound)?
                .clone();
            let (first, last) = body_field_range_blocks(doc.body(), *field)?;
            let removed: Vec<BlockNode> = doc
                .body_mut()
                .splice(first..=last, std::iter::empty())
                .collect();
            let dropped = doc.definitions_mut().field_ranges.remove(field);
            if doc.validate().is_err() {
                let body = doc.body_mut();
                for (offset, block) in removed.iter().enumerate() {
                    body.insert(first + offset, block.clone());
                }
                if let Some(dropped) = dropped {
                    doc.definitions_mut().field_ranges.insert(*field, dropped);
                }
                return Err(EditError::InvalidField);
            }
            Ok(Operation::InsertFieldRange {
                field: *field,
                definition: Box::new(definition),
                index: first as u32,
                blocks: removed,
            })
        }
        Operation::SetShapeFill { shape, fill } => {
            let target = find_shape_mut(doc, *shape).ok_or(EditError::NodeNotFound)?;
            let previous = target.fill.clone();
            target.fill = fill.clone();
            Ok(Operation::SetShapeFill {
                shape: *shape,
                fill: previous,
            })
        }
        Operation::SetShapeStroke { shape, stroke } => {
            let previous = if let Some(target) = find_shape_mut(doc, *shape) {
                core::mem::replace(&mut target.stroke, *stroke)
            } else {
                on_owning_surface_mut(doc, |blocks| set_picture_border(blocks, *shape, *stroke))
                    .ok_or(EditError::NodeNotFound)?
            };
            Ok(Operation::SetShapeStroke {
                shape: *shape,
                stroke: previous,
            })
        }
        Operation::SetTextBoxBody { object, properties } => {
            let previous = on_owning_surface_mut(doc, |blocks| {
                set_text_box_body(blocks, *object, *properties)
            })
            .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::SetTextBoxBody {
                object: *object,
                properties: previous,
            })
        }
        Operation::SetObjectLocks { object, locks } => {
            if !drawing_object_exists(doc, *object) {
                return Err(EditError::NodeNotFound);
            }
            let names = &mut doc.definitions_mut().object_names;
            let mut entry: ObjectName = names.get(object).cloned().unwrap_or_default();
            let previous = core::mem::replace(&mut entry.locks, *locks);
            if entry.is_empty() {
                names.remove(object);
            } else {
                names.insert(*object, entry);
            }
            Ok(Operation::SetObjectLocks {
                object: *object,
                locks: previous,
            })
        }
        Operation::SetSectionTitlePage {
            section,
            title_page,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = boundary.title_page;
            boundary.title_page = *title_page;
            Ok(Operation::SetSectionTitlePage {
                section: *section,
                title_page: previous,
            })
        }
        Operation::SetSectionLineNumbering {
            section,
            line_numbering,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = boundary.line_numbering;
            boundary.line_numbering = *line_numbering;
            if doc.validate().is_err() {
                doc.definitions_mut()
                    .sections
                    .iter_mut()
                    .find(|candidate| candidate.id == *section)
                    .expect("the section we just found still exists")
                    .line_numbering = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetSectionLineNumbering {
                section: *section,
                line_numbering: previous,
            })
        }
        Operation::SetSectionPageBorders {
            section,
            page_borders,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = core::mem::replace(&mut boundary.page_borders, (**page_borders).clone());
            if doc.validate().is_err() {
                doc.definitions_mut()
                    .sections
                    .iter_mut()
                    .find(|candidate| candidate.id == *section)
                    .expect("the section we just found still exists")
                    .page_borders = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetSectionPageBorders {
                section: *section,
                page_borders: Box::new(previous),
            })
        }
        Operation::SetNoteProperties {
            section,
            kind,
            properties,
        } => {
            let slot = note_properties_slot(doc, *section, *kind)?;
            let previous = core::mem::replace(slot, (**properties).clone());
            if doc.validate().is_err() {
                *note_properties_slot(doc, *section, *kind)
                    .expect("the slot we just wrote still exists") = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetNoteProperties {
                section: *section,
                kind: *kind,
                properties: Box::new(previous),
            })
        }
        Operation::SetSectionPageNumbering {
            section,
            page_numbering,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = boundary.page_numbering.clone();
            boundary.page_numbering = page_numbering.clone();
            if doc.validate().is_err() {
                doc.definitions_mut()
                    .sections
                    .iter_mut()
                    .find(|candidate| candidate.id == *section)
                    .expect("the section we just found still exists")
                    .page_numbering = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetSectionPageNumbering {
                section: *section,
                page_numbering: previous,
            })
        }
        Operation::SetSectionVerticalAlignment {
            section,
            vertical_alignment,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = boundary.vertical_alignment;
            boundary.vertical_alignment = *vertical_alignment;
            Ok(Operation::SetSectionVerticalAlignment {
                section: *section,
                vertical_alignment: previous,
            })
        }
        Operation::SetSectionWatermark { section, watermark } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let previous = boundary.watermark.take();
            boundary.watermark = watermark.as_ref().map(|w| (**w).clone());
            if doc.validate().is_err() {
                doc.definitions_mut()
                    .sections
                    .iter_mut()
                    .find(|candidate| candidate.id == *section)
                    .expect("the section we just found still exists")
                    .watermark = previous;
                return Err(EditError::ValueTooLarge);
            }
            Ok(Operation::SetSectionWatermark {
                section: *section,
                watermark: previous.map(Box::new),
            })
        }
        Operation::SetEvenAndOddHeaders { enabled } => {
            let settings = &mut doc.definitions_mut().settings;
            let previous = settings.even_and_odd_headers;
            settings.even_and_odd_headers = *enabled;
            Ok(Operation::SetEvenAndOddHeaders { enabled: previous })
        }
        Operation::SetDocumentBackground { color } => {
            let previous = doc.background();
            doc.set_background(*color);
            Ok(Operation::SetDocumentBackground { color: previous })
        }
        Operation::SetMirroredMargins { enabled } => {
            let settings = &mut doc.definitions_mut().settings;
            let previous = settings.mirror_margins;
            settings.mirror_margins = *enabled;
            Ok(Operation::SetMirroredMargins { enabled: previous })
        }
        Operation::SetDefaultTabStop { position_twips } => {
            if !(1..=31_680).contains(position_twips) {
                return Err(EditError::ValueTooLarge);
            }
            let previous = doc.definitions().settings.default_tab_stop;
            doc.definitions_mut().settings.default_tab_stop = Some(*position_twips);
            Ok(Operation::RestoreDefaultTabStop {
                position_twips: previous,
            })
        }
        Operation::RestoreDefaultTabStop { position_twips } => {
            if position_twips.is_some_and(|value| !(0..=31_680).contains(&value)) {
                return Err(EditError::ValueTooLarge);
            }
            let previous = doc.definitions().settings.default_tab_stop;
            doc.definitions_mut().settings.default_tab_stop = *position_twips;
            Ok(Operation::RestoreDefaultTabStop {
                position_twips: previous,
            })
        }
        Operation::SetTrackRevisions { enabled } => {
            let settings = &mut doc.definitions_mut().settings;
            let previous = settings.track_changes;
            settings.track_changes = *enabled;
            Ok(Operation::SetTrackRevisions { enabled: previous })
        }
        Operation::SetSectionFormProtection { section, protected } => {
            let definitions = doc.definitions_mut();
            if !definitions
                .sections
                .iter()
                .any(|candidate| candidate.id == *section)
            {
                return Err(EditError::NodeNotFound);
            }
            let previous = match protected {
                Some(value) => definitions.form_protection.insert(*section, *value),
                None => definitions.form_protection.remove(section),
            };
            Ok(Operation::SetSectionFormProtection {
                section: *section,
                protected: previous,
            })
        }
        Operation::CreateHeaderFooterBody { region, id, blocks } => {
            let map = match region {
                RunningRegion::Header => &doc.definitions().headers,
                RunningRegion::Footer => &doc.definitions().footers,
            };
            if map.contains_key(id) {
                return Err(EditError::Unsupported);
            }
            let body = HeaderFooter {
                blocks: blocks.clone(),
            };
            match region {
                RunningRegion::Header => doc.definitions_mut().headers.insert(*id, body),
                RunningRegion::Footer => doc.definitions_mut().footers.insert(*id, body),
            };
            Ok(Operation::RemoveHeaderFooterBody {
                region: *region,
                id: *id,
            })
        }
        Operation::RemoveHeaderFooterBody { region, id } => {
            let removed = match region {
                RunningRegion::Header => doc.definitions_mut().headers.remove(id),
                RunningRegion::Footer => doc.definitions_mut().footers.remove(id),
            }
            .ok_or(EditError::NodeNotFound)?;
            Ok(Operation::CreateHeaderFooterBody {
                region: *region,
                id: *id,
                blocks: removed.blocks,
            })
        }
        Operation::SetSectionRunningRef {
            section,
            region,
            kind,
            reference,
        } => {
            let boundary = doc
                .definitions_mut()
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == *section)
                .ok_or(EditError::NodeNotFound)?;
            let refs = match region {
                RunningRegion::Header => &mut boundary.headers,
                RunningRegion::Footer => &mut boundary.footers,
            };
            let existing = refs.iter().position(|entry| entry.kind == *kind);
            let previous = existing.map(|index| refs[index].reference);
            match (existing, reference) {
                (Some(index), Some(id)) => refs[index].reference = *id,
                (None, Some(id)) => refs.push(HeaderFooterRef {
                    kind: *kind,
                    reference: *id,
                }),
                (Some(index), None) => {
                    refs.remove(index);
                }
                (None, None) => {}
            }
            Ok(Operation::SetSectionRunningRef {
                section: *section,
                region: *region,
                kind: *kind,
                reference: previous,
            })
        }
        Operation::InsertNote {
            kind,
            note,
            at,
            reference_id,
            blocks,
        } => {
            let already_defined = match kind {
                NoteKind::Footnote => doc.definitions().footnotes.contains_key(note),
                NoteKind::Endnote => doc.definitions().endnotes.contains_key(note),
            };
            if already_defined {
                return Err(EditError::Unsupported);
            }
            let para = doc.paragraph_mut(at.node).ok_or(EditError::NodeNotFound)?;
            if at.offset > paragraph_text_len(para) {
                return Err(EditError::OffsetOutOfRange);
            }
            let old_inlines = para.inlines.clone();
            ensure_run_boundary(&mut para.inlines, at.offset, ids)?;
            let Some(index) = top_level_insert_index(&para.inlines, at.offset) else {
                para.inlines = old_inlines;
                return Err(EditError::Unsupported);
            };
            para.inlines.insert(
                index,
                InlineNode::NoteReference(NoteReference {
                    id: *reference_id,
                    kind: *kind,
                    note: *note,
                }),
            );
            match kind {
                NoteKind::Footnote => {
                    doc.definitions_mut().footnotes.insert(
                        *note,
                        Note {
                            blocks: blocks.clone(),
                        },
                    );
                }
                NoteKind::Endnote => {
                    doc.definitions_mut().endnotes.insert(
                        *note,
                        Note {
                            blocks: blocks.clone(),
                        },
                    );
                }
            }
            if doc.validate().is_err() {
                match kind {
                    NoteKind::Footnote => {
                        doc.definitions_mut().footnotes.remove(note);
                    }
                    NoteKind::Endnote => {
                        doc.definitions_mut().endnotes.remove(note);
                    }
                }
                let para = doc
                    .paragraph_mut(at.node)
                    .expect("the paragraph we just edited still exists");
                para.inlines = old_inlines;
                return Err(EditError::Unsupported);
            }
            Ok(Operation::RemoveNote {
                kind: *kind,
                note: *note,
                reference_id: *reference_id,
            })
        }
        Operation::RemoveNote {
            kind,
            note,
            reference_id,
        } => {
            let Some((para_node, offset, old_inlines)) =
                on_owning_surface_mut(doc, |blocks| remove_note_reference(blocks, *reference_id))
            else {
                return Err(EditError::NodeNotFound);
            };
            let removed = match kind {
                NoteKind::Footnote => doc.definitions_mut().footnotes.remove(note),
                NoteKind::Endnote => doc.definitions_mut().endnotes.remove(note),
            };
            let Some(removed) = removed else {
                let para = find_paragraph_any_mut(doc, para_node)
                    .expect("the paragraph we just edited still exists");
                para.inlines = old_inlines;
                return Err(EditError::NodeNotFound);
            };
            if doc.validate().is_err() {
                match kind {
                    NoteKind::Footnote => {
                        doc.definitions_mut().footnotes.insert(*note, removed);
                    }
                    NoteKind::Endnote => {
                        doc.definitions_mut().endnotes.insert(*note, removed);
                    }
                }
                let para = find_paragraph_any_mut(doc, para_node)
                    .expect("the paragraph we just edited still exists");
                para.inlines = old_inlines;
                return Err(EditError::Unsupported);
            }
            Ok(Operation::InsertNote {
                kind: *kind,
                note: *note,
                at: Pos::new(para_node, offset),
                reference_id: *reference_id,
                blocks: removed.blocks,
            })
        }
    }
}

fn note_properties_slot(
    doc: &mut Document,
    section: Option<SectionId>,
    kind: NoteKind,
) -> Result<&mut NoteProperties, EditError> {
    let definitions = doc.definitions_mut();
    let (footnotes, endnotes) = match section {
        None => {
            let settings = &mut definitions.settings;
            (&mut settings.footnote_props, &mut settings.endnote_props)
        }
        Some(id) => {
            let boundary = definitions
                .sections
                .iter_mut()
                .find(|candidate| candidate.id == id)
                .ok_or(EditError::NodeNotFound)?;
            (&mut boundary.footnote_props, &mut boundary.endnote_props)
        }
    };
    Ok(match kind {
        NoteKind::Footnote => footnotes,
        NoteKind::Endnote => endnotes,
    })
}

fn top_level_insert_index(inlines: &[InlineNode], offset: u32) -> Option<usize> {
    let mut cum = 0u32;
    for (idx, inline) in inlines.iter().enumerate() {
        if cum == offset {
            return Some(idx);
        }
        cum += inline_text_len(inline);
    }
    (cum == offset).then_some(inlines.len())
}

fn remove_note_reference(
    blocks: &mut [BlockNode],
    reference_id: NodeId,
) -> Option<(NodeId, u32, Vec<InlineNode>)> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(para) => {
                if let Some(found) = take_note_reference(para, reference_id) {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(found) = remove_note_reference(&mut cell.blocks, reference_id) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = remove_note_reference(&mut sdt.blocks, reference_id) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn take_note_reference(
    para: &mut Paragraph,
    reference_id: NodeId,
) -> Option<(NodeId, u32, Vec<InlineNode>)> {
    let mut cum = 0u32;
    let mut target = None;
    for (idx, inline) in para.inlines.iter().enumerate() {
        if matches!(inline, InlineNode::NoteReference(reference) if reference.id == reference_id) {
            target = Some((idx, cum));
            break;
        }
        cum += inline_text_len(inline);
    }
    let (idx, offset) = target?;
    let snapshot = para.inlines.clone();
    para.inlines.remove(idx);
    coalesce_adjacent_runs(&mut para.inlines);
    Some((para.id, offset, snapshot))
}

fn remove_table(
    blocks: &mut Vec<BlockNode>,
    container: Option<NodeId>,
    table_id: NodeId,
) -> Result<(Option<NodeId>, u32, Table), EditError> {
    if let Some(i) = blocks
        .iter()
        .position(|b| matches!(b, BlockNode::Table(t) if t.id == table_id))
    {
        if container.is_some() && blocks.len() == 1 {
            return Err(EditError::Unsupported);
        }
        let BlockNode::Table(t) = blocks.remove(i) else {
            unreachable!("position matched a table");
        };
        return Ok((container, i as u32, *t));
    }
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        match remove_table(&mut cell.blocks, Some(cell.id), table_id) {
                            Ok(found) => return Ok(found),
                            Err(EditError::NodeNotFound) => {}
                            Err(e) => return Err(e),
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                let sid = sdt.id;
                match remove_table(&mut sdt.blocks, Some(sid), table_id) {
                    Ok(found) => return Ok(found),
                    Err(EditError::NodeNotFound) => {}
                    Err(e) => return Err(e),
                }
            }
            _ => {}
        }
    }
    Err(EditError::NodeNotFound)
}

fn set_object_extent(
    blocks: &mut [BlockNode],
    object: NodeId,
    extent: Option<Extent>,
) -> Option<Option<Extent>> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(prev) =
                    set_object_extent_in_inlines(&mut paragraph.inlines, object, extent)
                {
                    return Some(prev);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(prev) = set_object_extent(&mut cell.blocks, object, extent) {
                            return Some(prev);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(prev) = set_object_extent(&mut sdt.blocks, object, extent) {
                    return Some(prev);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_text_box_body(
    blocks: &mut [BlockNode],
    object: NodeId,
    properties: TextBoxBodyProperties,
) -> Option<TextBoxBodyProperties> {
    fn in_children(
        children: &mut [GroupChild],
        object: NodeId,
        properties: TextBoxBodyProperties,
    ) -> Option<TextBoxBodyProperties> {
        for child in children {
            match child {
                GroupChild::TextBox(text_box) if text_box.id == object => {
                    return Some(core::mem::replace(
                        &mut text_box.body_properties,
                        properties,
                    ));
                }
                GroupChild::Group(group) => {
                    if let Some(previous) = in_children(&mut group.children, object, properties) {
                        return Some(previous);
                    }
                }
                GroupChild::TextBox(text_box) => {
                    if let Some(previous) =
                        set_text_box_body(&mut text_box.blocks, object, properties)
                    {
                        return Some(previous);
                    }
                }
                GroupChild::Picture(_) | GroupChild::Shape(_) => {}
            }
        }
        None
    }

    fn in_inlines(
        inlines: &mut [InlineNode],
        object: NodeId,
        properties: TextBoxBodyProperties,
    ) -> Option<TextBoxBodyProperties> {
        for inline in inlines {
            if let InlineNode::TextBox(text_box) = inline
                && text_box.id == object
            {
                return Some(core::mem::replace(
                    &mut text_box.body_properties,
                    properties,
                ));
            }
            match inline_descent_mut(inline) {
                InlineDescentMut::Inlines(nested) => {
                    if let Some(previous) = in_inlines(nested, object, properties) {
                        return Some(previous);
                    }
                }
                InlineDescentMut::Blocks(blocks) => {
                    if let Some(previous) = set_text_box_body(blocks, object, properties) {
                        return Some(previous);
                    }
                }
                InlineDescentMut::Group(children) => {
                    if let Some(previous) = in_children(children, object, properties) {
                        return Some(previous);
                    }
                }
                InlineDescentMut::Leaf => {}
            }
        }
        None
    }

    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(previous) = in_inlines(&mut paragraph.inlines, object, properties) {
                    return Some(previous);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(previous) =
                            set_text_box_body(&mut cell.blocks, object, properties)
                        {
                            return Some(previous);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(previous) = set_text_box_body(&mut sdt.blocks, object, properties) {
                    return Some(previous);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_object_extent_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    extent: Option<Extent>,
) -> Option<Option<Extent>> {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.extent, extent));
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                let previous = Some(drawing.extent);
                if let Some(new) = extent {
                    drawing.extent = new;
                }
                return Some(previous);
            }
            InlineNode::TextBox(text_box) if text_box.id == object => {
                return Some(core::mem::replace(&mut text_box.extent, extent));
            }
            InlineNode::EmbeddedObject(embedded) if embedded.id == object => {
                let previous = Some(embedded.extent);
                if let Some(new) = extent {
                    embedded.extent = new;
                }
                return Some(previous);
            }
            _ => {}
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(prev) = set_object_extent_in_inlines(nested, object, extent) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(prev) = set_object_extent(blocks, object, extent) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(prev) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    set_object_extent(blocks, object, extent)
                }) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn set_group_geometry(
    blocks: &mut [BlockNode],
    object: NodeId,
    extent: Extent,
    transform: GroupTransform,
) -> Option<(Extent, GroupTransform)> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(previous) =
                    set_group_geometry_in_inlines(&mut paragraph.inlines, object, extent, transform)
                {
                    return Some(previous);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(previous) =
                            set_group_geometry(&mut cell.blocks, object, extent, transform)
                        {
                            return Some(previous);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(previous) =
                    set_group_geometry(&mut sdt.blocks, object, extent, transform)
                {
                    return Some(previous);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_group_geometry_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    extent: Extent,
    transform: GroupTransform,
) -> Option<(Extent, GroupTransform)> {
    for inline in inlines.iter_mut() {
        if let InlineNode::Group(group) = inline
            && group.id == object
        {
            let previous = (group.extent, group.transform);
            group.extent = extent;
            group.transform = transform;
            return Some(previous);
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(previous) =
                    set_group_geometry_in_inlines(nested, object, extent, transform)
                {
                    return Some(previous);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(previous) = set_group_geometry(blocks, object, extent, transform) {
                    return Some(previous);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(previous) =
                    set_group_geometry_in_children(children, object, extent, transform)
                {
                    return Some(previous);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn set_group_geometry_in_children(
    children: &mut [GroupChild],
    object: NodeId,
    extent: Extent,
    transform: GroupTransform,
) -> Option<(Extent, GroupTransform)> {
    for child in children {
        let found = match child {
            GroupChild::Group(group) => {
                if group.id == object {
                    let previous = (group.extent, group.transform);
                    group.extent = extent;
                    group.transform = transform;
                    return Some(previous);
                }
                set_group_geometry_in_children(&mut group.children, object, extent, transform)
            }
            GroupChild::TextBox(text_box) => {
                set_group_geometry(&mut text_box.blocks, object, extent, transform)
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn set_object_anchor(
    blocks: &mut [BlockNode],
    object: NodeId,
    anchor: &DrawingAnchor,
) -> Option<DrawingAnchor> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(prev) =
                    set_object_anchor_in_inlines(&mut paragraph.inlines, object, anchor)
                {
                    return Some(prev);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(prev) = set_object_anchor(&mut cell.blocks, object, anchor) {
                            return Some(prev);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(prev) = set_object_anchor(&mut sdt.blocks, object, anchor) {
                    return Some(prev);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_object_anchor_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    anchor: &DrawingAnchor,
) -> Option<DrawingAnchor> {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.anchor, anchor.clone()));
            }
            InlineNode::TextBox(text_box) if text_box.id == object => {
                return text_box.anchor.replace(anchor.clone());
            }
            InlineNode::Group(group) if group.id == object => {
                return group.anchor.replace(anchor.clone());
            }
            InlineNode::EmbeddedObject(embedded) if embedded.id == object => {
                return embedded
                    .anchor
                    .as_mut()
                    .map(|current| core::mem::replace(current, anchor.clone()));
            }
            _ => {}
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(prev) = set_object_anchor_in_inlines(nested, object, anchor) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(prev) = set_object_anchor(blocks, object, anchor) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(prev) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    set_object_anchor(blocks, object, anchor)
                }) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn set_object_crop(
    blocks: &mut [BlockNode],
    object: NodeId,
    crop: Option<CropRect>,
) -> Option<Option<CropRect>> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(prev) = set_object_crop_in_inlines(&mut paragraph.inlines, object, crop)
                {
                    return Some(prev);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(prev) = set_object_crop(&mut cell.blocks, object, crop) {
                            return Some(prev);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(prev) = set_object_crop(&mut sdt.blocks, object, crop) {
                    return Some(prev);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_picture_border(
    blocks: &mut [BlockNode],
    object: NodeId,
    border: Option<ShapeStroke>,
) -> Option<Option<ShapeStroke>> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(prev) =
                    set_picture_border_in_inlines(&mut paragraph.inlines, object, border)
                {
                    return Some(prev);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(prev) = set_picture_border(&mut cell.blocks, object, border) {
                            return Some(prev);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(prev) = set_picture_border(&mut sdt.blocks, object, border) {
                    return Some(prev);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_picture_border_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    border: Option<ShapeStroke>,
) -> Option<Option<ShapeStroke>> {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.border, border));
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.border, border));
            }
            _ => {}
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(prev) = set_picture_border_in_inlines(nested, object, border) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(prev) = set_picture_border(blocks, object, border) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(picture) = group_picture_mut(children, object) {
                    return Some(core::mem::replace(&mut picture.border, border));
                }
                if let Some(prev) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    set_picture_border(blocks, object, border)
                }) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn set_object_crop_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    crop: Option<CropRect>,
) -> Option<Option<CropRect>> {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.crop, crop));
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.crop, crop));
            }
            _ => {}
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(prev) = set_object_crop_in_inlines(nested, object, crop) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(prev) = set_object_crop(blocks, object, crop) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(picture) = group_picture_mut(children, object) {
                    return Some(core::mem::replace(&mut picture.crop, crop));
                }
                if let Some(prev) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    set_object_crop(blocks, object, crop)
                }) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn set_object_descr(
    blocks: &mut [BlockNode],
    object: NodeId,
    descr: &Option<String>,
) -> Option<Option<String>> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(prev) =
                    set_object_descr_in_inlines(&mut paragraph.inlines, object, descr)
                {
                    return Some(prev);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(prev) = set_object_descr(&mut cell.blocks, object, descr) {
                            return Some(prev);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(prev) = set_object_descr(&mut sdt.blocks, object, descr) {
                    return Some(prev);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn set_object_descr_in_inlines(
    inlines: &mut [InlineNode],
    object: NodeId,
    descr: &Option<String>,
) -> Option<Option<String>> {
    for inline in inlines.iter_mut() {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.descr, descr.clone()));
            }
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return Some(core::mem::replace(&mut drawing.descr, descr.clone()));
            }
            _ => {}
        }
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(prev) = set_object_descr_in_inlines(nested, object, descr) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(prev) = set_object_descr(blocks, object, descr) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(picture) = group_picture_mut(children, object) {
                    return Some(core::mem::replace(&mut picture.descr, descr.clone()));
                }
                if let Some(prev) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    set_object_descr(blocks, object, descr)
                }) {
                    return Some(prev);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

#[derive(Clone, Copy, Debug)]
pub struct InlineObjectPosition<'a> {
    pub paragraph: NodeId,
    pub offset: u32,
    pub node: &'a InlineNode,
}

#[must_use]
pub fn inline_object_position(
    document: &Document,
    object: NodeId,
) -> Option<InlineObjectPosition<'_>> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| locate_inline_object(blocks, object))
        .filter(|(_, _, node)| is_object_node(node))
        .map(|(paragraph, offset, node)| InlineObjectPosition {
            paragraph,
            offset,
            node,
        })
}

#[must_use]
pub fn object_descr(document: &Document, object: NodeId) -> Option<String> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| object_descr_in_blocks(blocks, object))
}

#[must_use]
pub fn picture_border(document: &Document, object: NodeId) -> Option<Option<ShapeStroke>> {
    fn in_blocks(blocks: &[BlockNode], object: NodeId) -> Option<Option<ShapeStroke>> {
        for block in blocks {
            let found = match block {
                BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, object),
                BlockNode::Table(table) => table.rows.iter().find_map(|row| {
                    row.cells
                        .iter()
                        .find_map(|cell| in_blocks(&cell.blocks, object))
                }),
                BlockNode::Sdt(sdt) => in_blocks(&sdt.blocks, object),
                BlockNode::AltChunk(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    fn in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<Option<ShapeStroke>> {
        for inline in inlines {
            match inline {
                InlineNode::Drawing(drawing) if drawing.id == object => {
                    return Some(drawing.border);
                }
                InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                    return Some(drawing.border);
                }
                _ => {}
            }
            let found = match inline_descent(inline) {
                InlineDescent::Inlines(nested) => in_inlines(nested, object),
                InlineDescent::Blocks(blocks) => in_blocks(blocks, object),
                InlineDescent::Group(children) => match group_picture(children, object) {
                    Some(picture) => return Some(picture.border),
                    None => find_in_group_block_stories(children, &mut |blocks| {
                        in_blocks(blocks, object)
                    }),
                },
                InlineDescent::Leaf => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| in_blocks(blocks, object))
}

#[must_use]
pub fn standalone_picture_media(document: &Document, object: NodeId) -> Option<MediaId> {
    fn in_blocks(blocks: &[BlockNode], object: NodeId) -> Option<MediaId> {
        blocks.iter().find_map(|block| match block {
            BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, object),
            BlockNode::Table(table) => table.rows.iter().find_map(|row| {
                row.cells
                    .iter()
                    .find_map(|cell| in_blocks(&cell.blocks, object))
            }),
            BlockNode::Sdt(sdt) => in_blocks(&sdt.blocks, object),
            BlockNode::AltChunk(_) => None,
        })
    }
    fn in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<MediaId> {
        inlines.iter().find_map(|inline| match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => Some(drawing.media),
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => Some(drawing.media),
            _ => match inline_descent(inline) {
                InlineDescent::Inlines(nested) => in_inlines(nested, object),
                InlineDescent::Blocks(blocks) => in_blocks(blocks, object),
                InlineDescent::Group(children) => {
                    find_in_group_block_stories(children, &mut |blocks| in_blocks(blocks, object))
                }
                InlineDescent::Leaf => None,
            },
        })
    }
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| in_blocks(blocks, object))
}

#[must_use]
pub fn text_box_body_properties(
    document: &Document,
    object: NodeId,
) -> Option<TextBoxBodyProperties> {
    fn in_children(children: &[GroupChild], object: NodeId) -> Option<TextBoxBodyProperties> {
        for child in children {
            match child {
                GroupChild::TextBox(text_box) if text_box.id == object => {
                    return Some(text_box.body_properties);
                }
                GroupChild::Group(group) => {
                    if let Some(found) = in_children(&group.children, object) {
                        return Some(found);
                    }
                }
                GroupChild::TextBox(text_box) => {
                    if let Some(found) = text_box_body_in_blocks(&text_box.blocks, object) {
                        return Some(found);
                    }
                }
                GroupChild::Picture(_) | GroupChild::Shape(_) => {}
            }
        }
        None
    }
    fn in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<TextBoxBodyProperties> {
        for inline in inlines {
            if let InlineNode::TextBox(text_box) = inline
                && text_box.id == object
            {
                return Some(text_box.body_properties);
            }
            let found = match inline_descent(inline) {
                InlineDescent::Inlines(nested) => in_inlines(nested, object),
                InlineDescent::Blocks(blocks) => text_box_body_in_blocks(blocks, object),
                InlineDescent::Group(children) => in_children(children, object),
                InlineDescent::Leaf => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    fn text_box_body_in_blocks(
        blocks: &[BlockNode],
        object: NodeId,
    ) -> Option<TextBoxBodyProperties> {
        for block in blocks {
            let found = match block {
                BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, object),
                BlockNode::Table(table) => table
                    .rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .find_map(|cell| text_box_body_in_blocks(&cell.blocks, object)),
                BlockNode::Sdt(sdt) => text_box_body_in_blocks(&sdt.blocks, object),
                BlockNode::AltChunk(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| text_box_body_in_blocks(blocks, object))
}

fn object_descr_in_blocks(blocks: &[BlockNode], object: NodeId) -> Option<String> {
    for block in blocks {
        let found = match block {
            BlockNode::Paragraph(paragraph) => object_descr_in_inlines(&paragraph.inlines, object),
            BlockNode::Table(table) => table.rows.iter().find_map(|row| {
                row.cells
                    .iter()
                    .find_map(|cell| object_descr_in_blocks(&cell.blocks, object))
            }),
            BlockNode::Sdt(sdt) => object_descr_in_blocks(&sdt.blocks, object),
            BlockNode::AltChunk(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn object_descr_in_inlines(inlines: &[InlineNode], object: NodeId) -> Option<String> {
    for inline in inlines {
        match inline {
            InlineNode::Drawing(drawing) if drawing.id == object => return drawing.descr.clone(),
            InlineNode::AnchoredDrawing(drawing) if drawing.id == object => {
                return drawing.descr.clone();
            }
            _ => {}
        }
        let found = match inline_descent(inline) {
            InlineDescent::Inlines(nested) => object_descr_in_inlines(nested, object),
            InlineDescent::Blocks(blocks) => object_descr_in_blocks(blocks, object),
            InlineDescent::Group(children) => match group_picture(children, object) {
                Some(picture) => return picture.descr.clone(),
                None => find_in_group_block_stories(children, &mut |blocks| {
                    object_descr_in_blocks(blocks, object)
                }),
            },
            InlineDescent::Leaf => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn group_picture(children: &[GroupChild], object: NodeId) -> Option<&GroupPicture> {
    for child in children {
        match child {
            GroupChild::Picture(picture) if picture.id == object => return Some(picture),
            GroupChild::Group(nested) => {
                if let Some(found) = group_picture(&nested.children, object) {
                    return Some(found);
                }
            }
            GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => {}
        }
    }
    None
}

fn group_picture_mut(children: &mut [GroupChild], object: NodeId) -> Option<&mut GroupPicture> {
    for child in children.iter_mut() {
        match child {
            GroupChild::Picture(picture) if picture.id == object => return Some(picture),
            GroupChild::Group(nested) => {
                if let Some(found) = group_picture_mut(&mut nested.children, object) {
                    return Some(found);
                }
            }
            GroupChild::Picture(_) | GroupChild::TextBox(_) | GroupChild::Shape(_) => {}
        }
    }
    None
}

fn is_removable_inline_node(node: &InlineNode) -> bool {
    is_object_node(node) || matches!(node, InlineNode::Break(_) | InlineNode::Tab(_))
}

fn is_object_node(node: &InlineNode) -> bool {
    matches!(
        node,
        InlineNode::Drawing(_)
            | InlineNode::AnchoredDrawing(_)
            | InlineNode::TextBox(_)
            | InlineNode::Group(_)
            | InlineNode::EmbeddedObject(_)
    )
}

fn drawing_object_exists(document: &Document, object: NodeId) -> bool {
    fn in_blocks(blocks: &[BlockNode], object: NodeId) -> bool {
        blocks.iter().any(|block| match block {
            BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, object),
            BlockNode::Table(table) => table
                .rows
                .iter()
                .any(|row| row.cells.iter().any(|cell| in_blocks(&cell.blocks, object))),
            BlockNode::Sdt(sdt) => in_blocks(&sdt.blocks, object),
            BlockNode::AltChunk(_) => false,
        })
    }
    fn in_inlines(inlines: &[InlineNode], object: NodeId) -> bool {
        inlines.iter().any(|inline| {
            (inline.id() == object && is_object_node(inline))
                || contained_inlines(inline).is_some_and(|nested| in_inlines(nested, object))
        })
    }
    surface_block_lists(document)
        .into_iter()
        .any(|blocks| in_blocks(blocks, object))
}

fn remove_object(blocks: &mut [BlockNode], object: NodeId) -> Option<(NodeId, u32, InlineNode)> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(found) =
                    remove_object_from_inlines(paragraph.id, &mut paragraph.inlines, object)
                {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(found) = remove_object(&mut cell.blocks, object) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = remove_object(&mut sdt.blocks, object) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn remove_object_from_inlines(
    owner: NodeId,
    inlines: &mut Vec<InlineNode>,
    object: NodeId,
) -> Option<(NodeId, u32, InlineNode)> {
    if let Some(index) = inlines
        .iter()
        .position(|node| node.id() == object && is_object_node(node))
    {
        let node = inlines.remove(index);
        return Some((owner, index as u32, node));
    }
    for inline in inlines.iter_mut() {
        let owner = inline.id();
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if let Some(found) = remove_object_from_inlines(owner, nested, object) {
                    return Some(found);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if let Some(found) = remove_object(blocks, object) {
                    return Some(found);
                }
            }
            InlineDescentMut::Group(children) => {
                if let Some(found) = find_in_group_block_stories_mut(children, &mut |blocks| {
                    remove_object(blocks, object)
                }) {
                    return Some(found);
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    None
}

fn try_insert_object(
    blocks: &mut [BlockNode],
    owner: NodeId,
    index: u32,
    node: &InlineNode,
) -> Result<bool, EditError> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if paragraph.id == owner {
                    insert_object_at(&mut paragraph.inlines, index, node)?;
                    return Ok(true);
                }
                if try_insert_object_in_inlines(&mut paragraph.inlines, owner, index, node)? {
                    return Ok(true);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if try_insert_object(&mut cell.blocks, owner, index, node)? {
                            return Ok(true);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if try_insert_object(&mut sdt.blocks, owner, index, node)? {
                    return Ok(true);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    Ok(false)
}

fn try_insert_object_in_inlines(
    inlines: &mut [InlineNode],
    owner: NodeId,
    index: u32,
    node: &InlineNode,
) -> Result<bool, EditError> {
    for inline in inlines.iter_mut() {
        let id = inline.id();
        match inline_descent_mut(inline) {
            InlineDescentMut::Inlines(nested) => {
                if id == owner {
                    insert_object_at(nested, index, node)?;
                    return Ok(true);
                }
                if try_insert_object_in_inlines(nested, owner, index, node)? {
                    return Ok(true);
                }
            }
            InlineDescentMut::Blocks(blocks) => {
                if try_insert_object(blocks, owner, index, node)? {
                    return Ok(true);
                }
            }
            InlineDescentMut::Group(children) => {
                let inserted =
                    find_in_group_block_stories_mut(
                        children,
                        &mut |blocks| match try_insert_object(blocks, owner, index, node) {
                            Ok(true) => Some(Ok(true)),
                            Ok(false) => None,
                            Err(error) => Some(Err(error)),
                        },
                    );
                if let Some(result) = inserted {
                    return result;
                }
            }
            InlineDescentMut::Leaf => {}
        }
    }
    Ok(false)
}

fn insert_object_at(
    inlines: &mut Vec<InlineNode>,
    index: u32,
    node: &InlineNode,
) -> Result<(), EditError> {
    let idx = index as usize;
    if idx > inlines.len() {
        return Err(EditError::OffsetOutOfRange);
    }
    inlines.insert(idx, node.clone());
    Ok(())
}

fn find_container_blocks_mut(blocks: &mut [BlockNode], id: NodeId) -> Option<&mut Vec<BlockNode>> {
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        if cell.id == id {
                            return Some(&mut cell.blocks);
                        }
                        if let Some(found) = find_container_blocks_mut(&mut cell.blocks, id) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if sdt.id == id {
                    return Some(&mut sdt.blocks);
                }
                if let Some(found) = find_container_blocks_mut(&mut sdt.blocks, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn ensure_regular_table(table: &Table) -> Result<(), EditError> {
    let cols = table.grid.len();
    if cols == 0 {
        return Err(EditError::Unsupported);
    }
    for row in &table.rows {
        if row.cells.len() != cols {
            return Err(EditError::Unsupported);
        }
        for cell in &row.cells {
            if cell.properties.grid_span.is_some_and(|s| s > 1)
                || cell.properties.vertical_merge.is_some()
            {
                return Err(EditError::Unsupported);
            }
        }
    }
    Ok(())
}

fn find_cell_mut(blocks: &mut [BlockNode], cell: NodeId) -> Option<&mut TableCell> {
    let direct = blocks.iter().any(|b| match b {
        BlockNode::Table(t) => t.rows.iter().any(|r| r.cells.iter().any(|c| c.id == cell)),
        _ => false,
    });
    if direct {
        return blocks.iter_mut().find_map(|b| match b {
            BlockNode::Table(t) => t
                .rows
                .iter_mut()
                .find_map(|r| r.cells.iter_mut().find(|c| c.id == cell)),
            _ => None,
        });
    }
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Table(t) => {
                for row in &mut t.rows {
                    for c in &mut row.cells {
                        if let Some(found) = find_cell_mut(&mut c.blocks, cell) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = find_cell_mut(&mut sdt.blocks, cell) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

#[must_use]
pub fn locate_cell(document: &Document, node: NodeId) -> Option<(NodeId, NodeId)> {
    fn walk(blocks: &[BlockNode], node: NodeId) -> Option<(NodeId, NodeId)> {
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            if block_contains(&cell.blocks, node) {
                                return Some((table.id, cell.id));
                            }
                            if let Some(found) = walk(&cell.blocks, node) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = walk(&sdt.blocks, node) {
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
        .find_map(|blocks| walk(blocks, node))
}

#[must_use]
pub fn cell_properties(document: &Document, cell: NodeId) -> Option<TableCellProperties> {
    fn walk(blocks: &[BlockNode], cell: NodeId) -> Option<TableCellProperties> {
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for c in &row.cells {
                            if c.id == cell {
                                return Some(c.properties.clone());
                            }
                            if let Some(found) = walk(&c.blocks, cell) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = walk(&sdt.blocks, cell) {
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
        .find_map(|blocks| walk(blocks, cell))
}

#[must_use]
pub fn find_table(document: &Document, table: NodeId) -> Option<&Table> {
    document.table(table)
}

#[must_use]
pub fn locate_table_row(document: &Document, node: NodeId) -> Option<(NodeId, u32, TableRow)> {
    fn walk(blocks: &[BlockNode], node: NodeId) -> Option<(NodeId, u32, TableRow)> {
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for (i, row) in table.rows.iter().enumerate() {
                        for cell in &row.cells {
                            if block_contains(&cell.blocks, node) {
                                return Some((table.id, i as u32, row.clone()));
                            }
                            if let Some(found) = walk(&cell.blocks, node) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = walk(&sdt.blocks, node) {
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
        .find_map(|blocks| walk(blocks, node))
}

fn block_contains(blocks: &[BlockNode], node: NodeId) -> bool {
    blocks.iter().any(|b| match b {
        BlockNode::Paragraph(p) => p.id == node,
        _ => false,
    })
}

#[must_use]
pub fn locate_table_cell(document: &Document, node: NodeId) -> Option<(NodeId, u32)> {
    fn walk(blocks: &[BlockNode], node: NodeId) -> Option<(NodeId, u32)> {
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for (ci, cell) in row.cells.iter().enumerate() {
                            if block_contains(&cell.blocks, node) {
                                return Some((table.id, ci as u32));
                            }
                            if let Some(found) = walk(&cell.blocks, node) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(found) = walk(&sdt.blocks, node) {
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
        .find_map(|blocks| walk(blocks, node))
}

#[must_use]
pub fn paragraph_properties(document: &Document, node: NodeId) -> Option<ParagraphProperties> {
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| find_paragraph(blocks, node))
        .map(|paragraph| paragraph.properties.get().clone())
}

fn ensure_run_boundary(
    inlines: &mut Vec<InlineNode>,
    offset: u32,
    ids: &mut dyn RunIds,
) -> Result<(), EditError> {
    let target = collect_run_paths(inlines)
        .into_iter()
        .find(|s| offset > s.start && offset < s.end)
        .map(|s| (s.path, (offset - s.start) as usize));
    let Some((path, local)) = target else {
        return Ok(());
    };
    let (idx, parent_prefix) = path.split_last().ok_or(EditError::Unsupported)?;
    let parent = vec_at_path_mut(inlines, parent_prefix).ok_or(EditError::Unsupported)?;
    let InlineNode::Run(run) = &parent[*idx] else {
        return Ok(());
    };
    if !run.text.is_char_boundary(local) {
        return Err(EditError::NotCharBoundary);
    }
    let (head, tail, properties) = (
        run.text[..local].to_string(),
        run.text[local..].to_string(),
        run.properties.clone(),
    );
    let tail_id = ids.next().ok_or(EditError::IdExhausted)?;
    if let InlineNode::Run(run) = &mut parent[*idx] {
        run.text = head;
    }
    parent.insert(
        idx + 1,
        InlineNode::Run(Run {
            id: tail_id,
            properties,
            text: tail,
        }),
    );
    Ok(())
}

#[must_use]
pub fn caret_run_properties(
    document: &Document,
    node: NodeId,
    offset: u32,
) -> Option<&RunProperties> {
    let para = find_paragraph_any(document, node)?;
    let segs = flatten_run_segments(&para.inlines);
    segs.iter()
        .find(|s| offset > s.start && offset <= s.end)
        .or_else(|| segs.iter().find(|s| offset >= s.start && offset < s.end))
        .or_else(|| segs.first())
        .map(|s| s.properties)
}

#[must_use]
pub fn run_properties_in_range(document: &Document, range: Range) -> Vec<&RunProperties> {
    if range.start.node != range.end.node || range.end.offset <= range.start.offset {
        return Vec::new();
    }
    let Some(para) = find_paragraph_any(document, range.start.node) else {
        return Vec::new();
    };
    run_properties_in_paragraph_range(para, range.start.offset, range.end.offset)
}

#[must_use]
pub fn run_properties_in_paragraph_range(
    para: &Paragraph,
    start: u32,
    end: u32,
) -> Vec<&RunProperties> {
    if end <= start {
        return Vec::new();
    }
    flatten_run_segments(&para.inlines)
        .into_iter()
        .filter(|s| s.end > start && s.start < end && s.start < s.end)
        .map(|s| s.properties)
        .collect()
}

pub type RunPropertySpan<'a> = (u32, u32, &'a RunProperties);

#[must_use]
pub fn run_property_spans(para: &Paragraph) -> Vec<RunPropertySpan<'_>> {
    flatten_run_segments(&para.inlines)
        .into_iter()
        .filter(|s| s.start < s.end)
        .map(|s| (s.start, s.end, s.properties))
        .collect()
}

#[must_use]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Surface {
    Body,
    Header(HeaderFooterId),
    Footer(HeaderFooterId),
    Footnote(NoteId),
    Endnote(NoteId),
}

pub fn visit_paragraphs_all_surfaces(document: &Document, visit: &mut impl FnMut(&Paragraph)) {
    for blocks in surface_block_lists(document) {
        crate::docs::model::v1::visit_paragraphs(blocks, visit);
    }
}

pub fn surface_block_lists(document: &Document) -> Vec<&[BlockNode]> {
    note_document_scan();
    let definitions = document.definitions();
    let mut out: Vec<&[BlockNode]> = vec![document.body()];
    let mut boxes: Vec<&[BlockNode]> = Vec::new();
    collect_text_box_blocks(document.body(), &mut boxes);
    for (_, header) in definitions.headers.iter() {
        out.push(&header.blocks);
        collect_text_box_blocks(&header.blocks, &mut boxes);
    }
    for (_, footer) in definitions.footers.iter() {
        out.push(&footer.blocks);
        collect_text_box_blocks(&footer.blocks, &mut boxes);
    }
    for (_, note) in definitions.footnotes.iter() {
        out.push(&note.blocks);
        collect_text_box_blocks(&note.blocks, &mut boxes);
    }
    for (_, note) in definitions.endnotes.iter() {
        out.push(&note.blocks);
        collect_text_box_blocks(&note.blocks, &mut boxes);
    }
    out.extend(boxes);
    out
}

fn collect_text_box_blocks<'a>(blocks: &'a [BlockNode], out: &mut Vec<&'a [BlockNode]>) {
    fn from_group<'a>(children: &'a [GroupChild], out: &mut Vec<&'a [BlockNode]>) {
        for child in children {
            match child {
                GroupChild::TextBox(text_box) => {
                    out.push(&text_box.blocks);
                    collect_text_box_blocks(&text_box.blocks, out);
                }
                GroupChild::Group(nested) => from_group(&nested.children, out),
                GroupChild::Picture(_) | GroupChild::Shape(_) => {}
            }
        }
    }
    fn from_inlines<'a>(inlines: &'a [InlineNode], out: &mut Vec<&'a [BlockNode]>) {
        for inline in inlines {
            match inline_descent(inline) {
                InlineDescent::Blocks(blocks) => {
                    out.push(blocks);
                    collect_text_box_blocks(blocks, out);
                }
                InlineDescent::Group(children) => from_group(children, out),
                InlineDescent::Inlines(nested) => from_inlines(nested, out),
                InlineDescent::Leaf => {}
            }
        }
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => from_inlines(&paragraph.inlines, out),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_text_box_blocks(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_text_box_blocks(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn blocks_contain(blocks: &[BlockNode], id: NodeId) -> bool {
    if find_paragraph(blocks, id).is_some() {
        return true;
    }
    blocks.iter().any(|block| match block {
        BlockNode::Table(table) => {
            table.id == id
                || table.rows.iter().any(|row| {
                    row.id == id
                        || row
                            .cells
                            .iter()
                            .any(|cell| cell.id == id || blocks_contain(&cell.blocks, id))
                })
        }
        BlockNode::Sdt(sdt) => blocks_contain(&sdt.blocks, id),
        BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => false,
    })
}

#[must_use]
pub fn surface_of(doc: &Document, id: NodeId) -> Option<Surface> {
    note_document_scan();
    if blocks_contain(doc.body(), id) {
        return Some(Surface::Body);
    }
    let definitions = doc.definitions();
    for (key, header) in definitions.headers.iter() {
        if blocks_contain(&header.blocks, id) {
            return Some(Surface::Header(*key));
        }
    }
    for (key, footer) in definitions.footers.iter() {
        if blocks_contain(&footer.blocks, id) {
            return Some(Surface::Footer(*key));
        }
    }
    for (key, note) in definitions.footnotes.iter() {
        if blocks_contain(&note.blocks, id) {
            return Some(Surface::Footnote(*key));
        }
    }
    for (key, note) in definitions.endnotes.iter() {
        if blocks_contain(&note.blocks, id) {
            return Some(Surface::Endnote(*key));
        }
    }
    None
}

fn surface_blocks_mut<'a>(
    doc: &'a mut Document,
    surface: &Surface,
) -> Option<&'a mut Vec<BlockNode>> {
    match surface {
        Surface::Body => Some(doc.body_mut()),
        Surface::Header(key) => doc
            .definitions_mut()
            .headers
            .get_mut(key)
            .map(|header| &mut header.blocks),
        Surface::Footer(key) => doc
            .definitions_mut()
            .footers
            .get_mut(key)
            .map(|footer| &mut footer.blocks),
        Surface::Footnote(key) => doc
            .definitions_mut()
            .footnotes
            .get_mut(key)
            .map(|note| &mut note.blocks),
        Surface::Endnote(key) => doc
            .definitions_mut()
            .endnotes
            .get_mut(key)
            .map(|note| &mut note.blocks),
    }
}

#[must_use]
pub fn find_paragraph_any(doc: &Document, id: NodeId) -> Option<&Paragraph> {
    doc.paragraph(id)
}

fn all_surfaces(doc: &Document) -> Vec<Surface> {
    let definitions = doc.definitions();
    let mut out = vec![Surface::Body];
    out.extend(
        definitions
            .headers
            .iter()
            .map(|(key, _)| Surface::Header(*key)),
    );
    out.extend(
        definitions
            .footers
            .iter()
            .map(|(key, _)| Surface::Footer(*key)),
    );
    out.extend(
        definitions
            .footnotes
            .iter()
            .map(|(key, _)| Surface::Footnote(*key)),
    );
    out.extend(
        definitions
            .endnotes
            .iter()
            .map(|(key, _)| Surface::Endnote(*key)),
    );
    out
}

fn find_paragraph_any_mut(doc: &mut Document, id: NodeId) -> Option<&mut Paragraph> {
    doc.paragraph_mut(id)
}

fn on_owning_surface_mut<T>(
    doc: &mut Document,
    mut f: impl FnMut(&mut Vec<BlockNode>) -> Option<T>,
) -> Option<T> {
    for surface in all_surfaces(doc) {
        if let Some(blocks) = surface_blocks_mut(doc, &surface)
            && let Some(found) = f(blocks)
        {
            return Some(found);
        }
    }
    None
}

fn blocks_owning_mut(doc: &mut Document, id: NodeId) -> Result<&mut Vec<BlockNode>, EditError> {
    let surface = surface_of(doc, id).ok_or(EditError::NodeNotFound)?;
    surface_blocks_mut(doc, &surface).ok_or(EditError::NodeNotFound)
}

fn shape_surfaces(doc: &Document) -> Vec<(Surface, &[BlockNode])> {
    let definitions = doc.definitions();
    let mut out: Vec<(Surface, &[BlockNode])> = vec![(Surface::Body, doc.body())];
    for (key, header) in definitions.headers.iter() {
        out.push((Surface::Header(*key), &header.blocks));
    }
    for (key, footer) in definitions.footers.iter() {
        out.push((Surface::Footer(*key), &footer.blocks));
    }
    for (key, note) in definitions.footnotes.iter() {
        out.push((Surface::Footnote(*key), &note.blocks));
    }
    for (key, note) in definitions.endnotes.iter() {
        out.push((Surface::Endnote(*key), &note.blocks));
    }
    out
}

fn shape_in_blocks(blocks: &[BlockNode], id: NodeId) -> Option<&GroupShape> {
    fn in_children(children: &[GroupChild], id: NodeId) -> Option<&GroupShape> {
        for child in children {
            match child {
                GroupChild::Shape(shape) if shape.id == id => return Some(shape),
                GroupChild::Group(nested) => {
                    if let Some(found) = in_children(&nested.children, id) {
                        return Some(found);
                    }
                }
                GroupChild::TextBox(text_box) => {
                    if let Some(found) = shape_in_blocks(&text_box.blocks, id) {
                        return Some(found);
                    }
                }
                _ => {}
            }
        }
        None
    }
    fn in_inlines(inlines: &[InlineNode], id: NodeId) -> Option<&GroupShape> {
        for inline in inlines {
            let found = match inline_descent(inline) {
                InlineDescent::Group(children) => in_children(children, id),
                InlineDescent::Inlines(nested) => in_inlines(nested, id),
                InlineDescent::Blocks(blocks) => shape_in_blocks(blocks, id),
                InlineDescent::Leaf => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    for block in blocks {
        let found = match block {
            BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, id),
            BlockNode::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .find_map(|cell| shape_in_blocks(&cell.blocks, id)),
            BlockNode::Sdt(sdt) => shape_in_blocks(&sdt.blocks, id),
            BlockNode::AltChunk(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

#[must_use]
pub fn find_shape(doc: &Document, id: NodeId) -> Option<&GroupShape> {
    shape_surfaces(doc)
        .into_iter()
        .find_map(|(_, blocks)| shape_in_blocks(blocks, id))
}

fn shape_surface_of(doc: &Document, id: NodeId) -> Option<Surface> {
    shape_surfaces(doc)
        .into_iter()
        .find(|(_, blocks)| shape_in_blocks(blocks, id).is_some())
        .map(|(surface, _)| surface)
}

fn find_shape_mut(doc: &mut Document, id: NodeId) -> Option<&mut GroupShape> {
    fn in_children(children: &mut [GroupChild], id: NodeId) -> Option<&mut GroupShape> {
        if let Some(index) = children
            .iter()
            .position(|child| matches!(child, GroupChild::Shape(shape) if shape.id == id))
        {
            let GroupChild::Shape(shape) = &mut children[index] else {
                unreachable!("the position matched a shape");
            };
            return Some(shape);
        }
        for child in children {
            let found = match child {
                GroupChild::Group(nested) => in_children(&mut nested.children, id),
                GroupChild::TextBox(text_box) => in_blocks(&mut text_box.blocks, id),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    fn in_inlines(inlines: &mut [InlineNode], id: NodeId) -> Option<&mut GroupShape> {
        for inline in inlines {
            let found = match inline_descent_mut(inline) {
                InlineDescentMut::Group(children) => in_children(children, id),
                InlineDescentMut::Inlines(nested) => in_inlines(nested, id),
                InlineDescentMut::Blocks(blocks) => in_blocks(blocks, id),
                InlineDescentMut::Leaf => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    fn in_blocks(blocks: &mut [BlockNode], id: NodeId) -> Option<&mut GroupShape> {
        for block in blocks {
            let found = match block {
                BlockNode::Paragraph(paragraph) => in_inlines(&mut paragraph.inlines, id),
                BlockNode::Table(table) => {
                    let mut hit = None;
                    for row in &mut table.rows {
                        for cell in &mut row.cells {
                            if hit.is_none() {
                                hit = in_blocks(&mut cell.blocks, id);
                            }
                        }
                    }
                    hit
                }
                BlockNode::Sdt(sdt) => in_blocks(&mut sdt.blocks, id),
                BlockNode::AltChunk(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    let surface = shape_surface_of(doc, id)?;
    in_blocks(surface_blocks_mut(doc, &surface)?, id)
}

fn find_paragraph_in_group(children: &[GroupChild], id: NodeId) -> Option<&Paragraph> {
    for child in children {
        let found = match child {
            GroupChild::TextBox(text_box) => find_paragraph(&text_box.blocks, id),
            GroupChild::Group(nested) => find_paragraph_in_group(&nested.children, id),
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn find_paragraph_in_group_mut(children: &mut [GroupChild], id: NodeId) -> Option<&mut Paragraph> {
    for child in children {
        let found = match child {
            GroupChild::TextBox(text_box) => find_paragraph_mut(&mut text_box.blocks, id),
            GroupChild::Group(nested) => find_paragraph_in_group_mut(&mut nested.children, id),
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn find_paragraph_in_inlines(inlines: &[InlineNode], id: NodeId) -> Option<&Paragraph> {
    for inline in inlines {
        let found = match inline_descent(inline) {
            InlineDescent::Blocks(blocks) => find_paragraph(blocks, id),
            InlineDescent::Inlines(nested) => find_paragraph_in_inlines(nested, id),
            InlineDescent::Group(children) => find_paragraph_in_group(children, id),
            InlineDescent::Leaf => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn find_paragraph(blocks: &[BlockNode], id: NodeId) -> Option<&Paragraph> {
    note_blocks(blocks.len());
    for block in blocks {
        match block {
            BlockNode::Paragraph(p) if p.id == id => return Some(p),
            BlockNode::Paragraph(paragraph) => {
                if let Some(found) = find_paragraph_in_inlines(&paragraph.inlines, id) {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(p) = find_paragraph(&cell.blocks, id) {
                            return Some(p);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(p) = find_paragraph(&sdt.blocks, id) {
                    return Some(p);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

#[must_use]
pub fn block_visits() -> u64 {
    BLOCK_VISITS
        .with(Cell::get)
        .saturating_add(crate::docs::model::v1::route_block_visits())
}

pub fn reset_block_visits() {
    BLOCK_VISITS.with(|visits| visits.set(0));
    crate::docs::model::v1::reset_route_block_visits();
}

thread_local! {
    static BLOCK_VISITS: Cell<u64> = const { Cell::new(0) };
}

thread_local! {
    static INDEXED_PARAGRAPHS: Cell<u64> = const { Cell::new(0) };
}

fn note_indexed(n: usize) {
    INDEXED_PARAGRAPHS.with(|count| count.set(count.get().saturating_add(n as u64)));
}

fn note_blocks(n: usize) {
    BLOCK_VISITS.with(|visits| visits.set(visits.get().saturating_add(n as u64)));
}

#[derive(Debug, Default)]
pub struct ParagraphIndex<'a> {
    by_id: HashMap<NodeId, &'a Paragraph>,
    in_table_row: HashSet<NodeId>,
}

impl<'a> ParagraphIndex<'a> {
    #[must_use]
    pub fn build(document: &'a Document) -> Self {
        let mut index = Self::default();
        for blocks in surface_block_lists(document) {
            index_blocks(blocks, false, &mut index);
        }
        note_indexed(index.by_id.len());
        index
    }

    #[must_use]
    pub fn paragraph(&self, id: NodeId) -> Option<&'a Paragraph> {
        self.by_id.get(&id).copied()
    }

    #[must_use]
    pub fn properties(&self, id: NodeId) -> Option<ParagraphProperties> {
        self.paragraph(id)
            .map(|paragraph| paragraph.properties.get().clone())
    }

    #[must_use]
    pub fn in_table_row(&self, id: NodeId) -> bool {
        self.in_table_row.contains(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

fn index_blocks<'a>(blocks: &'a [BlockNode], in_cell: bool, out: &mut ParagraphIndex<'a>) {
    note_blocks(blocks.len());
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                out.by_id.entry(paragraph.id).or_insert(paragraph);
                if in_cell {
                    out.in_table_row.insert(paragraph.id);
                }
                index_inlines(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        index_blocks(&cell.blocks, true, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => index_blocks(&sdt.blocks, false, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn index_inlines<'a>(inlines: &'a [InlineNode], out: &mut ParagraphIndex<'a>) {
    for inline in inlines {
        match inline_descent(inline) {
            InlineDescent::Blocks(blocks) => index_blocks(blocks, false, out),
            InlineDescent::Inlines(nested) => index_inlines(nested, out),
            InlineDescent::Group(children) => index_group(children, out),
            InlineDescent::Leaf => {}
        }
    }
}

fn index_group<'a>(children: &'a [GroupChild], out: &mut ParagraphIndex<'a>) {
    for child in children {
        match child {
            GroupChild::TextBox(text_box) => index_blocks(&text_box.blocks, false, out),
            GroupChild::Group(nested) => index_group(&nested.children, out),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

fn swap_paragraph_inlines(
    doc: &mut Document,
    replacements: &[ReviewParagraphState],
) -> Result<Vec<ReviewParagraphState>, EditError> {
    let wanted: HashMap<NodeId, usize> = replacements
        .iter()
        .enumerate()
        .map(|(index, state)| (state.node, index))
        .collect();
    let mut taken: Vec<Option<Vec<InlineNode>>> = vec![None; replacements.len()];
    for surface in all_surfaces(doc) {
        let Some(blocks) = surface_blocks_mut(doc, &surface) else {
            continue;
        };
        swap_in_blocks(blocks, &wanted, replacements, &mut taken);
    }
    let mut previous = Vec::with_capacity(replacements.len());
    for (state, inlines) in replacements.iter().zip(taken) {
        previous.push(ReviewParagraphState {
            node: state.node,
            inlines: inlines.ok_or(EditError::NodeNotFound)?,
        });
    }
    Ok(previous)
}

fn swap_in_blocks(
    blocks: &mut [BlockNode],
    wanted: &HashMap<NodeId, usize>,
    replacements: &[ReviewParagraphState],
    taken: &mut [Option<Vec<InlineNode>>],
) {
    note_blocks(blocks.len());
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(&index) = wanted.get(&paragraph.id)
                    && taken[index].is_none()
                {
                    taken[index] = Some(std::mem::replace(
                        &mut paragraph.inlines,
                        replacements[index].inlines.clone(),
                    ));
                    continue;
                }
                swap_in_inlines(&mut paragraph.inlines, wanted, replacements, taken);
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        swap_in_blocks(&mut cell.blocks, wanted, replacements, taken);
                    }
                }
            }
            BlockNode::Sdt(sdt) => swap_in_blocks(&mut sdt.blocks, wanted, replacements, taken),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn swap_in_inlines(
    inlines: &mut [InlineNode],
    wanted: &HashMap<NodeId, usize>,
    replacements: &[ReviewParagraphState],
    taken: &mut [Option<Vec<InlineNode>>],
) {
    for inline in inlines.iter_mut() {
        match inline_descent_mut(inline) {
            InlineDescentMut::Blocks(blocks) => {
                swap_in_blocks(blocks, wanted, replacements, taken);
            }
            InlineDescentMut::Inlines(nested) => {
                swap_in_inlines(nested, wanted, replacements, taken);
            }
            InlineDescentMut::Group(children) => {
                swap_in_group(children, wanted, replacements, taken);
            }
            InlineDescentMut::Leaf => {}
        }
    }
}

fn swap_in_group(
    children: &mut [GroupChild],
    wanted: &HashMap<NodeId, usize>,
    replacements: &[ReviewParagraphState],
    taken: &mut [Option<Vec<InlineNode>>],
) {
    for child in children.iter_mut() {
        match child {
            GroupChild::TextBox(text_box) => {
                swap_in_blocks(&mut text_box.blocks, wanted, replacements, taken);
            }
            GroupChild::Group(nested) => {
                swap_in_group(&mut nested.children, wanted, replacements, taken);
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

pub trait RunIds {
    fn next(&mut self) -> Option<NodeId>;
}

impl RunIds for crate::docs::model::IdGenerator {
    fn next(&mut self) -> Option<NodeId> {
        self.next_id().ok()
    }
}

struct RunSeg {
    idx: usize,
    start: u32,
    end: u32,
}

#[must_use]
pub fn inline_text_len(inline: &InlineNode) -> u32 {
    match inline {
        InlineNode::Run(run) => run.text.len() as u32,
        InlineNode::Tab(_) => 1,
        InlineNode::Symbol(symbol) => {
            char::from_u32(symbol.char).map_or(0, |c| c.len_utf8() as u32)
        }
        InlineNode::Hyperlink(hyperlink) => nested_len(&hyperlink.inlines),
        InlineNode::Revision(revision)
            if revision
                .kind
                .contributes_to(ReviewProjection::FinalWithMarkup) =>
        {
            nested_len(&revision.inlines)
        }
        InlineNode::Revision(_) => 0,
        InlineNode::Sdt(sdt) => nested_len(&sdt.inlines),
        InlineNode::Field(field) => field_text_len(field),
        InlineNode::TextBox(_) | InlineNode::Group(_) => 0,
        InlineNode::PositionalTab(_) => 0,
        InlineNode::Break(_) => 1,
        InlineNode::Drawing(_) | InlineNode::AnchoredDrawing(_) | InlineNode::EmbeddedObject(_) => {
            0
        }
        InlineNode::NoteReference(_) | InlineNode::NoteNumberMark(_) => 0,
        InlineNode::Math(_)
        | InlineNode::HorizontalRule(_)
        | InlineNode::NoBreakHyphen(_)
        | InlineNode::SoftHyphen(_) => 0,
        InlineNode::CommentReference(_)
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

fn nested_len(inlines: &[InlineNode]) -> u32 {
    inlines.iter().map(inline_text_len).sum()
}

#[must_use]
pub fn field_text_len(field: &Field) -> u32 {
    match field.form.as_ref().map(|form| &form.kind) {
        Some(FormFieldKind::CheckBox(checkbox)) => checkbox.glyph().len_utf8() as u32,
        Some(FormFieldKind::TextInput(_) | FormFieldKind::DropDown(_)) | None => {
            nested_len(&field.inlines)
        }
    }
}

#[must_use]
pub fn inlines_text_len(inlines: &[InlineNode]) -> u32 {
    nested_len(inlines)
}

fn paragraph_text_len(para: &Paragraph) -> u32 {
    para.inlines.iter().map(inline_text_len).sum()
}

struct FlatRun<'a> {
    start: u32,
    end: u32,
    properties: &'a RunProperties,
}

fn flatten_run_segments(inlines: &[InlineNode]) -> Vec<FlatRun<'_>> {
    let mut out = Vec::new();
    let mut cum = 0u32;
    push_run_segments(inlines, &mut cum, &mut out);
    out
}

fn push_run_segments<'a>(inlines: &'a [InlineNode], cum: &mut u32, out: &mut Vec<FlatRun<'a>>) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                let start = *cum;
                let end = start.saturating_add(run.text.len() as u32);
                *cum = end;
                out.push(FlatRun {
                    start,
                    end,
                    properties: &run.properties,
                });
            }
            _ => match transparent_children(inline) {
                Some(children) => push_run_segments(children, cum, out),
                None => *cum = cum.saturating_add(inline_text_len(inline)),
            },
        }
    }
}

fn run_segments(inlines: &[InlineNode]) -> Vec<RunSeg> {
    let mut segs = Vec::new();
    let mut cum = 0u32;
    for (idx, inline) in inlines.iter().enumerate() {
        let len = inline_text_len(inline);
        if matches!(inline, InlineNode::Run(_)) {
            segs.push(RunSeg {
                idx,
                start: cum,
                end: cum + len,
            });
        }
        cum += len;
    }
    segs
}

struct RunPathSeg {
    path: Vec<usize>,
    start: u32,
    end: u32,
}

fn editing_transparent(inline: &InlineNode) -> bool {
    match inline {
        InlineNode::Hyperlink(_) | InlineNode::Sdt(_) => true,
        InlineNode::Revision(revision) => revision
            .kind
            .contributes_to(ReviewProjection::FinalWithMarkup),
        InlineNode::Field(field) => field_result_is_editable(field),
        InlineNode::TextBox(_) | InlineNode::Group(_) => false,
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
        | InlineNode::MoveRangeEnd(_) => false,
    }
}

fn transparent_children(inline: &InlineNode) -> Option<&[InlineNode]> {
    if !editing_transparent(inline) {
        return None;
    }
    contained_inlines(inline)
}

fn field_result_is_editable(field: &Field) -> bool {
    if PaginatedField::parse(&field.instruction).is_some() {
        return false;
    }
    !matches!(
        field.form.as_ref().map(|form| &form.kind),
        Some(FormFieldKind::CheckBox(_))
    )
}

fn is_text_form_field(field: &Field) -> bool {
    field
        .form
        .as_ref()
        .is_some_and(|form| matches!(form.kind, FormFieldKind::TextInput(_)))
}

fn text_form_field_at(inlines: &[InlineNode], offset: u32) -> Option<(usize, u32)> {
    let mut cum = 0u32;
    for (idx, inline) in inlines.iter().enumerate() {
        let len = inline_text_len(inline);
        let start = cum;
        let end = start.saturating_add(len);
        cum = end;
        if let InlineNode::Field(field) = inline
            && is_text_form_field(field)
            && offset >= start
            && offset <= end
        {
            return Some((idx, offset - start));
        }
    }
    None
}

fn text_control_ending_at(inlines: &[InlineNode], offset: u32) -> Option<(usize, u32)> {
    use crate::docs::model::v1::SdtControlKind;
    let mut cum = 0u32;
    for (idx, inline) in inlines.iter().enumerate() {
        let len = inline_text_len(inline);
        let start = cum;
        let end = start.saturating_add(len);
        cum = end;
        if let InlineNode::Sdt(sdt) = inline
            && len > 0
            && offset == end
            && matches!(
                sdt.properties.control_kind,
                None | Some(
                    SdtControlKind::RichText
                        | SdtControlKind::PlainText
                        | SdtControlKind::ComboBox
                        | SdtControlKind::Date
                )
            )
        {
            return Some((idx, offset - start));
        }
    }
    None
}

fn transparent_children_mut(inline: &mut InlineNode) -> Option<&mut Vec<InlineNode>> {
    if !editing_transparent(inline) {
        return None;
    }
    contained_inlines_mut(inline)
}

fn collect_run_paths(inlines: &[InlineNode]) -> Vec<RunPathSeg> {
    let mut out = Vec::new();
    let mut prefix = Vec::new();
    let mut cum = 0u32;
    push_run_paths(inlines, &mut prefix, &mut cum, &mut out);
    out
}

fn push_run_paths(
    inlines: &[InlineNode],
    prefix: &mut Vec<usize>,
    cum: &mut u32,
    out: &mut Vec<RunPathSeg>,
) {
    for (idx, inline) in inlines.iter().enumerate() {
        prefix.push(idx);
        match inline {
            InlineNode::Run(run) => {
                let start = *cum;
                let end = start.saturating_add(run.text.len() as u32);
                *cum = end;
                out.push(RunPathSeg {
                    path: prefix.clone(),
                    start,
                    end,
                });
            }
            _ => {
                if let Some(children) = transparent_children(inline) {
                    push_run_paths(children, prefix, cum, out);
                } else {
                    *cum = cum.saturating_add(inline_text_len(inline));
                }
            }
        }
        prefix.pop();
    }
}

fn vec_at_path_mut<'a>(
    inlines: &'a mut Vec<InlineNode>,
    path: &[usize],
) -> Option<&'a mut Vec<InlineNode>> {
    let Some((first, rest)) = path.split_first() else {
        return Some(inlines);
    };
    let children = transparent_children_mut(inlines.get_mut(*first)?)?;
    vec_at_path_mut(children, rest)
}

fn run_at_path_mut<'a>(inlines: &'a mut Vec<InlineNode>, path: &[usize]) -> Option<&'a mut Run> {
    let (idx, parent) = path.split_last()?;
    let parent_vec = vec_at_path_mut(inlines, parent)?;
    if let InlineNode::Run(run) = parent_vec.get_mut(*idx)? {
        Some(run)
    } else {
        None
    }
}

fn valid_hyperlink_values(target: Option<&HyperlinkTarget>, tooltip: Option<&str>) -> bool {
    let target_valid = target.is_none_or(|target| match target {
        HyperlinkTarget::External(external) => {
            !external.url.is_empty() && external.url.len() <= 2048
        }
        HyperlinkTarget::Internal(internal) => {
            !internal.anchor.is_empty() && internal.anchor.len() <= 255
        }
    });
    let tooltip_valid = tooltip.is_none_or(|value| !value.is_empty() && value.len() <= 255);
    target_valid && tooltip_valid
}

fn exact_hyperlink_index(inlines: &[InlineNode], start: u32, end: u32) -> Option<usize> {
    let mut offset = 0u32;
    for (index, inline) in inlines.iter().enumerate() {
        let next = offset.saturating_add(inline_text_len(inline));
        if matches!(inline, InlineNode::Hyperlink(_)) && offset == start && next == end {
            return Some(index);
        }
        offset = next;
    }
    None
}

fn covered_top_level_indices(
    inlines: &[InlineNode],
    start: u32,
    end: u32,
) -> Result<Vec<usize>, EditError> {
    let mut covered = Vec::new();
    let mut offset = 0u32;
    for (index, inline) in inlines.iter().enumerate() {
        let len = inline_text_len(inline);
        let next = offset.saturating_add(len);
        if len > 0 && offset < end && next > start {
            if offset < start || next > end {
                return Err(EditError::Unsupported);
            }
            covered.push(index);
        }
        offset = next;
    }
    Ok(covered)
}

fn covered_run_paths(inlines: &[InlineNode], start: u32, end: u32) -> Vec<Vec<usize>> {
    collect_run_paths(inlines)
        .into_iter()
        .filter(|s| s.start >= start && s.end <= end)
        .map(|s| s.path)
        .collect()
}

fn reject_partial_atomic(inlines: &[InlineNode], start: u32, end: u32) -> Result<(), EditError> {
    let mut offset = 0u32;
    for inline in inlines {
        let len = inline_text_len(inline);
        let next = offset.saturating_add(len);
        let straddles =
            len > 0 && offset < end && next > start && !(offset >= start && next <= end);
        if straddles {
            match inline {
                InlineNode::Run(_) => {}
                _ if transparent_children(inline).is_some() => {}
                InlineNode::Field(field) => {
                    return Err(EditError::FieldResult(field_result_refusal(field)));
                }
                _ => return Err(EditError::Unsupported),
            }
        }
        offset = next;
    }
    Ok(())
}

fn insert_text(
    inlines: &mut Vec<InlineNode>,
    offset: u32,
    text: &str,
    ids: &mut dyn RunIds,
) -> Result<(), EditError> {
    if let Some(seg) = collect_run_paths(inlines)
        .into_iter()
        .find(|s| offset > s.start && offset < s.end)
    {
        let local = (offset - seg.start) as usize;
        let run = run_at_path_mut(inlines, &seg.path).ok_or(EditError::Unsupported)?;
        if !run.text.is_char_boundary(local) {
            return Err(EditError::NotCharBoundary);
        }
        run.text.insert_str(local, text);
        return Ok(());
    }

    if let Some((idx, local)) = text_form_field_at(inlines, offset) {
        let InlineNode::Field(field) = &mut inlines[idx] else {
            return Err(EditError::Unsupported);
        };
        return insert_text(&mut field.inlines, local, text, ids);
    }

    if let Some((idx, local)) = text_control_ending_at(inlines, offset) {
        let InlineNode::Sdt(sdt) = &mut inlines[idx] else {
            return Err(EditError::Unsupported);
        };
        return insert_text(&mut sdt.inlines, local, text, ids);
    }

    if let Some(field) = opaque_field_containing(inlines, offset) {
        return Err(EditError::FieldResult(field_result_refusal(field)));
    }

    let segs = run_segments(inlines);

    if let Some(seg) = segs.iter().find(|s| offset >= s.start && offset <= s.end) {
        let local = (offset - seg.start) as usize;
        if let InlineNode::Run(run) = &mut inlines[seg.idx] {
            if !run.text.is_char_boundary(local) {
                return Err(EditError::NotCharBoundary);
            }
            run.text.insert_str(local, text);
            return Ok(());
        }
    }
    if let Some(seg) = segs.iter().find(|s| s.end == offset)
        && let InlineNode::Run(run) = &mut inlines[seg.idx]
    {
        run.text.push_str(text);
        return Ok(());
    }
    if let Some(seg) = segs.iter().find(|s| s.start == offset)
        && let InlineNode::Run(run) = &mut inlines[seg.idx]
    {
        run.text.insert_str(0, text);
        return Ok(());
    }
    let mut cum = 0u32;
    let mut insert_at = inlines.len();
    for (idx, inline) in inlines.iter().enumerate() {
        if cum == offset {
            insert_at = idx;
            break;
        }
        cum += inline_text_len(inline);
    }
    let id = ids.next().ok_or(EditError::IdExhausted)?;
    inlines.insert(
        insert_at,
        InlineNode::Run(Run {
            id,
            properties: RunProperties::default().into(),
            text: text.to_string(),
        }),
    );
    Ok(())
}

fn delete_text(
    inlines: &mut [InlineNode],
    start: u32,
    end: u32,
) -> Result<Option<String>, EditError> {
    let segs = run_segments(inlines);
    let Some(seg) = segs.iter().find(|s| start >= s.start && end <= s.end) else {
        return Ok(None);
    };
    if start == seg.start && end == seg.end {
        return Ok(None);
    }
    let (from, to) = ((start - seg.start) as usize, (end - seg.start) as usize);
    let idx = seg.idx;

    let InlineNode::Run(run) = &mut inlines[idx] else {
        return Ok(None);
    };
    if !run.text.is_char_boundary(from) || !run.text.is_char_boundary(to) {
        return Err(EditError::NotCharBoundary);
    }
    let removed = run.text[from..to].to_string();
    run.text.replace_range(from..to, "");
    Ok(Some(removed))
}

fn coalesce_adjacent_runs(inlines: &mut Vec<InlineNode>) {
    let mut i = 0;
    while i + 1 < inlines.len() {
        let mergeable = matches!(
            (&inlines[i], &inlines[i + 1]),
            (InlineNode::Run(a), InlineNode::Run(b)) if a.properties == b.properties
        );
        if mergeable {
            let InlineNode::Run(next) = inlines.remove(i + 1) else {
                unreachable!("matched a run above");
            };
            if let InlineNode::Run(cur) = &mut inlines[i] {
                cur.text.push_str(&next.text);
            }
        } else {
            i += 1;
        }
    }
    for inline in inlines.iter_mut() {
        if let Some(children) = transparent_children_mut(inline) {
            coalesce_adjacent_runs(children);
        }
    }
}

fn remove_covered_range(
    inlines: &mut Vec<InlineNode>,
    start: u32,
    end: u32,
) -> Result<(), EditError> {
    remove_covered_in(inlines, start, end, &mut 0u32)
}

fn remove_covered_in(
    inlines: &mut Vec<InlineNode>,
    start: u32,
    end: u32,
    cum: &mut u32,
) -> Result<(), EditError> {
    let mut i = 0;
    while i < inlines.len() {
        let base = *cum;
        let len = inline_text_len(&inlines[i]);
        let (s, e) = (base, base.saturating_add(len));
        *cum = e;
        if len == 0 {
            i += 1;
            continue;
        }
        if s >= start && e <= end {
            inlines.remove(i);
            continue;
        }
        if s < end && e > start {
            if transparent_children(&inlines[i]).is_none()
                && let InlineNode::Field(field) = &inlines[i]
            {
                return Err(EditError::FieldResult(field_result_refusal(field)));
            }
            let Some(children) = transparent_children_mut(&mut inlines[i]) else {
                return Err(EditError::Unsupported);
            };
            let mut child_cum = base;
            remove_covered_in(children, start, end, &mut child_cum)?;
            let now_empty = transparent_children(&inlines[i]).is_some_and(<[_]>::is_empty);
            if now_empty {
                inlines.remove(i);
                continue;
            }
        }
        i += 1;
    }
    Ok(())
}

fn split_paragraph(
    blocks: &mut Vec<BlockNode>,
    id: NodeId,
    offset: u32,
    new_id: NodeId,
    ids: &mut dyn RunIds,
) -> Result<bool, EditError> {
    if let Some(index) = blocks
        .iter()
        .position(|b| matches!(b, BlockNode::Paragraph(p) if p.id == id))
    {
        let BlockNode::Paragraph(para) = &mut blocks[index] else {
            unreachable!("index selected a paragraph");
        };
        if offset > paragraph_text_len(para) {
            return Err(EditError::OffsetOutOfRange);
        }
        let (left, right) = split_inlines(para.inlines.clone(), offset, ids)?;
        let properties = para.properties.clone();
        para.inlines = left;
        blocks.insert(
            index + 1,
            BlockNode::Paragraph(Paragraph {
                id: new_id,
                properties,
                inlines: right,
            }),
        );
        return Ok(true);
    }
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if split_paragraph(&mut cell.blocks, id, offset, new_id, ids)? {
                            return Ok(true);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if split_paragraph(&mut sdt.blocks, id, offset, new_id, ids)? {
                    return Ok(true);
                }
            }
            BlockNode::Paragraph(para) => {
                if split_paragraph_in_inlines(&mut para.inlines, id, offset, new_id, ids)? {
                    return Ok(true);
                }
            }
            _ => {}
        }
    }
    Ok(false)
}

fn split_paragraph_in_group(
    children: &mut [GroupChild],
    id: NodeId,
    offset: u32,
    new_id: NodeId,
    ids: &mut dyn RunIds,
) -> Result<bool, EditError> {
    for child in children {
        let split = match child {
            GroupChild::TextBox(text_box) => {
                split_paragraph(&mut text_box.blocks, id, offset, new_id, ids)?
            }
            GroupChild::Group(nested) => {
                split_paragraph_in_group(&mut nested.children, id, offset, new_id, ids)?
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => false,
        };
        if split {
            return Ok(true);
        }
    }
    Ok(false)
}

fn split_paragraph_in_inlines(
    inlines: &mut [InlineNode],
    id: NodeId,
    offset: u32,
    new_id: NodeId,
    ids: &mut dyn RunIds,
) -> Result<bool, EditError> {
    for inline in inlines {
        let split = match inline_descent_mut(inline) {
            InlineDescentMut::Blocks(blocks) => split_paragraph(blocks, id, offset, new_id, ids)?,
            InlineDescentMut::Inlines(nested) => {
                split_paragraph_in_inlines(nested, id, offset, new_id, ids)?
            }
            InlineDescentMut::Group(children) => {
                split_paragraph_in_group(children, id, offset, new_id, ids)?
            }
            InlineDescentMut::Leaf => false,
        };
        if split {
            return Ok(true);
        }
    }
    Ok(false)
}

fn join_paragraphs(
    blocks: &mut Vec<BlockNode>,
    first: NodeId,
    second: NodeId,
) -> Result<Option<u32>, EditError> {
    if let Some(i) = blocks
        .iter()
        .position(|b| matches!(b, BlockNode::Paragraph(p) if p.id == first))
    {
        if !matches!(blocks.get(i + 1), Some(BlockNode::Paragraph(p)) if p.id == second) {
            return Err(EditError::Unsupported);
        }
        let BlockNode::Paragraph(second_para) = blocks.remove(i + 1) else {
            unreachable!("checked it is a paragraph");
        };
        let BlockNode::Paragraph(first_para) = &mut blocks[i] else {
            unreachable!("position found a paragraph");
        };
        let split_at = paragraph_text_len(first_para);
        first_para.inlines.extend(second_para.inlines);
        coalesce_adjacent_runs(&mut first_para.inlines);
        return Ok(Some(split_at));
    }
    for block in blocks.iter_mut() {
        match block {
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(at) = join_paragraphs(&mut cell.blocks, first, second)? {
                            return Ok(Some(at));
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(at) = join_paragraphs(&mut sdt.blocks, first, second)? {
                    return Ok(Some(at));
                }
            }
            BlockNode::Paragraph(para) => {
                if let Some(at) = join_paragraphs_in_inlines(&mut para.inlines, first, second)? {
                    return Ok(Some(at));
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

fn join_paragraphs_in_group(
    children: &mut [GroupChild],
    first: NodeId,
    second: NodeId,
) -> Result<Option<u32>, EditError> {
    for child in children {
        let joined = match child {
            GroupChild::TextBox(text_box) => join_paragraphs(&mut text_box.blocks, first, second)?,
            GroupChild::Group(nested) => {
                join_paragraphs_in_group(&mut nested.children, first, second)?
            }
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if joined.is_some() {
            return Ok(joined);
        }
    }
    Ok(None)
}

fn join_paragraphs_in_inlines(
    inlines: &mut [InlineNode],
    first: NodeId,
    second: NodeId,
) -> Result<Option<u32>, EditError> {
    for inline in inlines {
        let joined = match inline_descent_mut(inline) {
            InlineDescentMut::Blocks(blocks) => join_paragraphs(blocks, first, second)?,
            InlineDescentMut::Inlines(nested) => join_paragraphs_in_inlines(nested, first, second)?,
            InlineDescentMut::Group(children) => join_paragraphs_in_group(children, first, second)?,
            InlineDescentMut::Leaf => None,
        };
        if joined.is_some() {
            return Ok(joined);
        }
    }
    Ok(None)
}

fn split_inlines(
    inlines: Vec<InlineNode>,
    offset: u32,
    ids: &mut dyn RunIds,
) -> Result<(Vec<InlineNode>, Vec<InlineNode>), EditError> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut cum = 0u32;
    for inline in inlines {
        let len = inline_text_len(&inline);
        if cum >= offset {
            right.push(inline);
        } else if cum + len <= offset {
            left.push(inline);
        } else {
            let local = offset - cum;
            match inline {
                InlineNode::Run(run) => {
                    let at = local as usize;
                    if !run.text.is_char_boundary(at) {
                        return Err(EditError::NotCharBoundary);
                    }
                    let (head, tail) = run.text.split_at(at);
                    left.push(InlineNode::Run(Run {
                        id: run.id,
                        properties: run.properties.clone(),
                        text: head.to_string(),
                    }));
                    let tail_id = ids.next().ok_or(EditError::IdExhausted)?;
                    right.push(InlineNode::Run(Run {
                        id: tail_id,
                        properties: run.properties,
                        text: tail.to_string(),
                    }));
                }
                InlineNode::Hyperlink(mut link) => {
                    let (lc, rc) = split_inlines(std::mem::take(&mut link.inlines), local, ids)?;
                    let mut tail = link.clone();
                    if !lc.is_empty() {
                        link.inlines = lc;
                        left.push(InlineNode::Hyperlink(link));
                    }
                    if !rc.is_empty() {
                        tail.id = ids.next().ok_or(EditError::IdExhausted)?;
                        tail.inlines = rc;
                        right.push(InlineNode::Hyperlink(tail));
                    }
                }
                InlineNode::Revision(mut revision) => {
                    let (lc, rc) =
                        split_inlines(std::mem::take(&mut revision.inlines), local, ids)?;
                    let mut tail = revision.clone();
                    if !lc.is_empty() {
                        revision.inlines = lc;
                        left.push(InlineNode::Revision(revision));
                    }
                    if !rc.is_empty() {
                        tail.id = ids.next().ok_or(EditError::IdExhausted)?;
                        tail.inlines = rc;
                        right.push(InlineNode::Revision(tail));
                    }
                }
                InlineNode::Sdt(mut sdt) => {
                    let (lc, rc) = split_inlines(std::mem::take(&mut sdt.inlines), local, ids)?;
                    let mut tail = sdt.clone();
                    if !lc.is_empty() {
                        sdt.inlines = lc;
                        left.push(InlineNode::Sdt(sdt));
                    }
                    if !rc.is_empty() {
                        tail.id = ids.next().ok_or(EditError::IdExhausted)?;
                        tail.inlines = rc;
                        right.push(InlineNode::Sdt(tail));
                    }
                }
                InlineNode::Field(_) => {
                    return Err(EditError::FieldResult(FieldRefusal::FieldCannotBeSplit));
                }
                _ => return Err(EditError::Unsupported),
            }
        }
        cum += len;
    }
    Ok((left, right))
}

fn find_paragraph_in_inlines_mut(inlines: &mut [InlineNode], id: NodeId) -> Option<&mut Paragraph> {
    for inline in inlines {
        let found = match inline_descent_mut(inline) {
            InlineDescentMut::Blocks(blocks) => find_paragraph_mut(blocks, id),
            InlineDescentMut::Inlines(nested) => find_paragraph_in_inlines_mut(nested, id),
            InlineDescentMut::Group(children) => find_paragraph_in_group_mut(children, id),
            InlineDescentMut::Leaf => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn find_paragraph_mut(blocks: &mut [BlockNode], id: NodeId) -> Option<&mut Paragraph> {
    note_blocks(blocks.len());
    if let Some(index) = blocks
        .iter()
        .position(|block| matches!(block, BlockNode::Paragraph(p) if p.id == id))
    {
        let BlockNode::Paragraph(paragraph) = &mut blocks[index] else {
            unreachable!("the position matched a paragraph");
        };
        return Some(paragraph);
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                if let Some(found) = find_paragraph_in_inlines_mut(&mut paragraph.inlines, id) {
                    return Some(found);
                }
            }
            BlockNode::Table(table) => {
                for row in &mut table.rows {
                    for cell in &mut row.cells {
                        if let Some(p) = find_paragraph_mut(&mut cell.blocks, id) {
                            return Some(p);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(p) = find_paragraph_mut(&mut sdt.blocks, id) {
                    return Some(p);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn valid_bookmark_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255
}

#[derive(Clone, Copy)]
struct MarkerSite {
    node: NodeId,
    offset: u32,
    marker: NodeId,
}

fn marker_insert_index(inlines: &[InlineNode], offset: u32) -> Option<usize> {
    let mut cumulative = 0u32;
    for (index, inline) in inlines.iter().enumerate() {
        if cumulative == offset {
            return Some(index);
        }
        cumulative = cumulative.saturating_add(inline_text_len(inline));
    }
    (cumulative == offset).then_some(inlines.len())
}

fn insert_marker_at(
    inlines: &mut Vec<InlineNode>,
    offset: u32,
    marker: InlineNode,
    ids: &mut dyn RunIds,
) -> Result<usize, EditError> {
    ensure_run_boundary(inlines, offset, ids)?;
    let index = marker_insert_index(inlines, offset).ok_or(EditError::Unsupported)?;
    inlines.insert(index, marker);
    Ok(index)
}

fn insert_bookmark_pair(
    blocks: &mut [BlockNode],
    start: Pos,
    start_marker: InlineNode,
    end: Pos,
    end_marker: InlineNode,
    ids: &mut dyn RunIds,
) -> Result<(), EditError> {
    if start.node == end.node {
        let para = find_paragraph_mut(blocks, start.node).ok_or(EditError::NodeNotFound)?;
        if end.offset > paragraph_text_len(para) {
            return Err(EditError::OffsetOutOfRange);
        }
        ensure_run_boundary(&mut para.inlines, end.offset, ids)?;
        ensure_run_boundary(&mut para.inlines, start.offset, ids)?;
        let end_index =
            marker_insert_index(&para.inlines, end.offset).ok_or(EditError::Unsupported)?;
        para.inlines.insert(end_index, end_marker);
        let start_index =
            marker_insert_index(&para.inlines, start.offset).ok_or(EditError::Unsupported)?;
        para.inlines.insert(start_index, start_marker);
        return Ok(());
    }
    {
        let para = find_paragraph_mut(blocks, start.node).ok_or(EditError::NodeNotFound)?;
        if start.offset > paragraph_text_len(para) {
            return Err(EditError::OffsetOutOfRange);
        }
        insert_marker_at(&mut para.inlines, start.offset, start_marker, ids)?;
    }
    {
        let para = find_paragraph_mut(blocks, end.node).ok_or(EditError::NodeNotFound)?;
        if end.offset > paragraph_text_len(para) {
            return Err(EditError::OffsetOutOfRange);
        }
        insert_marker_at(&mut para.inlines, end.offset, end_marker, ids)?;
    }
    Ok(())
}

fn insert_field_at(
    blocks: &mut [BlockNode],
    at: Pos,
    field: Field,
    ids: &mut dyn RunIds,
) -> Result<(), EditError> {
    let para = find_paragraph_mut(blocks, at.node).ok_or(EditError::NodeNotFound)?;
    if at.offset > paragraph_text_len(para) {
        return Err(EditError::OffsetOutOfRange);
    }
    insert_marker_at(
        &mut para.inlines,
        at.offset,
        InlineNode::Field(Box::new(field)),
        ids,
    )?;
    Ok(())
}

fn insert_inline_object_at(
    blocks: &mut [BlockNode],
    at: Pos,
    node: InlineNode,
    ids: &mut dyn RunIds,
) -> Result<(), EditError> {
    let para = find_paragraph_mut(blocks, at.node).ok_or(EditError::NodeNotFound)?;
    if at.offset > paragraph_text_len(para) {
        return Err(EditError::OffsetOutOfRange);
    }
    insert_marker_at(&mut para.inlines, at.offset, node, ids)?;
    Ok(())
}

fn locate_inline_object(
    blocks: &[BlockNode],
    object: NodeId,
) -> Option<(NodeId, u32, &InlineNode)> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0u32;
                for inline in &paragraph.inlines {
                    if is_removable_inline_node(inline) && inline.id() == object {
                        return Some((paragraph.id, offset, inline));
                    }
                    offset = offset.saturating_add(inline_text_len(inline));
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(found) = locate_inline_object(&cell.blocks, object) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = locate_inline_object(&sdt.blocks, object) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn push_field_range_markers(inlines: &[InlineNode], out: &mut Vec<(NodeId, FieldRangeId, bool)>) {
    for inline in inlines {
        match inline {
            InlineNode::FieldRangeStart(marker) => out.push((marker.id, marker.field, true)),
            InlineNode::FieldRangeEnd(marker) => out.push((marker.id, marker.field, false)),
            InlineNode::Hyperlink(link) => push_field_range_markers(&link.inlines, out),
            InlineNode::Revision(revision) => push_field_range_markers(&revision.inlines, out),
            InlineNode::Sdt(sdt) => push_field_range_markers(&sdt.inlines, out),
            _ => {}
        }
    }
}

fn push_block_field_range_markers(
    blocks: &[BlockNode],
    out: &mut Vec<(NodeId, FieldRangeId, bool)>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => push_field_range_markers(&paragraph.inlines, out),
            BlockNode::Sdt(sdt) => push_block_field_range_markers(&sdt.blocks, out),
            BlockNode::Table(_) | BlockNode::AltChunk(_) => {}
        }
    }
}

fn whole_field_ranges(markers: impl IntoIterator<Item = (FieldRangeId, bool)>) -> bool {
    let mut open = None;
    for (field, is_start) in markers {
        match (is_start, open) {
            (true, None) => open = Some(field),
            (false, Some(current)) if current == field => open = None,
            _ => return false,
        }
    }
    open.is_none()
}

fn blocks_hold_whole_field_ranges(blocks: &[BlockNode]) -> bool {
    let mut markers = Vec::new();
    push_block_field_range_markers(blocks, &mut markers);
    whole_field_ranges(
        markers
            .into_iter()
            .map(|(_, field, is_start)| (field, is_start)),
    )
}

fn replacement_keeps_field_ranges_whole(old: &[InlineNode], new: &[InlineNode]) -> bool {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    push_field_range_markers(old, &mut before);
    push_field_range_markers(new, &mut after);
    if before == after {
        return true;
    }
    let kept_before: HashSet<NodeId> = before.iter().map(|m| m.0).collect();
    let kept_after: HashSet<NodeId> = after.iter().map(|m| m.0).collect();
    let dropped = before.iter().filter(|m| !kept_after.contains(&m.0));
    let added = after.iter().filter(|m| !kept_before.contains(&m.0));
    let kept_old = before.iter().filter(|m| kept_after.contains(&m.0));
    let kept_new = after.iter().filter(|m| kept_before.contains(&m.0));
    whole_field_ranges(dropped.map(|m| (m.1, m.2)))
        && whole_field_ranges(added.map(|m| (m.1, m.2)))
        && kept_old.eq(kept_new)
}

pub fn body_field_range_blocks(
    blocks: &[BlockNode],
    field: FieldRangeId,
) -> Result<(usize, usize), EditError> {
    let (mut first, mut last) = (None, None);
    for (index, block) in blocks.iter().enumerate() {
        let BlockNode::Paragraph(paragraph) = block else {
            continue;
        };
        for (position, inline) in paragraph.inlines.iter().enumerate() {
            match inline {
                InlineNode::FieldRangeStart(marker) if marker.field == field => {
                    if position != 0 {
                        return Err(EditError::Unsupported);
                    }
                    first = Some(index);
                }
                InlineNode::FieldRangeEnd(marker) if marker.field == field => {
                    if position + 1 != paragraph.inlines.len() {
                        return Err(EditError::Unsupported);
                    }
                    last = Some(index);
                }
                _ => {}
            }
        }
    }
    match (first, last) {
        (Some(first), Some(last)) if first <= last => Ok((first, last)),
        (Some(_), Some(_)) => Err(EditError::Unsupported),
        _ => Err(EditError::FieldNotFound),
    }
}

fn locate_field(blocks: &[BlockNode], field: NodeId) -> Option<(NodeId, u32, Field)> {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0u32;
                for inline in &paragraph.inlines {
                    if let InlineNode::Field(found) = inline
                        && found.id == field
                    {
                        return Some((paragraph.id, offset, *found.clone()));
                    }
                    offset = offset.saturating_add(inline_text_len(inline));
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(found) = locate_field(&cell.blocks, field) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = locate_field(&sdt.blocks, field) {
                    return Some(found);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    None
}

fn remove_field_by_id(inlines: &mut Vec<InlineNode>, field: NodeId) {
    inlines.retain(|inline| !matches!(inline, InlineNode::Field(f) if f.id == field));
}

fn remove_marker_by_id(inlines: &mut Vec<InlineNode>, marker: NodeId) {
    inlines.retain(|inline| match inline {
        InlineNode::BookmarkStart(m) => m.id != marker,
        InlineNode::BookmarkEnd(m) => m.id != marker,
        _ => true,
    });
}

fn locate_bookmark_markers(
    blocks: &[BlockNode],
    bookmark: BookmarkId,
) -> Option<(MarkerSite, MarkerSite)> {
    let mut start = None;
    let mut end = None;
    scan_bookmark_markers(blocks, bookmark, &mut start, &mut end);
    Some((start?, end?))
}

fn scan_bookmark_markers(
    blocks: &[BlockNode],
    bookmark: BookmarkId,
    start: &mut Option<MarkerSite>,
    end: &mut Option<MarkerSite>,
) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                let mut offset = 0u32;
                for inline in &paragraph.inlines {
                    match inline {
                        InlineNode::BookmarkStart(m) if m.bookmark == bookmark => {
                            *start = Some(MarkerSite {
                                node: paragraph.id,
                                offset,
                                marker: m.id,
                            });
                        }
                        InlineNode::BookmarkEnd(m) if m.bookmark == bookmark => {
                            *end = Some(MarkerSite {
                                node: paragraph.id,
                                offset,
                                marker: m.id,
                            });
                        }
                        _ => {}
                    }
                    offset = offset.saturating_add(inline_text_len(inline));
                }
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        scan_bookmark_markers(&cell.blocks, bookmark, start, end);
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                scan_bookmark_markers(&sdt.blocks, bookmark, start, end);
            }
            BlockNode::AltChunk(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::IdGenerator;
    use crate::docs::model::v1::LineNumberRestart;
    use crate::docs::model::v1::{
        Definitions, DocGrid, NoteProperties, PageBorders, PageNumbering, PaperSource,
        ParagraphProperties, Revision, RevisionKind, SectionBoundary, SectionColumns, StyleKind,
    };

    fn apply(
        doc: &mut Document,
        ids: &mut IdGenerator,
        op: &Operation,
    ) -> Result<Operation, EditError> {
        super::apply(doc, Mint::reserve(ids, 1).expect("a mint"), op)
    }

    fn n(counter: u64) -> NodeId {
        NodeId::from_parts(7, counter).unwrap()
    }

    fn review_document(paragraphs: usize) -> (Document, Vec<NodeId>) {
        let mut blocks = Vec::with_capacity(paragraphs);
        let mut ids = Vec::with_capacity(paragraphs);
        for index in 0..paragraphs {
            let id = n(index as u64 * 2 + 1_000);
            ids.push(id);
            blocks.push(BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(index as u64 * 2 + 1_001, "abcdefgh")],
            }));
        }
        let document = Document::new(n(1), blocks, Definitions::default()).expect("a document");
        (document, ids)
    }

    fn visits_for_accept_all(paragraphs: usize) -> u64 {
        let (mut document, ids) = review_document(paragraphs);
        let op = Operation::UpdateReviewState {
            paragraphs: ids
                .iter()
                .enumerate()
                .map(|(index, id)| ReviewParagraphState {
                    node: *id,
                    inlines: vec![run(index as u64 * 2 + 1_001, "abcdefg")],
                })
                .collect(),
            comments: None,
        };
        reset_block_visits();
        let mint = Mint::reserve(&mut IdGenerator::new(9), 1).expect("a mint");
        super::apply(&mut document, mint, &op).expect("accept-all applies");
        block_visits()
    }

    #[test]
    fn accepting_every_change_is_linear_in_the_document_not_quadratic() {
        let small = visits_for_accept_all(100);
        let large = visits_for_accept_all(200);
        assert!(
            small > 0,
            "the meter read zero, so this guard measures nothing"
        );
        assert!(
            (large as f64) < 2.6 * (small as f64),
            "accept-all grew faster than the document: {small} visits at 100 paragraphs, \
             {large} at 200. A quadratic path lands near 4x here"
        );
        assert!(
            (large as f64) > 1.5 * (small as f64),
            "the work did not grow with the document at all ({small} then {large}), so the \
             walk is not visiting the paragraphs and this guard would pass over an operation \
             that swapped nothing"
        );
    }

    #[test]
    fn an_accept_all_naming_a_paragraph_that_is_not_there_swaps_nothing() {
        let (mut document, ids) = review_document(3);
        let before = document.clone();
        let op = Operation::UpdateReviewState {
            paragraphs: vec![
                ReviewParagraphState {
                    node: ids[0],
                    inlines: vec![run(9_001, "changed")],
                },
                ReviewParagraphState {
                    node: n(999_999),
                    inlines: vec![run(9_002, "nowhere")],
                },
            ],
            comments: None,
        };
        let mint = Mint::reserve(&mut IdGenerator::new(9), 1).expect("a mint");
        assert!(matches!(
            super::apply(&mut document, mint, &op),
            Err(EditError::NodeNotFound)
        ));
        assert_eq!(
            document, before,
            "a refused accept-all left the document changed, so the first paragraph was \
             rewritten with nothing to undo it"
        );
    }

    #[test]
    fn the_single_walk_reaches_a_paragraph_inside_a_table_cell() {
        let inner = n(5_000);
        let body = vec![BlockNode::Table(Box::new(Table {
            id: n(4_000),
            properties: Default::default(),
            grid: Vec::new(),
            grid_change: None,
            rows: vec![TableRow {
                id: n(4_001),
                properties: Default::default(),
                cells: vec![TableCell {
                    id: n(4_002),
                    properties: Default::default(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: inner,
                        properties: ParagraphProperties::default().into(),
                        inlines: vec![run(5_001, "in a cell")],
                    })],
                }],
            }],
        }))];
        let mut document = Document::new(n(1), body, Definitions::default()).expect("a document");
        let op = Operation::UpdateReviewState {
            paragraphs: vec![ReviewParagraphState {
                node: inner,
                inlines: vec![run(5_001, "rewritten")],
            }],
            comments: None,
        };
        let mint = Mint::reserve(&mut IdGenerator::new(9), 1).expect("a mint");
        let inverse = super::apply(&mut document, mint, &op).expect("the cell paragraph swaps");
        assert_eq!(
            paragraph_text_of(&document, inner),
            "rewritten",
            "the walk did not reach into the table cell"
        );
        let mint = Mint::reserve(&mut IdGenerator::new(11), 1).expect("a mint");
        super::apply(&mut document, mint, &inverse).expect("the inverse applies");
        assert_eq!(paragraph_text_of(&document, inner), "in a cell");
    }

    fn paragraph_text_of(document: &Document, id: NodeId) -> String {
        find_paragraph_any(document, id)
            .expect("the paragraph is in the document")
            .inlines
            .iter()
            .map(|inline| match inline {
                InlineNode::Run(run) => run.text.clone(),
                _ => String::new(),
            })
            .collect()
    }

    fn run(id: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: n(id),
            properties: RunProperties::default().into(),
            text: text.to_string(),
        })
    }

    fn revision(id: u64, run_id: u64, kind: RevisionKind, text: &str) -> InlineNode {
        InlineNode::Revision(Box::new(Revision {
            id: n(id),
            kind,
            author: Some("Reviewer".to_owned()),
            date: None,
            revision_id: Some(id.to_string()),
            editor_group: None,
            inlines: vec![run(run_id, text)],
        }))
    }

    fn para(id: u64, inlines: Vec<InlineNode>) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: n(id),
            properties: ParagraphProperties::default().into(),
            inlines,
        })
    }

    fn doc(paragraphs: Vec<BlockNode>) -> Document {
        Document::new(n(1000), paragraphs, Definitions::default()).expect("valid document")
    }

    fn external(url: &str) -> HyperlinkTarget {
        HyperlinkTarget::External(crate::docs::model::v1::ExternalTarget {
            url: url.to_owned(),
            anchor: None,
        })
    }

    fn runs_text(inlines: &[InlineNode]) -> String {
        inlines
            .iter()
            .filter_map(|inline| match inline {
                InlineNode::Run(run) => Some(run.text.clone()),
                _ => None,
            })
            .collect()
    }

    fn text_of(document: &Document, id: NodeId) -> String {
        fn walk(blocks: &[BlockNode], id: NodeId) -> Option<String> {
            for block in blocks {
                match block {
                    BlockNode::Paragraph(p) if p.id == id => {
                        return Some(
                            p.inlines
                                .iter()
                                .filter_map(|i| match i {
                                    InlineNode::Run(r) => Some(r.text.clone()),
                                    _ => None,
                                })
                                .collect(),
                        );
                    }
                    BlockNode::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                if let Some(s) = walk(&cell.blocks, id) {
                                    return Some(s);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        walk(document.body(), id).unwrap_or_default()
    }

    #[test]
    fn set_extent_resizes_an_inline_drawing_and_inverse_restores_it() {
        use crate::docs::model::v1::{Drawing, Extent, MediaId, MediaReference};
        let media = MediaId::new(NodeId::from_parts(7, 900).unwrap());
        let drawing_id = n(50);
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let mut d = Document::new(
            n(1000),
            vec![BlockNode::Paragraph(Paragraph {
                id: n(2),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    run(3, "before"),
                    InlineNode::Drawing(Box::new(Drawing {
                        hyperlink: None,
                        opacity: None,
                        id: drawing_id,
                        media,
                        extent: Some(Extent {
                            width_emu: 914_400,
                            height_emu: 457_200,
                        }),
                        descr: None,
                        crop: None,
                        border: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    })),
                ],
            })],
            definitions,
        )
        .expect("valid document with a registered media part");
        let mut ids = IdGenerator::new(9);

        let new_extent = Some(Extent {
            width_emu: 1_828_800,
            height_emu: 914_400,
        });
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetExtent {
                object: drawing_id,
                extent: new_extent,
            },
        )
        .expect("resize the drawing");
        assert_eq!(
            inverse,
            Operation::SetExtent {
                object: drawing_id,
                extent: Some(Extent {
                    width_emu: 914_400,
                    height_emu: 457_200,
                }),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("undo the resize");
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        let InlineNode::Drawing(drawing) = &p.inlines[1] else {
            panic!("the drawing is intact");
        };
        assert_eq!(drawing.extent.unwrap().width_emu, 914_400);

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetExtent {
                    object: n(999),
                    extent: new_extent,
                },
            ),
            Err(EditError::NodeNotFound)
        ));
    }

    #[test]
    fn set_group_geometry_retains_the_complete_exact_inverse() {
        let group_id = n(70);
        let mut d = doc(vec![shape_paragraph(2, 70, 71)]);
        let mut ids = IdGenerator::new(9);
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            unreachable!()
        };
        let InlineNode::Group(group) = &paragraph.inlines[0] else {
            panic!("shape group");
        };
        let original_extent = group.extent;
        let original_transform = group.transform;
        let extent = Extent {
            width_emu: 1_828_800,
            height_emu: 1_371_600,
        };
        let mut transform = original_transform;
        transform.offset.x_emu = 123_400;
        transform.offset.y_emu = -56_700;
        transform.extent = extent;

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetGroupGeometry {
                object: group_id,
                extent,
                transform,
            },
        )
        .expect("replace the group geometry");
        assert_eq!(
            inverse,
            Operation::SetGroupGeometry {
                object: group_id,
                extent: original_extent,
                transform: original_transform,
            }
        );

        apply(&mut d, &mut ids, &inverse).expect("restore the group geometry");
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            unreachable!()
        };
        let InlineNode::Group(group) = &paragraph.inlines[0] else {
            panic!("shape group survived");
        };
        assert_eq!(group.extent, original_extent);
        assert_eq!(group.transform, original_transform);
    }

    #[test]
    fn set_anchor_moves_and_rewraps_a_floating_drawing_with_exact_inverse() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, AnchoredDrawing, DrawingAnchor, Extent,
            HorizontalAnchor, HorizontalPosition, MediaId, MediaReference, VerticalAnchor,
            VerticalPosition, WrapDistances, WrapMode,
        };
        let media = MediaId::new(NodeId::from_parts(7, 901).unwrap());
        let float_id = n(60);
        let original = DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Column,
                position: HorizontalPosition::Offset(100_000),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(50_000),
            },
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        };
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let mut d = Document::new(
            n(1000),
            vec![BlockNode::Paragraph(Paragraph {
                id: n(2),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    run(3, "anchor"),
                    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                        hyperlink: None,
                        opacity: None,
                        id: float_id,
                        media,
                        extent: Extent {
                            width_emu: 914_400,
                            height_emu: 457_200,
                        },
                        anchor: original.clone(),
                        descr: None,
                        relative_height: None,
                        crop: None,
                        border: None,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    })),
                ],
            })],
            definitions,
        )
        .expect("valid document with a floating drawing");
        let mut ids = IdGenerator::new(9);

        let moved = DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Offset(2_000_000),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Page,
                position: VerticalPosition::Offset(3_000_000),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: true,
            allow_overlap: true,
        };
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetAnchor {
                object: float_id,
                anchor: Box::new(moved.clone()),
            },
        )
        .expect("move + re-wrap the float");
        assert_eq!(
            inverse,
            Operation::SetAnchor {
                object: float_id,
                anchor: Box::new(original.clone()),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("undo the move");
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        let InlineNode::AnchoredDrawing(drawing) = &p.inlines[1] else {
            panic!("the float is intact");
        };
        assert_eq!(drawing.anchor, original);

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetAnchor {
                    object: n(3),
                    anchor: Box::new(moved),
                },
            ),
            Err(EditError::NodeNotFound)
        ));
    }

    fn media_defs(media: crate::docs::model::v1::MediaId) -> Definitions {
        use crate::docs::model::v1::MediaReference;
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        definitions
    }

    fn drawing(
        id: u64,
        media: crate::docs::model::v1::MediaId,
        descr: Option<String>,
        crop: Option<CropRect>,
    ) -> InlineNode {
        use crate::docs::model::v1::{Drawing, Extent};
        InlineNode::Drawing(Box::new(Drawing {
            hyperlink: None,
            opacity: None,
            id: n(id),
            media,
            extent: Some(Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            }),
            descr,
            crop,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }))
    }

    #[test]
    fn set_image_crop_sets_clears_clamps_and_round_trips() {
        use crate::docs::model::v1::{CROP_MAX, MediaId};
        let media = MediaId::new(NodeId::from_parts(7, 900).unwrap());
        let drawing_id = n(50);
        let mut d = Document::new(
            n(1000),
            vec![para(
                2,
                vec![run(3, "before"), drawing(50, media, None, None)],
            )],
            media_defs(media),
        )
        .expect("valid document with a registered media part");
        let mut ids = IdGenerator::new(9);

        let requested = CropRect {
            left: 10_000,
            top: 20_000,
            right: 5_000,
            bottom: 999_999,
        };
        let stored = CropRect {
            left: 10_000,
            top: 20_000,
            right: 5_000,
            bottom: CROP_MAX,
        };
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetImageCrop {
                object: drawing_id,
                crop: Some(requested),
            },
        )
        .expect("crop the drawing");
        assert_eq!(
            inverse,
            Operation::SetImageCrop {
                object: drawing_id,
                crop: None,
            }
        );
        let crop_of = |doc: &Document| {
            let BlockNode::Paragraph(p) = &doc.body()[0] else {
                unreachable!()
            };
            let InlineNode::Drawing(dr) = &p.inlines[1] else {
                panic!("the drawing is intact");
            };
            dr.crop
        };
        assert_eq!(crop_of(&d), Some(stored));

        apply(&mut d, &mut ids, &inverse).expect("undo the crop");
        assert_eq!(crop_of(&d), None);
        let clear = apply(
            &mut d,
            &mut ids,
            &Operation::SetImageCrop {
                object: drawing_id,
                crop: Some(requested),
            },
        )
        .expect("redo the crop");
        assert_eq!(crop_of(&d), Some(stored));

        assert_eq!(
            clear,
            Operation::SetImageCrop {
                object: drawing_id,
                crop: None,
            }
        );
        let restore = apply(
            &mut d,
            &mut ids,
            &Operation::SetImageCrop {
                object: drawing_id,
                crop: None,
            },
        )
        .expect("clear the crop");
        assert_eq!(crop_of(&d), None);
        assert_eq!(
            restore,
            Operation::SetImageCrop {
                object: drawing_id,
                crop: Some(stored),
            }
        );

        apply(
            &mut d,
            &mut ids,
            &Operation::SetImageCrop {
                object: drawing_id,
                crop: Some(CropRect::default()),
            },
        )
        .expect("identity crop is a no-op clear");
        assert_eq!(crop_of(&d), None);

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetImageCrop {
                    object: n(999),
                    crop: Some(stored),
                },
            ),
            Err(EditError::NodeNotFound)
        ));
    }

    #[test]
    fn set_object_locks_writes_the_side_table_and_its_inverse_restores_it_exactly() {
        use crate::docs::model::v1::{LockFlags, MediaId};
        let media = MediaId::new(NodeId::from_parts(7, 902).unwrap());
        let picture = n(50);
        let mut d = Document::new(
            n(1000),
            vec![para(2, vec![drawing(50, media, None, None)])],
            media_defs(media),
        )
        .expect("valid document with a registered media part");
        let mut ids = IdGenerator::new(9);
        let word = ObjectLocks {
            frame: LockFlags {
                no_change_aspect: true,
                ..LockFlags::default()
            },
            object: LockFlags::default(),
        };

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectLocks {
                object: picture,
                locks: word,
            },
        )
        .expect("lock the picture's aspect ratio");
        assert!(
            d.definitions().locks_aspect_ratio(picture),
            "the lock is what the resize grips read"
        );
        assert_eq!(
            inverse,
            Operation::SetObjectLocks {
                object: picture,
                locks: ObjectLocks::default(),
            }
        );
        d.validate()
            .expect("the entry the lock created is a valid one");

        apply(&mut d, &mut ids, &inverse).expect("undo the lock");
        assert!(!d.definitions().locks_aspect_ratio(picture));
        assert!(
            d.definitions().object_names.get(&picture).is_none(),
            "no empty entry is left behind"
        );
        d.validate().expect("valid after the undo");

        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectLocks {
                object: picture,
                locks: word,
            },
        )
        .expect("lock again");
        d.definitions_mut()
            .object_names
            .get_mut(&picture)
            .expect("the entry")
            .name = Some("Logo".to_owned());
        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectLocks {
                object: picture,
                locks: ObjectLocks::default(),
            },
        )
        .expect("clear the lock");
        assert_eq!(
            d.definitions()
                .object_names
                .get(&picture)
                .and_then(|entry| entry.name.clone()),
            Some("Logo".to_owned())
        );

        for stranger in [n(2), n(4040)] {
            assert_eq!(
                apply(
                    &mut d,
                    &mut ids,
                    &Operation::SetObjectLocks {
                        object: stranger,
                        locks: word,
                    },
                ),
                Err(EditError::NodeNotFound)
            );
            assert!(d.definitions().object_names.get(&stranger).is_none());
        }
    }

    #[test]
    fn set_object_descr_sets_clears_round_trips_and_bounds_length() {
        use crate::docs::model::v1::{MAX_DESCR_BYTES, MediaId};
        let media = MediaId::new(NodeId::from_parts(7, 901).unwrap());
        let drawing_id = n(50);
        let mut d = Document::new(
            n(1000),
            vec![para(2, vec![drawing(50, media, None, None)])],
            media_defs(media),
        )
        .expect("valid document with a registered media part");
        let mut ids = IdGenerator::new(9);

        let descr_of = |doc: &Document| {
            let BlockNode::Paragraph(p) = &doc.body()[0] else {
                unreachable!()
            };
            let InlineNode::Drawing(dr) = &p.inlines[0] else {
                panic!("the drawing is intact");
            };
            dr.descr.clone()
        };

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectDescr {
                object: drawing_id,
                descr: Some("Company logo".to_owned()),
            },
        )
        .expect("set the alt text");
        assert_eq!(
            inverse,
            Operation::SetObjectDescr {
                object: drawing_id,
                descr: None,
            }
        );
        assert_eq!(descr_of(&d), Some("Company logo".to_owned()));

        apply(&mut d, &mut ids, &inverse).expect("undo the alt text");
        assert_eq!(descr_of(&d), None);
        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectDescr {
                object: drawing_id,
                descr: Some("Company logo".to_owned()),
            },
        )
        .expect("redo the alt text");
        assert_eq!(descr_of(&d), Some("Company logo".to_owned()));

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetObjectDescr {
                    object: drawing_id,
                    descr: Some(String::new()),
                },
            ),
            Err(EditError::ValueTooLarge)
        ));
        assert_eq!(descr_of(&d), Some("Company logo".to_owned()));

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetObjectDescr {
                    object: drawing_id,
                    descr: Some("x".repeat(MAX_DESCR_BYTES + 1)),
                },
            ),
            Err(EditError::ValueTooLarge)
        ));
        assert_eq!(descr_of(&d), Some("Company logo".to_owned()));
    }

    #[test]
    fn object_descr_reads_the_current_alt_text() {
        use crate::docs::model::v1::MediaId;
        let media = MediaId::new(NodeId::from_parts(7, 903).unwrap());
        let drawing_id = n(50);
        let with_alt = Document::new(
            n(1000),
            vec![para(
                2,
                vec![drawing(50, media, Some("Company logo".to_owned()), None)],
            )],
            media_defs(media),
        )
        .expect("valid document");
        assert_eq!(
            object_descr(&with_alt, drawing_id),
            Some("Company logo".to_owned())
        );
        assert_eq!(object_descr(&with_alt, n(999)), None);
        let without_alt = Document::new(
            n(1001),
            vec![para(2, vec![drawing(50, media, None, None)])],
            media_defs(media),
        )
        .expect("valid document");
        assert_eq!(object_descr(&without_alt, drawing_id), None);
    }

    #[test]
    fn insert_inline_object_splits_the_run_and_inverse_removes_the_drawing() {
        use crate::docs::model::v1::MediaId;
        let media = MediaId::new(NodeId::from_parts(7, 950).unwrap());
        let drawing_id = n(60);
        let mut d = Document::new(
            n(1000),
            vec![para(2, vec![run(3, "AB")])],
            media_defs(media),
        )
        .expect("valid document with registered media");
        let original = d.clone();
        let mut ids = IdGenerator::new(30);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertInlineObject {
                at: Pos::new(n(2), 1),
                node: Box::new(drawing(60, media, None, None)),
            },
        )
        .expect("insert the image");
        assert!(
            inlines_of(&d, n(2))
                .iter()
                .any(|i| matches!(i, InlineNode::Drawing(dr) if dr.id == drawing_id)),
            "the drawing was inserted"
        );
        assert_eq!(
            text_of(&d, n(2)),
            "AB",
            "the run's text is preserved across the split"
        );
        assert!(
            matches!(inverse, Operation::RemoveInlineObject { object } if object == drawing_id)
        );

        apply(&mut d, &mut ids, &inverse).expect("remove the image (inverse)");
        let restored = inlines_of(&d, n(2));
        assert_eq!(restored.len(), 1, "the split run coalesced back to one run");
        assert!(matches!(&restored[0], InlineNode::Run(_)));
        assert_eq!(text_of(&d, n(2)), "AB");
        assert!(
            !restored.iter().any(|i| matches!(i, InlineNode::Drawing(_))),
            "the drawing is gone"
        );
        d.validate()
            .expect("the document is valid after the round trip");
        let _ = original;
    }

    #[test]
    fn delete_object_removes_an_inline_drawing_and_inverse_restores_it() {
        use crate::docs::model::v1::MediaId;
        let media = MediaId::new(NodeId::from_parts(7, 902).unwrap());
        let drawing_id = n(50);
        let original = drawing(50, media, Some("Alt".to_owned()), None);
        let bold_before = InlineNode::Run(Run {
            id: n(3),
            properties: RunProperties {
                bold: Some(true),
                ..RunProperties::default()
            }
            .into(),
            text: "before".to_owned(),
        });
        let mut d = Document::new(
            n(1000),
            vec![para(
                2,
                vec![bold_before, original.clone(), run(4, "after")],
            )],
            media_defs(media),
        )
        .expect("valid document with an inline drawing");
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteObject { object: drawing_id },
        )
        .expect("delete the drawing");
        assert_eq!(
            inverse,
            Operation::InsertObjectNode {
                owner: n(2),
                index: 1,
                node: Box::new(original.clone()),
            }
        );
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        assert_eq!(p.inlines.len(), 2);
        assert!(!p.inlines.iter().any(|node| node.id() == drawing_id));

        let redo = apply(&mut d, &mut ids, &inverse).expect("undo the delete");
        assert_eq!(redo, Operation::DeleteObject { object: drawing_id });
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        assert_eq!(p.inlines.len(), 3);
        assert_eq!(p.inlines[1], original);

        apply(&mut d, &mut ids, &redo).expect("redo the delete");
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        assert_eq!(p.inlines.len(), 2);

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::DeleteObject { object: n(999) }
            ),
            Err(EditError::NodeNotFound)
        ));

        let wedged_id = n(80);
        let mut wedged = Document::new(
            n(1001),
            vec![para(
                5,
                vec![
                    run(6, "left"),
                    drawing(80, media, None, None),
                    run(7, "right"),
                ],
            )],
            media_defs(media),
        )
        .expect("valid document with a wedged drawing");
        assert!(matches!(
            apply(
                &mut wedged,
                &mut ids,
                &Operation::DeleteObject { object: wedged_id },
            ),
            Err(EditError::Unsupported)
        ));
        let BlockNode::Paragraph(p) = &wedged.body()[0] else {
            unreachable!()
        };
        assert_eq!(p.inlines.len(), 3);
        assert_eq!(p.inlines[1].id(), wedged_id);
    }

    #[test]
    fn delete_object_removes_an_anchored_float_and_rejects_emptying_a_wrapper() {
        use crate::docs::model::v1::{
            AnchorHorizontal, AnchorVertical, AnchoredDrawing, DrawingAnchor, Extent,
            HorizontalAnchor, HorizontalPosition, MediaId, VerticalAnchor, VerticalPosition,
            WrapDistances, WrapMode,
        };
        let media = MediaId::new(NodeId::from_parts(7, 903).unwrap());
        let float_id = n(60);
        let float = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: float_id,
            media,
            extent: Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Page,
                    position: HorizontalPosition::Offset(100_000),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Page,
                    position: VerticalPosition::Offset(50_000),
                },
                wrap: WrapMode::None,
                wrap_text: None,
                wrap_distances: WrapDistances::default(),
                wrap_polygon: None,
                behind_doc: true,
                allow_overlap: true,
            },
            descr: None,
            relative_height: None,
            crop: None,
            border: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
        }));
        let linked_id = n(70);
        let linked_drawing = drawing(70, media, None, None);
        let hyperlink = InlineNode::Hyperlink(Box::new(Hyperlink {
            id: n(71),
            target: external("https://example.com"),
            tooltip: None,
            inlines: vec![linked_drawing],
            history: false,
        }));
        let mut d = Document::new(
            n(1000),
            vec![
                para(2, vec![run(3, "anchor"), float.clone()]),
                para(4, vec![hyperlink]),
            ],
            media_defs(media),
        )
        .expect("valid document with a floating drawing");
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteObject { object: float_id },
        )
        .expect("delete the float");
        assert_eq!(
            inverse,
            Operation::InsertObjectNode {
                owner: n(2),
                index: 1,
                node: Box::new(float.clone()),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("undo the float delete");
        let BlockNode::Paragraph(p) = &d.body()[0] else {
            unreachable!()
        };
        assert_eq!(p.inlines[1], float);

        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::DeleteObject { object: linked_id }
            ),
            Err(EditError::Unsupported)
        ));
        let BlockNode::Paragraph(p) = &d.body()[1] else {
            unreachable!()
        };
        let InlineNode::Hyperlink(link) = &p.inlines[0] else {
            panic!("the hyperlink is intact");
        };
        assert_eq!(link.inlines.len(), 1);
        assert_eq!(link.inlines[0].id(), linked_id);
    }

    #[test]
    fn cropped_and_alt_texted_image_survives_a_model_write_reopen() {
        use crate::docs::model::v1::MediaId;
        let media = MediaId::new(NodeId::from_parts(7, 904).unwrap());
        let crop = CropRect {
            left: 10_000,
            top: 20_000,
            right: 5_000,
            bottom: 15_000,
        };
        let m1 = Document::new(
            n(1000),
            vec![para(
                2,
                vec![drawing(
                    50,
                    media,
                    Some("Quarterly chart".to_owned()),
                    Some(crop),
                )],
            )],
            media_defs(media),
        )
        .expect("valid document with a cropped, alt-texted image");
        let json = serde_json::to_string(&m1).expect("serialize the model");
        let m2: Document = serde_json::from_str(&json).expect("reopen the model");
        assert_eq!(m1, m2);
    }

    #[test]
    fn insert_blocks_splices_a_sequence_and_inverse_removes_it() {
        let mut d = doc(vec![
            para(2, vec![run(3, "one")]),
            para(4, vec![run(5, "two")]),
        ]);
        let mut ids = IdGenerator::new(9);

        let inserted = vec![para(6, vec![run(7, "A")]), para(8, vec![run(9, "B")])];
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertBlocks {
                container: None,
                index: 1,
                blocks: inserted.clone(),
            },
        )
        .expect("insert blocks");
        assert_eq!(d.body().len(), 4, "two blocks spliced in");
        assert_eq!(text_of(&d, n(6)), "A");
        assert_eq!(text_of(&d, n(8)), "B");
        assert_eq!(
            inverse,
            Operation::DeleteBlocks {
                container: None,
                index: 1,
                count: 2,
            }
        );

        let redo = apply(&mut d, &mut ids, &inverse).expect("delete blocks");
        assert_eq!(d.body().len(), 2, "the two inserted blocks are gone");
        assert_eq!(text_of(&d, n(2)), "one");
        assert_eq!(text_of(&d, n(4)), "two");
        assert_eq!(
            redo,
            Operation::InsertBlocks {
                container: None,
                index: 1,
                blocks: inserted,
            }
        );
        apply(&mut d, &mut ids, &redo).expect("redo");
        assert_eq!(d.body().len(), 4);
        assert_eq!(text_of(&d, n(6)), "A");
    }

    #[test]
    fn insert_blocks_rejects_an_out_of_range_index_and_empty_edit() {
        let mut d = doc(vec![para(2, vec![run(3, "x")])]);
        let mut ids = IdGenerator::new(9);
        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertBlocks {
                    container: None,
                    index: 9,
                    blocks: vec![para(4, vec![run(5, "y")])],
                },
            ),
            Err(EditError::OffsetOutOfRange)
        ));
        assert!(matches!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertBlocks {
                    container: None,
                    index: 0,
                    blocks: Vec::new(),
                },
            ),
            Err(EditError::EmptyEdit)
        ));
    }

    #[test]
    fn insert_splices_and_inverse_removes() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Helloworld")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 5),
                text: " brave ".to_string(),
            },
        )
        .unwrap();
        assert_eq!(text_of(&d, p), "Hello brave world");
        assert_eq!(
            inverse,
            Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 5),
                    end: Pos::new(p, 12),
                },
            }
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(text_of(&d, p), "Helloworld");
    }

    #[test]
    fn edits_after_hidden_deletion_use_final_projected_offsets() {
        let p = n(2);
        let mut d = doc(vec![para(
            2,
            vec![
                revision(3, 4, RevisionKind::Deletion, "removed"),
                run(5, "B"),
            ],
        )]);
        let mut ids = IdGenerator::new(9);
        let paragraph = find_paragraph(d.body(), p).expect("paragraph");
        assert_eq!(paragraph_text_len(paragraph), 1);

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 0),
                text: "A".to_owned(),
            },
        )
        .expect("insert at projected start");
        assert_eq!(text_of(&d, p), "AB");
        let paragraph = find_paragraph(d.body(), p).expect("paragraph");
        assert_eq!(paragraph_text_len(paragraph), 2);
    }

    #[test]
    fn set_hyperlink_create_update_remove_and_inverse_are_exact() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello world")])]);
        let mut ids = IdGenerator::new(9);
        let range = Range {
            start: Pos::new(p, 6),
            end: Pos::new(p, 11),
        };

        let original = d.clone();
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetHyperlink {
                range,
                id: n(4),
                target: Some(external("https://example.com/one")),
                tooltip: Some("Example".to_owned()),
            },
        )
        .unwrap();
        d.validate().unwrap();
        let para = find_paragraph(d.body(), p).unwrap();
        let InlineNode::Hyperlink(link) = &para.inlines[1] else {
            panic!("selected text was not wrapped");
        };
        assert_eq!(link.id, n(4));
        assert_eq!(link.target, external("https://example.com/one"));
        assert_eq!(nested_len(&link.inlines), 5);
        let created = d.clone();

        let update_inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetHyperlink {
                range,
                id: n(99),
                target: Some(external("https://example.com/two")),
                tooltip: None,
            },
        )
        .unwrap();
        let para = find_paragraph(d.body(), p).unwrap();
        let InlineNode::Hyperlink(link) = &para.inlines[1] else {
            panic!("existing link disappeared");
        };
        assert_eq!(link.id, n(4), "updates preserve the imported link identity");
        assert_eq!(link.target, external("https://example.com/two"));

        apply(&mut d, &mut ids, &update_inverse).unwrap();
        assert_eq!(d, created, "inverse restores the post-create inline tree");

        let remove_inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetHyperlink {
                range,
                id: n(4),
                target: None,
                tooltip: None,
            },
        )
        .unwrap();
        d.validate().unwrap();
        assert!(
            find_paragraph(d.body(), p)
                .unwrap()
                .inlines
                .iter()
                .all(|inline| !matches!(inline, InlineNode::Hyperlink(_)))
        );
        apply(&mut d, &mut ids, &remove_inverse).unwrap();
        assert!(matches!(
            find_paragraph(d.body(), p).unwrap().inlines[1],
            InlineNode::Hyperlink(_)
        ));

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d, original);
    }

    #[test]
    fn set_hyperlink_rejects_partial_existing_wrapper_without_mutation() {
        let p = n(2);
        let linked = InlineNode::Hyperlink(Box::new(Hyperlink {
            id: n(4),
            target: external("https://example.com"),
            tooltip: None,
            inlines: vec![run(5, "linked")],
            history: false,
        }));
        let mut d = doc(vec![para(2, vec![run(3, "A "), linked])]);
        let before = d.clone();
        let mut ids = IdGenerator::new(9);
        let result = apply(
            &mut d,
            &mut ids,
            &Operation::SetHyperlink {
                range: Range {
                    start: Pos::new(p, 3),
                    end: Pos::new(p, 8),
                },
                id: n(6),
                target: Some(external("https://other.example")),
                tooltip: None,
            },
        );
        assert_eq!(result, Err(EditError::Unsupported));
        assert_eq!(d, before);
    }

    #[test]
    fn delete_within_run_and_inverse_reinserts() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello world")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 5),
                    end: Pos::new(p, 11),
                },
            },
        )
        .unwrap();
        assert_eq!(text_of(&d, p), "Hello");
        assert_eq!(
            inverse,
            Operation::InsertText {
                at: Pos::new(p, 5),
                text: " world".to_string(),
            }
        );
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(text_of(&d, p), "Hello world");
    }

    fn runs_of(document: &Document, id: NodeId) -> Vec<(String, Option<bool>)> {
        document
            .body()
            .iter()
            .find_map(|b| match b {
                BlockNode::Paragraph(p) if p.id == id => Some(
                    p.inlines
                        .iter()
                        .filter_map(|i| match i {
                            InlineNode::Run(r) => Some((r.text.clone(), r.properties.bold)),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    #[test]
    fn format_splits_runs_and_undo_restores() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "HelloWorld")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 0),
                    end: Pos::new(p, 5),
                },
                delta: FormatDelta {
                    bold: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .unwrap();
        assert_eq!(
            runs_of(&d, p),
            vec![
                ("Hello".to_string(), Some(true)),
                ("World".to_string(), None),
            ]
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(runs_of(&d, p), vec![("HelloWorld".to_string(), None)]);
    }

    #[test]
    fn run_direction_formats_only_the_selection_and_undo_restores_it() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "abcd")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(9);
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 3),
                },
                delta: FormatDelta {
                    rtl: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .unwrap();
        let paragraph = d.paragraph(p).unwrap();
        let actual: Vec<_> = paragraph
            .inlines
            .iter()
            .map(|inline| {
                let InlineNode::Run(run) = inline else {
                    panic!("run")
                };
                (run.text.as_str(), run.properties.rtl)
            })
            .collect();
        assert_eq!(actual, vec![("a", None), ("bc", Some(true)), ("d", None)]);
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d, original);
    }

    #[test]
    fn typed_underline_format_sets_clears_and_undoes_exactly() {
        let p = n(2);
        let original = para(2, vec![run(3, "abcd")]);
        let mut d = doc(vec![original.clone()]);
        let mut ids = IdGenerator::new(9);
        let red = RgbColor {
            r: 0xcc,
            g: 0x11,
            b: 0x22,
        };

        let undo_set = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 3),
                },
                delta: FormatDelta {
                    underline: Some(true),
                    underline_style: Some(Some(UnderlineStyle::Double)),
                    underline_color: Some(Some(red)),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("set a typed underline");

        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            panic!("paragraph");
        };
        assert_eq!(paragraph.inlines.len(), 3, "range boundaries split exactly");
        let InlineNode::Run(underlined) = &paragraph.inlines[1] else {
            panic!("middle run");
        };
        assert_eq!(underlined.text, "bc");
        assert_eq!(underlined.properties.underline, Some(true));
        assert_eq!(
            underlined.properties.underline_style,
            Some(UnderlineStyle::Double)
        );
        assert_eq!(underlined.properties.underline_color, Some(red));

        let undo_clear = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 3),
                },
                delta: FormatDelta {
                    underline_style: Some(None),
                    underline_color: Some(None),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("clear direct underline details");
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            panic!("paragraph");
        };
        let InlineNode::Run(underlined) = &paragraph.inlines[1] else {
            panic!("middle run");
        };
        assert_eq!(underlined.properties.underline, Some(true));
        assert_eq!(underlined.properties.underline_style, None);
        assert_eq!(underlined.properties.underline_color, None);

        apply(&mut d, &mut ids, &undo_clear).expect("undo clear");
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            panic!("paragraph");
        };
        let InlineNode::Run(underlined) = &paragraph.inlines[1] else {
            panic!("middle run");
        };
        assert_eq!(
            underlined.properties.underline_style,
            Some(UnderlineStyle::Double)
        );
        assert_eq!(underlined.properties.underline_color, Some(red));

        apply(&mut d, &mut ids, &undo_set).expect("undo set");
        assert_eq!(d.body(), &[original]);
    }

    #[test]
    fn clear_formatting_restores_direct_defaults_and_undoes() {
        let p = n(2);
        let mut styled = run(3, "Styled text");
        if let InlineNode::Run(run) = &mut styled {
            run.properties.bold = Some(true);
            run.properties.italic = Some(true);
            run.properties.size_half_points = Some(28);
        }
        let original = styled.clone();
        let mut d = doc(vec![para(2, vec![styled])]);
        let mut ids = IdGenerator::new(9);
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::ClearFormatting {
                range: Range {
                    start: Pos::new(p, 0),
                    end: Pos::new(p, 11),
                },
            },
        )
        .unwrap();
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            panic!("expected paragraph");
        };
        let InlineNode::Run(cleared) = &paragraph.inlines[0] else {
            panic!("expected cleared run");
        };
        assert_eq!(cleared.properties, RunProperties::default());
        apply(&mut d, &mut ids, &inverse).unwrap();
        let BlockNode::Paragraph(paragraph) = &d.body()[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(paragraph.inlines[0], original);
    }

    #[test]
    fn inserted_text_cannot_carry_characters_xml_forbids() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 5),
                text: "\u{0}A\u{b}B\u{c}C\u{7}".to_owned(),
            },
        )
        .expect("the insert still succeeds; only the unrepresentable is dropped");

        let text = text_of(&d, p);
        assert_eq!(text, "HelloABC", "the readable text survives intact");
        assert!(
            !text
                .chars()
                .any(|c| c < ' ' && c != '\t' && c != '\n' && c != '\r'),
            "no XML-forbidden character reaches the model: {text:?}"
        );
        d.validate().expect("the document stays valid");
    }

    #[test]
    fn the_inverse_of_a_sanitised_insert_removes_the_sanitised_range() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 5),
                text: "\u{0}World\u{b}".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(text_of(&d, p), "HelloWorld");

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(
            text_of(&d, p),
            "Hello",
            "undo restores exactly the prior text"
        );
    }

    #[test]
    fn a_refused_delete_leaves_the_paragraph_untouched() {
        use crate::docs::model::v1::Symbol;

        let p = n(2);
        let mut d = doc(vec![BlockNode::Paragraph(Paragraph {
            id: p,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(3, "ab"),
                InlineNode::Symbol(Box::new(Symbol {
                    id: n(4),
                    font: "Wingdings".to_owned(),
                    char: 0x1_F600,
                    properties: RunProperties::default().into(),
                })),
                run(5, "cd"),
            ],
        })]);
        let mut ids = IdGenerator::new(9);
        let before = d.clone();

        let result = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 0),
                    end: Pos::new(p, 4),
                },
            },
        );

        assert!(
            result.is_err(),
            "a range straddling an atomic leaf is refused"
        );
        assert_eq!(d, before, "a refused delete must not have removed anything");
    }

    #[test]
    fn a_refused_operation_leaves_the_document_unchanged() {
        use crate::docs::model::v1::BookmarkId;
        use crate::docs::model::v1::Symbol;

        let p = n(2);
        let fixture = || {
            doc(vec![
                BlockNode::Paragraph(Paragraph {
                    id: p,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![
                        run(4, "ab"),
                        InlineNode::Symbol(Box::new(Symbol {
                            id: n(5),
                            font: "Wingdings".to_owned(),
                            char: 0x1_F600,
                            properties: RunProperties::default().into(),
                        })),
                        run(6, "cd"),
                    ],
                }),
                para(3, vec![run(7, "second")]),
            ])
        };
        let straddle = Range {
            start: Pos::new(p, 0),
            end: Pos::new(p, 4),
        };
        let beyond = Range {
            start: Pos::new(p, 0),
            end: Pos::new(p, 99),
        };
        let missing = n(9999);

        let refusals: Vec<(&str, Operation)> = vec![
            (
                "InsertText past the end of the paragraph",
                Operation::InsertText {
                    at: Pos::new(p, 99),
                    text: "x".to_owned(),
                },
            ),
            (
                "DeleteText across an atomic leaf",
                Operation::DeleteText { range: straddle },
            ),
            (
                "FormatText past the end of the paragraph",
                Operation::FormatText {
                    range: beyond,
                    delta: FormatDelta {
                        bold: Some(true),
                        ..FormatDelta::default()
                    },
                },
            ),
            (
                "ClearFormatting past the end of the paragraph",
                Operation::ClearFormatting { range: beyond },
            ),
            (
                "SetHyperlink past the end of the paragraph",
                Operation::SetHyperlink {
                    range: beyond,
                    id: n(9000),
                    target: Some(external("https://example.invalid/")),
                    tooltip: None,
                },
            ),
            (
                "SplitParagraph on a node that is not there",
                Operation::SplitParagraph {
                    at: Pos::new(missing, 0),
                    new_id: n(9001),
                    properties: None,
                },
            ),
            (
                "JoinParagraphs with a second that is not there",
                Operation::JoinParagraphs {
                    first: p,
                    second: missing,
                    properties: None,
                },
            ),
            (
                "SetInlines on a node that is not there",
                Operation::SetInlines {
                    node: missing,
                    inlines: vec![run(9002, "x")],
                },
            ),
            (
                "SetParagraphProperties on a node that is not there",
                Operation::SetParagraphProperties {
                    node: missing,
                    properties: Box::new(ParagraphProperties::default()),
                },
            ),
            (
                "DeleteRow on something that is not a table",
                Operation::DeleteRow { table: p, index: 0 },
            ),
            (
                "DeleteColumn on something that is not a table",
                Operation::DeleteColumn { table: p, index: 0 },
            ),
            (
                "DeleteTable on something that is not a table",
                Operation::DeleteTable { table: p },
            ),
            (
                "DeleteObject on a node that is not there",
                Operation::DeleteObject { object: missing },
            ),
            (
                "DeleteBookmark for a bookmark that is not there",
                Operation::DeleteBookmark {
                    bookmark: BookmarkId::new(missing),
                },
            ),
            (
                "RemoveField for a field that is not there",
                Operation::RemoveField { field: missing },
            ),
        ];

        for (what, operation) in refusals {
            let mut d = fixture();
            let before = d.clone();
            let mut ids = IdGenerator::new(9);
            let error = apply(&mut d, &mut ids, &operation)
                .err()
                .unwrap_or_else(|| panic!("{what} must be refused, not applied"));
            assert_eq!(
                d, before,
                "{what} was refused with {error:?} but still changed the document \
                 — `apply`'s \"on Err, doc is unchanged\" contract is broken, and \
                 the editor's single-op path relies on it"
            );
        }
    }

    #[test]
    fn joining_paragraphs_leaves_the_document_valid() {
        let first = n(2);
        let second = n(3);
        let mut d = doc(vec![
            para(2, vec![run(4, "Hello")]),
            para(3, vec![run(5, "World")]),
        ]);
        let mut ids = IdGenerator::new(9);

        assert!(d.validate().is_ok(), "the fixture starts valid");

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::JoinParagraphs {
                first,
                second,
                properties: None,
            },
        )
        .unwrap();

        assert_eq!(text_of(&d, first), "HelloWorld");
        d.validate()
            .expect("a joined paragraph must leave the document valid");

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d.body().len(), 2, "the split restores both paragraphs");
        assert_eq!(text_of(&d, first), "Hello");
        assert_eq!(text_of(&d, second), "World");
        d.validate().expect("the inverse also leaves it valid");
    }

    fn para_props(d: &Document, id: NodeId) -> ParagraphProperties {
        d.body()
            .iter()
            .find_map(|block| match block {
                BlockNode::Paragraph(p) if p.id == id => Some(p.properties.get().clone()),
                _ => None,
            })
            .expect("paragraph present")
    }

    fn para_with(id: u64, text_id: u64, text: &str, properties: ParagraphProperties) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: n(id),
            properties: properties.into(),
            inlines: vec![run(text_id, text)],
        })
    }

    fn centered_with_deleted_mark() -> ParagraphProperties {
        use crate::docs::model::v1::{Alignment, MarkRevision, MarkRevisionKind};
        ParagraphProperties {
            alignment: Some(Alignment::Center),
            mark_revision: Some(Box::new(MarkRevision {
                kind: MarkRevisionKind::Deletion,
                author: Some("Reviewer".to_owned()),
                date: None,
                revision_id: Some("7".to_owned()),
            })),
            ..ParagraphProperties::default()
        }
    }

    #[test]
    fn undoing_a_join_restores_the_second_paragraphs_own_properties() {
        let (first, second) = (n(2), n(4));
        let original = centered_with_deleted_mark();
        let mut d = doc(vec![
            para(2, vec![run(3, "Hello")]),
            para_with(4, 5, "World", original.clone()),
        ]);
        let mut ids = IdGenerator::new(9);
        let before_first = para_props(&d, first);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::JoinParagraphs {
                first,
                second,
                properties: None,
            },
        )
        .unwrap();
        assert_eq!(para_props(&d, first), before_first);

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(text_of(&d, first), "Hello");
        assert_eq!(text_of(&d, second), "World");
        assert_eq!(
            para_props(&d, first),
            before_first,
            "the first paragraph is unchanged"
        );
        assert_eq!(
            para_props(&d, second),
            original,
            "undo must restore the second paragraph's own alignment AND its tracked mark",
        );
    }

    #[test]
    fn enter_moves_a_tracked_mark_revision_to_the_trailing_half_only() {
        let (node, new) = (n(2), n(50));
        let original = centered_with_deleted_mark();
        let mut d = doc(vec![para_with(2, 3, "HelloWorld", original.clone())]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(node, 5),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();
        assert_eq!(
            para_props(&d, new),
            original,
            "the trailing half holds the original mark"
        );
        let leading = para_props(&d, node);
        assert_eq!(
            leading.mark_revision, None,
            "the leading half's mark is new"
        );
        assert_eq!(
            leading.alignment, original.alignment,
            "every other property carries over"
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d.body().len(), 1);
        assert_eq!(text_of(&d, node), "HelloWorld");
        assert_eq!(para_props(&d, node), original);
    }

    #[test]
    fn split_and_join_payloads_are_exact_and_invert_exactly() {
        use crate::docs::model::v1::Alignment;
        let (first, second) = (n(2), n(4));
        let right = ParagraphProperties {
            alignment: Some(Alignment::End),
            ..ParagraphProperties::default()
        };
        let original_second = centered_with_deleted_mark();
        let mut d = doc(vec![
            para(2, vec![run(3, "Hello")]),
            para_with(4, 5, "World", original_second.clone()),
        ]);
        let mut ids = IdGenerator::new(9);
        let snapshot = d.clone();

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::JoinParagraphs {
                first,
                second,
                properties: Some(Box::new(original_second.clone())),
            },
        )
        .unwrap();
        assert_eq!(para_props(&d, first), original_second);
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(
            (text_of(&d, first), text_of(&d, second)),
            ("Hello".into(), "World".into())
        );
        assert_eq!(para_props(&d, first), para_props(&snapshot, first));
        assert_eq!(
            para_props(&d, second),
            original_second,
            "undo of a join with a payload is exact"
        );

        let mut d = doc(vec![para(2, vec![run(3, "HelloWorld")])]);
        let snapshot = d.clone();
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(first, 5),
                new_id: second,
                properties: Some(Box::new(SplitProperties {
                    leading: right.clone(),
                    trailing: original_second.clone(),
                })),
            },
        )
        .unwrap();
        assert_eq!(para_props(&d, first), right);
        assert_eq!(para_props(&d, second), original_second);
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d.body().len(), 1);
        assert_eq!(text_of(&d, first), "HelloWorld");
        assert_eq!(
            para_props(&d, first),
            para_props(&snapshot, first),
            "undo of a split with a payload is exact"
        );
    }

    #[test]
    fn split_and_join_are_inverses() {
        let p = n(2);
        let new = n(50);
        let mut d = doc(vec![para(2, vec![run(3, "HelloWorld")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 5),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();
        assert_eq!(d.body().len(), 2, "one paragraph became two");
        assert_eq!(text_of(&d, p), "Hello");
        assert_eq!(text_of(&d, new), "World");
        assert_eq!(
            inverse,
            Operation::JoinParagraphs {
                first: p,
                second: new,
                properties: Some(Box::new(ParagraphProperties::default())),
            }
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d.body().len(), 1);
        assert_eq!(text_of(&d, p), "HelloWorld");
    }

    #[test]
    fn table_operations_reach_a_table_that_is_not_in_the_body() {
        use crate::docs::model::v1::{
            GridColumn, Table, TableCell, TableCellProperties, TableProperties, TableRow,
            TableRowProperties,
        };

        let header_id = HeaderFooterId::new(n(990));
        let table_id = n(991);
        let row_id = n(992);
        let cell_id = n(993);

        let cell = |id: NodeId, para_id: u64, run_id: u64, text: &str| TableCell {
            id,
            properties: TableCellProperties::default(),
            blocks: vec![para(para_id, vec![run(run_id, text)])],
        };
        let new_row = |row: NodeId, c: NodeId, para_id: u64, run_id: u64| TableRow {
            id: row,
            properties: TableRowProperties::default(),
            cells: vec![cell(c, para_id, run_id, "added")],
        };

        let mut definitions = Definitions::default();
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![BlockNode::Table(Box::new(Table {
                    id: table_id,
                    grid: vec![GridColumn {
                        width_twips: Some(3000),
                    }],
                    grid_change: None,
                    properties: TableProperties::default(),
                    rows: vec![TableRow {
                        id: row_id,
                        properties: TableRowProperties::default(),
                        cells: vec![cell(cell_id, 994, 995, "header cell")],
                    }],
                }))],
            },
        );
        let mut d = Document::new(n(1002), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9000);

        assert!(surface_of(&d, table_id).is_some(), "table id resolves");
        assert!(surface_of(&d, row_id).is_some(), "row id resolves");
        assert!(surface_of(&d, cell_id).is_some(), "cell id resolves");

        apply(
            &mut d,
            &mut ids,
            &Operation::SetTableCellProperties {
                cell: cell_id,
                properties: Box::new(TableCellProperties::default()),
            },
        )
        .expect("cell properties apply to a header table");

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertRow {
                table: table_id,
                index: 1,
                row: Box::new(new_row(n(996), n(997), 998, 999)),
            },
        )
        .expect("a row inserts into a header table");

        let table = find_table(&d, table_id).expect("the header table is still there");
        assert_eq!(table.rows.len(), 2, "the row landed on the header's table");
        d.validate().expect("the document stays valid");

        let header_paragraph = n(994);
        apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark: crate::docs::model::v1::BookmarkId::new(n(1100)),
                name: "in-the-header".to_owned(),
                start: Pos::new(header_paragraph, 0),
                start_id: n(1101),
                end: Pos::new(header_paragraph, 6),
                end_id: n(1102),
            },
        )
        .expect("a bookmark can be created over header text");

        let para = find_paragraph_any(&d, header_paragraph).expect("the header paragraph");
        assert!(
            para.inlines
                .iter()
                .any(|inline| matches!(inline, InlineNode::BookmarkStart(_))),
            "the start marker landed in the header, not the body: {:?}",
            para.inlines
        );
        d.validate().expect("the document is still valid");
    }

    #[test]
    fn caret_run_properties_are_read_from_whichever_surface_owns_them() {
        let header_id = HeaderFooterId::new(n(980));
        let para_id = n(981);
        let mut definitions = Definitions::default();
        let bold_run = InlineNode::Run(Run {
            id: n(982),
            properties: RunProperties {
                bold: Some(true),
                ..RunProperties::default()
            }
            .into(),
            text: "Bold footer text".to_owned(),
        });
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: para_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![bold_run],
                })],
            },
        );
        let d = Document::new(n(1001), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");

        assert_eq!(
            caret_run_properties(&d, para_id, 4).and_then(|p| p.bold),
            Some(true),
            "the header run's own bold, not a default"
        );
        assert!(caret_run_properties(&d, n(2), 1).is_some());
        assert!(caret_run_properties(&d, n(4242), 0).is_none());
    }

    #[test]
    fn paragraph_properties_are_read_from_whichever_surface_owns_them() {
        let header_id = HeaderFooterId::new(n(970));
        let para_id = n(971);
        let mut definitions = Definitions::default();
        let properties = ParagraphProperties {
            alignment: Some(crate::docs::model::v1::Alignment::End),
            ..ParagraphProperties::default()
        };
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: para_id,
                    properties: properties.into(),
                    inlines: vec![run(972, "Right aligned")],
                })],
            },
        );
        let d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");

        assert_eq!(
            paragraph_properties(&d, para_id).and_then(|p| p.alignment),
            Some(crate::docs::model::v1::Alignment::End),
            "the header paragraph's own alignment, not a default"
        );
        assert!(paragraph_properties(&d, n(2)).is_some());
        assert!(paragraph_properties(&d, n(4242)).is_none());
    }

    #[test]
    fn text_ops_reach_a_paragraph_inside_an_inline_text_box() {
        let inner = n(960);
        let box_id = n(961);
        let host = n(2);
        let mut d = doc(vec![BlockNode::Paragraph(Paragraph {
            id: host,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(3, "before"),
                InlineNode::TextBox(Box::new(crate::docs::model::v1::TextBox {
                    hyperlink: None,
                    id: box_id,
                    anchor: None,
                    relative_height: None,
                    extent: None,
                    fill: None,
                    border: None,
                    body_properties: crate::docs::model::v1::TextBoxBodyProperties::default(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: inner,
                        properties: ParagraphProperties::default().into(),
                        inlines: vec![run(962, "Caption")],
                    })],
                    shadow: None,
                })),
            ],
        })]);
        let mut ids = IdGenerator::new(9);

        assert_eq!(
            surface_of(&d, inner),
            Some(Surface::Body),
            "the box lives in the body, so its content resolves to the body surface"
        );

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(inner, 7),
                text: " text".to_owned(),
            },
        )
        .unwrap();

        let paragraph = find_paragraph(d.body(), inner).expect("the box's paragraph");
        assert_eq!(runs_text(&paragraph.inlines), "Caption text");
        assert_eq!(text_of(&d, host), "before");
    }

    #[test]
    fn the_first_page_flag_toggles_and_restores() {
        let mut definitions = Definitions::default();
        let mut boundary = section(950);
        boundary.title_page = None;
        let section_id = boundary.id;
        definitions.sections.push(boundary);
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionTitlePage {
                section: section_id,
                title_page: Some(true),
            },
        )
        .unwrap();
        assert_eq!(d.definitions().sections[0].title_page, Some(true));
        assert_eq!(
            inverse,
            Operation::SetSectionTitlePage {
                section: section_id,
                title_page: None,
            },
            "the inverse carries the value that was there before"
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(d.definitions().sections[0].title_page, None);
    }

    fn line_numbered_document() -> (Document, IdGenerator, SectionId) {
        let mut definitions = Definitions::default();
        let boundary = section(950);
        let section_id = boundary.id;
        definitions.sections.push(boundary);
        let d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        (d, IdGenerator::new(9), section_id)
    }

    #[test]
    fn line_numbering_installs_and_restores() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        let rule = LineNumbering {
            count_by: Some(5),
            start: Some(1),
            distance: Some(360),
            restart: Some(LineNumberRestart::Continuous),
        };

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionLineNumbering {
                section: section_id,
                line_numbering: rule,
            },
        )
        .unwrap();
        assert_eq!(d.definitions().sections[0].line_numbering, rule);
        assert_eq!(
            inverse,
            Operation::SetSectionLineNumbering {
                section: section_id,
                line_numbering: LineNumbering::default(),
            },
            "the inverse carries the rule that was there before"
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(
            d.definitions().sections[0].line_numbering,
            LineNumbering::default(),
            "undo turns numbering back off"
        );
    }

    #[test]
    fn the_empty_rule_is_how_numbering_is_turned_off() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionLineNumbering {
                section: section_id,
                line_numbering: LineNumbering {
                    count_by: Some(1),
                    ..LineNumbering::default()
                },
            },
        )
        .unwrap();

        apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionLineNumbering {
                section: section_id,
                line_numbering: LineNumbering::default(),
            },
        )
        .unwrap();
        assert!(
            d.definitions().sections[0].line_numbering.is_empty(),
            "an empty rule is indistinguishable from no line numbering"
        );
    }

    #[test]
    fn an_out_of_domain_rule_is_refused_without_changing_the_section() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        let good = LineNumbering {
            count_by: Some(2),
            ..LineNumbering::default()
        };
        apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionLineNumbering {
                section: section_id,
                line_numbering: good,
            },
        )
        .unwrap();

        for bad in [
            LineNumbering {
                count_by: Some(40_000),
                ..LineNumbering::default()
            },
            LineNumbering {
                start: Some(-1),
                ..LineNumbering::default()
            },
            LineNumbering {
                count_by: Some(1),
                distance: Some(31_681),
                ..LineNumbering::default()
            },
        ] {
            let outcome = apply(
                &mut d,
                &mut ids,
                &Operation::SetSectionLineNumbering {
                    section: section_id,
                    line_numbering: bad,
                },
            );
            assert!(
                matches!(outcome, Err(EditError::ValueTooLarge)),
                "{bad:?} is outside the model's domain and must be refused"
            );
            assert_eq!(
                d.definitions().sections[0].line_numbering,
                good,
                "a refused edit leaves the previous rule in place, not the bad one"
            );
        }
    }

    fn draft_watermark() -> Watermark {
        Watermark {
            content: crate::docs::model::v1::WatermarkContent::Text(
                crate::docs::model::v1::WatermarkText {
                    text: "DRAFT".to_owned(),
                    font: None,
                    size_half_points: None,
                    color: crate::docs::model::v1::Rgba {
                        r: 192,
                        g: 192,
                        b: 192,
                        a: 255,
                    },
                    bold: false,
                    italic: false,
                    shape_box: None,
                },
            ),
            layout: crate::docs::model::v1::WatermarkLayout::Diagonal,
            semi_transparent: true,
        }
    }

    #[test]
    fn a_watermark_installs_and_undo_removes_it() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        let watermark = draft_watermark();

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionWatermark {
                section: section_id,
                watermark: Some(Box::new(watermark.clone())),
            },
        )
        .unwrap();
        assert_eq!(d.definitions().sections[0].watermark, Some(watermark));
        assert_eq!(
            inverse,
            Operation::SetSectionWatermark {
                section: section_id,
                watermark: None,
            },
            "the inverse carries what was there before — nothing"
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(
            d.definitions().sections[0].watermark,
            None,
            "undo takes the stamp off"
        );
    }

    #[test]
    fn replacing_a_watermark_restores_the_previous_one_on_undo() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        let first = draft_watermark();
        let mut second = draft_watermark();
        let crate::docs::model::v1::WatermarkContent::Text(text) = &mut second.content else {
            panic!("text");
        };
        text.text = "CONFIDENTIAL".to_owned();

        apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionWatermark {
                section: section_id,
                watermark: Some(Box::new(first.clone())),
            },
        )
        .unwrap();
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionWatermark {
                section: section_id,
                watermark: Some(Box::new(second.clone())),
            },
        )
        .unwrap();
        assert_eq!(d.definitions().sections[0].watermark, Some(second));

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(
            d.definitions().sections[0].watermark,
            Some(first),
            "undo restores DRAFT, it does not clear the section"
        );
    }

    #[test]
    fn an_invalid_watermark_is_refused_without_changing_the_section() {
        let (mut d, mut ids, section_id) = line_numbered_document();
        let good = draft_watermark();
        apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionWatermark {
                section: section_id,
                watermark: Some(Box::new(good.clone())),
            },
        )
        .unwrap();

        for bad_text in ["", &"x".repeat(600)] {
            let mut bad = draft_watermark();
            let crate::docs::model::v1::WatermarkContent::Text(text) = &mut bad.content else {
                panic!("text");
            };
            text.text = bad_text.to_owned();
            let outcome = apply(
                &mut d,
                &mut ids,
                &Operation::SetSectionWatermark {
                    section: section_id,
                    watermark: Some(Box::new(bad)),
                },
            );
            assert!(
                matches!(outcome, Err(EditError::ValueTooLarge)),
                "text of {} bytes is outside the model's domain",
                bad_text.len()
            );
            assert_eq!(
                d.definitions().sections[0].watermark,
                Some(good.clone()),
                "a refused edit leaves DRAFT in place, not the bad value"
            );
        }
    }

    #[test]
    fn line_numbering_on_an_unknown_section_is_reported() {
        let (mut d, mut ids, _) = line_numbered_document();
        let outcome = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionLineNumbering {
                section: SectionId::new(n(7777)),
                line_numbering: LineNumbering {
                    count_by: Some(1),
                    ..LineNumbering::default()
                },
            },
        );
        assert!(matches!(outcome, Err(EditError::NodeNotFound)));
    }

    fn shape_paragraph(paragraph: u64, group: u64, shape: u64) -> BlockNode {
        use crate::docs::model::v1::{
            GroupTransform, PointEmu, ShapeGeometry, WordprocessingGroup,
        };

        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        BlockNode::Paragraph(Paragraph {
            id: n(paragraph),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Group(Box::new(WordprocessingGroup {
                hyperlink: None,
                id: n(group),
                anchor: None,
                relative_height: None,
                extent,
                transform: GroupTransform {
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent,
                    child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                    child_extent: extent,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                },
                children: vec![GroupChild::Shape(GroupShape {
                    hyperlink: None,
                    id: n(shape),
                    offset: PointEmu { x_emu: 0, y_emu: 0 },
                    extent,
                    geometry: ShapeGeometry::Rectangle,
                    preset: None,
                    adjustments: Vec::new(),
                    path: None,
                    fill: None,
                    stroke: None,
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                    shadow: None,
                })],
            }))],
        })
    }

    fn solid(r: u8, g: u8, b: u8) -> Fill {
        Fill::Solid(crate::docs::model::v1::Rgba { r, g, b, a: 255 })
    }

    #[test]
    fn an_object_in_a_header_can_be_deleted_described_and_restored() {
        use crate::docs::model::v1::MediaId;

        let media = MediaId::new(NodeId::from_parts(7, 901).unwrap());
        let header_id = HeaderFooterId::new(n(970));
        let paragraph = n(971);
        let image = n(972);
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            crate::docs::model::v1::MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/logo.png".to_owned(),
            },
        );
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: paragraph,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![drawing(972, media, None, None)],
                })],
            },
        );
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectDescr {
                object: image,
                descr: Some("Company logo".to_owned()),
            },
        )
        .expect("a header image is describable");

        let inverse = apply(&mut d, &mut ids, &Operation::DeleteObject { object: image })
            .expect("a header image is deletable");
        assert!(
            d.definitions().headers.get(&header_id).unwrap().blocks[0]
                == BlockNode::Paragraph(Paragraph {
                    id: paragraph,
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                }),
            "the header paragraph is left empty"
        );
        apply(&mut d, &mut ids, &inverse).expect("undo restores it");
        let restored = &d.definitions().headers.get(&header_id).unwrap().blocks[0];
        let BlockNode::Paragraph(restored) = restored else {
            panic!("the header still holds its paragraph");
        };
        assert_eq!(
            restored.inlines.len(),
            1,
            "the image came back to the header"
        );
        assert!(
            d.body().iter().all(|block| match block {
                BlockNode::Paragraph(p) => p.inlines.len() == 1,
                _ => true,
            }),
            "and did not land in the body"
        );
    }

    #[test]
    fn setting_a_shape_fill_is_self_inverse() {
        let mut d = doc(vec![shape_paragraph(2, 3, 4)]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetShapeFill {
                shape: n(4),
                fill: Some(solid(0xc9, 0xd7, 0xf0)),
            },
        )
        .unwrap();
        assert_eq!(
            find_shape(&d, n(4)).unwrap().fill,
            Some(solid(0xc9, 0xd7, 0xf0))
        );
        assert_eq!(
            inverse,
            Operation::SetShapeFill {
                shape: n(4),
                fill: None,
            },
            "the inverse carries the fill that was there before — none"
        );

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(find_shape(&d, n(4)).unwrap().fill, None);
    }

    #[test]
    fn setting_and_clearing_a_shape_outline_is_self_inverse() {
        let mut d = doc(vec![shape_paragraph(2, 3, 4)]);
        let mut ids = IdGenerator::new(9);
        let stroke = ShapeStroke {
            color: crate::docs::model::v1::Rgba {
                r: 0x2a,
                g: 0x4b,
                b: 0x8d,
                a: 255,
            },
            width_emu: 12_700,
            dash: None,
            head_end: None,
            tail_end: None,
        };

        apply(
            &mut d,
            &mut ids,
            &Operation::SetShapeStroke {
                shape: n(4),
                stroke: Some(stroke),
            },
        )
        .unwrap();
        assert_eq!(find_shape(&d, n(4)).unwrap().stroke, Some(stroke));

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetShapeStroke {
                shape: n(4),
                stroke: None,
            },
        )
        .unwrap();
        assert_eq!(find_shape(&d, n(4)).unwrap().stroke, None);
        assert_eq!(
            inverse,
            Operation::SetShapeStroke {
                shape: n(4),
                stroke: Some(stroke),
            }
        );
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert_eq!(find_shape(&d, n(4)).unwrap().stroke, Some(stroke));
    }

    #[test]
    fn a_shape_outside_the_body_can_still_be_filled() {
        let header_id = HeaderFooterId::new(n(970));
        let mut definitions = Definitions::default();
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![shape_paragraph(971, 972, 973)],
            },
        );
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        assert!(
            find_shape(&d, n(973)).is_some(),
            "a header shape must be findable"
        );
        apply(
            &mut d,
            &mut ids,
            &Operation::SetShapeFill {
                shape: n(973),
                fill: Some(solid(1, 2, 3)),
            },
        )
        .expect("a header shape is editable");
        assert_eq!(find_shape(&d, n(973)).unwrap().fill, Some(solid(1, 2, 3)));
    }

    #[test]
    fn filling_an_unknown_shape_reports_not_found() {
        let mut d = doc(vec![shape_paragraph(2, 3, 4)]);
        let mut ids = IdGenerator::new(9);
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetShapeFill {
                    shape: n(99),
                    fill: Some(solid(1, 2, 3)),
                },
            ),
            Err(EditError::NodeNotFound)
        );
    }

    #[test]
    fn page_background_and_mirror_settings_undo_exactly() {
        let mut d = doc(vec![para(2, vec![run(3, "body")])]);
        let mut ids = IdGenerator::new(9);
        let color = RgbColor {
            r: 12,
            g: 34,
            b: 56,
        };
        for op in [
            Operation::SetDocumentBackground { color: Some(color) },
            Operation::SetMirroredMargins { enabled: true },
        ] {
            let original = d.clone();
            let inverse = apply(&mut d, &mut ids, &op).unwrap();
            match op {
                Operation::SetDocumentBackground { .. } => assert_eq!(d.background(), Some(color)),
                _ => assert!(d.definitions().settings.mirror_margins),
            }
            let changed = d.clone();
            let redo = apply(&mut d, &mut ids, &inverse).unwrap();
            assert_eq!(d, original);
            apply(&mut d, &mut ids, &redo).unwrap();
            assert_eq!(d, changed);
            apply(&mut d, &mut ids, &inverse).unwrap();
        }
    }

    #[test]
    fn default_tab_stop_is_bounded_and_undo_restores_absence_and_imported_zero() {
        for previous in [None, Some(0), Some(720)] {
            let mut d = doc(vec![para(2, vec![run(3, "body")])]);
            d.definitions_mut().settings.default_tab_stop = previous;
            let original = d.clone();
            let mut ids = IdGenerator::new(9);
            for invalid in [-1, 0, 31_681, i32::MAX] {
                assert_eq!(
                    apply(
                        &mut d,
                        &mut ids,
                        &Operation::SetDefaultTabStop {
                            position_twips: invalid,
                        }
                    ),
                    Err(EditError::ValueTooLarge)
                );
                assert_eq!(d, original);
            }
            let inverse = apply(
                &mut d,
                &mut ids,
                &Operation::SetDefaultTabStop {
                    position_twips: 31_680,
                },
            )
            .unwrap();
            assert_eq!(d.definitions().settings.default_tab_stop, Some(31_680));
            let redo = apply(&mut d, &mut ids, &inverse).unwrap();
            assert_eq!(d, original);
            apply(&mut d, &mut ids, &redo).unwrap();
            assert_eq!(d.definitions().settings.default_tab_stop, Some(31_680));
        }
    }

    #[test]
    fn the_even_odd_flag_is_document_scoped_and_self_inverse() {
        let mut d = doc(vec![para(2, vec![run(3, "body")])]);
        let mut ids = IdGenerator::new(9);
        assert!(!d.definitions().settings.even_and_odd_headers);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetEvenAndOddHeaders { enabled: true },
        )
        .unwrap();
        assert!(d.definitions().settings.even_and_odd_headers);
        assert_eq!(inverse, Operation::SetEvenAndOddHeaders { enabled: false });

        apply(&mut d, &mut ids, &inverse).unwrap();
        assert!(!d.definitions().settings.even_and_odd_headers);
    }

    #[test]
    fn creating_a_header_body_round_trips_through_its_inverse() {
        let id = HeaderFooterId::new(n(920));
        let mut d = doc(vec![para(2, vec![run(3, "body")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::CreateHeaderFooterBody {
                region: RunningRegion::Header,
                id,
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: n(921),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(922, "Running title")],
                })],
            },
        )
        .unwrap();
        assert!(d.definitions().headers.get(&id).is_some());
        assert_eq!(
            inverse,
            Operation::RemoveHeaderFooterBody {
                region: RunningRegion::Header,
                id
            }
        );

        let redo = apply(&mut d, &mut ids, &inverse).unwrap();
        assert!(d.definitions().headers.get(&id).is_none());
        let Operation::CreateHeaderFooterBody { blocks, .. } = &redo else {
            panic!("the inverse of a remove is a create");
        };
        assert_eq!(blocks.len(), 1, "the removed body is carried back out");
    }

    #[test]
    fn creating_a_header_body_twice_is_refused() {
        let id = HeaderFooterId::new(n(930));
        let mut d = doc(vec![para(2, vec![run(3, "body")])]);
        let mut ids = IdGenerator::new(9);
        let op = Operation::CreateHeaderFooterBody {
            region: RunningRegion::Header,
            id,
            blocks: Vec::new(),
        };
        apply(&mut d, &mut ids, &op).unwrap();
        assert_eq!(apply(&mut d, &mut ids, &op), Err(EditError::Unsupported));
    }

    #[test]
    fn pointing_and_unpointing_a_section_running_ref_is_self_inverse() {
        let body = HeaderFooterId::new(n(940));
        let section_num = 941_u64;
        let mut definitions = Definitions::default();
        definitions.headers.insert(
            body,
            crate::docs::model::v1::HeaderFooter { blocks: Vec::new() },
        );
        let mut boundary = section(section_num);
        boundary.headers.clear();
        let section_id = boundary.id;
        definitions.sections.push(boundary);
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        let link = Operation::SetSectionRunningRef {
            section: section_id,
            region: RunningRegion::Header,
            kind: HeaderFooterKind::Default,
            reference: Some(body),
        };
        let inverse = apply(&mut d, &mut ids, &link).unwrap();
        assert_eq!(
            d.definitions().sections[0].headers.len(),
            1,
            "the section now declares its own header"
        );
        assert_eq!(
            inverse,
            Operation::SetSectionRunningRef {
                section: section_id,
                region: RunningRegion::Header,
                kind: HeaderFooterKind::Default,
                reference: None,
            }
        );
        apply(&mut d, &mut ids, &inverse).unwrap();
        assert!(
            d.definitions().sections[0].headers.is_empty(),
            "removing the ref restores inheritance"
        );
    }

    #[test]
    fn text_ops_reach_a_paragraph_inside_a_header() {
        let header_id = HeaderFooterId::new(n(900));
        let para_id = n(901);
        let mut definitions = Definitions::default();
        definitions.headers.insert(
            header_id,
            crate::docs::model::v1::HeaderFooter {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: para_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(902, "Draft")],
                })],
            },
        );
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        assert_eq!(
            surface_of(&d, para_id),
            Some(Surface::Header(header_id)),
            "the header's paragraph resolves to the header surface"
        );

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(para_id, 5),
                text: " copy".to_owned(),
            },
        )
        .unwrap();

        let header = d
            .definitions()
            .headers
            .get(&header_id)
            .expect("header definition");
        let BlockNode::Paragraph(paragraph) = &header.blocks[0] else {
            unreachable!("the header holds one paragraph");
        };
        assert_eq!(runs_text(&paragraph.inlines), "Draft copy");
        assert_eq!(text_of(&d, n(2)), "body");
    }

    #[test]
    fn text_ops_reach_a_paragraph_inside_a_footnote() {
        let note_id = NoteId::new(n(910));
        let para_id = n(911);
        let mut definitions = Definitions::default();
        definitions.footnotes.insert(
            note_id,
            Note {
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: para_id,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(912, "See")],
                })],
            },
        );
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "body")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        assert_eq!(surface_of(&d, para_id), Some(Surface::Footnote(note_id)));

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(para_id, 3),
                text: " also".to_owned(),
            },
        )
        .unwrap();

        let note = d
            .definitions()
            .footnotes
            .get(&note_id)
            .expect("footnote definition");
        let BlockNode::Paragraph(paragraph) = &note.blocks[0] else {
            unreachable!("the note holds one paragraph");
        };
        assert_eq!(runs_text(&paragraph.inlines), "See also");
    }

    #[test]
    fn an_unknown_node_still_resolves_to_nothing() {
        let d = doc(vec![para(2, vec![run(3, "body")])]);
        assert_eq!(surface_of(&d, n(4242)), None);
    }

    #[test]
    fn split_at_end_starts_the_style_the_current_one_is_followed_by() {
        let heading = StyleId::new(n(700));
        let body = StyleId::new(n(701));
        let mut definitions = Definitions::default();
        let mut heading_style = paragraph_style("Heading 1", None);
        heading_style.next = Some(body);
        definitions.styles.insert(heading, heading_style);
        definitions
            .styles
            .insert(body, paragraph_style("Body", None));

        let p = n(2);
        let new = n(50);
        let mut block = para(2, vec![run(3, "Title")]);
        let BlockNode::Paragraph(paragraph) = &mut block else {
            unreachable!("para() builds a paragraph");
        };
        paragraph.properties.style_ref = Some(heading);
        let mut d = Document::new(n(1000), vec![block], definitions).expect("valid document");
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 5),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();

        let original = find_paragraph(d.body(), p).expect("original paragraph");
        let started = find_paragraph(d.body(), new).expect("new paragraph");
        assert_eq!(
            original.properties.style_ref.as_ref(),
            Some(&heading),
            "the heading itself is untouched"
        );
        assert_eq!(
            started.properties.style_ref.as_ref(),
            Some(&body),
            "the paragraph Enter started takes the heading's next style"
        );
    }

    #[test]
    fn split_in_the_middle_keeps_the_style_on_both_halves() {
        let heading = StyleId::new(n(700));
        let body = StyleId::new(n(701));
        let mut definitions = Definitions::default();
        let mut heading_style = paragraph_style("Heading 1", None);
        heading_style.next = Some(body);
        definitions.styles.insert(heading, heading_style);
        definitions
            .styles
            .insert(body, paragraph_style("Body", None));

        let p = n(2);
        let new = n(50);
        let mut block = para(2, vec![run(3, "Title")]);
        let BlockNode::Paragraph(paragraph) = &mut block else {
            unreachable!("para() builds a paragraph");
        };
        paragraph.properties.style_ref = Some(heading);
        let mut d = Document::new(n(1000), vec![block], definitions).expect("valid document");
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 2),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();

        assert_eq!(
            find_paragraph(d.body(), new)
                .expect("new paragraph")
                .properties
                .style_ref
                .as_ref(),
            Some(&heading),
            "a mid-paragraph split keeps the style"
        );
    }

    #[test]
    fn a_style_that_follows_itself_leaves_the_new_paragraph_alone() {
        let body = StyleId::new(n(701));
        let mut definitions = Definitions::default();
        let mut body_style = paragraph_style("Body", None);
        body_style.next = Some(body);
        definitions.styles.insert(body, body_style);

        let p = n(2);
        let new = n(50);
        let mut block = para(2, vec![run(3, "text")]);
        let BlockNode::Paragraph(paragraph) = &mut block else {
            unreachable!("para() builds a paragraph");
        };
        paragraph.properties.style_ref = Some(body);
        let mut d = Document::new(n(1000), vec![block], definitions).expect("valid document");
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 4),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();

        assert_eq!(
            find_paragraph(d.body(), new)
                .expect("new paragraph")
                .properties
                .style_ref
                .as_ref(),
            Some(&body),
        );
    }

    #[test]
    fn split_at_start_leaves_an_empty_leading_paragraph() {
        let p = n(2);
        let new = n(50);
        let mut d = doc(vec![para(2, vec![run(3, "abc")])]);
        let mut ids = IdGenerator::new(9);
        apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 0),
                new_id: new,
                properties: None,
            },
        )
        .unwrap();
        assert_eq!(text_of(&d, p), "");
        assert_eq!(text_of(&d, new), "abc");
    }

    #[test]
    fn join_requires_the_second_to_be_adjacent() {
        let mut d = doc(vec![
            para(2, vec![run(3, "a")]),
            para(4, vec![run(5, "b")]),
            para(6, vec![run(7, "c")]),
        ]);
        let mut ids = IdGenerator::new(9);
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::JoinParagraphs {
                    first: n(2),
                    second: n(6),
                    properties: None,
                }
            ),
            Err(EditError::Unsupported)
        );
        assert_eq!(d.body().len(), 3, "no mutation on error");
    }

    #[test]
    fn typing_into_an_empty_paragraph_creates_a_run() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![])]);
        let mut ids = IdGenerator::new(9);
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 0),
                text: "hi".to_string(),
            },
        )
        .unwrap();
        assert_eq!(text_of(&d, p), "hi");
    }

    #[test]
    fn out_of_range_and_missing_node_are_errors_and_do_not_mutate() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "abc")])]);
        let mut ids = IdGenerator::new(9);

        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertText {
                    at: Pos::new(p, 99),
                    text: "x".into()
                }
            ),
            Err(EditError::OffsetOutOfRange)
        );
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertText {
                    at: Pos::new(n(404), 0),
                    text: "x".into()
                }
            ),
            Err(EditError::NodeNotFound)
        );
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::DeleteText {
                    range: Range {
                        start: Pos::new(p, 0),
                        end: Pos::new(n(3), 1)
                    }
                }
            ),
            Err(EditError::CrossParagraph)
        );
        assert_eq!(text_of(&d, p), "abc", "no mutation on error");
    }

    #[test]
    fn delete_across_runs_removes_range_and_undo_restores_formatting() {
        let bold = RunProperties {
            bold: Some(true),
            ..RunProperties::default()
        };
        let p = n(2);
        let mut d = doc(vec![BlockNode::Paragraph(Paragraph {
            id: p,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                InlineNode::Run(Run {
                    id: n(3),
                    properties: bold.into(),
                    text: "Hello".into(),
                }),
                run(4, "World"),
            ],
        })]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 3),
                    end: Pos::new(p, 7),
                },
            },
        )
        .expect("multi-run delete succeeds");
        assert_eq!(text_of(&d, p), "Helrld");

        apply(&mut d, &mut ids, &inverse).expect("undo restores");
        assert_eq!(text_of(&d, p), "HelloWorld");
        let BlockNode::Paragraph(para) = &d.body()[0] else {
            panic!("paragraph");
        };
        let InlineNode::Run(first) = &para.inlines[0] else {
            panic!("run");
        };
        assert_eq!(
            first.properties.bold,
            Some(true),
            "undo restored the run's bold, not just its text"
        );
    }

    #[test]
    fn delete_whole_paragraph_text_leaves_it_empty() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "alphabeta")])]);
        let mut ids = IdGenerator::new(9);
        apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 0),
                    end: Pos::new(p, 9),
                },
            },
        )
        .expect("full delete");
        assert_eq!(text_of(&d, p), "");
    }

    #[test]
    fn format_to_match_neighbour_coalesces_to_stay_valid() {
        let bold = RunProperties {
            bold: Some(true),
            ..RunProperties::default()
        };
        let p = n(2);
        let mut d = doc(vec![BlockNode::Paragraph(Paragraph {
            id: p,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                InlineNode::Run(Run {
                    id: n(3),
                    properties: bold.into(),
                    text: "abc".into(),
                }),
                run(4, "def"),
            ],
        })]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 3),
                    end: Pos::new(p, 6),
                },
                delta: FormatDelta {
                    bold: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("bold the second run");
        let BlockNode::Paragraph(para) = &d.body()[0] else {
            panic!("paragraph");
        };
        assert_eq!(para.inlines.len(), 1, "the two bold runs must coalesce");
        assert_eq!(text_of(&d, p), "abcdef");
        Document::new(
            n(1001),
            d.body().to_vec(),
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("stays valid after formatting");

        apply(&mut d, &mut ids, &inverse).expect("undo");
        let BlockNode::Paragraph(para) = &d.body()[0] else {
            panic!("paragraph");
        };
        assert_eq!(para.inlines.len(), 2, "undo restores the split");
    }

    #[test]
    fn delete_between_equal_runs_coalesces_to_stay_valid() {
        let bold = RunProperties {
            bold: Some(true),
            ..RunProperties::default()
        };
        let p = n(2);
        let mut d = doc(vec![BlockNode::Paragraph(Paragraph {
            id: p,
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(3, "a"),
                InlineNode::Run(Run {
                    id: n(4),
                    properties: bold.into(),
                    text: "BOLD".into(),
                }),
                run(5, "c"),
            ],
        })]);
        let mut ids = IdGenerator::new(9);

        apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 5),
                },
            },
        )
        .expect("delete the middle run");
        assert_eq!(text_of(&d, p), "ac");

        let BlockNode::Paragraph(para) = &d.body()[0] else {
            panic!("paragraph");
        };
        assert_eq!(
            para.inlines.len(),
            1,
            "the two equal-property runs must coalesce into one"
        );
        Document::new(
            n(1001),
            d.body().to_vec(),
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("document stays valid after the delete");
    }

    #[test]
    fn set_core_properties_applies_and_inverse_restores() {
        let mut d = doc(vec![para(2, vec![run(3, "text")])]);
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetCoreProperties {
                properties: Box::new(CoreProperties {
                    title: Some("Quarterly Report".to_string()),
                    creator: Some("Ada Lovelace".to_string()),
                    ..CoreProperties::default()
                }),
            },
        )
        .expect("core properties install");
        assert_eq!(
            d.properties().unwrap().core.title.as_deref(),
            Some("Quarterly Report")
        );

        apply(&mut d, &mut ids, &inverse).expect("undo restores previous properties");
        assert!(d.properties().is_none_or(|p| p.core.is_empty()));
    }

    #[test]
    fn set_core_properties_rejects_an_oversized_field_and_leaves_doc_unchanged() {
        let mut d = doc(vec![para(2, vec![run(3, "text")])]);
        let mut ids = IdGenerator::new(9);
        let huge = "x".repeat(5_000);

        let err = apply(
            &mut d,
            &mut ids,
            &Operation::SetCoreProperties {
                properties: Box::new(CoreProperties {
                    title: Some(huge),
                    ..CoreProperties::default()
                }),
            },
        )
        .unwrap_err();
        assert_eq!(err, EditError::ValueTooLarge);
        assert!(d.properties().is_none_or(|p| p.core.is_empty()));
    }

    fn chart_fixture(object: NodeId) -> (InlineNode, Chart) {
        use crate::docs::model::v1::{
            ChartCoverage, DisplayBlanks, EmbeddedKind, EmbeddedObject, EmbeddedPart, Extent,
            PlotArea,
        };
        let node = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: object,
            kind: EmbeddedKind::Chart,
            part: EmbeddedPart {
                relationship_id: "rId10".to_owned(),
                relationship_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                        .to_owned(),
                part_name: "word/charts/chart1.xml".to_owned(),
            },
            extra_parts: Vec::new(),
            preview: None,
            extent: Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }));
        let projection = Chart {
            font: None,
            chart_retained: Default::default(),
            namespaces: Default::default(),
            space_retained: Default::default(),
            object,
            coverage: ChartCoverage::default(),
            title: None,
            auto_title_deleted: false,
            plot_area: PlotArea::default(),
            legend: None,
            plot_visible_only: false,
            display_blanks_as: DisplayBlanks::default(),
            vary_colors: false,
            external_data: None,
            dirty: false,
        };
        (node, projection)
    }

    #[test]
    fn deleting_a_paragraph_that_holds_a_chart_leaves_the_document_editable() {
        let object = n(50);
        let (chart_node, projection) = chart_fixture(object);
        let mut definitions = Definitions::default();
        assert!(
            definitions
                .charts
                .insert(ChartId::new(n(901)), projection)
                .is_none(),
            "the fixture's chart key must be fresh"
        );
        let mut d = Document::new(
            n(1000),
            vec![
                para(2, vec![run(3, "Chart "), chart_node]),
                para(10, vec![run(11, "a second paragraph")]),
            ],
            definitions,
        )
        .expect("a document with a live chart projection is valid");
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteBlocks {
                container: None,
                index: 0,
                count: 1,
            },
        )
        .expect("the positional delete applies");
        assert_eq!(d.body().len(), 1, "the chart's paragraph is gone");
        assert!(
            d.definitions().charts.iter().count() == 1,
            "the projection is NOT evicted — nothing names it, so there is nothing to \
             evict it, and keeping it is what lets undo bring the chart back whole"
        );
        d.validate()
            .expect("an orphaned read projection is stale cache, not an invalid document");

        apply(
            &mut d,
            &mut ids,
            &Operation::SetCoreProperties {
                properties: Box::new(CoreProperties {
                    title: Some("Quarterly Report".to_owned()),
                    ..CoreProperties::default()
                }),
            },
        )
        .expect(
            "an unrelated validating edit must not be refused for a chart it has \
             nothing to do with",
        );

        apply(&mut d, &mut ids, &inverse).expect("undo restores the paragraph");
        assert_eq!(d.body().len(), 2);
        d.validate()
            .expect("the restored chart and its projection agree again");
    }

    #[test]
    fn a_projection_anchored_to_a_non_chart_object_is_still_refused() {
        use crate::docs::model::v1::{EmbeddedKind, EmbeddedObject};
        let object = n(50);
        let (chart_node, projection) = chart_fixture(object);
        let InlineNode::EmbeddedObject(embedded) = chart_node else {
            unreachable!("the fixture builds an embedded object");
        };
        let ole = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            kind: EmbeddedKind::OleObject,
            prog_id: Some("Excel.Sheet.12".to_owned()),
            ..*embedded
        }));
        let mut definitions = Definitions::default();
        assert!(
            definitions
                .charts
                .insert(ChartId::new(n(901)), projection)
                .is_none(),
            "the fixture's chart key must be fresh"
        );
        let refusal = Document::new(n(1000), vec![para(2, vec![run(3, "x"), ole])], definitions)
            .expect_err("a projection describing an OLE object is a false claim");
        assert!(
            matches!(
                refusal,
                crate::docs::model::ModelError::DanglingChartObjectRef(named) if named == object
            ),
            "the refusal must name the anchor it disbelieves: {refusal:?}"
        );
    }

    #[test]
    fn scoped_review_state_applies_inverts_and_rolls_back_atomically() {
        let paragraph = n(2);
        let mut d = doc(vec![
            para(2, vec![run(3, "before")]),
            para(4, vec![run(5, "untouched")]),
        ]);
        let original = d.clone();
        let mut ids = IdGenerator::new(9);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::UpdateReviewState {
                paragraphs: vec![ReviewParagraphState {
                    node: paragraph,
                    inlines: vec![run(6, "after")],
                }],
                comments: None,
            },
        )
        .expect("scoped review update");
        assert_eq!(text_of(&d, paragraph), "after");
        assert_eq!(text_of(&d, n(4)), "untouched");
        assert!(matches!(
            &inverse,
            Operation::UpdateReviewState {
                paragraphs,
                comments: None,
            } if paragraphs.len() == 1 && paragraphs[0].node == paragraph
        ));

        apply(&mut d, &mut ids, &inverse).expect("exact review undo");
        assert_eq!(d, original);

        let invalid = Operation::UpdateReviewState {
            paragraphs: vec![ReviewParagraphState {
                node: paragraph,
                inlines: vec![run(10, "a"), run(11, "b")],
            }],
            comments: None,
        };
        assert_eq!(
            apply(&mut d, &mut ids, &invalid),
            Err(EditError::ValueTooLarge)
        );
        assert_eq!(d, original, "failed review update leaves no partial state");
    }

    fn section(id: u64) -> SectionBoundary {
        SectionBoundary {
            id: SectionId::new(n(id)),
            page_size: PageSize {
                width_twips: 12_240,
                height_twips: 15_840,
            },
            page_margins: PageMargins {
                top_twips: 1_440,
                bottom_twips: 1_440,
                start_twips: 1_440,
                end_twips: 1_440,
                header_twips: None,
                footer_twips: None,
                gutter_twips: None,
            },
            columns: SectionColumns {
                count: 1,
                space_twips: None,
                separator: None,
                equal_width: None,
                columns: Vec::new(),
            },
            headers: Vec::new(),
            footers: Vec::new(),
            section_type: None,
            title_page: None,
            vertical_alignment: None,
            page_numbering: PageNumbering::default(),
            doc_grid: DocGrid::default(),
            orientation: None,
            paper_source: PaperSource::default(),
            page_borders: PageBorders::default(),
            line_numbering: LineNumbering::default(),
            watermark: None,
            footnote_props: NoteProperties::default(),
            endnote_props: NoteProperties::default(),
            text_direction: None,
            bidi: false,
            section_change: None,
        }
    }

    fn doc_with_section(paragraphs: Vec<BlockNode>, section_id: u64) -> Document {
        let mut definitions = Definitions::default();
        definitions.sections.push(section(section_id));
        Document::new(n(1000), paragraphs, definitions).expect("valid document")
    }

    #[test]
    fn set_section_geometry_applies_and_inverse_restores() {
        let mut d = doc_with_section(vec![para(2, vec![run(3, "text")])], 500);
        let mut ids = IdGenerator::new(9);
        let sid = SectionId::new(n(500));
        let previous_columns = d.definitions().sections[0].columns.clone();
        let columns = SectionColumns {
            count: 2,
            space_twips: Some(360),
            separator: Some(true),
            equal_width: Some(true),
            columns: Vec::new(),
        };

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionGeometry {
                section: sid,
                page_size: PageSize {
                    width_twips: 15_840,
                    height_twips: 12_240,
                },
                page_margins: PageMargins {
                    top_twips: 720,
                    bottom_twips: 720,
                    start_twips: 720,
                    end_twips: 720,
                    header_twips: None,
                    footer_twips: None,
                    gutter_twips: None,
                },
                orientation: Some(PageOrientation::Landscape),
                columns,
            },
        )
        .expect("section geometry install");

        let installed = &d.definitions().sections[0];
        assert_eq!(installed.page_size.width_twips, 15_840);
        assert_eq!(installed.page_margins.top_twips, 720);
        assert_eq!(installed.orientation, Some(PageOrientation::Landscape));
        assert_eq!(installed.columns.count, 2);
        assert_eq!(installed.columns.space_twips, Some(360));
        assert_eq!(installed.columns.separator, Some(true));

        apply(&mut d, &mut ids, &inverse).expect("undo restores previous geometry");
        let restored = &d.definitions().sections[0];
        assert_eq!(restored.page_size.width_twips, 12_240);
        assert_eq!(restored.page_margins.top_twips, 1_440);
        assert_eq!(restored.orientation, None);
        assert_eq!(restored.columns, previous_columns);
    }

    #[test]
    fn set_section_geometry_rejects_an_oversized_page_and_leaves_doc_unchanged() {
        let mut d = doc_with_section(vec![para(2, vec![run(3, "text")])], 500);
        let mut ids = IdGenerator::new(9);
        let sid = SectionId::new(n(500));
        let columns = d.definitions().sections[0].columns.clone();

        let original_margins = d.definitions().sections[0].page_margins;
        let err = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionGeometry {
                section: sid,
                page_size: PageSize {
                    width_twips: 999_999,
                    height_twips: 15_840,
                },
                page_margins: original_margins,
                orientation: None,
                columns,
            },
        )
        .unwrap_err();
        assert_eq!(err, EditError::ValueTooLarge);
        assert_eq!(d.definitions().sections[0].page_size.width_twips, 12_240);
    }

    #[test]
    fn set_section_geometry_rejects_an_unknown_section() {
        let mut d = doc_with_section(vec![para(2, vec![run(3, "text")])], 500);
        let mut ids = IdGenerator::new(9);
        let original = d.definitions().sections[0].clone();

        let err = apply(
            &mut d,
            &mut ids,
            &Operation::SetSectionGeometry {
                section: SectionId::new(n(999)),
                page_size: original.page_size,
                page_margins: original.page_margins,
                orientation: None,
                columns: original.columns.clone(),
            },
        )
        .unwrap_err();
        assert_eq!(err, EditError::NodeNotFound);
    }

    fn paragraph_style(name: &str, run: Option<RunProperties>) -> Style {
        Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: Some(name.to_owned()),
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        }
    }

    #[test]
    fn set_style_definition_updates_and_inverse_restores() {
        let mut definitions = Definitions::default();
        let sid = StyleId::new(n(700));
        definitions.styles.insert(
            sid,
            paragraph_style(
                "Body",
                Some(RunProperties {
                    size_half_points: Some(24),
                    ..RunProperties::default()
                }),
            ),
        );
        let mut d = Document::new(n(1000), vec![para(2, vec![run(3, "text")])], definitions)
            .expect("valid document");
        let mut ids = IdGenerator::new(9);

        let updated = paragraph_style(
            "Body",
            Some(RunProperties {
                bold: Some(true),
                size_half_points: Some(32),
                ..RunProperties::default()
            }),
        );
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetStyleDefinition {
                id: sid,
                style: Some(Box::new(updated)),
            },
        )
        .expect("update style");

        let now = d.definitions().styles.get(&sid).expect("style present");
        assert_eq!(now.run.as_ref().unwrap().bold, Some(true));
        assert_eq!(now.run.as_ref().unwrap().size_half_points, Some(32));

        assert_eq!(
            inverse,
            Operation::SetStyleDefinition {
                id: sid,
                style: Some(Box::new(paragraph_style(
                    "Body",
                    Some(RunProperties {
                        size_half_points: Some(24),
                        ..RunProperties::default()
                    }),
                ))),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("undo restores style");
        let restored = d.definitions().styles.get(&sid).expect("style present");
        assert_eq!(restored.run.as_ref().unwrap().bold, None);
        assert_eq!(restored.run.as_ref().unwrap().size_half_points, Some(24));
    }

    #[test]
    fn set_style_definition_creates_and_inverse_removes() {
        let mut d = doc(vec![para(2, vec![run(3, "text")])]);
        let mut ids = IdGenerator::new(9);
        let sid = StyleId::new(n(800));
        assert!(!d.definitions().styles.contains_key(&sid));

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetStyleDefinition {
                id: sid,
                style: Some(Box::new(paragraph_style(
                    "Callout",
                    Some(RunProperties {
                        italic: Some(true),
                        ..RunProperties::default()
                    }),
                ))),
            },
        )
        .expect("create style");

        assert!(d.definitions().styles.contains_key(&sid));
        assert_eq!(
            inverse,
            Operation::SetStyleDefinition {
                id: sid,
                style: None,
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("undo removes the created style");
        assert!(!d.definitions().styles.contains_key(&sid));
    }

    fn hyperlink(id: u64, run_id: u64, text: &str) -> InlineNode {
        InlineNode::Hyperlink(Box::new(Hyperlink {
            id: n(id),
            target: external("https://example.com/"),
            tooltip: None,
            inlines: vec![run(run_id, text)],
            history: false,
        }))
    }

    fn deep_text(inlines: &[InlineNode]) -> String {
        let mut out = String::new();
        for inline in inlines {
            match inline {
                InlineNode::Run(run) => out.push_str(&run.text),
                InlineNode::Hyperlink(link) => out.push_str(&deep_text(&link.inlines)),
                InlineNode::Sdt(sdt) => out.push_str(&deep_text(&sdt.inlines)),
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    out.push_str(&deep_text(&revision.inlines));
                }
                _ => {}
            }
        }
        out
    }

    fn inlines_of(document: &Document, id: NodeId) -> Vec<InlineNode> {
        for block in document.body() {
            if let BlockNode::Paragraph(p) = block
                && p.id == id
            {
                return p.inlines.clone();
            }
        }
        panic!("paragraph not found");
    }

    #[test]
    fn typing_inside_a_pending_insertion_splices_into_the_suggestion() {
        let p = n(2);
        let mut d = doc(vec![para(
            2,
            vec![
                run(3, "AB"),
                revision(10, 4, RevisionKind::Insertion, "CD"),
                run(5, "EF"),
            ],
        )]);
        let mut ids = IdGenerator::new(20);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(p, 3),
                text: "X".into(),
            },
        )
        .expect("insert inside a suggestion succeeds");

        let after = inlines_of(&d, p);
        assert_eq!(deep_text(&after), "ABCXDEF");
        assert_eq!(after.len(), 3, "no stray top-level run was appended");
        let InlineNode::Revision(rev) = &after[1] else {
            panic!("the pending insertion is still a revision");
        };
        assert_eq!(
            deep_text(&rev.inlines),
            "CXD",
            "text went into the suggestion"
        );

        apply(&mut d, &mut ids, &inverse).expect("undo removes the typed char");
        assert_eq!(deep_text(&inlines_of(&d, p)), "ABCDEF");
    }

    #[test]
    fn deleting_partway_into_a_pending_insertion_keeps_the_suggestion() {
        let p = n(2);
        let original = vec![
            run(3, "AB"),
            revision(10, 4, RevisionKind::Insertion, "CD"),
            run(5, "EF"),
        ];
        let mut d = doc(vec![para(2, original.clone())]);
        let mut ids = IdGenerator::new(20);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 3),
                },
            },
        )
        .expect("delete spanning normal + pending text succeeds");

        let after = inlines_of(&d, p);
        assert_eq!(deep_text(&after), "ADEF");
        let InlineNode::Revision(rev) = &after[1] else {
            panic!("the insertion survived");
        };
        assert_eq!(deep_text(&rev.inlines), "D");

        apply(&mut d, &mut ids, &inverse).expect("undo");
        assert_eq!(
            inlines_of(&d, p),
            original,
            "inverse restores the tree exactly"
        );
    }

    #[test]
    fn deleting_the_whole_pending_insertion_prunes_the_empty_wrapper() {
        let p = n(2);
        let original = vec![
            run(3, "AB"),
            revision(10, 4, RevisionKind::Insertion, "CD"),
            run(5, "EF"),
        ];
        let mut d = doc(vec![para(2, original.clone())]);
        let mut ids = IdGenerator::new(20);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(p, 2),
                    end: Pos::new(p, 4),
                },
            },
        )
        .expect("delete the whole suggestion");

        let after = inlines_of(&d, p);
        assert_eq!(deep_text(&after), "ABEF");
        assert_eq!(
            after.len(),
            1,
            "the emptied revision was pruned and runs merged"
        );

        apply(&mut d, &mut ids, &inverse).expect("undo");
        assert_eq!(inlines_of(&d, p), original);
    }

    #[test]
    fn formatting_a_pending_suggestion_bolds_the_nested_run() {
        let p = n(2);
        let original = vec![
            run(3, "AB"),
            revision(10, 4, RevisionKind::Insertion, "CD"),
            run(5, "EF"),
        ];
        let mut d = doc(vec![para(2, original.clone())]);
        let mut ids = IdGenerator::new(20);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 2),
                    end: Pos::new(p, 4),
                },
                delta: FormatDelta {
                    bold: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("formatting a suggestion succeeds");

        let after = inlines_of(&d, p);
        let InlineNode::Revision(rev) = &after[1] else {
            panic!("still a revision");
        };
        let InlineNode::Run(nested) = &rev.inlines[0] else {
            panic!("nested run");
        };
        assert_eq!(
            nested.properties.bold,
            Some(true),
            "the suggestion is now bold"
        );

        apply(&mut d, &mut ids, &inverse).expect("undo");
        assert_eq!(inlines_of(&d, p), original);
    }

    #[test]
    fn formatting_across_a_hyperlink_boundary_splits_and_formats() {
        let p = n(2);
        let original = vec![run(3, "AB"), hyperlink(10, 4, "CD"), run(5, "EF")];
        let mut d = doc(vec![para(2, original.clone())]);
        let mut ids = IdGenerator::new(20);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 5),
                },
                delta: FormatDelta {
                    bold: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("formatting across a hyperlink boundary succeeds");

        let after = inlines_of(&d, p);
        let link = after
            .iter()
            .find_map(|i| match i {
                InlineNode::Hyperlink(h) => Some(h),
                _ => None,
            })
            .expect("hyperlink preserved");
        let InlineNode::Run(nested) = &link.inlines[0] else {
            panic!("nested run");
        };
        assert_eq!(
            nested.properties.bold,
            Some(true),
            "link text was formatted"
        );
        assert_eq!(deep_text(&after), "ABCDEF", "no text was lost");

        apply(&mut d, &mut ids, &inverse).expect("undo");
        assert_eq!(inlines_of(&d, p), original);
    }

    fn contents_blocks(field: FieldRangeId) -> Vec<BlockNode> {
        use crate::docs::model::v1::{FieldRangeEnd, FieldRangeStart};

        vec![
            para(
                40,
                vec![
                    InlineNode::FieldRangeStart(FieldRangeStart { id: n(41), field }),
                    run(42, "First"),
                ],
            ),
            para(
                43,
                vec![
                    run(44, "Second"),
                    InlineNode::FieldRangeEnd(FieldRangeEnd { id: n(45), field }),
                ],
            ),
        ]
    }

    fn contents_definition() -> Box<FieldRange> {
        Box::new(FieldRange {
            instruction: r#" TOC \o "1-3" "#.to_owned(),
            kind: FieldKind::Toc,
            update: FieldUpdateState::default(),
        })
    }

    #[test]
    fn a_field_range_lands_with_its_definition_and_its_inverse_removes_both() {
        let field = FieldRangeId::new(n(39));
        let mut d = doc(vec![para(2, vec![run(10, "Body")])]);
        let mut ids = IdGenerator::new(80);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertFieldRange {
                field,
                definition: contents_definition(),
                index: 0,
                blocks: contents_blocks(field),
            },
        )
        .expect("a field range and its definition land together");

        assert_eq!(d.body().len(), 3, "two entry blocks were inserted");
        assert!(
            d.definitions().field_ranges.contains_key(&field),
            "the definition landed with them — a marker without one does not validate"
        );
        assert_eq!(inverse, Operation::RemoveFieldRange { field });

        let redo = apply(&mut d, &mut ids, &inverse).expect("remove the range");
        assert_eq!(
            d.body().len(),
            1,
            "the whole span went, not just the markers"
        );
        assert!(
            d.definitions().field_ranges.is_empty(),
            "and so did the definition"
        );
        apply(&mut d, &mut ids, &redo).expect("re-insert");
        assert_eq!(d.body().len(), 3);
        assert_eq!(deep_text(&inlines_of(&d, n(40))), "First");
    }

    #[test]
    fn a_duplicate_field_range_id_is_refused_and_changes_nothing() {
        let field = FieldRangeId::new(n(39));
        let mut d = doc(vec![para(2, vec![run(10, "Body")])]);
        let mut ids = IdGenerator::new(80);
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertFieldRange {
                field,
                definition: contents_definition(),
                index: 0,
                blocks: contents_blocks(field),
            },
        )
        .expect("first insert");
        let before = d.body().len();
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertFieldRange {
                    field,
                    definition: contents_definition(),
                    index: 0,
                    blocks: contents_blocks(field),
                },
            ),
            Err(EditError::InvalidField),
            "one id, one range"
        );
        assert_eq!(d.body().len(), before, "and nothing was inserted");
        assert!(
            d.definitions().field_ranges.contains_key(&field),
            "the range that was already there is untouched"
        );
        assert_eq!(deep_text(&inlines_of(&d, n(40))), "First");
    }

    #[test]
    fn removing_a_field_range_is_refused_when_it_would_take_content_with_it() {
        let field = FieldRangeId::new(n(39));
        let mut blocks = contents_blocks(field);
        let BlockNode::Paragraph(first) = &mut blocks[0] else {
            panic!("paragraph");
        };
        first.inlines.insert(0, run(46, "Contents"));

        let mut d = doc(vec![para(2, vec![run(10, "Body")])]);
        let mut ids = IdGenerator::new(80);
        d.definitions_mut()
            .field_ranges
            .insert(field, *contents_definition());
        for (offset, block) in blocks.into_iter().enumerate() {
            d.body_mut().insert(offset, block);
        }
        d.validate().expect("the fixture is a valid document");

        assert_eq!(
            apply(&mut d, &mut ids, &Operation::RemoveFieldRange { field }),
            Err(EditError::Unsupported),
            "refused rather than deleting the author's text with the table"
        );
        assert_eq!(d.body().len(), 3, "and nothing was removed");
        assert!(d.definitions().field_ranges.contains_key(&field));
    }

    fn document_with_contents(field: FieldRangeId) -> Document {
        let mut d = doc(vec![para(2, vec![run(10, "Body")])]);
        d.definitions_mut()
            .field_ranges
            .insert(field, *contents_definition());
        for block in contents_blocks(field) {
            d.body_mut().push(block);
        }
        d.validate().expect("the fixture is a valid document");
        d
    }

    #[test]
    fn deleting_one_end_of_a_field_range_is_refused_and_changes_nothing() {
        let field = FieldRangeId::new(n(39));
        let mut d = document_with_contents(field);
        let mut ids = IdGenerator::new(80);
        for (index, count, which) in [(2, 1, "the end"), (0, 2, "the start")] {
            assert_eq!(
                apply(
                    &mut d,
                    &mut ids,
                    &Operation::DeleteBlocks {
                        container: None,
                        index,
                        count,
                    },
                ),
                Err(EditError::SplitsFieldRange),
                "removing {which} alone is refused"
            );
            assert_eq!(d.body().len(), 3, "and nothing was removed");
            d.validate().expect("the document is still valid");
        }
        assert!(
            EditError::SplitsFieldRange
                .reason()
                .is_some_and(|reason| reason.contains("select the whole field")),
            "the refusal says what to do instead"
        );
    }

    #[test]
    fn deleting_a_whole_field_range_as_blocks_is_allowed_and_undo_restores_it() {
        let field = FieldRangeId::new(n(39));
        let mut d = document_with_contents(field);
        let mut ids = IdGenerator::new(80);
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::DeleteBlocks {
                container: None,
                index: 1,
                count: 2,
            },
        )
        .expect("both ends go together");
        assert_eq!(d.body().len(), 1);
        d.validate().expect("valid with the whole range gone");

        apply(&mut d, &mut ids, &inverse).expect("undo puts the whole range back");
        assert_eq!(d.body().len(), 3);
        d.validate().expect("valid with the range restored");
    }

    #[test]
    fn a_lone_field_marker_cannot_be_inserted_or_land_inside_a_range() {
        use crate::docs::model::v1::{FieldRangeEnd, FieldRangeStart};

        let field = FieldRangeId::new(n(39));
        let mut d = document_with_contents(field);
        let mut ids = IdGenerator::new(80);
        let lone_end = para(
            50,
            vec![InlineNode::FieldRangeEnd(FieldRangeEnd {
                id: n(51),
                field,
            })],
        );
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertBlocks {
                    container: None,
                    index: 3,
                    blocks: vec![lone_end],
                },
            ),
            Err(EditError::SplitsFieldRange),
        );
        let other = FieldRangeId::new(n(60));
        d.definitions_mut()
            .field_ranges
            .insert(other, *contents_definition());
        let nested = vec![
            para(
                100,
                vec![
                    InlineNode::FieldRangeStart(FieldRangeStart {
                        id: n(101),
                        field: other,
                    }),
                    run(102, "Other"),
                ],
            ),
            para(
                103,
                vec![
                    run(104, "Other end"),
                    InlineNode::FieldRangeEnd(FieldRangeEnd {
                        id: n(105),
                        field: other,
                    }),
                ],
            ),
        ];
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertBlocks {
                    container: None,
                    index: 2,
                    blocks: nested.clone(),
                },
            ),
            Err(EditError::SplitsFieldRange),
            "inside the open range is refused"
        );
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertBlocks {
                container: None,
                index: 3,
                blocks: nested,
            },
        )
        .expect("after the range's end is between ranges, and lands");
        d.validate().expect("two whole ranges, one after the other");
        assert_eq!(d.body().len(), 3 + 2);
    }

    #[test]
    fn replacing_a_paragraphs_inlines_keeps_its_field_marker() {
        use crate::docs::model::v1::FieldRangeStart;

        let field = FieldRangeId::new(n(39));
        let mut d = document_with_contents(field);
        let mut ids = IdGenerator::new(80);
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::SetInlines {
                    node: n(40),
                    inlines: vec![run(42, "First")],
                },
            ),
            Err(EditError::SplitsFieldRange),
        );
        d.validate().expect("refused before it changed anything");
        apply(
            &mut d,
            &mut ids,
            &Operation::SetInlines {
                node: n(40),
                inlines: vec![
                    InlineNode::FieldRangeStart(FieldRangeStart { id: n(41), field }),
                    run(42, "First entry"),
                ],
            },
        )
        .expect("the marker stays, so the replacement lands");
        d.validate().expect("still valid");
    }

    #[test]
    fn a_text_delete_never_removes_a_field_marker() {
        let field = FieldRangeId::new(n(39));
        let mut d = document_with_contents(field);
        let mut ids = IdGenerator::new(80);
        apply(
            &mut d,
            &mut ids,
            &Operation::DeleteText {
                range: Range {
                    start: Pos::new(n(40), 0),
                    end: Pos::new(n(40), 5),
                },
            },
        )
        .expect("the entry's text goes");
        assert!(
            inlines_of(&d, n(40))
                .iter()
                .any(|inline| matches!(inline, InlineNode::FieldRangeStart(_))),
            "and its marker stays"
        );
        d.validate().expect("still valid");
    }

    #[test]
    fn splitting_a_paragraph_inside_a_hyperlink_splits_the_link() {
        let p = n(2);
        let new = n(50);
        let mut d = doc(vec![para(2, vec![hyperlink(10, 3, "ABCD")])]);
        let mut ids = IdGenerator::new(20);

        apply(
            &mut d,
            &mut ids,
            &Operation::SplitParagraph {
                at: Pos::new(p, 2),
                new_id: new,
                properties: None,
            },
        )
        .expect("split inside a hyperlink succeeds");

        assert_eq!(d.body().len(), 2, "one paragraph became two");
        let left = inlines_of(&d, p);
        let right = inlines_of(&d, new);
        assert_eq!(deep_text(&left), "AB");
        assert_eq!(deep_text(&right), "CD");
        assert!(
            matches!(left.first(), Some(InlineNode::Hyperlink(_)))
                && matches!(right.first(), Some(InlineNode::Hyperlink(_))),
            "each half is still a hyperlink"
        );
    }

    #[test]
    fn coalescing_never_merges_two_runs_across_a_surviving_revision() {
        let p = n(2);
        let mut d = doc(vec![para(
            2,
            vec![
                run(3, "A"),
                revision(10, 4, RevisionKind::Insertion, "B"),
                run(5, "C"),
            ],
        )]);
        let mut ids = IdGenerator::new(20);

        apply(
            &mut d,
            &mut ids,
            &Operation::FormatText {
                range: Range {
                    start: Pos::new(p, 1),
                    end: Pos::new(p, 2),
                },
                delta: FormatDelta {
                    bold: Some(true),
                    ..FormatDelta::default()
                },
            },
        )
        .expect("format the middle suggestion");

        let after = inlines_of(&d, p);
        assert_eq!(
            after.len(),
            3,
            "outer runs were not merged across the revision"
        );
        assert!(matches!(&after[0], InlineNode::Run(r) if r.text == "A"));
        assert!(matches!(&after[2], InlineNode::Run(r) if r.text == "C"));
    }

    fn bkid(counter: u64) -> BookmarkId {
        BookmarkId::new(n(counter))
    }

    fn bookmark_name(document: &Document, bookmark: BookmarkId) -> Option<String> {
        document
            .definitions()
            .bookmarks
            .get(&bookmark)
            .map(|b| b.name.clone())
    }

    #[test]
    fn create_bookmark_wraps_the_range_and_inverse_removes_it_verbatim() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(20);
        let bookmark = bkid(50);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark,
                name: "anchor".to_owned(),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            },
        )
        .expect("create bookmark over the whole run");

        assert_eq!(bookmark_name(&d, bookmark).as_deref(), Some("anchor"));
        let after = inlines_of(&d, p);
        assert!(matches!(&after[0], InlineNode::BookmarkStart(m) if m.bookmark == bookmark));
        assert!(matches!(&after[1], InlineNode::Run(r) if r.text == "Hello"));
        assert!(matches!(&after[2], InlineNode::BookmarkEnd(m) if m.bookmark == bookmark));
        d.validate().expect("created bookmark validates");

        assert_eq!(
            inverse,
            Operation::DeleteBookmark { bookmark },
            "create inverts to a delete of the same id"
        );
        apply(&mut d, &mut ids, &inverse).expect("inverse removes the bookmark");
        assert_eq!(d, original, "create + inverse is a verbatim round-trip");
    }

    #[test]
    fn create_bookmark_splits_an_interior_range_and_round_trips() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(20);
        let bookmark = bkid(50);

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark,
                name: "mid".to_owned(),
                start: Pos::new(p, 2),
                start_id: n(51),
                end: Pos::new(p, 4),
                end_id: n(52),
            },
        )
        .expect("create bookmark over an interior range");

        let after = inlines_of(&d, p);
        assert!(matches!(&after[0], InlineNode::Run(r) if r.text == "He"));
        assert!(matches!(&after[1], InlineNode::BookmarkStart(_)));
        assert!(matches!(&after[2], InlineNode::Run(r) if r.text == "ll"));
        assert!(matches!(&after[3], InlineNode::BookmarkEnd(_)));
        assert!(matches!(&after[4], InlineNode::Run(r) if r.text == "o"));
        d.validate().expect("interior bookmark validates");

        apply(&mut d, &mut ids, &inverse).expect("inverse removes and re-coalesces");
        assert_eq!(
            d, original,
            "interior create + inverse restores the single run"
        );
    }

    #[test]
    fn delete_bookmark_inverse_reinserts_at_the_same_positions() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(20);
        let bookmark = bkid(50);

        apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark,
                name: "anchor".to_owned(),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            },
        )
        .expect("create bookmark");
        let with_bookmark = d.clone();

        let inverse = apply(&mut d, &mut ids, &Operation::DeleteBookmark { bookmark })
            .expect("delete the bookmark");
        assert!(bookmark_name(&d, bookmark).is_none(), "definition removed");
        assert!(
            !inlines_of(&d, p)
                .iter()
                .any(|i| matches!(i, InlineNode::BookmarkStart(_) | InlineNode::BookmarkEnd(_))),
            "both markers removed"
        );

        assert_eq!(
            inverse,
            Operation::CreateBookmark {
                bookmark,
                name: "anchor".to_owned(),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("inverse re-inserts the bookmark");
        assert_eq!(
            d, with_bookmark,
            "delete + inverse is a verbatim round-trip"
        );
    }

    #[test]
    fn delete_bookmark_spanning_two_paragraphs_round_trips() {
        let a = n(2);
        let b = n(4);
        let bookmark = bkid(50);
        let mut definitions = Definitions::default();
        definitions.bookmarks.insert(
            bookmark,
            Bookmark {
                name: "span".to_owned(),
            },
        );
        let mut d = Document::new(
            n(1000),
            vec![
                para(
                    2,
                    vec![
                        run(3, "Hi"),
                        InlineNode::BookmarkStart(BookmarkStart {
                            id: n(60),
                            bookmark,
                        }),
                    ],
                ),
                para(
                    4,
                    vec![
                        InlineNode::BookmarkEnd(BookmarkEnd {
                            id: n(61),
                            bookmark,
                        }),
                        run(5, "there"),
                    ],
                ),
            ],
            definitions,
        )
        .expect("cross-paragraph bookmark validates");
        let original = d.clone();
        let mut ids = IdGenerator::new(80);

        let inverse = apply(&mut d, &mut ids, &Operation::DeleteBookmark { bookmark })
            .expect("delete the cross-paragraph bookmark");
        assert!(bookmark_name(&d, bookmark).is_none());
        assert_eq!(
            inverse,
            Operation::CreateBookmark {
                bookmark,
                name: "span".to_owned(),
                start: Pos::new(a, 2),
                start_id: n(60),
                end: Pos::new(b, 0),
                end_id: n(61),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("inverse re-inserts across paragraphs");
        assert_eq!(d, original, "cross-paragraph delete + inverse round-trips");
    }

    #[test]
    fn rename_bookmark_inverse_restores_the_previous_name() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(20);
        let bookmark = bkid(50);
        apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark,
                name: "before".to_owned(),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            },
        )
        .expect("create bookmark");

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::RenameBookmark {
                bookmark,
                name: "after".to_owned(),
            },
        )
        .expect("rename the bookmark");
        assert_eq!(bookmark_name(&d, bookmark).as_deref(), Some("after"));
        assert_eq!(
            inverse,
            Operation::RenameBookmark {
                bookmark,
                name: "before".to_owned(),
            }
        );
        apply(&mut d, &mut ids, &inverse).expect("inverse restores the name");
        assert_eq!(bookmark_name(&d, bookmark).as_deref(), Some("before"));
    }

    #[test]
    fn create_bookmark_rejects_an_empty_or_oversized_name() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(20);

        let empty = apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark: bkid(50),
                name: String::new(),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            },
        );
        assert_eq!(empty, Err(EditError::InvalidName));

        let oversized = apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark: bkid(50),
                name: "x".repeat(256),
                start: Pos::new(p, 0),
                start_id: n(51),
                end: Pos::new(p, 5),
                end_id: n(52),
            },
        );
        assert_eq!(oversized, Err(EditError::InvalidName));
        assert_eq!(
            d, original,
            "a rejected create leaves the document untouched"
        );
    }

    #[test]
    fn rename_and_delete_reject_an_unknown_bookmark() {
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(20);
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::DeleteBookmark { bookmark: bkid(99) }
            ),
            Err(EditError::BookmarkNotFound)
        );
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::RenameBookmark {
                    bookmark: bkid(99),
                    name: "x".to_owned(),
                }
            ),
            Err(EditError::BookmarkNotFound)
        );
    }

    #[test]
    fn created_bookmark_survives_a_json_write_reopen() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(20);
        apply(
            &mut d,
            &mut ids,
            &Operation::CreateBookmark {
                bookmark: bkid(50),
                name: "anchor".to_owned(),
                start: Pos::new(p, 1),
                start_id: n(51),
                end: Pos::new(p, 4),
                end_id: n(52),
            },
        )
        .expect("create bookmark");

        let json = d.to_json().expect("serialize");
        let reopened = Document::from_json(&json, crate::docs::model::SnapshotLimits::default())
            .expect("reopen");
        assert_eq!(d, reopened, "the created bookmark survives write -> reopen");
    }

    fn field_of(document: &Document, id: NodeId) -> Option<Field> {
        inlines_of(document, id).into_iter().find_map(|inline| {
            if let InlineNode::Field(field) = inline {
                Some(*field)
            } else {
                None
            }
        })
    }

    fn round_trip_field(common: CommonField, instruction: &str) {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(20);
        let field = common.build(n(50), n(51));

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertField {
                at: Pos::new(p, 2),
                field: Box::new(field.clone()),
            },
        )
        .expect("insert field");

        let inserted = field_of(&d, p).expect("field present after insert");
        assert_eq!(inserted.instruction, instruction, "instruction string");
        assert_eq!(
            inserted.kind,
            FieldKind::parse(instruction),
            "kind projection agrees with the instruction"
        );
        assert_eq!(inverse, Operation::RemoveField { field: n(50) });
        assert_eq!(text_of(&d, p), "Hello");

        let redo = apply(&mut d, &mut ids, &inverse).expect("remove field");
        assert!(field_of(&d, p).is_none(), "field gone after inverse");
        assert_eq!(d, original, "inverse restores the document verbatim");

        apply(&mut d, &mut ids, &redo).expect("re-insert field");
        assert_eq!(
            field_of(&d, p).expect("field back after redo").instruction,
            instruction,
        );
    }

    #[test]
    fn insert_field_round_trips_for_each_common_kind() {
        round_trip_field(CommonField::Page, "PAGE \\* MERGEFORMAT");
        round_trip_field(CommonField::NumPages, "NUMPAGES \\* MERGEFORMAT");
        round_trip_field(
            CommonField::Date {
                format: None,
                result: "1/2/2026".to_owned(),
            },
            "DATE",
        );
        round_trip_field(
            CommonField::Date {
                format: Some("M/d/yyyy".to_owned()),
                result: "1/2/2026".to_owned(),
            },
            "DATE \\@ \"M/d/yyyy\"",
        );
        round_trip_field(
            CommonField::Time {
                format: None,
                result: "3:04 PM".to_owned(),
            },
            "TIME",
        );
        round_trip_field(
            CommonField::FileName {
                result: "report.docx".to_owned(),
            },
            "FILENAME \\* MERGEFORMAT",
        );
        round_trip_field(
            CommonField::Author {
                result: "Ada".to_owned(),
            },
            "AUTHOR \\* MERGEFORMAT",
        );
    }

    #[test]
    fn page_and_numpages_seed_a_recomputable_placeholder() {
        let page = CommonField::Page.build(n(50), n(51));
        assert!(
            matches!(page.inlines.as_slice(), [InlineNode::Run(r)] if r.text == "1"),
            "PAGE seeds a \"1\" placeholder run",
        );
        assert_eq!(page.kind, FieldKind::Page);
        let total = CommonField::NumPages.build(n(52), n(53));
        assert_eq!(total.kind, FieldKind::NumPages);
    }

    #[test]
    fn date_field_caches_the_caller_supplied_display_text() {
        let field = CommonField::Date {
            format: Some("M/d/yyyy".to_owned()),
            result: "8/6/2026".to_owned(),
        }
        .build(n(50), n(51));
        assert!(matches!(field.inlines.as_slice(), [InlineNode::Run(r)] if r.text == "8/6/2026"),);
    }

    #[test]
    fn insert_field_into_an_empty_paragraph_leaves_only_the_field() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![])]);
        let mut ids = IdGenerator::new(20);
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertField {
                at: Pos::new(p, 0),
                field: Box::new(CommonField::Page.build(n(50), n(51))),
            },
        )
        .expect("insert into empty paragraph");
        assert!(matches!(
            inlines_of(&d, p).as_slice(),
            [InlineNode::Field(_)]
        ));
    }

    #[test]
    fn insert_field_rejects_a_missing_node_and_out_of_range_offset() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hi")])]);
        let mut ids = IdGenerator::new(20);
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertField {
                    at: Pos::new(n(999), 0),
                    field: Box::new(CommonField::Page.build(n(50), n(51))),
                },
            ),
            Err(EditError::NodeNotFound),
        );
        assert_eq!(
            apply(
                &mut d,
                &mut ids,
                &Operation::InsertField {
                    at: Pos::new(p, 99),
                    field: Box::new(CommonField::Page.build(n(50), n(51))),
                },
            ),
            Err(EditError::OffsetOutOfRange),
        );
    }

    #[test]
    fn remove_field_rejects_an_unknown_id() {
        let mut d = doc(vec![para(2, vec![run(3, "Hi")])]);
        let mut ids = IdGenerator::new(20);
        assert_eq!(
            apply(&mut d, &mut ids, &Operation::RemoveField { field: n(777) }),
            Err(EditError::FieldNotFound),
        );
    }

    #[test]
    fn inserted_field_survives_write_reopen() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let mut ids = IdGenerator::new(20);
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertField {
                at: Pos::new(p, 2),
                field: Box::new(
                    CommonField::Date {
                        format: Some("M/d/yyyy".to_owned()),
                        result: "8/6/2026".to_owned(),
                    }
                    .build(n(50), n(51)),
                ),
            },
        )
        .expect("insert field");

        let json = d.to_json().expect("serialize");
        let reopened = Document::from_json(&json, crate::docs::model::SnapshotLimits::default())
            .expect("reopen");
        assert_eq!(d, reopened, "the inserted field survives write -> reopen");
    }

    fn empty_note_body(id: NodeId) -> Vec<BlockNode> {
        vec![BlockNode::Paragraph(Paragraph {
            id,
            properties: ParagraphProperties::default().into(),
            inlines: Vec::new(),
        })]
    }

    fn note_references_in(document: &Document, id: NodeId) -> usize {
        inlines_of(document, id)
            .into_iter()
            .filter(|inline| matches!(inline, InlineNode::NoteReference(_)))
            .count()
    }

    #[test]
    fn insert_footnote_creates_reference_and_definition_and_inverse_removes_both() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(9);

        let note = NoteId::new(ids.next_id().unwrap());
        let reference_id = ids.next_id().unwrap();
        let body = empty_note_body(ids.next_id().unwrap());

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 2),
                reference_id,
                blocks: body,
            },
        )
        .expect("insert footnote");

        assert_eq!(d.definitions().footnotes.len(), 1);
        assert!(d.definitions().footnotes.contains_key(&note));
        assert!(d.definitions().endnotes.is_empty());
        assert_eq!(note_references_in(&d, p), 1);
        assert_eq!(text_of(&d, p), "Hello");
        d.validate()
            .expect("document is valid after inserting a footnote");

        assert!(matches!(
            inverse,
            Operation::RemoveNote {
                kind: NoteKind::Footnote,
                note: inverse_note,
                reference_id: inverse_ref,
            } if inverse_note == note && inverse_ref == reference_id
        ));
        apply(&mut d, &mut ids, &inverse).expect("remove footnote (inverse)");
        assert_eq!(d, original, "the inverse restored the original document");
    }

    #[test]
    fn insert_endnote_creates_reference_and_definition_and_inverse_removes_both() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hello")])]);
        let original = d.clone();
        let mut ids = IdGenerator::new(9);

        let note = NoteId::new(ids.next_id().unwrap());
        let reference_id = ids.next_id().unwrap();
        let body = empty_note_body(ids.next_id().unwrap());

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Endnote,
                note,
                at: Pos::new(p, 5),
                reference_id,
                blocks: body,
            },
        )
        .expect("insert endnote");

        assert_eq!(d.definitions().endnotes.len(), 1);
        assert!(d.definitions().endnotes.contains_key(&note));
        assert!(d.definitions().footnotes.is_empty());
        assert_eq!(note_references_in(&d, p), 1);
        d.validate()
            .expect("document is valid after inserting an endnote");

        assert!(matches!(
            inverse,
            Operation::RemoveNote {
                kind: NoteKind::Endnote,
                ..
            }
        ));
        apply(&mut d, &mut ids, &inverse).expect("remove endnote (inverse)");
        assert_eq!(d, original, "the inverse restored the original document");
    }

    #[test]
    fn insert_note_into_an_empty_paragraph_and_inverse_round_trips() {
        let p = n(2);
        let mut d = doc(vec![para(2, Vec::new())]);
        let original = d.clone();
        let mut ids = IdGenerator::new(9);

        let note = NoteId::new(ids.next_id().unwrap());
        let reference_id = ids.next_id().unwrap();
        let body = empty_note_body(ids.next_id().unwrap());

        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 0),
                reference_id,
                blocks: body,
            },
        )
        .expect("insert footnote into an empty paragraph");
        assert_eq!(note_references_in(&d, p), 1);

        apply(&mut d, &mut ids, &inverse).expect("remove footnote (inverse)");
        assert_eq!(d, original, "the inverse restored the empty paragraph");
    }

    #[test]
    fn insert_note_rejects_an_out_of_range_caret() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hi")])]);
        let before = d.clone();
        let mut ids = IdGenerator::new(9);
        let note = NoteId::new(ids.next_id().unwrap());
        let reference_id = ids.next_id().unwrap();
        let body = empty_note_body(ids.next_id().unwrap());

        let result = apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 99),
                reference_id,
                blocks: body,
            },
        );
        assert_eq!(result, Err(EditError::OffsetOutOfRange));
        assert_eq!(d, before, "a rejected insert leaves the document unchanged");
    }

    #[test]
    fn insert_note_rejects_a_duplicate_note_id() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Hi")])]);
        let mut ids = IdGenerator::new(9);
        let note = NoteId::new(ids.next_id().unwrap());
        let first_ref = ids.next_id().unwrap();
        let first_body = empty_note_body(ids.next_id().unwrap());

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 0),
                reference_id: first_ref,
                blocks: first_body,
            },
        )
        .expect("first footnote inserted");
        let after_first = d.clone();

        let second_ref = ids.next_id().unwrap();
        let second_body = empty_note_body(ids.next_id().unwrap());
        let result = apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 2),
                reference_id: second_ref,
                blocks: second_body,
            },
        );
        assert_eq!(result, Err(EditError::Unsupported));
        assert_eq!(
            d, after_first,
            "a rejected duplicate-id insert leaves the document unchanged"
        );
    }

    #[test]
    fn inserted_footnote_survives_a_write_reopen_round_trip() {
        let p = n(2);
        let mut d = doc(vec![para(2, vec![run(3, "Body")])]);
        let mut ids = IdGenerator::new(9);
        let note = NoteId::new(ids.next_id().unwrap());
        let reference_id = ids.next_id().unwrap();
        let body_para = ids.next_id().unwrap();

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertNote {
                kind: NoteKind::Footnote,
                note,
                at: Pos::new(p, 4),
                reference_id,
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: body_para,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![run(700, "footnote text")],
                })],
            },
        )
        .expect("insert footnote");

        let bytes = d.to_json().expect("serialize the document");
        let reopened = Document::from_json(&bytes, crate::docs::model::SnapshotLimits::default())
            .expect("reopen the document");
        assert_eq!(d, reopened, "m1 == m2 after a write -> reopen round trip");
        assert!(
            reopened.definitions().footnotes.contains_key(&note),
            "the created footnote survived the round trip"
        );
    }

    fn every_surface_document() -> (Document, Vec<NodeId>) {
        use crate::docs::model::v1::{
            GroupTextBox, GroupTransform, PointEmu, TextBox, WordprocessingGroup,
        };

        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        let text_box = |id: u64, inner: u64, text_id: u64| TextBox {
            hyperlink: None,
            id: n(id),
            anchor: None,
            relative_height: None,
            extent: None,
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties::default(),
            blocks: vec![para(inner, vec![run(text_id, "boxed")])],
            shadow: None,
        };

        let mut definitions = Definitions::default();
        definitions.headers.insert(
            HeaderFooterId::new(n(51)),
            HeaderFooter {
                blocks: vec![para(50, vec![run(52, "header")])],
            },
        );
        definitions.footers.insert(
            HeaderFooterId::new(n(61)),
            HeaderFooter {
                blocks: vec![para(60, vec![run(62, "footer")])],
            },
        );
        definitions.footnotes.insert(
            NoteId::new(n(71)),
            Note {
                blocks: vec![para(70, vec![run(72, "footnote")])],
            },
        );
        definitions.endnotes.insert(
            NoteId::new(n(81)),
            Note {
                blocks: vec![para(80, vec![run(82, "endnote")])],
            },
        );

        let body = vec![
            BlockNode::Paragraph(Paragraph {
                id: n(2),
                properties: ParagraphProperties {
                    alignment: Some(crate::docs::model::v1::Alignment::Center),
                    ..ParagraphProperties::default()
                }
                .into(),
                inlines: vec![
                    run(3, "body"),
                    InlineNode::TextBox(Box::new(text_box(31, 30, 32))),
                    InlineNode::Group(Box::new(WordprocessingGroup {
                        hyperlink: None,
                        id: n(41),
                        anchor: None,
                        relative_height: None,
                        extent,
                        transform: GroupTransform {
                            offset: PointEmu { x_emu: 0, y_emu: 0 },
                            extent,
                            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                            child_extent: extent,
                            flip_h: false,
                            flip_v: false,
                            rotation: None,
                        },
                        children: vec![GroupChild::TextBox(GroupTextBox {
                            hyperlink: None,
                            id: n(42),
                            offset: PointEmu { x_emu: 0, y_emu: 0 },
                            extent,
                            geometry: crate::docs::model::v1::ShapeGeometry::Rectangle,
                            preset: None,
                            adjustments: Vec::new(),
                            blocks: vec![para(40, vec![run(43, "boxed in a group")])],
                            fill: None,
                            border: None,
                            body_properties: TextBoxBodyProperties::default(),
                            flip_h: false,
                            flip_v: false,
                            rotation: None,
                            shadow: None,
                        })],
                    })),
                ],
            }),
            BlockNode::Table(Box::new(Table {
                id: n(11),
                grid: Vec::new(),
                grid_change: None,
                properties: TableProperties::default(),
                rows: vec![TableRow {
                    id: n(12),
                    properties: crate::docs::model::v1::TableRowProperties::default(),
                    cells: vec![TableCell {
                        id: n(13),
                        properties: TableCellProperties::default(),
                        blocks: vec![
                            para(10, vec![run(14, "cell")]),
                            BlockNode::Sdt(Box::new(crate::docs::model::v1::BlockSdt {
                                id: n(15),
                                properties: crate::docs::model::v1::SdtProperties::default(),
                                blocks: vec![para(16, vec![run(17, "control in a cell")])],
                            })),
                        ],
                    }],
                }],
            })),
            BlockNode::Sdt(Box::new(crate::docs::model::v1::BlockSdt {
                id: n(21),
                properties: crate::docs::model::v1::SdtProperties::default(),
                blocks: vec![para(20, vec![run(22, "control")])],
            })),
        ];
        let document = Document::new(n(1000), body, definitions).expect("valid document");
        let ids = vec![
            n(2),
            n(30),
            n(40),
            n(10),
            n(16),
            n(20),
            n(50),
            n(60),
            n(70),
            n(80),
        ];
        (document, ids)
    }

    #[test]
    fn the_paragraph_index_answers_exactly_what_the_linear_walks_answer() {
        let (document, ids) = every_surface_document();
        let index = ParagraphIndex::build(&document);
        assert_eq!(
            index.len(),
            ids.len(),
            "every paragraph on every surface is indexed exactly once"
        );
        assert!(!index.is_empty());
        for id in ids {
            assert_eq!(
                index.paragraph(id).map(|p| p.id),
                find_paragraph_any(&document, id).map(|p| p.id),
                "index and walk disagree about which paragraph {id} is"
            );
            assert_eq!(
                index.properties(id),
                paragraph_properties(&document, id),
                "index and walk disagree about paragraph {id}'s properties"
            );
            assert_eq!(
                index.in_table_row(id),
                locate_table_row(&document, id).is_some(),
                "index and walk disagree about whether paragraph {id} is in a table row"
            );
        }
        let absent = n(4242);
        assert!(index.paragraph(absent).is_none());
        assert_eq!(
            index.properties(absent),
            paragraph_properties(&document, absent)
        );
    }

    fn flat_document(blocks: u64) -> Document {
        let body = (0..blocks)
            .map(|i| para(2 + i * 2, vec![run(3 + i * 2, "text")]))
            .collect();
        Document::new(n(1_000_000), body, Definitions::default()).expect("valid document")
    }

    #[test]
    fn reading_every_paragraph_through_the_index_is_linear_in_the_document() {
        fn visits(blocks: u64) -> u64 {
            let document = flat_document(blocks);
            let ids: Vec<NodeId> = document
                .body()
                .iter()
                .filter_map(|block| match block {
                    BlockNode::Paragraph(paragraph) => Some(paragraph.id),
                    _ => None,
                })
                .collect();
            reset_block_visits();
            let index = ParagraphIndex::build(&document);
            let found = ids
                .iter()
                .filter(|id| index.properties(**id).is_some())
                .count();
            assert_eq!(found as u64, blocks, "every paragraph resolves");
            block_visits()
        }

        let small_n = 400;
        let small = visits(small_n);
        let large = visits(small_n * 2);
        assert!(
            small > 0,
            "the counter must observe the index build, or this guard cannot fail"
        );
        assert!(
            large < small * 3,
            "work must roughly double, not quadruple: {small} visits at {small_n} \
             blocks and {large} at {}",
            small_n * 2
        );
    }

    #[test]
    fn a_keystroke_resolves_its_paragraph_without_walking_the_document() {
        fn work(blocks: u64) -> (u64, u64) {
            let mut document = flat_document(blocks);
            let target = match document.body().last().expect("a paragraph") {
                BlockNode::Paragraph(paragraph) => paragraph.id,
                _ => unreachable!("flat_document builds paragraphs"),
            };
            let mut ids = IdGenerator::new(9);
            let mut keystroke = |offset: u32| {
                let mint = Mint::reserve(&mut ids, 1).expect("a mint");
                reset_block_visits();
                super::apply(
                    &mut document,
                    mint,
                    &Operation::InsertText {
                        at: Pos::new(target, offset),
                        text: "x".to_owned(),
                    },
                )
                .expect("typing applies");
                block_visits()
            };
            (keystroke(0), keystroke(1))
        }

        let small_n = 400;
        let (small_cold, small_warm) = work(small_n);
        let (large_cold, large_warm) = work(small_n * 2);
        assert_eq!(
            (small_warm, large_warm),
            (0, 0),
            "the second keystroke in a paragraph must examine no blocks at either \
             size; it examined {small_warm} at {small_n} paragraphs and {large_warm} \
             at {}",
            small_n * 2
        );
        assert!(
            large_cold >= small_cold * 2 - 8,
            "the measurement cannot see growth — the first keystroke went \
             {small_cold} -> {large_cold} across a doubled document — so the zeroes \
             above prove nothing"
        );
    }

    fn picture(id: u64, media: u64) -> (crate::docs::model::v1::MediaId, InlineNode) {
        use crate::docs::model::v1::{Drawing, Extent, MediaId};
        let media = MediaId::new(n(media));
        (
            media,
            InlineNode::Drawing(Box::new(Drawing {
                hyperlink: None,
                opacity: None,
                id: n(id),
                media,
                extent: Some(Extent {
                    width_emu: 914_400,
                    height_emu: 457_200,
                }),
                descr: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            })),
        )
    }

    fn definitions_with_media(media: crate::docs::model::v1::MediaId) -> Definitions {
        use crate::docs::model::v1::MediaReference;
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        definitions
    }

    fn field_holding(id: u64, inlines: Vec<InlineNode>) -> InlineNode {
        InlineNode::Field(Box::new(Field {
            id: n(id),
            instruction: " SEQ Figure \\* ARABIC ".to_owned(),
            kind: FieldKind::Seq {
                name: "Figure".to_owned(),
            },
            inlines,
            form: None,
            update: FieldUpdateState::default(),
        }))
    }

    fn sdt_holding(id: u64, inlines: Vec<InlineNode>) -> InlineNode {
        use crate::docs::model::v1::{InlineSdt, SdtProperties};
        InlineNode::Sdt(Box::new(InlineSdt {
            id: n(id),
            properties: SdtProperties::default(),
            inlines,
        }))
    }

    fn grouped_text_box(id: u64, blocks: Vec<BlockNode>) -> crate::docs::model::v1::GroupTextBox {
        use crate::docs::model::v1::{Extent, GroupTextBox, PointEmu};
        GroupTextBox {
            id: n(id),
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: Extent {
                width_emu: 1_000_000,
                height_emu: 500_000,
            },
            geometry: crate::docs::model::v1::ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            blocks,
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties::default(),
            hyperlink: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        }
    }

    fn text_box_holding(id: u64, blocks: Vec<BlockNode>) -> Box<crate::docs::model::v1::TextBox> {
        use crate::docs::model::v1::TextBox;
        Box::new(TextBox {
            hyperlink: None,
            id: n(id),
            anchor: None,
            relative_height: None,
            extent: None,
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties::default(),
            blocks,
            shadow: None,
        })
    }

    fn group_holding(id: u64, boxed: crate::docs::model::v1::GroupTextBox) -> InlineNode {
        use crate::docs::model::v1::{Extent, PointEmu, WordprocessingGroup};
        let extent = Extent {
            width_emu: 2_000_000,
            height_emu: 1_000_000,
        };
        InlineNode::Group(Box::new(WordprocessingGroup {
            id: n(id),
            anchor: None,
            relative_height: None,
            extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            hyperlink: None,
            children: vec![GroupChild::TextBox(boxed)],
        }))
    }

    #[test]
    fn an_image_inside_a_field_result_can_be_resized_cropped_and_described() {
        use crate::docs::model::v1::Extent;
        let (media, image) = picture(50, 900);
        let mut d = Document::new(
            n(1000),
            vec![para(
                2,
                vec![run(3, "Figure "), field_holding(4, vec![image])],
            )],
            definitions_with_media(media),
        )
        .expect("valid document");
        let mut ids = IdGenerator::new(9);
        let object = n(50);

        let resized = Some(Extent {
            width_emu: 1_828_800,
            height_emu: 914_400,
        });
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetExtent {
                object,
                extent: resized,
            },
        )
        .expect("an image inside a field result is resizable");
        assert_eq!(
            drawing_extent(&d, object),
            resized,
            "the resize must reach the drawing inside the field's cached result"
        );
        apply(&mut d, &mut ids, &inverse).expect("the inverse applies");
        assert_eq!(
            drawing_extent(&d, object),
            Some(Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            }),
            "and the inverse restores the authored extent exactly"
        );

        let crop = Some(CropRect {
            left: 5_000,
            top: 0,
            right: 5_000,
            bottom: 0,
        });
        apply(&mut d, &mut ids, &Operation::SetImageCrop { object, crop })
            .expect("an image inside a field result is croppable");
        assert_eq!(
            drawing_crop(&d, object),
            crop,
            "the crop must reach the same drawing"
        );

        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectDescr {
                object,
                descr: Some("A bar chart of quarterly revenue".to_owned()),
            },
        )
        .expect("an image inside a field result can be given alt text");
        assert_eq!(
            object_descr(&d, object).as_deref(),
            Some("A bar chart of quarterly revenue"),
            "and the read-only inspector reads back what the write side stored — the \
             two walks have to agree or a host prefills a dialog from a value it \
             cannot change"
        );
    }

    #[test]
    fn an_image_inside_a_content_control_is_deletable_and_its_undo_restores_it() {
        let (media, image) = picture(50, 900);
        let mut d = Document::new(
            n(1000),
            vec![para(2, vec![sdt_holding(4, vec![run(3, "before"), image])])],
            definitions_with_media(media),
        )
        .expect("valid document");
        let mut ids = IdGenerator::new(9);
        let object = n(50);

        let inverse = apply(&mut d, &mut ids, &Operation::DeleteObject { object })
            .expect("an image inside a content control is deletable");
        assert!(
            drawing_extent(&d, object).is_none(),
            "the drawing must be gone from the control's inline list"
        );
        let Operation::InsertObjectNode { owner, index, .. } = &inverse else {
            panic!("the inverse of a delete is an insert; got {inverse:?}");
        };
        assert_eq!(
            (*owner, *index),
            (n(4), 1),
            "the inverse must name the CONTROL as the owner and the exact index the \
             image occupied, not the paragraph"
        );

        apply(&mut d, &mut ids, &inverse).expect("the undo of the delete applies");
        assert!(
            drawing_extent(&d, object).is_some(),
            "and the image is back — a delete whose undo cannot find its owner is a \
             silent loss"
        );
    }

    #[test]
    fn an_image_inside_a_grouped_text_box_can_be_described_and_resized() {
        use crate::docs::model::v1::Extent;
        let (media, image) = picture(50, 900);
        let boxed = grouped_text_box(6, vec![para(7, vec![image])]);
        let mut d = Document::new(
            n(1000),
            vec![para(2, vec![run(3, "anchor"), group_holding(8, boxed)])],
            definitions_with_media(media),
        )
        .expect("valid document");
        let mut ids = IdGenerator::new(9);
        let object = n(50);

        apply(
            &mut d,
            &mut ids,
            &Operation::SetObjectDescr {
                object,
                descr: Some("Logo".to_owned()),
            },
        )
        .expect("an image inside a grouped text box can be given alt text");
        assert_eq!(object_descr(&d, object).as_deref(), Some("Logo"));

        let resized = Some(Extent {
            width_emu: 457_200,
            height_emu: 228_600,
        });
        apply(
            &mut d,
            &mut ids,
            &Operation::SetExtent {
                object,
                extent: resized,
            },
        )
        .expect("and resized");
        assert_eq!(drawing_extent(&d, object), resized);
    }

    #[test]
    fn a_text_box_inside_a_content_control_or_a_tracked_insertion_takes_keystrokes() {
        type Wrap = fn(InlineNode) -> InlineNode;
        let wrappers: [(&str, Wrap); 2] = [
            ("content control", |boxed| sdt_holding(4, vec![boxed])),
            ("tracked insertion", |boxed| {
                InlineNode::Revision(Box::new(Revision {
                    id: n(4),
                    kind: RevisionKind::Insertion,
                    author: Some("Reviewer".to_owned()),
                    date: None,
                    revision_id: Some("4".to_owned()),
                    editor_group: None,
                    inlines: vec![boxed],
                }))
            }),
        ];
        for (label, wrap) in wrappers {
            let inner = n(7);
            let boxed =
                InlineNode::TextBox(text_box_holding(6, vec![para(7, vec![run(8, "Cap")])]));
            let mut d = doc(vec![para(2, vec![run(3, "host"), wrap(boxed)])]);
            let mut ids = IdGenerator::new(900);

            let typed = apply(
                &mut d,
                &mut ids,
                &Operation::InsertText {
                    at: Pos::new(inner, 3),
                    text: "tion".to_owned(),
                },
            )
            .unwrap_or_else(|e| panic!("typing in a box inside a {label}: {e:?}"));
            assert_eq!(
                runs_text(
                    &find_paragraph(d.body(), inner)
                        .expect("the box paragraph")
                        .inlines
                ),
                "Caption",
                "the typed text lands in the box inside the {label}"
            );

            let second = n(950);
            apply(
                &mut d,
                &mut ids,
                &Operation::SplitParagraph {
                    at: Pos::new(inner, 3),
                    new_id: second,
                    properties: None,
                },
            )
            .unwrap_or_else(|e| panic!("Enter in a box inside a {label}: {e:?}"));
            assert!(
                find_paragraph(d.body(), second).is_some(),
                "Enter makes a second paragraph inside the box inside the {label}"
            );

            apply(
                &mut d,
                &mut ids,
                &Operation::JoinParagraphs {
                    first: inner,
                    second,
                    properties: None,
                },
            )
            .unwrap_or_else(|e| panic!("Backspace at the start inside a {label}: {e:?}"));
            assert!(find_paragraph(d.body(), second).is_none());
            assert_eq!(
                runs_text(&find_paragraph(d.body(), inner).expect("joined").inlines),
                "Caption",
                "Backspace at the second paragraph's start joins it back, inside the {label}"
            );

            apply(&mut d, &mut ids, &typed)
                .unwrap_or_else(|e| panic!("undoing the typing inside a {label}: {e:?}"));
            assert_eq!(
                runs_text(
                    &find_paragraph(d.body(), inner)
                        .expect("the box paragraph")
                        .inlines
                ),
                "Cap",
                "and the typing's inverse restores the box inside the {label}"
            );
            assert_eq!(text_of(&d, n(2)), "host", "the host paragraph is untouched");
        }
    }

    fn drawing_extent(
        document: &Document,
        object: NodeId,
    ) -> Option<crate::docs::model::v1::Extent> {
        find_drawing(document, object).and_then(|drawing| drawing.extent)
    }

    fn drawing_crop(document: &Document, object: NodeId) -> Option<CropRect> {
        find_drawing(document, object).and_then(|drawing| drawing.crop)
    }

    fn find_drawing(
        document: &Document,
        object: NodeId,
    ) -> Option<&crate::docs::model::v1::Drawing> {
        fn in_blocks(
            blocks: &[BlockNode],
            object: NodeId,
        ) -> Option<&crate::docs::model::v1::Drawing> {
            for block in blocks {
                let found = match block {
                    BlockNode::Paragraph(paragraph) => in_inlines(&paragraph.inlines, object),
                    BlockNode::Table(table) => table
                        .rows
                        .iter()
                        .flat_map(|row| &row.cells)
                        .find_map(|cell| in_blocks(&cell.blocks, object)),
                    BlockNode::Sdt(sdt) => in_blocks(&sdt.blocks, object),
                    BlockNode::AltChunk(_) => None,
                };
                if found.is_some() {
                    return found;
                }
            }
            None
        }
        fn in_children(
            children: &[GroupChild],
            object: NodeId,
        ) -> Option<&crate::docs::model::v1::Drawing> {
            for child in children {
                let found = match child {
                    GroupChild::TextBox(text_box) => in_blocks(&text_box.blocks, object),
                    GroupChild::Group(nested) => in_children(&nested.children, object),
                    GroupChild::Picture(_) | GroupChild::Shape(_) => None,
                };
                if found.is_some() {
                    return found;
                }
            }
            None
        }
        fn in_inlines(
            inlines: &[InlineNode],
            object: NodeId,
        ) -> Option<&crate::docs::model::v1::Drawing> {
            for inline in inlines {
                if let InlineNode::Drawing(drawing) = inline
                    && drawing.id == object
                {
                    return Some(drawing);
                }
                let found = match inline {
                    InlineNode::Hyperlink(link) => in_inlines(&link.inlines, object),
                    InlineNode::Field(field) => in_inlines(&field.inlines, object),
                    InlineNode::Revision(revision) => in_inlines(&revision.inlines, object),
                    InlineNode::Sdt(sdt) => in_inlines(&sdt.inlines, object),
                    InlineNode::TextBox(text_box) => in_blocks(&text_box.blocks, object),
                    InlineNode::Group(group) => in_children(&group.children, object),
                    _ => None,
                };
                if found.is_some() {
                    return found;
                }
            }
            None
        }
        in_blocks(document.body(), object)
    }

    #[test]
    fn a_charts_preview_inside_a_field_result_is_resizable() {
        use crate::docs::model::v1::{
            EmbeddedKind, EmbeddedObject, EmbeddedPart, Extent, MediaId, MediaReference,
        };
        let media = MediaId::new(n(900));
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId9".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let object = n(50);
        let chart = InlineNode::EmbeddedObject(Box::new(EmbeddedObject {
            id: object,
            kind: EmbeddedKind::Chart,
            part: EmbeddedPart {
                relationship_id: "rId10".to_owned(),
                relationship_type:
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
                        .to_owned(),
                part_name: "word/charts/chart1.xml".to_owned(),
            },
            extra_parts: Vec::new(),
            preview: Some(media),
            extent: Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            },
            prog_id: None,
            anchor: None,
            relative_height: None,
        }));
        let mut d = Document::new(
            n(1000),
            vec![para(
                2,
                vec![run(3, "Chart "), field_holding(4, vec![chart])],
            )],
            definitions,
        )
        .expect("valid document");
        let mut ids = IdGenerator::new(9);

        let resized = Extent {
            width_emu: 1_828_800,
            height_emu: 914_400,
        };
        let inverse = apply(
            &mut d,
            &mut ids,
            &Operation::SetExtent {
                object,
                extent: Some(resized),
            },
        )
        .expect("a previewed chart inside a field result is resizable");
        assert_eq!(
            embedded_extent(&d, object),
            resized,
            "the resize must reach the embedded object inside the field's result"
        );
        apply(&mut d, &mut ids, &inverse).expect("the inverse applies");
        assert_eq!(
            embedded_extent(&d, object),
            Extent {
                width_emu: 914_400,
                height_emu: 457_200,
            },
            "and restores the authored extent exactly — the operation is self-inverse"
        );
    }

    fn embedded_extent(document: &Document, object: NodeId) -> crate::docs::model::v1::Extent {
        for block in document.body() {
            let BlockNode::Paragraph(paragraph) = block else {
                continue;
            };
            for inline in &paragraph.inlines {
                let Some(children) = (match inline {
                    InlineNode::Field(field) => Some(&field.inlines),
                    _ => None,
                }) else {
                    continue;
                };
                for child in children {
                    if let InlineNode::EmbeddedObject(embedded) = child
                        && embedded.id == object
                    {
                        return embedded.extent;
                    }
                }
            }
        }
        panic!("the fixture must hold the embedded object");
    }

    #[test]
    fn a_paragraph_holding_a_text_box_is_as_long_as_its_own_text() {
        let boxed = InlineNode::TextBox(text_box_holding(
            6,
            vec![para(7, vec![run(8, "a caption inside the box")])],
        ));
        let inlines = vec![run(3, "Left"), boxed, run(4, "Right")];
        assert_eq!(
            inlines.iter().map(inline_text_len).sum::<u32>(),
            "LeftRight".len() as u32,
            "the box contributes nothing to the anchoring paragraph's length"
        );

        let mut d = doc(vec![para(2, inlines)]);
        let mut ids = IdGenerator::new(9);
        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(n(2), "LeftRight".len() as u32),
                text: "!".to_owned(),
            },
        )
        .expect("an offset at the paragraph's own end is valid");
        assert_eq!(text_of(&d, n(2)), "LeftRight!");

        apply(
            &mut d,
            &mut ids,
            &Operation::InsertText {
                at: Pos::new(n(7), "a caption inside the box".len() as u32),
                text: " 1".to_owned(),
            },
        )
        .expect("the box's own paragraph takes an edit at its own offsets");
        assert_eq!(
            paragraph_text_by_id(&d, n(7)),
            "a caption inside the box 1",
            "the box's story is edited through its own paragraph id"
        );
    }

    fn paragraph_text_by_id(document: &Document, id: NodeId) -> String {
        surface_block_lists(document)
            .into_iter()
            .find_map(|blocks| find_paragraph(blocks, id))
            .map(|paragraph| runs_text(&paragraph.inlines))
            .unwrap_or_default()
    }

    #[test]
    fn paragraph_length_agrees_with_the_text_the_reader_sees() {
        let (_media, image) = picture(50, 900);
        let boxed = InlineNode::TextBox(text_box_holding(
            6,
            vec![para(7, vec![run(8, "a caption inside the box")])],
        ));
        let grouped = group_holding(
            9,
            grouped_text_box(10, vec![para(11, vec![run(12, "in a group")])]),
        );
        let subjects: Vec<InlineNode> = vec![
            run(3, "plain"),
            InlineNode::Tab(crate::docs::model::v1::Tab { id: n(13) }),
            field_holding(14, vec![run(15, "Figure 1")]),
            sdt_holding(16, vec![run(17, "controlled")]),
            InlineNode::Hyperlink(Box::new(Hyperlink {
                id: n(18),
                target: external("https://example.org/"),
                tooltip: None,
                inlines: vec![run(19, "a link")],
                history: false,
            })),
            revision(20, 21, RevisionKind::Insertion, "suggested"),
            revision(22, 23, RevisionKind::Deletion, "removed"),
            image,
            boxed,
            grouped,
        ];
        assert!(
            subjects.len() >= 10,
            "the fixture must cover the text-bearing kinds AND both block-story \
             containers, or the agreement is vacuous"
        );
        for inline in &subjects {
            let editing = inline_text_len(inline);
            let reader = crate::docs::layout::flow::node_plain_text(std::slice::from_ref(inline));
            assert_eq!(
                editing,
                reader.len() as u32,
                "`inline_text_len` and `node_plain_text` disagree about {:.60}: \
                 editing measures {editing} bytes and the reader sees {} — a caret \
                 resolved against one and applied against the other lands in the \
                 wrong place",
                format!("{inline:?}"),
                reader.len()
            );
        }
        assert_eq!(
            subjects.iter().map(inline_text_len).sum::<u32>(),
            crate::docs::layout::flow::node_plain_text(&subjects).len() as u32,
            "and the paragraph's total length must agree too"
        );
    }
}
