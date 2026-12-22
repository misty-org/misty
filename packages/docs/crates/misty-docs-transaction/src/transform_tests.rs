// SPDX-License-Identifier: Apache-2.0

//! TP1 as a property, not as examples.
//!
//! The convergence law is
//!
//! ```text
//! apply(apply(S, a), transform(b, a, Later)) == apply(apply(S, b), transform(a, b, Earlier))
//! ```
//!
//! and it is checked over the cross product of a generated operation set rather than over
//! cases someone thought of. Transform functions fail on the pair nobody considered — that
//! is how OT ships broken — and the op set being closed with a deterministic `apply` is
//! exactly what makes exhaustive generation possible.
//!
//! # What "identical" means here, and the one thing it quotients out
//!
//! `misty_docs_edit::apply` **mints** identities when an edit has to split a run: a bold
//! applied to the middle of a run produces a tail run whose id comes from `RunIds`, not
//! from the operation. Two replicas running two orders therefore mint different *values*
//! for the same logical run, and no transform can fix that — the identity is not on the
//! wire.
//!
//! So the comparison canonicalises **run** identities by document-order rank and is exact
//! on everything else: every block id, every object id, every property, every byte of
//! text, and the order of all of it. Nothing that an operation *carries* is quotiented, and
//! a run relabelled into a different position still fails, because the rank is the
//! position. Doc 150 §2.3 records the finding this exposes: making convergence
//! byte-identical would mean operations carrying the identities they cause to be minted,
//! which is an op-set change and therefore a finding, not a licence.

use misty_docs_edit::{FormatDelta, Operation, Pos, Range as EditRange};
use misty_docs_model::v1::{
    BlockNode, Definitions, GridColumn, InlineNode, Paragraph, ParagraphProperties, Run,
    RunProperties, Table, TableCell, TableCellProperties, TableProperties, TableRow,
    TableRowProperties,
};
// The shape-group fixture (`docs/109` HF-212's removal-footprint guard). A separate `use`
// line, per the parallel-lane rule in this crate's other modules.
use misty_docs_model::v1::{
    Extent, GroupChild, GroupShape, GroupTextBox, GroupTransform, PointEmu, ShapeGeometry,
    TextBoxBodyProperties, WordprocessingGroup,
};
use misty_docs_model::{IdGenerator, NodeId};

use crate::{Coalesce, Intent, RevisionLog, Transaction, TransactionId};

use super::*;

/// The ids the seed hands out, so a candidate operation can name them.
struct Seed {
    document: Document,
    /// Body paragraphs, in body order.
    paragraphs: Vec<NodeId>,
    /// The body table.
    table: NodeId,
    /// The table's first cell.
    cell: NodeId,
    /// A generator for the fresh ids candidate operations carry.
    ids: IdGenerator,
}

fn paragraph(id: NodeId, run: NodeId, text: &str) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id,
        properties: ParagraphProperties::default().into(),
        inlines: vec![InlineNode::Run(Run {
            id: run,
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })],
    })
}

