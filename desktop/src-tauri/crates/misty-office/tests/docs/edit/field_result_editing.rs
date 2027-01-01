use misty_office::docs::edit::{EditError, FieldRefusal, Mint, Operation, Pos, find_paragraph_any};
use misty_office::docs::model::v1::{BlockNode, Document, Field, FieldKind, InlineNode};
use misty_office::docs::model::{IdGenerator, NodeId};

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
    IdGenerator::new(0x5150)
}

fn apply(
    document: &mut Document,
    ids: &mut IdGenerator,
    op: &Operation,
) -> Result<Operation, EditError> {
    misty_office::docs::edit::apply(document, Mint::reserve(ids, 1).expect("a mint"), op)
}

fn refusal(error: EditError) -> FieldRefusal {
    match error {
        EditError::FieldResult(refusal) => refusal,
        other => panic!("expected a field-result refusal, got {other:?}"),
    }
}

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

fn one_field_document(instruction: &str, result: &str) -> Document {
    one_field_document_styled(instruction, result, false)
}

fn one_field_document_styled(instruction: &str, result: &str, bold: bool) -> Document {
    use misty_office::docs::model::v1::{
        Definitions, Paragraph, ParagraphProperties, Run, RunProperties,
    };
    let id = |counter: u64| NodeId::from_parts(9, counter).unwrap();
    let properties = RunProperties {
        bold: bold.then_some(true),
        ..RunProperties::default()
    };
    let field = Field {
        id: id(3),
        instruction: instruction.to_owned(),
        kind: FieldKind::parse(instruction),
        inlines: vec![InlineNode::Run(Run {
            id: id(4),
            properties: properties.into(),
            text: result.to_owned(),
        })],
        form: None,
        update: misty_office::docs::model::v1::FieldUpdateState::default(),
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
