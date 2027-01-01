use std::collections::BTreeMap;

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, GroupChild, InlineNode, NoteId, NoteKind, NoteNumberRestart, NotePosition,
    NoteProperties, NumberFormat, ReviewProjection, SectionBoundary, SectionId,
};

use crate::docs::layout::numbering::format_number;
use crate::docs::layout::page::PaginatedLayout;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ResolvedNoteProps {
    pub(crate) position: NotePosition,
    pub(crate) format: NumberFormat,
    pub(crate) start: u32,
    pub(crate) restart: NoteNumberRestart,
}

fn default_position(kind: NoteKind) -> NotePosition {
    match kind {
        NoteKind::Footnote => NotePosition::PageBottom,
        NoteKind::Endnote => NotePosition::DocumentEnd,
    }
}

fn default_format(kind: NoteKind) -> NumberFormat {
    match kind {
        NoteKind::Footnote => NumberFormat::Decimal,
        NoteKind::Endnote => NumberFormat::LowerRoman,
    }
}

fn position_applies(kind: NoteKind, position: NotePosition) -> bool {
    match kind {
        NoteKind::Footnote => matches!(
            position,
            NotePosition::PageBottom | NotePosition::BeneathText
        ),
        NoteKind::Endnote => matches!(
            position,
            NotePosition::SectionEnd | NotePosition::DocumentEnd
        ),
    }
}

fn resolve_props(
    kind: NoteKind,
    section: Option<&NoteProperties>,
    defaults: &NoteProperties,
) -> ResolvedNoteProps {
    let layered = |pick: &dyn Fn(&NoteProperties) -> bool| -> Option<&NoteProperties> {
        section
            .filter(|props| pick(props))
            .or(Some(defaults).filter(|props| pick(props)))
    };
    let position = layered(&|props: &NoteProperties| {
        props
            .position
            .is_some_and(|position| position_applies(kind, position))
    })
    .and_then(|props| props.position)
    .unwrap_or_else(|| default_position(kind));
    let format = layered(&|props: &NoteProperties| props.number_format.is_some())
        .and_then(|props| props.number_format.clone())
        .unwrap_or_else(|| default_format(kind));
    let start = layered(&|props: &NoteProperties| props.number_start.is_some())
        .and_then(|props| props.number_start)
        .unwrap_or(1)
        .max(0) as u32;
    let restart = layered(&|props: &NoteProperties| props.number_restart.is_some())
        .and_then(|props| props.number_restart)
        .unwrap_or(NoteNumberRestart::Continuous);
    ResolvedNoteProps {
        position,
        format,
        start,
        restart,
    }
}

pub(crate) fn note_props_for_section(
    document: &Document,
    section: Option<&SectionBoundary>,
    kind: NoteKind,
) -> ResolvedNoteProps {
    let settings = &document.definitions().settings;
    let defaults = match kind {
        NoteKind::Footnote => &settings.footnote_props,
        NoteKind::Endnote => &settings.endnote_props,
    };
    let own = section.map(|section| match kind {
        NoteKind::Footnote => &section.footnote_props,
        NoteKind::Endnote => &section.endnote_props,
    });
    resolve_props(kind, own, defaults)
}

