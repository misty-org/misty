// SPDX-License-Identifier: Apache-2.0

//! `docs/181` §3, guard G7: the editor's wasm method and the capability
//! registry's lowering produce the **same operations** on the same document
//! and the same resolved input, family by family (tables, character and
//! paragraph formatting, lists, links, fields, notes, sections, objects,
//! charts, and the reference family: tables of contents, captions and
//! cross-references, whose resolved input includes what the editor's layout
//! lends them).
//!
//! Each case clones the document's id generator, asks `misty_docs_command`
//! for the operations, then drives the editor's method on the real document
//! and reads the commit it made back off the revision log. Equal lists mean an
//! agent's edit and a person's are one edit. A second, inline lowering in a
//! wasm method (the shape of the `docs/181` §0 row divergence) breaks this the
//! moment it differs; [`the_editor_builds_no_moved_lowering_itself`] refuses
//! the inline copy even before it differs.

use misty_docs_command::lists;
use misty_docs_edit::{Operation, Pos};
use misty_docs_model::v1::BlockNode;
use misty_docs_model::{IdGenerator, NodeId};

use crate::WasmDocument;
// Lane references, on their own lines per the parallel-lane
// import rule.
use crate::toc::EditorFacts;
use misty_docs_command::references;
use misty_docs_edit::references::{
    CaptionChapter, CaptionNumberFormat, CaptionPosition, CaptionSeparator, CaptionSpec,
    ReferenceTo,
};
use misty_docs_model::v1::InlineNode;
use std::collections::HashMap;

/// The operations of the newest commit: what the editor's method applied.
fn committed(d: &WasmDocument) -> Vec<Operation> {
    d.log
        .commits()
        .last()
        .expect("the method committed")
        .operations()
        .to_vec()
}

/// A generator that will mint exactly what the editor's next action mints.
fn ids(d: &WasmDocument) -> IdGenerator {
    d.edit_ids.clone()
}

/// The body paragraphs of a text document, in order.
fn paragraphs(d: &WasmDocument) -> Vec<NodeId> {
    d.document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(paragraph.id),
            _ => None,
        })
        .collect()
}

/// The production lines of the editor's sources: a test module, whole-file
/// (`*_tests.rs`) or trailing (`#[cfg(test)] mod …`), is not production.
/// A body of headings, captions' targets and text, imported from real markup so
/// the headings carry an `w:outlineLvl` the cascade has to resolve: "Preface",
/// "Chapter A" (level 1), "The wiring", "Chapter B" (level 2), "The layout".
fn reference_document() -> WasmDocument {
    let document = misty_docs_import::import_main_document_xml(
        br#"<w:document xmlns:w="urn:w"><w:body>
            <w:p><w:r><w:t>Preface</w:t></w:r></w:p>
            <w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>Chapter A</w:t></w:r></w:p>
            <w:p><w:r><w:t>The wiring</w:t></w:r></w:p>
            <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Chapter B</w:t></w:r></w:p>
            <w:p><w:r><w:t>The layout</w:t></w:r></w:p>
        </w:body></w:document>"#,
        misty_docs_import::ImportConfig::default(),
    )
    .expect("import")
    .document;
    crate::tests::wasm_document(document)
}

/// The caption the editor's dialog defaults to, plus what each case varies.
fn caption(label: &str, position: CaptionPosition, chapter: Option<CaptionChapter>) -> CaptionSpec {
    CaptionSpec {
        label: label.to_owned(),
        text: ": parity".to_owned(),
        position,
        exclude_label: false,
        number_format: CaptionNumberFormat::Arabic,
        chapter,
    }
}