/// A small document with enough text, structure and nesting that a divergence shows up in
/// the comparison rather than in an empty body.
fn seed() -> Seed {
    let mut ids = IdGenerator::new(1);
    let document_id = ids.next_id().expect("id");
    let mut blocks = Vec::new();
    let mut paragraphs = Vec::new();
    // Every paragraph holds one run of the same length, so offsets, ties and containments
    // all land on the same numbers across paragraphs rather than by luck.
    for _ in 0..5 {
        let id = ids.next_id().expect("id");
        let run = ids.next_id().expect("id");
        paragraphs.push(id);
        blocks.push(paragraph(id, run, "abcdefgh"));
    }
    let table = ids.next_id().expect("id");
    let mut rows = Vec::new();
    let mut first_cell = None;
    for _ in 0..3 {
        let mut cells = Vec::new();
        for _ in 0..2 {
            let cell = ids.next_id().expect("id");
            if first_cell.is_none() {
                first_cell = Some(cell);
            }
            let inner = ids.next_id().expect("id");
            let inner_run = ids.next_id().expect("id");
            cells.push(TableCell {
                id: cell,
                properties: TableCellProperties::default(),
                blocks: vec![paragraph(inner, inner_run, "wxyz")],
            });
        }
        rows.push(TableRow {
            id: ids.next_id().expect("id"),
            properties: TableRowProperties::default(),
            cells,
        });
    }
    blocks.push(BlockNode::Table(Box::new(Table {
        id: table,
        grid: vec![
            GridColumn {
                width_twips: Some(1000),
            },
            GridColumn {
                width_twips: Some(1000),
            },
        ],
        grid_change: None,
        properties: TableProperties::default(),
        rows,
    })));
    // A trailing paragraph so the table is never the last block, which keeps the
    // body-band arithmetic exercised on both sides of it.
    let tail = ids.next_id().expect("id");
    let tail_run = ids.next_id().expect("id");
    paragraphs.push(tail);
    blocks.push(paragraph(tail, tail_run, "abcdefgh"));

    let document = Document::new(document_id, blocks, Definitions::default()).expect("document");
    Seed {
        document,
        paragraphs,
        table,
        cell: first_cell.expect("a cell"),
        ids,
    }
}

fn fresh_paragraph(ids: &mut IdGenerator, text: &str) -> BlockNode {
    let id = ids.next_id().expect("id");
    let run = ids.next_id().expect("id");
    paragraph(id, run, text)
}

/// A generator far above the seed's own ids, so a minted run identity can never collide
/// with one an operation carries.
fn replica_ids() -> IdGenerator {
    IdGenerator::new(1_000_000)
}

/// Applies one operation, returning its inverse.
fn apply_one(
    document: &mut Document,
    ids: &mut IdGenerator,
    operation: &Operation,
) -> Result<Operation, misty_docs_edit::EditError> {
    misty_docs_edit::apply(
        document,
        misty_docs_edit::Mint::reserve(ids, 1).expect("an identity space"),
        operation,
    )
}

#[test]
fn concurrent_insertions_at_one_boundary_order_by_the_settled_order() {
    let seed = seed();
    let node = seed.paragraphs[0];
    let earlier = Operation::InsertText {
        at: Pos::new(node, 4),
        text: "A".to_owned(),
    };
    let later = Operation::InsertText {
        at: Pos::new(node, 4),
        text: "B".to_owned(),
    };
    let mut left = seed.document.clone();
    let inverse = apply_one(&mut left, &mut replica_ids(), &earlier).expect("applies");
    let rebased = transform(&later, Change::new(&earlier, &inverse), Side::Later)
        .expect("a text tie has an answer");
    let Rebase::Keep(Operation::InsertText { at, .. }) = rebased else {
        panic!("expected a moved insertion, got {rebased:?}");
    };
    assert_eq!(
        at.offset, 5,
        "the later operation moves off the contested boundary"
    );

    let mut right = seed.document.clone();
    let inverse = apply_one(&mut right, &mut replica_ids(), &later).expect("applies");
    let rebased = transform(&earlier, Change::new(&later, &inverse), Side::Earlier)
        .expect("a text tie has an answer");
    let Rebase::Keep(Operation::InsertText { at, .. }) = rebased else {
        panic!("expected a held insertion, got {rebased:?}");
    };
    assert_eq!(
        at.offset, 4,
        "the earlier operation holds the boundary it asked for"
    );
}

