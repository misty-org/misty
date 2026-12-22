//! Captions and cross-references, host side (`docs/105` OO-005).
//!
//! `misty-docs-edit`'s `references` module writes the OOXML field markup and reads
//! no document. `misty_docs_command::references` reads the document — **once per
//! command** — and lowers a request to operations; agents call the same lowering
//! (`docs/181` §12, lane references). This module is the editor's glue: it parses
//! the host's arguments, lends the command what the editor's layout knows
//! ([`EditorFacts`]: the heading cascade, and for a page reference the page the
//! target is painted on), and applies the result as one undoable action.
//!
//! # The performance rule the lowering obeys
//!
//! The feature that most wants to enumerate a whole document is the one that
//! lists every caption in it. The defect this repository already paid for
//! (`docs/116`) was `documentOutline` calling `paragraph_properties` per node —
//! a by-id lookup that is itself a whole-document walk, so 1.3M paragraphs cost
//! 1.3M walks. The shape is always one walk carrying what it needs.
//! `misty_docs_edit::document_scans` counts the walks, and
//! `references_read_the_document_a_bounded_number_of_times` in the test module
//! asserts that count does not grow with the document — which a timing
//! threshold cannot do.
//!
//! Typing stays O(1) because nothing here is on the keystroke path: a caption's
//! number is resolved when the caption is inserted, cached in the model as the
//! field's result, and repainted from the model thereafter. A document full of
//! captions costs a keystroke exactly what a document full of text costs.

use std::collections::HashMap;

use misty_docs_command::references::{self, ReferenceScan, ScanRequest, TargetRecord};
use misty_docs_edit::Pos;
use misty_docs_edit::references::{
    CaptionChapter, CaptionNumberFormat, CaptionPosition, CaptionSeparator, CaptionSpec,
    ReferenceTo,
};
use wasm_bindgen::prelude::*;

use crate::toc::EditorFacts;
use crate::{EditResult, HistoryKind, WasmDocument, node_id, to_js};

#[wasm_bindgen]
impl WasmDocument {
    /// Every caption label the document uses, unioned with Word's built-ins
    /// (`Figure`, `Table`, `Equation`), sorted — the Insert Caption dialog's label
    /// list. A label is a `SEQ` sequence name, so a document another producer
    /// wrote teaches us its labels without any configuration.
    ///
    /// **O(document), ONE walk.**
    #[wasm_bindgen(js_name = captionLabels)]
    #[must_use]
    pub fn caption_labels(&self) -> Vec<String> {
        self.scan_references(ScanRequest::default())
            .caption_labels()
    }

    /// Every caption in the document as `"{node}\t{label}\t{number}\t{text}"`
    /// rows in document order — what the cross-reference picker lists and what a
    /// table of figures will enumerate.
    ///
    /// **O(document), ONE walk.**
    #[wasm_bindgen(js_name = captionEntries)]
    #[must_use]
    pub fn caption_entries(&self) -> Vec<String> {
        self.scan_references(ScanRequest::default())
            .captions
            .iter()
            .map(|caption| {
                format!(
                    "{}\t{}\t{}\t{}",
                    caption.node,
                    caption.label,
                    // The number the document SHOWS, not the one a field update
                    // would compute — a picker lists what the reader sees. The two
                    // agree for every caption this engine wrote, which is what
                    // `a_caption_after_an_existing_one_continues_its_sequence`
                    // asserts.
                    caption.cached_number,
                    caption.text
                )
            })
            .collect()
    }

    /// The cross-reference targets of one reference type, as `"{node}\t{text}"`
    /// rows in document order.
    ///
    /// `kind` is `"heading"`, `"bookmark"`, `"footnote"`, `"endnote"`, or a
    /// caption label (`"Figure"`, `"Table"`, or any label the document uses) —
    /// Word's *Reference type* list. An unknown label is not an error, so a host
    /// offering a label the document has since stopped using gets an empty list
    /// and says so, instead of throwing.
    ///
    /// **O(document), ONE walk.**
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