pub(crate) fn note_props_for_section_id(
    document: &Document,
    id: SectionId,
    kind: NoteKind,
) -> ResolvedNoteProps {
    let section = document
        .definitions()
        .sections
        .iter()
        .find(|section| section.id == id);
    note_props_for_section(document, section, kind)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NoteLabels {
    footnotes: BTreeMap<NoteId, String>,
    endnotes: BTreeMap<NoteId, String>,
    endnote_blocks: BTreeMap<NodeId, NoteId>,
    restarts_each_page: bool,
}

impl NoteLabels {
    #[must_use]
    pub fn label(&self, kind: NoteKind, note: NoteId) -> Option<&str> {
        self.map(kind).get(&note).map(String::as_str)
    }

    #[must_use]
    pub(crate) fn endnote_body_label(&self, block: NodeId) -> Option<&str> {
        let note = self.endnote_blocks.get(&block)?;
        self.label(NoteKind::Endnote, *note)
    }

    #[must_use]
    pub(crate) fn restarts_each_page(&self) -> bool {
        self.restarts_each_page
    }

    #[must_use]
    pub(crate) fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (kind, map) in [(0u8, &self.footnotes), (1, &self.endnotes)] {
            kind.hash(&mut hasher);
            map.len().hash(&mut hasher);
            for (id, label) in map {
                id.hash(&mut hasher);
                label.hash(&mut hasher);
            }
        }
        self.endnote_blocks.len().hash(&mut hasher);
        for (block, note) in &self.endnote_blocks {
            block.hash(&mut hasher);
            note.hash(&mut hasher);
        }
        self.restarts_each_page.hash(&mut hasher);
        hasher.finish()
    }

    fn map(&self, kind: NoteKind) -> &BTreeMap<NoteId, String> {
        match kind {
            NoteKind::Footnote => &self.footnotes,
            NoteKind::Endnote => &self.endnotes,
        }
    }

    fn map_mut(&mut self, kind: NoteKind) -> &mut BTreeMap<NoteId, String> {
        match kind {
            NoteKind::Footnote => &mut self.footnotes,
            NoteKind::Endnote => &mut self.endnotes,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct NoteRef {
    kind: NoteKind,
    note: NoteId,
    section: Option<SectionId>,
}

#[must_use]
pub(crate) fn resolve_note_labels(
    document: &Document,
    layout: Option<&PaginatedLayout>,
) -> NoteLabels {
    let mut labels = NoteLabels::default();
    let references = document_order_note_refs(document);
    labels.restarts_each_page =
        !references.is_empty() && any_container_restarts_each_page(document);
    let pages = layout.map(note_pages);
    for kind in [NoteKind::Footnote, NoteKind::Endnote] {
        let mut counter: u32 = 0;
        let mut started = false;
        let mut previous_section: Option<Option<SectionId>> = None;
        let mut previous_page: Option<usize> = None;
        for reference in references.iter().filter(|r| r.kind == kind) {
            if labels.map(kind).contains_key(&reference.note) {
                continue;
            }
            let section = reference
                .section
                .and_then(|id| find_section(document, id))
                .or_else(|| document.definitions().sections.first());
            let props = note_props_for_section(document, section, kind);
            let page = pages
                .as_ref()
                .and_then(|pages| pages.get(kind, reference.note));
            let restart = !started
                || match props.restart {
                    NoteNumberRestart::Continuous => false,
                    NoteNumberRestart::EachSection => previous_section != Some(reference.section),
                    NoteNumberRestart::EachPage => page.is_some() && previous_page != page,
                };
            counter = if restart {
                props.start
            } else {
                counter.saturating_add(1)
            };
            started = true;
            previous_section = Some(reference.section);
            previous_page = page;
            labels
                .map_mut(kind)
                .insert(reference.note, format_number(counter, &props.format));
        }
    }
    for note in labels.endnotes.keys().copied().collect::<Vec<_>>() {
        if let Some(definition) = document.definitions().endnotes.get(&note) {
            for block in &definition.blocks {
                labels
                    .endnote_blocks
                    .insert(top_level_block_id(block), note);
            }
        }
    }
    labels
}

fn top_level_block_id(block: &BlockNode) -> NodeId {
    match block {
        BlockNode::Paragraph(paragraph) => paragraph.id,
        BlockNode::Table(table) => table.id,
        BlockNode::Sdt(sdt) => sdt.id,
        BlockNode::AltChunk(chunk) => chunk.id,
    }
}

fn find_section(document: &Document, id: SectionId) -> Option<&SectionBoundary> {
    document
        .definitions()
        .sections
        .iter()
        .find(|section| section.id == id)
}

fn any_container_restarts_each_page(document: &Document) -> bool {
    let sections = &document.definitions().sections;
    [NoteKind::Footnote, NoteKind::Endnote]
        .into_iter()
        .any(|kind| {
            std::iter::once(None)
                .chain(sections.iter().map(Some))
                .any(|section| {
                    note_props_for_section(document, section, kind).restart
                        == NoteNumberRestart::EachPage
                })
        })
}

#[derive(Clone, Debug, Default)]
struct NotePages {
    footnotes: BTreeMap<NoteId, usize>,
    endnotes: BTreeMap<NoteId, usize>,
}

impl NotePages {
    fn get(&self, kind: NoteKind, note: NoteId) -> Option<usize> {
        self.map(kind).get(&note).copied()
    }

    fn map(&self, kind: NoteKind) -> &BTreeMap<NoteId, usize> {
        match kind {
            NoteKind::Footnote => &self.footnotes,
            NoteKind::Endnote => &self.endnotes,
        }
    }

    fn map_mut(&mut self, kind: NoteKind) -> &mut BTreeMap<NoteId, usize> {
        match kind {
            NoteKind::Footnote => &mut self.footnotes,
            NoteKind::Endnote => &mut self.endnotes,
        }
    }
}

fn note_pages(layout: &PaginatedLayout) -> NotePages {
    let mut pages = NotePages::default();
    for (index, page) in layout.pages.iter().enumerate() {
        for placed in &page.placed {
            crate::docs::layout::notes::collect_fragment_note_markers(
                &placed.fragment,
                &mut |marker| {
                    pages
                        .map_mut(marker.kind)
                        .entry(marker.note)
                        .or_insert(index);
                },
            );
        }
    }
    pages
}

fn document_order_note_refs(document: &Document) -> Vec<NoteRef> {
    let sections = &document.definitions().sections;
    let body = document.body();
    let cuts: Vec<(usize, SectionId)> = body
        .iter()
        .enumerate()
        .filter_map(|(index, block)| match block {
            BlockNode::Paragraph(paragraph) => {
                paragraph.properties.section_break.map(|id| (index + 1, id))
            }
            _ => None,
        })
        .collect();
    let trailing = sections.last().map(|section| section.id);
    let mut refs = Vec::new();
    for (index, block) in body.iter().enumerate() {
        let section = cuts
            .iter()
            .find(|(end, _)| index < *end)
            .map(|(_, id)| *id)
            .or(trailing);
        visit_block_note_refs(block, &mut |kind, note| {
            refs.push(NoteRef {
                kind,
                note,
                section,
            });
        });
    }
    refs
}

pub(crate) fn visit_block_note_refs(block: &BlockNode, f: &mut impl FnMut(NoteKind, NoteId)) {
    match block {
        BlockNode::Paragraph(paragraph) => visit_inline_note_refs(&paragraph.inlines, f),
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        visit_block_note_refs(block, f);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for block in &sdt.blocks {
                visit_block_note_refs(block, f);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn visit_inline_note_refs(inlines: &[InlineNode], f: &mut impl FnMut(NoteKind, NoteId)) {
    for inline in inlines {
        match inline {
            InlineNode::NoteReference(reference) => f(reference.kind, reference.note),
            InlineNode::Hyperlink(hyperlink) => visit_inline_note_refs(&hyperlink.inlines, f),
            InlineNode::Field(field) => visit_inline_note_refs(&field.inlines, f),
            InlineNode::TextBox(text_box) => {
                for block in &text_box.blocks {
                    visit_block_note_refs(block, f);
                }
            }
            InlineNode::Group(group) => visit_group_note_refs(&group.children, f),
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                visit_inline_note_refs(&revision.inlines, f);
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => visit_inline_note_refs(&sdt.inlines, f),
            InlineNode::Run(_)
            | InlineNode::Tab(_)
            | InlineNode::Break(_)
            | InlineNode::Drawing(_)
            | InlineNode::AnchoredDrawing(_)
            | InlineNode::EmbeddedObject(_)
            | InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_)
            | InlineNode::BookmarkStart(_)
            | InlineNode::BookmarkEnd(_)
            | InlineNode::FieldRangeStart(_)
            | InlineNode::FieldRangeEnd(_)
            | InlineNode::MoveRangeStart(_)
            | InlineNode::MoveRangeEnd(_)
            | InlineNode::Math(_)
            | InlineNode::Symbol(_)
            | InlineNode::HorizontalRule(_)
            | InlineNode::NoBreakHyphen(_)
            | InlineNode::SoftHyphen(_)
            | InlineNode::PositionalTab(_)
            | InlineNode::NoteNumberMark(_) => {}
        }
    }
}

fn visit_group_note_refs(children: &[GroupChild], f: &mut impl FnMut(NoteKind, NoteId)) {
    for child in children {
        match child {
            GroupChild::TextBox(text_box) => {
                for block in &text_box.blocks {
                    visit_block_note_refs(block, f);
                }
            }
            GroupChild::Group(group) => visit_group_note_refs(&group.children, f),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_props_win_field_by_field_over_the_document_default() {
        let defaults = NoteProperties {
            number_format: Some(NumberFormat::LowerRoman),
            number_start: Some(3),
            ..NoteProperties::default()
        };
        let section = NoteProperties {
            number_restart: Some(NoteNumberRestart::EachPage),
            ..NoteProperties::default()
        };
        let resolved = resolve_props(NoteKind::Footnote, Some(&section), &defaults);
        assert_eq!(resolved.restart, NoteNumberRestart::EachPage);
        assert_eq!(
            resolved.format,
            NumberFormat::LowerRoman,
            "a section that overrides only the restart policy must not discard the \
             document-default number format"
        );
        assert_eq!(resolved.start, 3);
        assert_eq!(resolved.position, NotePosition::PageBottom);
    }

    #[test]
    fn a_note_position_from_the_other_kinds_vocabulary_is_ignored() {
        let endnote_token = NoteProperties {
            position: Some(NotePosition::SectionEnd),
            ..NoteProperties::default()
        };
        let resolved = resolve_props(
            NoteKind::Footnote,
            Some(&endnote_token),
            &NoteProperties::default(),
        );
        assert_eq!(
            resolved.position,
            NotePosition::PageBottom,
            "`sectEnd` belongs to ST_EdnPos; a footnote container keeps its own default"
        );
        let footnote_token = NoteProperties {
            position: Some(NotePosition::BeneathText),
            ..NoteProperties::default()
        };
        let resolved = resolve_props(
            NoteKind::Endnote,
            Some(&footnote_token),
            &NoteProperties::default(),
        );
        assert_eq!(resolved.position, NotePosition::DocumentEnd);
    }

    #[test]
    fn with_no_declared_format_endnotes_are_roman_and_footnotes_decimal() {
        let none = NoteProperties::default();
        assert_eq!(
            resolve_props(NoteKind::Endnote, None, &none).format,
            NumberFormat::LowerRoman,
            "Word's default endnote format is lowerRoman (i, ii, iii)"
        );
        assert_eq!(
            resolve_props(NoteKind::Footnote, None, &none).format,
            NumberFormat::Decimal
        );
    }

    #[test]
    fn a_negative_number_start_clamps_to_zero() {
        let props = NoteProperties {
            number_start: Some(-5),
            ..NoteProperties::default()
        };
        assert_eq!(
            resolve_props(NoteKind::Footnote, Some(&props), &NoteProperties::default()).start,
            0
        );
    }
}