#[test]
fn captions_and_cross_references_are_one_lowering_for_the_editor_and_agents() {
    let mut d = reference_document();
    let [_, _, wiring, _, layout] = paragraphs(&d)[..] else {
        panic!("five paragraphs");
    };

    // Below "The layout", then above "The wiring": the second renumbers the
    // first (a `SetInlines`), and a chapter-numbered one counts the headings.
    let cases = [
        (layout, caption("Figure", CaptionPosition::Below, None)),
        (wiring, caption("Figure", CaptionPosition::Above, None)),
        (
            layout,
            caption(
                "Table",
                CaptionPosition::Below,
                Some(CaptionChapter {
                    heading_level: 1,
                    separator: CaptionSeparator::Period,
                }),
            ),
        ),
    ];
    for (target, spec) in cases {
        let mut expected_ids = ids(&d);
        let expected = {
            let facts = EditorFacts::with_pages(d.document.definitions(), HashMap::new());
            references::insert_caption(
                &d.document,
                &facts,
                target,
                spec.clone(),
                &mut mint(&mut expected_ids),
            )
            .expect("lowers")
        };
        let chapter = spec.chapter.map_or(0, |chapter| chapter.heading_level);
        let separator = spec
            .chapter
            .map_or("hyphen", |chapter| chapter.separator.wire_name());
        d.insert_caption(
            &target.to_string(),
            &spec.label,
            spec.text.clone(),
            if spec.position == CaptionPosition::Above {
                "above"
            } else {
                "below"
            },
            spec.exclude_label,
            spec.number_format.wire_name(),
            chapter,
            separator,
        )
        .expect("the editor inserts a caption");
        assert_eq!(
            committed(&d),
            expected.operations,
            "caption {} {:?}: editor and command differ",
            spec.label,
            spec.position
        );
    }

    // A stale number, as a document another producer saved arrives with: the
    // first caption's cached `SEQ` result is overwritten in place.
    let first_caption = paragraphs(&d)[2];
    for block in d.document.body_mut() {
        if let BlockNode::Paragraph(paragraph) = block
            && paragraph.id == first_caption
            && let Some(InlineNode::Field(field)) = paragraph
                .inlines
                .iter_mut()
                .find(|inline| matches!(inline, InlineNode::Field(_)))
            && let Some(InlineNode::Run(run)) = field.inlines.first_mut()
        {
            run.text = "9".to_owned();
        }
    }
    let mut expected_ids = ids(&d);
    let expected = {
        let facts = EditorFacts::with_pages(d.document.definitions(), HashMap::new());
        references::update_caption_numbers(&d.document, &facts, &mut mint(&mut expected_ids))
            .expect("one caption is stale")
    };
    d.update_caption_numbers_inner()
        .expect("the editor renumbers");
    assert_eq!(
        committed(&d),
        expected.operations,
        "update caption numbers: editor and command differ"
    );

    // Cross-references to that caption: each kind, with and without a link and
    // the above/below suffix, and a page reference (the editor's one layout
    // query, lent as the target's page).
    let caret = Pos::new(layout, 3);
    for (to, hyperlink, above_below) in [
        (ReferenceTo::EntireCaption, false, true),
        (ReferenceTo::LabelAndNumber, true, false),
        (ReferenceTo::CaptionTextOnly, false, false),
        (ReferenceTo::PageNumber, true, false),
        (ReferenceTo::AboveBelow, false, false),
        (ReferenceTo::ParagraphText, false, true),
    ] {
        let target = paragraphs(&d)[2];
        let mut pages = HashMap::new();
        if let Some(page) = d.page_label_of(target) {
            pages.insert(target, page);
        }
        let mut expected_ids = ids(&d);
        let expected = {
            let facts = EditorFacts::with_pages(d.document.definitions(), pages);
            references::insert_cross_reference(
                &d.document,
                &facts,
                caret,
                target,
                to,
                hyperlink,
                above_below,
                &mut mint(&mut expected_ids),
            )
            .expect("lowers")
        };
        d.insert_cross_reference(
            &layout.to_string(),
            caret.offset,
            &target.to_string(),
            to.wire_name(),
            hyperlink,
            above_below,
        )
        .expect("the editor inserts a cross-reference");
        assert_eq!(
            committed(&d),
            expected,
            "cross-reference {}: editor and command differ",
            to.wire_name()
        );
    }
}

/// HF-227: `misty-docs-io` holds a copy of the editor's list level (the viewer
/// must not link the editing crates), so an imported Markdown or plain-text
/// list and a list made with the ribbon number and indent identically only if
/// the two copies agree. Every level of both kinds is compared. Mutation proof:
/// change only the command crate's numbered step to 360 and this goes red at
/// `numbered level 1`.
#[test]
fn the_imported_list_level_is_the_editor_list_level() {
    for numbered in [true, false] {
        for level in 0u8..9 {
            assert_eq!(
                misty_docs_io::default_list_level(numbered, level),
                lists::level(numbered, level),
                "{} level {level}",
                if numbered { "numbered" } else { "bullet" }
            );
        }
    }
}

fn mint(ids: &mut IdGenerator) -> impl FnMut() -> Option<NodeId> + '_ {
    move || ids.next_id().ok()
}