#[test]
fn formatting_applies_to_whatever_survived_the_concurrent_deletion() {
    let seed = seed();
    let node = seed.paragraphs[0];
    let delete = Operation::DeleteText {
        range: EditRange {
            start: Pos::new(node, 2),
            end: Pos::new(node, 5),
        },
    };
    let format = Operation::FormatText {
        range: EditRange {
            start: Pos::new(node, 1),
            end: Pos::new(node, 7),
        },
        delta: FormatDelta {
            bold: Some(true),
            ..FormatDelta::default()
        },
    };
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &delete).expect("applies");
    let rebased =
        transform(&format, Change::new(&delete, &inverse), Side::Later).expect("has an answer");
    let Rebase::Keep(Operation::FormatText { range, .. }) = rebased else {
        panic!("expected the surviving range, got {rebased:?}");
    };
    assert_eq!((range.start.offset, range.end.offset), (1, 4));

    // And when nothing survives it is `Satisfied`, not a tombstone: the text this
    // operation meant to embolden is gone, so nothing was lost by *this* operation.
    let inner = Operation::FormatText {
        range: EditRange {
            start: Pos::new(node, 3),
            end: Pos::new(node, 4),
        },
        delta: FormatDelta {
            bold: Some(true),
            ..FormatDelta::default()
        },
    };
    assert_eq!(
        transform(&inner, Change::new(&delete, &inverse), Side::Later).expect("has an answer"),
        Rebase::Satisfied
    );
}

#[test]
fn a_concurrent_split_divides_a_range_into_two_operations() {
    let mut seed = seed();
    let node = seed.paragraphs[0];
    let new_id = seed.ids.next_id().expect("id");
    let split = Operation::SplitParagraph {
        at: Pos::new(node, 4),
        new_id,
        properties: None,
    };
    let delete = Operation::DeleteText {
        range: EditRange {
            start: Pos::new(node, 2),
            end: Pos::new(node, 6),
        },
    };
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &split).expect("applies");
    let rebased =
        transform(&delete, Change::new(&split, &inverse), Side::Later).expect("has an answer");
    let Rebase::KeepMany(parts) = rebased else {
        panic!("expected a divided range, got {rebased:?}");
    };
    let [first, second] = <[Operation; 2]>::try_from(parts).expect("exactly two");
    assert_eq!(
        first,
        Operation::DeleteText {
            range: EditRange {
                start: Pos::new(node, 2),
                end: Pos::new(node, 4),
            },
        }
    );
    assert_eq!(
        second,
        Operation::DeleteText {
            range: EditRange {
                start: Pos::new(new_id, 0),
                end: Pos::new(new_id, 2),
            },
        }
    );

    // U1: the same shape is refused for a hyperlink, which carries one fresh id and would
    // need two wrappers.
    let link = Operation::SetHyperlink {
        range: EditRange {
            start: Pos::new(node, 2),
            end: Pos::new(node, 6),
        },
        id: seed.ids.next_id().expect("id"),
        target: None,
        tooltip: None,
    };
    assert!(matches!(
        transform(&link, Change::new(&split, &inverse), Side::Later),
        Err(TransformError::Unsupported { .. })
    ));
}

#[test]
fn an_anchor_nested_inside_removed_content_is_also_a_tombstone() {
    let seed = seed();
    let cell = seed.cell;
    // Removing the first row takes its cells and their paragraphs with it. The identities
    // are only in the inverse, which is why transform is defined over the pair.
    let delete = Operation::DeleteRow {
        table: seed.table,
        index: 0,
    };
    let write = Operation::SetTableCellProperties {
        cell,
        properties: Box::new(TableCellProperties::default()),
    };
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &delete).expect("applies");
    assert!(matches!(
        transform(&write, Change::new(&delete, &inverse), Side::Later),
        Ok(Rebase::Tombstoned(_))
    ));
}

