//! Editing a field's cached result, driven against the repository's real
//! `sample.docx` rather than a constructed fixture.
//!
//! The defect these guard against was reported from the running editor: editing
//! the **total page count** in a footer answered "That edit isn't supported for
//! this selection yet" — the host's one generic sentence for any refusal the engine
//! did not explain. `sample.docx`'s three footers each carry a `PAGE` and a
//! `NUMPAGES` field in the four-part complex spelling (`fldChar begin` /
//! `instrText` / `separate` / `end`, all inside a single `w:r`), which import
//! reads as an inline [`InlineNode::Field`] — not a `FieldRangeStart`/`End` pair,
//! because both markers are in the same paragraph.
//!
//! Three gestures on the same two bytes behaved three different ways before this:
//!
//! | gesture | before | after |
//! | --- | --- | --- |
//! | Backspace over the last digit | `Unsupported` → generic sentence | refused, and says the count is calculated |
//! | type with the caret between the digits | **appended at the paragraph end** | refused, same sentence |
//! | select both digits and type | field replaced with the typed text | unchanged |
//!
//! The middle row is the one that mattered most: it reported success and put the
//! character somewhere the reader did not ask for.
//!
//! The fixture is loaded from the committed copy at the repository root, never
//! `webapp/sample.docx` — that one is staged by `webapp/build.sh` and is not in
//! the repository, so a test reading it passes only on a machine that has built
//! the webapp.


use misty_docs_edit::{EditError, FieldRefusal, Mint, Operation, Pos, find_paragraph_any};
use misty_docs_model::v1::{BlockNode, Document, Field, FieldKind, InlineNode};
use misty_docs_model::{IdGenerator, NodeId};

/// The projected text of an inline list, descending into the wrappers that
/// contribute text — enough for `sample.docx`'s footers (a run, a field, a run, a
/// field) and its TOC paragraph (one field). Deliberately local to this test: it
/// asserts what the READER sees, and must not be able to agree with the engine by
/// sharing the engine's own accounting.
fn projected(inlines: &[InlineNode]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => out.push_str(&run.text),
            InlineNode::Tab(_) => out.push('\t'),
            InlineNode::Field(field) => out.push_str(&projected(&field.inlines)),
            InlineNode::Hyperlink(link) => out.push_str(&projected(&link.inlines)),
            _ => {}
        }
    }
    out
}

fn paragraph_text(document: &Document, node: NodeId) -> String {
    projected(
        &find_paragraph_any(document, node)
            .expect("paragraph is in the document")
            .inlines,
    )
}

/// Every paragraph id on every surface this fixture has — body, headers, footers.
fn all_paragraph_ids(document: &Document) -> Vec<NodeId> {
    fn walk(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => out.push(paragraph.id),
                BlockNode::Table(table) => {
                    for cell in table.rows.iter().flat_map(|row| &row.cells) {
                        walk(&cell.blocks, out);
                    }
                }
                BlockNode::Sdt(sdt) => walk(&sdt.blocks, out),
                BlockNode::AltChunk(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(document.body(), &mut out);
    for (_, header) in document.definitions().headers.iter() {
        walk(&header.blocks, &mut out);
    }
    for (_, footer) in document.definitions().footers.iter() {
        walk(&footer.blocks, &mut out);
    }
    out
}

fn ids() -> IdGenerator {
    // A namespace no node in `sample.docx` occupies, so a minted run id cannot
    // collide with an imported one.
    IdGenerator::new(0x5150)
}

/// `misty_docs_edit::apply`, with the mint taken from the generator the caller supplies.
///
/// Production reserves one [`Mint`] per operation from the author's generator; this does
/// the same thing, so these tests keep saying what an operation *does* without also
/// restating where its identities come from.
fn apply(
    document: &mut Document,
    ids: &mut IdGenerator,
    op: &Operation,
) -> Result<Operation, EditError> {
    misty_docs_edit::apply(document, Mint::reserve(ids, 1).expect("a mint"), op)
}

fn refusal(error: EditError) -> FieldRefusal {
    match error {
        EditError::FieldResult(refusal) => refusal,
        other => panic!("expected a field-result refusal, got {other:?}"),
    }
}

/// Every non-`PAGE`/`NUMPAGES` field's result is editable and those two are not —
/// asserted through the public refusal rather than the private predicate, so the
/// guard cannot pass by agreeing with an implementation detail.
#[test]
fn only_the_pagination_dependent_fields_refuse_an_interior_edit() {
    for (instruction, expected) in [
        (" PAGE ", Some(FieldRefusal::PageNumberIsCalculated)),
        (" NUMPAGES ", Some(FieldRefusal::PageCountIsCalculated)),
        (
            "PAGE \\* MERGEFORMAT",
            Some(FieldRefusal::PageNumberIsCalculated),
        ),
        (" TOC \\o \"1-3\" ", None),
        (" SEQ Figure ", None),
        (" REF _Ref1 ", None),
        (" STYLEREF 1 \\s ", None),
        (" PAGEREF _Ref1 ", None),
    ] {
        let mut document = one_field_document(instruction, "AB");
        let node = all_paragraph_ids(&document)[0];
        let outcome = apply(
            &mut document,
            &mut ids(),
            &Operation::InsertText {
                at: Pos::new(node, 1),
                text: "x".to_owned(),
            },
        );
        match expected {
            Some(wanted) => {
                // The document first: a regression shows the misplaced text.
                assert_eq!(paragraph_text(&document, node), "AB", "for {instruction:?}");
                let error = outcome
                    .err()
                    .unwrap_or_else(|| panic!("{instruction:?} must refuse an interior edit"));
                assert_eq!(refusal(error), wanted, "for {instruction:?}");
            }
            None => {
                outcome.unwrap_or_else(|error| {
                    panic!("{instruction:?} must accept an interior edit: {error:?}")
                });
                assert_eq!(
                    paragraph_text(&document, node),
                    "AxB",
                    "for {instruction:?}"
                );
            }
        }
    }
}

/// One paragraph holding one field whose cached result is `result`.
fn one_field_document(instruction: &str, result: &str) -> Document {
    one_field_document_styled(instruction, result, false)
}

/// [`one_field_document`] with the cached result's run optionally bold, for the
/// reflection guard.
fn one_field_document_styled(instruction: &str, result: &str, bold: bool) -> Document {
    use misty_docs_model::v1::{Definitions, Paragraph, ParagraphProperties, Run, RunProperties};
    let id = |counter: u64| NodeId::from_parts(9, counter).unwrap();
    let properties = RunProperties {
        bold: bold.then_some(true),
        ..RunProperties::default()
    };
    let field = Field {
        id: id(3),
        instruction: instruction.to_owned(),
        // Deliberately the real projection, not a default: the engine reads the
        // INSTRUCTION (`kind` is documented as best-effort and defaults to
        // `Other` on legacy payloads), and a fixture that defaulted it would
        // leave that unproven.
        kind: FieldKind::parse(instruction),
        inlines: vec![InlineNode::Run(Run {
            id: id(4),
            properties: properties.into(),
            text: result.to_owned(),
        })],
        form: None,
        update: misty_docs_model::v1::FieldUpdateState::default(),
    };
    Document::new(
        id(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: id(2),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Field(Box::new(field))],
        })],
        Definitions::default(),
    )
    .expect("valid document")
}
