use std::collections::HashMap;

use crate::docs::command::references::{self, ReferenceScan, ScanRequest, TargetRecord};
use crate::docs::edit::Pos;
use crate::docs::edit::references::{
    CaptionChapter, CaptionNumberFormat, CaptionPosition, CaptionSeparator, CaptionSpec,
    ReferenceTo,
};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::toc::EditorFacts;
use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, node_id, to_js};

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = captionLabels)]
    #[must_use]
    pub fn caption_labels(&self) -> Vec<String> {
        self.scan_references(ScanRequest::default())
            .caption_labels()
    }

    #[wasm_bindgen(js_name = captionEntries)]
    #[must_use]
    pub fn caption_entries(&self) -> Vec<String> {
        self.scan_references(ScanRequest::default())
            .captions
            .iter()
            .map(|caption| {
                format!(
                    "{}\t{}\t{}\t{}",
                    caption.node, caption.label, caption.cached_number, caption.text
                )
            })
            .collect()
    }

    #[wasm_bindgen(js_name = referenceTargets)]
    #[must_use]
    pub fn reference_targets(&self, kind: &str) -> Vec<String> {
        let scan = self.scan_references(ScanRequest::default());
        let mut rows: Vec<TargetRecord> = match kind {
            "heading" => scan
                .headings
                .iter()
                .enumerate()
                .map(|(order, (_, node, text))| TargetRecord {
                    node: *node,
                    order,
                    text: text.clone(),
                })
                .collect(),
            "bookmark" => references::bookmark_targets(&self.document),
            "footnote" | "endnote" => references::note_targets(&self.document, kind == "footnote"),
            label => scan
                .captions
                .iter()
                .filter(|caption| caption.label == label)
                .map(|caption| TargetRecord {
                    node: caption.node,
                    order: caption.order,
                    text: caption.text.clone(),
                })
                .collect(),
        };
        rows.sort_by_key(|row| row.order);
        rows.iter()
            .map(|row| format!("{}\t{}", row.node, row.text))
            .collect()
    }

    #[wasm_bindgen(js_name = staleCaptionNumbers)]
    #[must_use]
    pub fn stale_caption_numbers(&self) -> Vec<String> {
        self.scan_references(ScanRequest::default())
            .captions
            .iter()
            .filter_map(|caption| {
                let correct = caption.format.render(caption.number);
                (caption.cached_number != correct)
                    .then(|| format!("{}\t{}\t{}", caption.node, caption.cached_number, correct))
            })
            .collect()
    }

    #[wasm_bindgen(js_name = updateCaptionNumbers)]
    pub fn update_caption_numbers(&mut self) -> Result<EditResult, JsValue> {
        self.update_caption_numbers_inner().map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertCaption)]
    #[allow(clippy::too_many_arguments)]
    pub fn insert_caption(
        &mut self,
        target_node: &str,
        label: &str,
        text: String,
        position: &str,
        exclude_label: bool,
        number_format: &str,
        chapter_level: u8,
        separator: &str,
    ) -> Result<EditResult, JsValue> {
        let target = node_id(target_node)?;
        let position = match position {
            "above" => CaptionPosition::Above,
            "below" => CaptionPosition::Below,
            other => return Err(to_js(format!("unknown caption position {other:?}"))),
        };
        let number_format = CaptionNumberFormat::parse(number_format)
            .ok_or_else(|| to_js(format!("unknown caption number format {number_format:?}")))?;
        let chapter = if chapter_level == 0 {
            None
        } else {
            Some(CaptionChapter {
                heading_level: chapter_level,
                separator: CaptionSeparator::parse(separator)
                    .ok_or_else(|| to_js(format!("unknown caption separator {separator:?}")))?,
            })
        };
        let spec = CaptionSpec {
            label: label.to_owned(),
            text,
            position,
            exclude_label,
            number_format,
            chapter,
        };
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        let ids = &mut self.edit_ids;
        let placed = references::insert_caption(&self.document, &facts, target, spec, &mut || {
            ids.next_id().ok()
        })
        .map_err(to_js)?;
        drop(facts);
        self.apply_action_caret_as(placed.operations, placed.caret, HistoryKind::FieldChange)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertCrossReference)]
    pub fn insert_cross_reference(
        &mut self,
        caret_node: &str,
        caret_offset: u32,
        target_node: &str,
        reference_to: &str,
        hyperlink: bool,
        include_above_below: bool,
    ) -> Result<EditResult, JsValue> {
        let caret = Pos::new(node_id(caret_node)?, caret_offset);
        let target = node_id(target_node)?;
        let to = ReferenceTo::parse(reference_to)
            .ok_or_else(|| to_js(format!("unknown reference kind {reference_to:?}")))?;
        let operations = self
            .cross_reference_operations(caret, target, to, hyperlink, include_above_below)
            .map_err(to_js)?;
        self.apply_action_caret_as(operations, caret, HistoryKind::FieldChange)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn update_caption_numbers_inner(&mut self) -> Result<EditResult, String> {
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        let ids = &mut self.edit_ids;
        let placed =
            references::update_caption_numbers(&self.document, &facts, &mut || ids.next_id().ok())?;
        drop(facts);
        self.apply_action_caret_as(placed.operations, placed.caret, HistoryKind::FieldChange)
    }

    pub(crate) fn cross_reference_operations(
        &mut self,
        caret: Pos,
        target: crate::docs::model::NodeId,
        to: ReferenceTo,
        hyperlink: bool,
        include_above_below: bool,
    ) -> Result<Vec<crate::docs::edit::Operation>, String> {
        let mut pages = HashMap::new();
        if to == ReferenceTo::PageNumber
            && let Some(page) = self.page_label_of(target)
        {
            pages.insert(target, page);
        }
        let facts = EditorFacts::with_pages(self.document.definitions(), pages);
        let ids = &mut self.edit_ids;
        references::insert_cross_reference(
            &self.document,
            &facts,
            caret,
            target,
            to,
            hyperlink,
            include_above_below,
            &mut || ids.next_id().ok(),
        )
    }

    fn scan_references(&self, request: ScanRequest<'_>) -> ReferenceScan {
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        references::scan(&self.document, &facts, request)
    }

    pub(crate) fn page_label_of(&self, node: crate::docs::model::NodeId) -> Option<String> {
        let snapshot = self.painted_snapshot();
        let page = snapshot
            .caret_rect(self.view_pos(crate::docs::layout::model::ModelPos::new(node, 0)))
            .map(|(page, _)| page)?;
        if self.layout.is_windowed() {
            return Some(page.to_string());
        }
        let labels = crate::docs::layout::paginate::page_number_labels(
            self.layout.resident(),
            &self.document.definitions().sections,
        );
        let index = usize::try_from(page).ok()?.checked_sub(1)?;
        Some(
            labels
                .get(index)
                .cloned()
                .unwrap_or_else(|| page.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::command::references::{caption_target_refusal, locate_block, renumbered};
    use crate::docs::wasm::{node_plain_text, open_document};

    use crate::docs::edit::references::REFERENCE_BOOKMARK_PREFIX;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{BlockNode, Document, FieldKind, InlineNode, Paragraph};

    fn insert_figure(document: &mut WasmDocument, target: &str, text: &str) -> Result<(), String> {
        document
            .insert_caption(
                target,
                "Figure",
                text.to_owned(),
                "below",
                false,
                "arabic",
                0,
                "hyphen",
            )
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    fn plain_text_of(lines: usize) -> Vec<u8> {
        "A paragraph of ordinary body text.\r\n"
            .repeat(lines)
            .into_bytes()
    }

    fn body_paragraph_ids(document: &WasmDocument) -> Vec<String> {
        document
            .document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph.id.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_keystroke_costs_a_bounded_number_of_document_scans() {
        const BUDGET: usize = 1;

        let scans_for_a_keystroke = |lines: usize, with_caption: bool| {
            let mut document = open_document(&plain_text_of(lines)).expect("open");
            let target = body_paragraph_ids(&document)[0].clone();
            if with_caption {
                insert_figure(&mut document, &target, ": Wiring diagram").expect("insert");
            }
            crate::docs::edit::reset_document_scans();
            document
                .insert_text(&target, 0, "x".to_owned())
                .expect("type one character");
            crate::docs::edit::document_scans()
        };

        let plain = scans_for_a_keystroke(200, false);
        let captioned = scans_for_a_keystroke(200, true);
        let captioned_twice_as_long = scans_for_a_keystroke(400, true);
        assert!(
            captioned <= BUDGET,
            "a keystroke in a document with a caption scanned the whole document \
             {captioned} times, against a budget of {BUDGET}; per-keystroke work is \
             O(1) in document size"
        );
        assert_eq!(
            plain, captioned,
            "a document with a caption must not make a keystroke cost more than the \
             same document without one"
        );
        assert_eq!(
            captioned, captioned_twice_as_long,
            "a keystroke cost {captioned} scans at 200 paragraphs and \
             {captioned_twice_as_long} at 400 — the cost grows with the document"
        );
    }

    #[test]
    fn enumerating_captions_costs_one_walk_however_many_captions_there_are() {
        const CAPTIONS: usize = 20;
        const BUDGET: usize = 6;

        let scans = |lines: usize| {
            let mut document = open_document(&plain_text_of(lines)).expect("open");
            let ids = body_paragraph_ids(&document);
            for index in 0..CAPTIONS {
                insert_figure(&mut document, &ids[index * 2], ": a figure").expect("insert");
            }
            assert_eq!(
                document.caption_entries().len(),
                CAPTIONS,
                "the fixture must actually hold captions, or this guard proves nothing"
            );
            crate::docs::edit::reset_document_scans();
            let _ = document.caption_entries();
            let _ = document.caption_labels();
            let _ = document.reference_targets("Figure");
            crate::docs::edit::document_scans()
        };

        let one = scans(120);
        let two = scans(240);
        assert!(
            one <= BUDGET,
            "reading {CAPTIONS} captions scanned the whole document {one} times, \
             against a budget of {BUDGET}; a document-wide read resolves ids once, \
             not once per caption"
        );
        assert_eq!(
            one, two,
            "reading the captions scanned the document {one} times at 120 paragraphs \
             and {two} times at 240 — the cost grows with the document"
        );
    }

    fn fixture_ids(space: u64) -> impl FnMut() -> NodeId {
        let mut next = 1u64;
        move || {
            next += 1;
            NodeId::from_parts(space, next).unwrap()
        }
    }

    fn fixture_link_target() -> crate::docs::model::v1::HyperlinkTarget {
        crate::docs::model::v1::HyperlinkTarget::Internal(crate::docs::model::v1::InternalTarget {
            anchor: "Anywhere".to_owned(),
        })
    }

    fn fixture_run(id: NodeId, text: &str) -> InlineNode {
        InlineNode::Run(crate::docs::model::v1::Run {
            id,
            properties: crate::docs::model::v1::RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn fixture_paragraph(id: NodeId, inlines: Vec<InlineNode>) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id,
            properties: crate::docs::model::v1::ParagraphProperties::default().into(),
            inlines,
        })
    }

    fn fixture_seq(id: NodeId, result: NodeId, number: &str) -> InlineNode {
        InlineNode::Field(Box::new(crate::docs::model::v1::Field {
            id,
            instruction: "SEQ Figure \\* ARABIC".to_owned(),
            kind: FieldKind::Seq {
                name: "Figure".to_owned(),
            },
            inlines: vec![fixture_run(result, number)],
            form: None,
            update: crate::docs::model::v1::FieldUpdateState::default(),
        }))
    }

    fn fixture_text_box(id: NodeId, blocks: Vec<BlockNode>) -> InlineNode {
        InlineNode::TextBox(Box::new(crate::docs::model::v1::TextBox {
            hyperlink: None,
            id,
            anchor: None,
            relative_height: None,
            extent: Some(crate::docs::model::v1::Extent {
                width_emu: 2_743_200,
                height_emu: 1_828_800,
            }),
            fill: None,
            border: None,
            body_properties: crate::docs::model::v1::TextBoxBodyProperties::default(),
            blocks,
            shadow: None,
        }))
    }

    #[test]
    fn a_seq_inside_a_hyperlink_still_splits_label_from_caption_text() {
        let mut id = fixture_ids(72);
        let caption = id();
        let caret = id();
        let document = Document::new(
            NodeId::from_parts(72, 1).unwrap(),
            vec![
                fixture_paragraph(
                    caption,
                    vec![InlineNode::Hyperlink(Box::new(
                        crate::docs::model::v1::Hyperlink {
                            id: id(),
                            target: fixture_link_target(),
                            tooltip: None,
                            inlines: vec![
                                fixture_run(id(), "Figure "),
                                fixture_seq(id(), id(), "1"),
                            ],
                            history: false,
                        },
                    ))],
                ),
                fixture_paragraph(caret, vec![fixture_run(id(), "see ")]),
            ],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid hyperlinked-caption document");

        let mut d = crate::docs::wasm::tests::wasm_document(document);
        {
            let BlockNode::Paragraph(paragraph) = &mut d.document.body_mut()[0] else {
                panic!("the caption paragraph");
            };
            let InlineNode::Hyperlink(link) = &mut paragraph.inlines[0] else {
                panic!("the hyperlink");
            };
            link.inlines
                .push(fixture_run(NodeId::from_parts(72, 90).unwrap(), ": Wiring"));
        }

        let scan = d.scan_references(ScanRequest {
            interest: &[caption],
            keep_inlines: false,
        });
        let found = scan.found(caption).expect("the caption is in the scan");
        assert_eq!(
            found.length,
            "Figure 1: Wiring".len() as u32,
            "the paragraph's length must count text nested in the hyperlink, or the \
             bookmark a reference creates stops short of what it names"
        );
        assert_eq!(
            found.after_sequence,
            Some("Figure 1".len() as u32),
            "the boundary between the caption's label-and-number and its own text \
             is the end of the `SEQ` field, and a `SEQ` inside a hyperlink is still \
             the caption's `SEQ`"
        );

        let BlockNode::Paragraph(caption_paragraph) = &d.document.body()[0] else {
            panic!("the caption paragraph");
        };
        let mut allocate = || Some(NodeId::from_parts(72, 95).unwrap());
        let rewritten = renumbered(&caption_paragraph.inlines, "4", &mut allocate)
            .expect("a caption whose SEQ sits inside a hyperlink can be renumbered");
        assert_eq!(
            node_plain_text(&rewritten),
            "Figure 4: Wiring",
            "the renumber must reach the nested `SEQ`'s cached result"
        );
    }

    #[test]
    fn a_reference_bookmark_nested_in_a_hyperlink_is_reused() {
        use crate::docs::model::v1::{Bookmark, BookmarkEnd, BookmarkStart};

        let mut id = fixture_ids(73);
        let bookmark =
            crate::docs::model::v1::BookmarkId::new(NodeId::from_parts(73, 800).unwrap());
        let mut definitions = crate::docs::model::v1::Definitions::default();
        definitions.bookmarks.insert(
            bookmark,
            Bookmark {
                name: format!("{REFERENCE_BOOKMARK_PREFIX}123456789"),
            },
        );
        let caption = id();
        let document = Document::new(
            NodeId::from_parts(73, 1).unwrap(),
            vec![fixture_paragraph(
                caption,
                vec![InlineNode::Hyperlink(Box::new(
                    crate::docs::model::v1::Hyperlink {
                        id: id(),
                        target: fixture_link_target(),
                        tooltip: None,
                        inlines: vec![
                            InlineNode::BookmarkStart(BookmarkStart { id: id(), bookmark }),
                            fixture_run(id(), "Figure 1"),
                            InlineNode::BookmarkEnd(BookmarkEnd { id: id(), bookmark }),
                        ],
                        history: false,
                    },
                ))],
            )],
            definitions,
        )
        .expect("a valid nested-bookmark document");

        let d = crate::docs::wasm::tests::wasm_document(document);
        let scan = d.scan_references(ScanRequest {
            interest: &[caption],
            keep_inlines: false,
        });
        assert_eq!(
            scan.reference_bookmark(caption, 0, "Figure 1".len() as u32),
            Some(bookmark),
            "a `_Ref` bookmark inside a hyperlink covers the same characters as one \
             beside it, and must be reused for a reference over that range rather \
             than duplicated"
        );
    }

    #[test]
    fn a_picture_inside_a_text_box_resolves_to_the_block_that_anchors_it() {
        use crate::docs::model::v1::{Definitions, Drawing, MediaId, MediaReference};

        let mut id = fixture_ids(74);
        let media = MediaId::new(NodeId::from_parts(74, 800).unwrap());
        let mut definitions = Definitions::default();
        definitions.media.insert(
            media,
            MediaReference {
                relationship_id: "rId74".to_owned(),
                media_type: "image/png".to_owned(),
                part_name: "word/media/image1.png".to_owned(),
            },
        );
        let picture = id();
        let document = Document::new(
            NodeId::from_parts(74, 1).unwrap(),
            vec![fixture_paragraph(
                id(),
                vec![fixture_text_box(
                    id(),
                    vec![fixture_paragraph(
                        id(),
                        vec![InlineNode::Drawing(Box::new(Drawing {
                            hyperlink: None,
                            opacity: None,
                            id: picture,
                            media,
                            extent: Some(crate::docs::model::v1::Extent {
                                width_emu: 914_400,
                                height_emu: 914_400,
                            }),
                            crop: None,
                            descr: None,
                            border: None,
                            flip_h: false,
                            flip_v: false,
                            rotation: None,
                        }))],
                    )],
                )],
            )],
            definitions,
        )
        .expect("a valid boxed-picture document");

        let d = crate::docs::wasm::tests::wasm_document(document);
        assert_eq!(
            locate_block(&d.document, picture),
            Some((None, 0)),
            "a picture selected inside a text box must resolve to the body block \
             that anchors the box — index 0 of the body, with no `InsertBlocks` \
             container, because the engine cannot address a text box as a container"
        );
        assert_eq!(
            caption_target_refusal(&d.document, picture),
            Some("the caption's target is not in the document"),
            "Insert Caption is still refused for a boxed picture, by \
             `crate::docs::edit::surface_of`, which does not descend a paragraph's \
             inline text boxes. Reported as a row; when it does, update this guard \
             deliberately"
        );
    }

    #[test]
    fn a_bookmark_inside_a_hyperlink_is_offered_as_a_target() {
        use crate::docs::model::v1::{Bookmark, BookmarkEnd, BookmarkStart};

        let mut id = fixture_ids(75);
        let nested = crate::docs::model::v1::BookmarkId::new(NodeId::from_parts(75, 800).unwrap());
        let top_level =
            crate::docs::model::v1::BookmarkId::new(NodeId::from_parts(75, 801).unwrap());
        let mut definitions = crate::docs::model::v1::Definitions::default();
        for (bookmark, name) in [(nested, "InsideTheLink"), (top_level, "BesideTheLink")] {
            definitions.bookmarks.insert(
                bookmark,
                Bookmark {
                    name: name.to_owned(),
                },
            );
        }
        let document = Document::new(
            NodeId::from_parts(75, 1).unwrap(),
            vec![fixture_paragraph(
                id(),
                vec![
                    InlineNode::BookmarkStart(BookmarkStart {
                        id: id(),
                        bookmark: top_level,
                    }),
                    fixture_run(id(), "plain"),
                    InlineNode::BookmarkEnd(BookmarkEnd {
                        id: id(),
                        bookmark: top_level,
                    }),
                    InlineNode::Hyperlink(Box::new(crate::docs::model::v1::Hyperlink {
                        id: id(),
                        target: fixture_link_target(),
                        tooltip: None,
                        inlines: vec![
                            InlineNode::BookmarkStart(BookmarkStart {
                                id: id(),
                                bookmark: nested,
                            }),
                            fixture_run(id(), "linked"),
                            InlineNode::BookmarkEnd(BookmarkEnd {
                                id: id(),
                                bookmark: nested,
                            }),
                        ],
                        history: false,
                    })),
                ],
            )],
            definitions,
        )
        .expect("a valid bookmark document");

        let d = crate::docs::wasm::tests::wasm_document(document);
        let rows = d.reference_targets("bookmark");
        assert!(
            rows.iter().any(|row| row.contains("BesideTheLink")),
            "the fixture's top-level bookmark must be offered, or this guard cannot \
             tell a missing descent from a broken picker: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| row.contains("InsideTheLink")),
            "a bookmark an author placed over linked text is not offered as a \
             cross-reference target, so it is in the document and unreachable from \
             the product: {rows:?}"
        );
    }
}