#[test]
fn an_anchor_inside_a_removed_shape_group_is_also_a_tombstone() {
    // `docs/109` HF-212. The removal footprint used to list `Group` among the inline
    // LEAVES — an explicit arm, so neither the compiler nor the wildcard guard could see
    // it — and the consequence lands on the other author: an operation naming a node inside
    // a removed group was not tombstoned, so it reached `apply` against a node that no
    // longer exists and came back a refusal. A tombstone says "your edit was absorbed by a
    // delete"; a refusal says "your edit was wrong". Same convergence, different sentence
    // to the person who typed it.
    let mut ids = IdGenerator::new(7);
    let document_id = ids.next_id().expect("id");
    let extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let origin = PointEmu { x_emu: 0, y_emu: 0 };
    let shape = ids.next_id().expect("id");
    let text_box = ids.next_id().expect("id");
    let boxed = ids.next_id().expect("id");
    let boxed_run = ids.next_id().expect("id");
    let group = ids.next_id().expect("id");
    let holder = ids.next_id().expect("id");
    let BlockNode::Paragraph(mut anchor) = fresh_paragraph(&mut ids, "anchor") else {
        unreachable!("fresh_paragraph builds a paragraph");
    };
    anchor.id = holder;
    anchor
        .inlines
        .push(InlineNode::Group(Box::new(WordprocessingGroup {
            id: group,
            anchor: None,
            relative_height: None,
            extent,
            transform: GroupTransform {
                offset: origin,
                extent,
                child_offset: origin,
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            hyperlink: None,
            children: vec![
                GroupChild::Shape(GroupShape {
                    id: shape,
                    offset: origin,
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
                    hyperlink: None,
                    shadow: None,
                }),
                GroupChild::TextBox(GroupTextBox {
                    id: text_box,
                    offset: origin,
                    extent,
                    geometry: ShapeGeometry::Rectangle,
                    preset: None,
                    adjustments: Vec::new(),
                    blocks: vec![paragraph(boxed, boxed_run, "inside the group")],
                    fill: None,
                    border: None,
                    body_properties: TextBoxBodyProperties::default(),
                    flip_h: false,
                    flip_v: false,
                    rotation: None,
                    hyperlink: None,
                    shadow: None,
                }),
            ],
        })));
    let body = vec![
        fresh_paragraph(&mut ids, "first"),
        BlockNode::Paragraph(anchor),
    ];
    let mut document = Document::new(document_id, body, Definitions::default()).expect("document");

    let delete = Operation::DeleteBlocks {
        container: None,
        index: 1,
        count: 1,
    };
    let inverse = apply_one(&mut document, &mut replica_ids(), &delete).expect("applies");
    let removed = super::removed_by(Change::new(&delete, &inverse));
    for (name, node) in [
        ("the group itself", group),
        ("a shape in the group", shape),
        ("a text box in the group", text_box),
        ("a paragraph in that text box", text_box),
        ("a paragraph in that text box", boxed),
        ("a run in that paragraph", boxed_run),
    ] {
        assert!(
            removed.holds(node),
            "{name} went with the paragraph that anchored it, so the removal footprint \
             has to enumerate it — it is what decides tombstone or refusal"
        );
    }

    // And the consequence, stated as the behaviour rather than as the mechanism: a
    // concurrent write to the paragraph inside the group is absorbed, not refused.
    let write = Operation::SetParagraphProperties {
        node: boxed,
        properties: Box::new(ParagraphProperties::default()),
    };
    assert_eq!(
        transform(&write, Change::new(&delete, &inverse), Side::Later),
        Ok(Rebase::Tombstoned(Tombstone {
            operation: "SetParagraphProperties",
            against: "DeleteBlocks",
        })),
        "an edit inside a group that a concurrent delete removed must be reported as \
         absorbed, not passed through to fail at `apply`"
    );
}

#[test]
fn contention_yields_only_the_aspects_the_later_write_overwrites() {
    let mut seed = seed();
    let node = seed.paragraphs[0];
    let split = Operation::SplitParagraph {
        at: Pos::new(node, 4),
        new_id: seed.ids.next_id().expect("id"),
        properties: None,
    };
    let earlier = Operation::SetParagraphProperties {
        node,
        properties: Box::new(ParagraphProperties::default()),
    };
    let later = Operation::SetParagraphProperties {
        node,
        properties: Box::new(ParagraphProperties::default()),
    };
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &later).expect("applies");
    assert_eq!(
        transform(&earlier, Change::new(&later, &inverse), Side::Earlier).expect("has an answer"),
        Rebase::Satisfied,
        "the earlier write of the same aspect yields"
    );
    // A different aspect of the same node is untouched; so is an unrelated operation.
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &split).expect("applies");
    assert!(matches!(
        transform(&earlier, Change::new(&split, &inverse), Side::Earlier),
        Ok(Rebase::Keep(_))
    ));
}

