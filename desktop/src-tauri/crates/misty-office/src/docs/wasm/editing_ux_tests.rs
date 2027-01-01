// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Definitions, Document, InlineNode, Paragraph, ParagraphProperties, Run,
    RunProperties,
};

use crate::docs::wasm::{WasmDocument, open_document, write_document};

fn paragraphs(d: &WasmDocument) -> Vec<(NodeId, String)> {
    d.document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some((paragraph.id, d.paragraph_text(paragraph.id))),
            _ => None,
        })
        .collect()
}

fn first(d: &WasmDocument) -> (String, NodeId) {
    let (id, _) = paragraphs(d)[0].clone();
    (id.to_string(), id)
}

fn tables(d: &WasmDocument) -> usize {
    d.document
        .body()
        .iter()
        .filter(|block| matches!(block, BlockNode::Table(_)))
        .count()
}

fn inlines_of(d: &WasmDocument, node: NodeId) -> Vec<InlineNode> {
    d.document
        .body()
        .iter()
        .find_map(|block| match block {
            BlockNode::Paragraph(paragraph) if paragraph.id == node => {
                Some(paragraph.inlines.clone())
            }
            _ => None,
        })
        .expect("the paragraph")
}

fn ends(result: &crate::docs::wasm::EditResult) -> ((String, u32), (String, u32)) {
    (
        (result.anchor_node(), result.anchor_offset()),
        (result.node(), result.offset()),
    )
}

fn table_block(rows: u32, cols: u32) -> BlockNode {
    let mut seed = open_document(b"seed").expect("open");
    let (node, _) = first(&seed);
    seed.insert_table_inner(&node, rows, cols)
        .expect("insert table");
    seed.document
        .body()
        .iter()
        .find(|block| matches!(block, BlockNode::Table(_)))
        .cloned()
        .expect("a table")
}

fn document_of(blocks: &[Option<&str>]) -> WasmDocument {
    let id = |n: u64| NodeId::from_parts(n, 0x5eed).expect("id");
    let body = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| match block {
            Some(text) => BlockNode::Paragraph(Paragraph {
                id: id(10 + 2 * index as u64),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: id(11 + 2 * index as u64),
                    properties: RunProperties::default().into(),
                    text: (*text).to_owned(),
                })],
            }),
            None => table_block(2, 2),
        })
        .collect();
    let document = Document::new(id(1), body, Definitions::default()).expect("valid");
    let bytes = write_document(&document, &BTreeMap::new()).expect("write");
    open_document(&bytes).expect("reopen")
}

fn ordered(d: &WasmDocument) -> Vec<(String, u32)> {
    d.ordered_paragraphs()
        .into_iter()
        .map(|(id, len)| (id.to_string(), len))
        .collect()
}

#[test]
fn insert_tab_puts_a_tab_inline_at_the_caret_and_one_undo_removes_it() {
    let mut d = open_document(b"alpha").expect("open");
    let (node, id) = first(&d);
    let result = d.insert_tab_inner(&node, 5, &node, 5).expect("tab");
    assert_eq!((result.node(), result.offset()), (node.clone(), 6));
    let inlines = inlines_of(&d, id);
    assert!(
        matches!(inlines.last(), Some(InlineNode::Tab(_))),
        "{inlines:?}"
    );
    assert!(inlines.iter().all(|inline| match inline {
        InlineNode::Run(run) => !run.text.contains('\t'),
        _ => true,
    }));
    d.undo_inner().expect("undo");
    assert_eq!(d.paragraph_text(id), "alpha");
    assert!(
        !inlines_of(&d, id)
            .iter()
            .any(|inline| matches!(inline, InlineNode::Tab(_)))
    );
}

