// SPDX-License-Identifier: Apache-2.0

use crate::docs::command::lists;
use crate::docs::edit::{Operation, Pos};
use crate::docs::model::v1::BlockNode;
use crate::docs::model::{IdGenerator, NodeId};

use crate::docs::command::references;
use crate::docs::edit::references::{
    CaptionChapter, CaptionNumberFormat, CaptionPosition, CaptionSeparator, CaptionSpec,
    ReferenceTo,
};
use crate::docs::model::v1::InlineNode;
use crate::docs::wasm::WasmDocument;
use crate::docs::wasm::toc::EditorFacts;
use std::collections::HashMap;

fn committed(d: &WasmDocument) -> Vec<Operation> {
    d.log
        .commits()
        .last()
        .expect("the method committed")
        .operations()
        .to_vec()
}

fn ids(d: &WasmDocument) -> IdGenerator {
    d.edit_ids.clone()
}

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

fn reference_document() -> WasmDocument {
    let document = crate::docs::import::import_main_document_xml(
        br#"<w:document xmlns:w="urn:w"><w:body>
            <w:p><w:r><w:t>Preface</w:t></w:r></w:p>
            <w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>Chapter A</w:t></w:r></w:p>
            <w:p><w:r><w:t>The wiring</w:t></w:r></w:p>
            <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>Chapter B</w:t></w:r></w:p>
            <w:p><w:r><w:t>The layout</w:t></w:r></w:p>
        </w:body></w:document>"#,
        crate::docs::import::ImportConfig::default(),
    )
    .expect("import")
    .document;
    crate::docs::wasm::tests::wasm_document(document)
}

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

#[test]
fn the_imported_list_level_is_the_editor_list_level() {
    for numbered in [true, false] {
        for level in 0u8..9 {
            assert_eq!(
                crate::docs::io::default_list_level(numbered, level),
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