    /// Every caption whose `SEQ` field **shows** a number that disagrees with the
    /// number the document would resolve now, as `"{node}\t{shown}\t{correct}"`.
    ///
    /// # Dirty, not silently stale — and why this exists at all
    ///
    /// Word caches a field's result and leaves it stale until the reader presses
    /// F9; nothing in the document says it is stale, and nothing in the UI says so
    /// either. We diverge deliberately: inserting a caption renumbers what follows
    /// in the same undoable action, so this engine never *creates* staleness. But
    /// two things still produce it and neither is ours to prevent:
    ///
    /// 1. a caption paragraph deleted with Backspace, which is ordinary text
    ///    editing and must not trigger a document-wide renumber (that would make a
    ///    keystroke O(document) — see
    ///    `a_keystroke_costs_a_bounded_number_of_document_scans`);
    /// 2. a document another producer wrote, which arrives with whatever its last
    ///    reader cached.
    ///
    /// So the answer is not "always correct" and not "silently wrong": it is
    /// **reportable**. This is the read a host uses to say so, and
    /// [`updateCaptionNumbers`](Self::update_caption_numbers) is how a reader fixes
    /// it. An empty result means every caption shows the right number.
    ///
    /// **O(document), ONE walk.**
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

    /// Rewrites every caption's `SEQ` result to the number the document resolves
    /// now — Word's F9 over the caption sequences, as ONE undoable action.
    ///
    /// Refuses with a reason when nothing is stale, rather than pushing an empty
    /// history entry a user would then have to undo twice.
    ///
    /// **O(document)** — one walk, then one operation per caption that actually
    /// changed. A caption already showing the right number produces no operation,
    /// so updating a correct document costs no history.
    #[wasm_bindgen(js_name = updateCaptionNumbers)]
    pub fn update_caption_numbers(&mut self) -> Result<EditResult, JsValue> {
        self.update_caption_numbers_inner().map_err(to_js)
    }

    /// Inserts a caption paragraph above or below the block that holds
    /// `target_node`, and renumbers the captions of the same label that follow it
    /// — Word's Insert Caption, as one undoable action.
    ///
    /// The paragraph is `Caption`-styled; the style is created first when the
    /// document has not got one, which is what Word does and is the difference
    /// between a caption and a line of body text that happens to hold a number.
    ///
    /// `position` is `"above"`/`"below"`, `number_format` and `separator` take the
    /// wire names from `misty_docs_edit::references`, and `chapter_level` is `0`
    /// for "do not include a chapter number" or a 1-based heading level.
    ///
    /// **O(document)**: two walks — one to number and enumerate, one to locate the
    /// target block — plus O(captions after the insertion point) renumbering
    /// operations. Never a lookup by id inside a loop.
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

    /// Inserts a cross-reference field at the caret, pointing at `target_node` —
    /// Word's Cross-reference, as one undoable action.
    ///
    /// The target is bookmarked first when it is not already: Word names its own
    /// automatic bookmarks `_Ref` plus a decimal, and we reuse that prefix and
    /// reuse an existing `_Ref` bookmark on the same target, so a document with
    /// ten references to one figure carries one bookmark rather than ten.
    ///
    /// `reference_to` takes the wire names from `misty_docs_edit::references`
    /// (`"entireCaption"`, `"pageNumber"`, `"aboveBelow"`, …); `hyperlink` writes
    /// the `\h` switch, which is Word's *Insert as hyperlink*.
    ///
    /// `include_above_below` is Word's *Include above/below* checkbox, and it is
    /// **two fields, one action**: the reference, then a space, then a second
    /// ` REF … \p ` naming the same bookmark — which is exactly what Word writes
    /// for it. It is ignored for a reference that already IS the above/below word.
    /// Taking it as an argument rather than leaving the checkbox disabled is
    /// deliberate: a control that cannot run is a dead control (`SKILL.md` §10),
    /// and the alternative was shipping one.
    ///
    /// **O(document)** — one walk for the target's text and document order, plus,
    /// for `"pageNumber"` only, one layout query for the page the target is on.
    /// That query is the single hard coupling to layout in this feature, and it is
    /// why a page reference is the one result that can go stale after a reflow,
    /// exactly as it does in Word.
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
    /// See [`WasmDocument::update_caption_numbers`]. Split out so native guards
    /// read its two refusals: a `JsValue` cannot be constructed on a native
    /// target, so a refusal asserted only through the binding panics inside
    /// `wasm-bindgen` before it reaches the code under test.
    pub(crate) fn update_caption_numbers_inner(&mut self) -> Result<EditResult, String> {
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        let ids = &mut self.edit_ids;
        let placed =
            references::update_caption_numbers(&self.document, &facts, &mut || ids.next_id().ok())?;
        drop(facts);
        self.apply_action_caret_as(placed.operations, placed.caret, HistoryKind::FieldChange)
    }