#[test]
fn the_caret_after_a_trailing_tab_has_a_rect_beyond_the_tab() {
    let mut d = open_document(b"Alpha").expect("open");
    let (node, _) = first(&d);
    d.insert_tab_inner(&node, 5, &node, 5).expect("tab");
    let start = d.caret_rect(&node, 0);
    let before = d.caret_rect(&node, 5);
    let after = d.caret_rect(&node, 6);
    assert_eq!(before.len(), 5, "a caret before the tab");
    assert_eq!(after.len(), 5, "a caret after the trailing tab: {after:?}");
    assert!(
        before[1] > start[1],
        "before the tab is the end of the text: {start:?} {before:?}"
    );
    assert!(
        after[1] > before[1],
        "after the tab is right of before it: {before:?} {after:?}"
    );
}

#[test]
fn insert_tab_replaces_the_selection_in_one_step() {
    let mut d = open_document(b"alpha beta").expect("open");
    let (node, id) = first(&d);
    d.insert_tab_inner(&node, 5, &node, 6)
        .expect("tab over the space");
    assert_eq!(d.paragraph_text(id), "alpha\tbeta");
    d.undo_inner().expect("undo");
    assert_eq!(
        d.paragraph_text(id),
        "alpha beta",
        "one undo restores it all"
    );
}

#[test]
fn undoing_a_format_reselects_the_formatted_range() {
    let mut d = open_document(b"one two three").expect("open");
    let (node, _) = first(&d);
    d.format_selection(&node, 8, &node, 13, Some(true), None, None, None)
        .expect("bold 'three'");
    let undone = d.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((node.clone(), 8), (node.clone(), 13)));
    let redone = d.redo_inner().expect("redo");
    assert_eq!(ends(&redone), ((node.clone(), 8), (node.clone(), 13)));
}

#[test]
fn undoing_a_delete_selects_the_restored_text() {
    let mut d = open_document(b"one two three").expect("open");
    let (node, id) = first(&d);
    d.delete_selection(&node, 4, &node, 13).expect("delete");
    assert_eq!(d.paragraph_text(id), "one ");
    let undone = d.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((node.clone(), 4), (node.clone(), 13)));
    let redone = d.redo_inner().expect("redo");
    assert_eq!(ends(&redone), ((node.clone(), 4), (node.clone(), 4)));
}

#[test]
fn undoing_a_cross_paragraph_delete_selects_across_both_paragraphs() {
    let mut d = open_document(b"first line\nsecond line").expect("open");
    let paras = paragraphs(&d);
    let (a, b) = (paras[0].0.to_string(), paras[1].0.to_string());
    d.delete_selection(&a, 6, &b, 6).expect("delete");
    let undone = d.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((a, 6), (b, 6)));
}

#[test]
fn undoing_typing_collapses_where_it_was_typed() {
    let mut d = open_document(b"one").expect("open");
    let (node, _) = first(&d);
    d.insert_text(&node, 3, " two".to_owned()).expect("type");
    let undone = d.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((node.clone(), 3), (node.clone(), 3)));
}

#[test]
fn undoing_an_autocorrect_leaves_the_caret_after_what_was_typed() {
    let mut d = open_document(b"one teh ").expect("open");
    let (node, id) = first(&d);
    d.auto_correct(&node, 4, &node, 8, "the ".to_owned())
        .expect("autocorrect");
    assert_eq!(d.paragraph_text(id), "one the ");
    let undone = d.undo_inner().expect("undo");
    assert_eq!(d.paragraph_text(id), "one teh ");
    assert_eq!(ends(&undone), ((node.clone(), 8), (node.clone(), 8)));
    let redone = d.redo_inner().expect("redo");
    assert_eq!(ends(&redone), ((node.clone(), 8), (node.clone(), 8)));
    let mut typed = open_document(b"one teh ").expect("open");
    let (node, _) = first(&typed);
    typed
        .replace_selection(&node, 4, &node, 8, "the ".to_owned())
        .expect("type over");
    let undone = typed.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((node.clone(), 4), (node.clone(), 8)));
}