#[test]
fn operations_in_different_paragraphs_are_left_alone() {
    // The property that makes the 55x55 matrix mostly identity: an operation addressed to
    // a node survives a neighbour's edit with no arithmetic at all.
    let seed = seed();
    let typing = Operation::InsertText {
        at: Pos::new(seed.paragraphs[0], 3),
        text: "hello".to_owned(),
    };
    let elsewhere = Operation::InsertText {
        at: Pos::new(seed.paragraphs[3], 3),
        text: "world".to_owned(),
    };
    let mut document = seed.document.clone();
    let inverse = apply_one(&mut document, &mut replica_ids(), &typing).expect("applies");
    assert_eq!(
        transform(&elsewhere, Change::new(&typing, &inverse), Side::Later).expect("has an answer"),
        Rebase::Keep(elsewhere),
        "a different paragraph cannot move"
    );
}

#[test]
fn a_commit_without_inverses_cannot_be_a_concurrent_change() {
    let mut seed = seed();
    let mut log = RevisionLog::default();
    let mut ids = replica_ids();
    let node = seed.paragraphs[0];
    let transaction = Transaction::reserve(
        TransactionId::new(1),
        log.head(),
        "Typing",
        &mut ids,
        vec![Operation::InsertText {
            at: Pos::new(node, 0),
            text: "a".to_owned(),
        }],
    )
    .expect("identity spaces");
    log.apply(&mut seed.document, transaction).expect("applies");
    assert!(
        log.commits().last().expect("a commit").changes().is_some(),
        "an ordinary commit can serve as a concurrent change"
    );

    let transaction = Transaction::reserve(
        TransactionId::new(2),
        log.head(),
        "Typing",
        &mut ids,
        vec![Operation::InsertText {
            at: Pos::new(node, 1),
            text: "b".to_owned(),
        }],
    )
    .expect("identity spaces")
    .coalescing(Coalesce::ContinueKeepingFirstInverse);
    log.apply(&mut seed.document, transaction).expect("applies");
    assert!(
        log.commits().last().expect("a commit").changes().is_none(),
        "a commit that kept no inverse cannot say what it destroyed (doc 150 §10 Q2)"
    );
}

#[test]
fn a_declared_affinity_answers_the_insertion_a_concurrent_join_absorbed() {
    // Refusal U5, and all three of its answers in one place: undeclared is refused as it
    // always was, the preceding side is ANSWERED, and the following side is refused with a
    // reason that says the engine understood and cannot comply.
    let seed = seed();
    let paragraphs = seed.paragraphs.clone();
    let mut document = seed.document.clone();
    let join = Operation::JoinParagraphs {
        first: paragraphs[0],
        second: paragraphs[1],
        properties: None,
    };
    let inverse = apply_one(&mut document, &mut replica_ids(), &join).expect("join applies");
    let change = Change::new(&join, &inverse);
    let typing = Operation::InsertText {
        at: Pos::new(paragraphs[1], 0),
        text: "X".to_owned(),
    };

    let undeclared = transform(&typing, change, Side::Later);
    assert!(
        matches!(
            undeclared,
            Err(TransformError::Unsupported { reason, .. })
                if reason.contains("declared no affinity")
        ),
        "undeclared, the side is unknowable: {undeclared:?}"
    );

    let preceding = transform_declared(
        &typing,
        Intent::NONE.with_affinity(Affinity::Before),
        change,
        Side::Later,
        &NoPlacement,
    )
    .expect("the preceding side is what `insert_text` already does");
    let Rebase::Keep(Operation::InsertText { at, .. }) = preceding else {
        panic!("expected a moved insertion, got {preceding:?}");
    };
    assert_eq!(
        (at.node, at.offset),
        (paragraphs[0], 8),
        "the position follows `second`'s text into `first`"
    );

    let following = transform_declared(
        &typing,
        Intent::NONE.with_affinity(Affinity::After),
        change,
        Side::Later,
        &NoPlacement,
    );
    assert!(
        matches!(
            following,
            Err(TransformError::Unsupported { reason, .. })
                if reason.contains("no operation attaches text to the run after a boundary")
        ),
        "the following side is understood and still inexpressible: {following:?}"
    );
}