    /// The operations [`WasmDocument::insert_cross_reference`] applies. A page
    /// reference reads the page the target's first position is painted on — the
    /// editor's one layout query in this feature, made once, for that one node.
    pub(crate) fn cross_reference_operations(
        &mut self,
        caret: Pos,
        target: misty_docs_model::NodeId,
        to: ReferenceTo,
        hyperlink: bool,
        include_above_below: bool,
    ) -> Result<Vec<misty_docs_edit::Operation>, String> {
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

    /// ONE walk of every block surface, carrying everything captions and
    /// cross-references need (`misty_docs_command::references::scan`).
    ///
    /// **O(document) time, and exactly one whole-document scan.**
    fn scan_references(&self, request: ScanRequest<'_>) -> ReferenceScan {
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        references::scan(&self.document, &facts, request)
    }

    /// The label the page printing the start of `node` shows (`v` on the first page
    /// of a section numbered in lower-case roman from 5, as Word's `PAGEREF` shows),
    /// or `None` when the layout cannot say (a node the painted layout does not
    /// hold).
    ///
    /// The page is the one the target's first position is painted on; its label
    /// comes from `misty_docs_layout::paginate::page_number_labels`, the table the
    /// table of contents reads too, so an editor's page reference and an agent's
    /// print the same thing (`docs/181` §12, lane references, where the editor
    /// printed the PHYSICAL page number instead). A body laid out a window at a
    /// time has no whole-document label table, and keeps the physical number.
    ///
    /// **O(lines in the document)** for the geometry query plus O(pages) for the
    /// labels, once per inserted page reference. It is deliberately not called per
    /// caption: doing that inside a loop is the shape of the `docs/116` defect.
    pub(crate) fn page_label_of(&self, node: misty_docs_model::NodeId) -> Option<String> {
        let snapshot = self.painted_snapshot();
        let page = snapshot
            .caret_rect(self.view_pos(misty_docs_layout::model::ModelPos::new(node, 0)))
            .map(|(page, _)| page)?;
        if self.layout.is_windowed() {
            return Some(page.to_string());
        }
        let labels = misty_docs_layout::paginate::page_number_labels(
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
    use crate::{node_plain_text, open_document};
    use misty_docs_command::references::{caption_target_refusal, locate_block, renumbered};
    use misty_docs_edit::Operation;
    use misty_docs_edit::references::REFERENCE_BOOKMARK_PREFIX;
    use misty_docs_model::NodeId;
    use misty_docs_model::v1::{BlockNode, Document, FieldKind, InlineNode, Paragraph};

    /// Arabic, below, label shown, no chapter number — the defaults Word's dialog
    /// opens with.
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

    /// A plain-text document of `lines` paragraphs — the cheapest way to get a
    /// document of a known size, and the same shape the class guard uses.
    fn plain_text_of(lines: usize) -> Vec<u8> {
        "A paragraph of ordinary body text.\r\n"
            .repeat(lines)
            .into_bytes()
    }

    /// Every top-level body paragraph id, in document order.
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

    /// **Typing stays O(1) in document size.**
    ///
    /// A caption's number is resolved once, at insertion, and cached in the model
    /// as the field's result. So a keystroke must cost a bounded number of
    /// whole-document scans, that number must not change because the document holds
    /// captions, and it must not grow with the document.
    ///
    /// All three assertions are needed, and the third is why there is a budget
    /// rather than only a comparison: a renumbering pass bolted onto the keystroke
    /// path costs ONE extra whole-document scan, which is a real O(document)
    /// keystroke but is the same number at any document size and in a document with
    /// or without captions. A comparison alone passes it; the budget does not.
    /// `docs/107` §4 makes per-keystroke work an owner constraint, so this is a
    /// budget, not a measurement — raising it needs the same justification any
    /// other budget change needs.
    #[test]
    fn a_keystroke_costs_a_bounded_number_of_document_scans() {
        /// ONE. The editing path resolves the caret's surface once, and that is
        /// the whole per-keystroke document cost. This is a budget, not a
        /// measurement: `docs/107` §4 makes per-keystroke work O(1) in document
        /// size an owner constraint, so a second whole-document walk on the
        /// keystroke path is a defect to fix, not a number to raise. A renumbering
        /// pass bolted on here costs exactly one more, which is why the budget is
        /// tight enough to notice it.
        const BUDGET: usize = 1;

        let scans_for_a_keystroke = |lines: usize, with_caption: bool| {
            let mut document = open_document(&plain_text_of(lines)).expect("open");
            let target = body_paragraph_ids(&document)[0].clone();
            if with_caption {
                insert_figure(&mut document, &target, ": Wiring diagram").expect("insert");
            }
            misty_docs_edit::reset_document_scans();
            document
                .insert_text(&target, 0, "x".to_owned())
                .expect("type one character");
            misty_docs_edit::document_scans()
        };

        let plain = scans_for_a_keystroke(200, false);
        let captioned = scans_for_a_keystroke(200, true);
        let captioned_twice_as_long = scans_for_a_keystroke(400, true);
        assert!(
            captioned <= BUDGET,
            "a keystroke in a document with a caption scanned the whole document \
             {captioned} times, against a budget of {BUDGET}; per-keystroke work is \
             O(1) in document size (`docs/107` §4)"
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

    /// **Enumerating the captions is one walk, not one walk per caption.**
    ///
    /// The class guard in this crate's `tests` module
    /// (`document_wide_reads_do_not_scan_the_document_once_per_node`) covers the
    /// same rule for every document-wide read, but its fixture is plain text and
    /// therefore holds **no captions** — so a scan added inside the per-caption loop
    /// would never execute there, and the guard would pass while the defect shipped.
    /// That is the "green for the wrong reason" failure `SKILL.md` §4 warns about,
    /// found by mutating this exact code and watching the class guard stay green.
    /// This guard uses a caption-bearing document, and asserts both shapes: a budget
    /// (which catches per-caption cost) and a doubling (which catches per-paragraph
    /// cost).
    #[test]
    fn enumerating_captions_costs_one_walk_however_many_captions_there_are() {
        /// Enough captions that one scan each is unmistakable against the budget.
        const CAPTIONS: usize = 20;
        /// A handful of whole-document scans, independent of the caption count.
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
            misty_docs_edit::reset_document_scans();
            let _ = document.caption_entries();
            let _ = document.caption_labels();
            let _ = document.reference_targets("Figure");
            misty_docs_edit::document_scans()
        };

        let one = scans(120);
        let two = scans(240);
        assert!(
            one <= BUDGET,
            "reading {CAPTIONS} captions scanned the whole document {one} times, \
             against a budget of {BUDGET}; a document-wide read resolves ids once, \
             not once per caption (`docs/116`)"
        );
        assert_eq!(
            one, two,
            "reading the captions scanned the document {one} times at 120 paragraphs \
             and {two} times at 240 — the cost grows with the document"
        );
    }

    // ---- A paragraph's inline containers are descended, on every reference path -
    // Four walks in this file stopped at a paragraph's top-level inlines or at
    // three of the four inline containers. The guards below assert the guarantee a
    // user would notice — a caption is listed, a bookmark is offered, a cross
    // reference resolves to text, Insert Caption is not refused — rather than the
    // shape of what a walk returned.

    /// Ids for a fixture, from one space so nothing collides with the sample.
    fn fixture_ids(space: u64) -> impl FnMut() -> NodeId {
        let mut next = 1u64;
        move || {
            next += 1;
            NodeId::from_parts(space, next).unwrap()
        }
    }

    /// A hyperlink target for a fixture whose point is the WRAPPER, not where it
    /// points.
    fn fixture_link_target() -> misty_docs_model::v1::HyperlinkTarget {
        misty_docs_model::v1::HyperlinkTarget::Internal(misty_docs_model::v1::InternalTarget {
            anchor: "Anywhere".to_owned(),
        })
    }

    fn fixture_run(id: NodeId, text: &str) -> InlineNode {
        InlineNode::Run(misty_docs_model::v1::Run {
            id,
            properties: misty_docs_model::v1::RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn fixture_paragraph(id: NodeId, inlines: Vec<InlineNode>) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id,
            properties: misty_docs_model::v1::ParagraphProperties::default().into(),
            inlines,
        })
    }

    /// A `SEQ Figure` field whose cached result reads `number`.
    fn fixture_seq(id: NodeId, result: NodeId, number: &str) -> InlineNode {
        InlineNode::Field(Box::new(misty_docs_model::v1::Field {
            id,
            instruction: "SEQ Figure \\* ARABIC".to_owned(),
            kind: FieldKind::Seq {
                name: "Figure".to_owned(),
            },
            inlines: vec![fixture_run(result, number)],
            form: None,
            update: misty_docs_model::v1::FieldUpdateState::default(),
        }))
    }

    fn fixture_text_box(id: NodeId, blocks: Vec<BlockNode>) -> InlineNode {
        InlineNode::TextBox(Box::new(misty_docs_model::v1::TextBox {
            hyperlink: None,
            id,
            anchor: None,
            relative_height: None,
            extent: Some(misty_docs_model::v1::Extent {
                width_emu: 2_743_200,
                height_emu: 1_828_800,
            }),
            fill: None,
            border: None,
            body_properties: misty_docs_model::v1::TextBoxBodyProperties::default(),
            blocks,
            shadow: None,
        }))
    }

    /// A cross-reference to a caption whose `SEQ` field sits inside a hyperlink
    /// resolves to the caption's text, not to nothing.
    ///
    /// `paragraph_offsets` looked at top-level inlines only, so for such a caption
    /// `after_sequence` was `None` and every reference kind fell back to the whole
    /// paragraph — Word's "Only label and number" and "Only caption text" silently
    /// became "Entire caption", which is three rows in a dialog that do the same
    /// thing.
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
                        misty_docs_model::v1::Hyperlink {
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
            misty_docs_model::v1::Definitions::default(),
        )
        .expect("a valid hyperlinked-caption document");

        let mut d = crate::tests::wasm_document(document);
        // Append the caption's own text after the field, inside the link, so the
        // label/number boundary has text on both sides of it.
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

        // And a caption this engine LISTS is one it can RENUMBER. `renumbered`
        // rewrote a top-level `SEQ` only, which agreed with `sequence_of` while
        // that was also top-level and became a half-fix the moment it was not: the
        // caption would be listed, counted, and then silently skipped by every
        // renumber, so Update Caption Numbers reported nothing stale while the
        // document read 1, 1, 2.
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

    /// A `_Ref` bookmark nested inside a hyperlink is found and reused, so ten
    /// references to one figure carry one bookmark rather than ten.
    ///
    /// The extent scan was top-level only, so a bookmark Word itself had written
    /// inside the link of a hyperlinked cross-reference was invisible and every new
    /// reference minted another `_Ref…` over the same range.
    #[test]
    fn a_reference_bookmark_nested_in_a_hyperlink_is_reused() {
        use misty_docs_model::v1::{Bookmark, BookmarkEnd, BookmarkStart};

        let mut id = fixture_ids(73);
        let bookmark = misty_docs_model::v1::BookmarkId::new(NodeId::from_parts(73, 800).unwrap());
        let mut definitions = misty_docs_model::v1::Definitions::default();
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
                    misty_docs_model::v1::Hyperlink {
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

        let d = crate::tests::wasm_document(document);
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

    /// A picture selected inside a text box resolves to the body block that
    /// anchors the box, so a caption has somewhere to go.
    ///
    /// `inlines_hold` searched the four inline-in-inline containers only, so a node
    /// inside a text box's own block content was not "held" by any paragraph and
    /// `locate_block` returned `None` — the insertion point for Word's most
    /// ordinary floated figure, a picture in a box, could not be computed at all.
    ///
    /// **Insert Caption on such a picture is still refused, one layer above this,
    /// and the guard says so rather than pretending otherwise.**
    /// `caption_target_refusal` asks `misty_docs_edit::surface_of`, whose
    /// `blocks_contain` matches paragraph, table, row and cell ids and does not
    /// descend a paragraph's inline text boxes, so it answers "not in the document"
    /// and the command refuses before `locate_block` is consulted. That function is
    /// in another lane's crate, so it is reported as a row instead of edited here —
    /// and the assertion below pins the refusal that is CURRENTLY correct behaviour
    /// for this engine, so the day `surface_of` learns text boxes this guard fails
    /// and is updated deliberately rather than silently passing on a changed
    /// meaning.
    #[test]
    fn a_picture_inside_a_text_box_resolves_to_the_block_that_anchors_it() {
        use misty_docs_model::v1::{Definitions, Drawing, MediaId, MediaReference};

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
                            extent: Some(misty_docs_model::v1::Extent {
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

        let d = crate::tests::wasm_document(document);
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
             `misty_docs_edit::surface_of`, which does not descend a paragraph's \
             inline text boxes. Reported as a row; when it does, update this guard \
             deliberately"
        );
    }

    /// An authored bookmark inside a hyperlink is offered as a cross-reference
    /// target.
    ///
    /// `bookmark_targets` looked at a paragraph's top-level inlines, so a bookmark
    /// an author had placed over linked text simply had no row in the picker — a
    /// capability present in the model and unreachable from the product.
    #[test]
    fn a_bookmark_inside_a_hyperlink_is_offered_as_a_target() {
        use misty_docs_model::v1::{Bookmark, BookmarkEnd, BookmarkStart};

        let mut id = fixture_ids(75);
        let nested = misty_docs_model::v1::BookmarkId::new(NodeId::from_parts(75, 800).unwrap());
        let top_level = misty_docs_model::v1::BookmarkId::new(NodeId::from_parts(75, 801).unwrap());
        let mut definitions = misty_docs_model::v1::Definitions::default();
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
                    InlineNode::Hyperlink(Box::new(misty_docs_model::v1::Hyperlink {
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

        let d = crate::tests::wasm_document(document);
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