#[test]
fn undoing_an_autoformat_link_selects_nothing() {
    let mut d = open_document(b"see https://x.org ").expect("open");
    let (node, _) = first(&d);
    d.auto_format_hyperlink(&node, 4, 17, "https://x.org".to_owned())
        .expect("link");
    let undone = d.undo_inner().expect("undo");
    let (anchor, focus) = ends(&undone);
    assert_eq!(anchor, focus, "Undo of an AutoFormat link selects nothing");

    let mut dialog = open_document(b"see https://x.org ").expect("open");
    let (node, _) = first(&dialog);
    dialog
        .set_hyperlink(&node, 4, 17, "https://x.org".to_owned(), None)
        .expect("link");
    let undone = dialog.undo_inner().expect("undo");
    assert_eq!(ends(&undone), ((node.clone(), 4), (node.clone(), 17)));
}

#[test]
fn a_select_all_delete_removes_a_leading_table() {
    let mut d = document_of(&[None, Some("tail")]);
    assert_eq!(tables(&d), 1);
    let order = ordered(&d);
    let (start, end) = (order[0].clone(), order[order.len() - 1].clone());
    let result = d
        .delete_selection(&start.0, 0, &end.0, end.1)
        .expect("delete");
    assert_eq!(tables(&d), 0, "the covered table is removed");
    assert_eq!(d.document.body().len(), 1, "one paragraph is left");
    assert_eq!(paragraphs(&d)[0].1, "", "and it is empty");
    assert_eq!(
        result.node(),
        paragraphs(&d)[0].0.to_string(),
        "the caret is in it"
    );
    d.undo_inner().expect("undo");
    assert_eq!(tables(&d), 1);
    assert_eq!(
        paragraphs(&d).last().map(|p| p.1.clone()),
        Some("tail".to_owned())
    );
    d.redo_inner().expect("redo");
    assert_eq!(tables(&d), 0);
    let order = ordered(&d);
    assert_eq!(order.len(), 1);
    let only = order[0].0.clone();
    d.insert_text(&only, 0, "fresh".to_owned()).expect("type");
    assert_eq!(paragraphs(&d)[0].1, "fresh");
}

#[test]
fn a_delete_across_a_table_removes_it_and_joins_the_paragraphs_around_it() {
    let mut d = document_of(&[Some("a"), None, Some("b")]);
    let paras = paragraphs(&d);
    let (a, b) = (paras[0].0.to_string(), paras[1].0.to_string());
    d.delete_selection(&a, 0, &b, 1).expect("delete");
    assert_eq!(tables(&d), 0);
    assert_eq!(d.document.body().len(), 1);
    assert_eq!(paragraphs(&d)[0].1, "");
    d.undo_inner().expect("undo");
    assert_eq!(tables(&d), 1);
    assert_eq!(d.document.body().len(), 3);
}

#[test]
fn typing_over_a_selection_that_covers_a_table_lands_in_the_surviving_paragraph() {
    let mut d = document_of(&[Some("a"), None, Some("b")]);
    let paras = paragraphs(&d);
    let (a, b) = (paras[0].0.to_string(), paras[1].0.to_string());
    d.replace_selection(&a, 0, &b, 1, "X".to_owned())
        .expect("type over");
    assert_eq!(tables(&d), 0);
    assert_eq!(paragraphs(&d).len(), 1);
    assert_eq!(paragraphs(&d)[0].1, "X");
}

#[test]
fn a_delete_that_ends_inside_a_table_keeps_it_and_clears_the_covered_cells() {
    let mut d = document_of(&[Some("a"), None, Some("b")]);
    let order = ordered(&d);
    let (a, cell) = (order[0].0.clone(), order[2].0.clone());
    d.insert_text(&cell, 0, "kept?".to_owned())
        .expect("type in a cell");
    d.delete_selection(&a, 0, &cell, 2).expect("delete");
    assert_eq!(tables(&d), 1, "a partly covered table stays");
    let after = ordered(&d);
    let cell_len = after
        .iter()
        .find(|(id, _)| *id == cell)
        .map(|(_, len)| *len);
    assert_eq!(cell_len, Some(3), "only the covered head of the cell went");
}
