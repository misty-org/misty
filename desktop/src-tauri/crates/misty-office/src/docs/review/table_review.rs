// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::{Operation, Pos, find_table, surface_block_lists};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Document, InlineNode, MarkRevision, MarkRevisionKind, Revision, RevisionKind, Table,
};

use crate::docs::review::body::{
    collect_block_text, decide_all_review_revisions, validate_authored_revision_author,
};
use crate::docs::review::lower::{Lowered, ReviewIds};

pub const TABLE_REVISION_SUFFIX: &str = ":table";

#[must_use]
pub fn table_revision_id(table: NodeId) -> String {
    format!("{table}{TABLE_REVISION_SUFFIX}")
}

#[must_use]
pub fn tracked_table_kind(table: &Table) -> Option<MarkRevisionKind> {
    let first = table.rows.first()?.properties.row_revision.as_ref()?.kind;
    table
        .rows
        .iter()
        .all(|row| {
            row.properties
                .row_revision
                .as_ref()
                .is_some_and(|mark| mark.kind == first)
        })
        .then_some(first)
}

fn first_paragraph(table: &Table) -> Option<NodeId> {
    table
        .rows
        .first()?
        .cells
        .first()?
        .blocks
        .iter()
        .find_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(paragraph.id),
            _ => None,
        })
}

#[must_use]
pub fn table_revision_item(table: &Table, kind: MarkRevisionKind) -> serde_json::Value {
    let mark = table
        .rows
        .first()
        .and_then(|row| row.properties.row_revision.as_ref());
    let header = table
        .rows
        .first()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| {
                    let mut text = Vec::new();
                    collect_block_text(&cell.blocks, &mut text);
                    text.into_iter()
                        .map(|(_, text)| text)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default();
    let text: String = header.chars().take(120).collect();
    serde_json::json!({
        "id": table_revision_id(table.id),
        "kind": match kind {
            MarkRevisionKind::Insertion => "table_insertion",
            MarkRevisionKind::Deletion => "table_deletion",
        },
        "author": mark.and_then(|mark| mark.author.clone()),
        "date": mark.and_then(|mark| mark.date.clone()),
        "revisionId": mark.and_then(|mark| mark.revision_id.clone()),
        "text": text,
        "anchor": {
            "node": first_paragraph(table).unwrap_or(table.id).to_string(),
            "start": 0,
            "end": 0,
        },
    })
}

const fn keeps(kind: MarkRevisionKind, accept: bool) -> bool {
    matches!(
        (kind, accept),
        (MarkRevisionKind::Insertion, true) | (MarkRevisionKind::Deletion, false)
    )
}

fn kept(table: &Table, accept: bool) -> Table {
    let mut out = table.clone();
    for row in &mut out.rows {
        row.properties.row_revision = None;
        for cell in &mut row.cells {
            decide_all_review_revisions(&mut cell.blocks, accept);
        }
    }
    out
}

fn sole_block_of_a_cell(document: &Document, table: NodeId) -> bool {
    fn walk(blocks: &[BlockNode], table: NodeId, in_cell: bool) -> Option<bool> {
        for block in blocks {
            match block {
                BlockNode::Table(found) if found.id == table => {
                    return Some(in_cell && blocks.len() == 1);
                }
                BlockNode::Table(other) => {
                    for row in &other.rows {
                        for cell in &row.cells {
                            if let Some(answer) = walk(&cell.blocks, table, true) {
                                return Some(answer);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if let Some(answer) = walk(&sdt.blocks, table, false) {
                        return Some(answer);
                    }
                }
                BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
            }
        }
        None
    }
    surface_block_lists(document)
        .into_iter()
        .find_map(|blocks| walk(blocks, table, false))
        .unwrap_or(false)
}

fn decision(document: &Document, table: &Table, accept: bool) -> Result<Operation, String> {
    let kind = tracked_table_kind(table).ok_or_else(|| "revision not found".to_owned())?;
    if keeps(kind, accept) {
        return Ok(Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(kept(table, accept)),
        });
    }
    if sole_block_of_a_cell(document, table.id) {
        return Err(crate::refused!(
            "review.table-sole-block",
            "This table is the only content of the cell that holds it, so it cannot be removed \
             on its own. Remove the outer table's row instead."
        )
        .to_string());
    }
    Ok(Operation::DeleteTable { table: table.id })
}

pub fn decide_table_revision(
    document: &Document,
    table: &str,
    accept: bool,
) -> Result<Lowered, String> {
    let id: NodeId = table.parse().map_err(|_| "revision not found".to_owned())?;
    let found = find_table(document, id).ok_or_else(|| "revision not found".to_owned())?;
    let operation = decision(document, found, accept)?;
    let caret = match &operation {
        Operation::ReplaceTable { .. } => first_paragraph(found).unwrap_or(id),
        _ => document.id(),
    };
    Ok(Lowered {
        operations: vec![operation],
        caret: Pos::new(caret, 0),
        group: None,
    })
}

pub fn collect_tracked_tables<'a>(blocks: &'a [BlockNode], out: &mut Vec<&'a Table>) {
    for block in blocks {
        match block {
            BlockNode::Table(table) if tracked_table_kind(table).is_some() => out.push(table),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        collect_tracked_tables(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => collect_tracked_tables(&sdt.blocks, out),
            BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
        }
    }
}

pub fn decide_all_tables(
    document: &Document,
    decided: &[Vec<BlockNode>],
    accept: bool,
) -> Result<Vec<Operation>, String> {
    let mut tables = Vec::new();
    for blocks in surface_block_lists(document) {
        collect_tracked_tables(blocks, &mut tables);
    }
    let mut ops = Vec::new();
    for table in tables {
        let kind = tracked_table_kind(table).expect("collected as tracked");
        if keeps(kind, accept) {
            let after = decided
                .iter()
                .find_map(|blocks| find_in(blocks, table.id))
                .unwrap_or(table);
            let mut replacement = after.clone();
            for row in &mut replacement.rows {
                row.properties.row_revision = None;
            }
            ops.push(Operation::ReplaceTable {
                table: table.id,
                replacement: Box::new(replacement),
            });
        } else {
            ops.push(decision(document, table, accept)?);
        }
    }
    Ok(ops)
}

fn find_in(blocks: &[BlockNode], id: NodeId) -> Option<&Table> {
    for block in blocks {
        match block {
            BlockNode::Table(table) if table.id == id => return Some(table),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        if let Some(found) = find_in(&cell.blocks, id) {
                            return Some(found);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                if let Some(found) = find_in(&sdt.blocks, id) {
                    return Some(found);
                }
            }
            BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
        }
    }
    None
}

#[must_use]
pub fn has_tracked_tables(document: &Document) -> bool {
    let mut tables = Vec::new();
    for blocks in surface_block_lists(document) {
        collect_tracked_tables(blocks, &mut tables);
    }
    !tables.is_empty()
}

fn fresh_copy(
    paragraph: &mut crate::docs::model::v1::Paragraph,
    ids: &mut ReviewIds<'_>,
) -> Result<(), String> {
    let mut mint = || {
        ids.nodes
            .next_id()
            .map_err(|_| "id space exhausted".to_owned())
    };
    paragraph.id = mint()?;
    for inline in &mut paragraph.inlines {
        match inline {
            InlineNode::Run(run) => run.id = mint()?,
            InlineNode::Tab(tab) => tab.id = mint()?,
            _ => {
                return Err(crate::refused!(
                    "review.text-to-table-objects",
                    "These paragraphs hold more than text (a link, field, picture, comment or \
                     bookmark), which a suggested conversion would have to copy into the table \
                     while the original stays struck through. Convert them in Editing mode."
                )
                .to_string());
            }
        }
    }
    Ok(())
}

pub fn suggest_text_to_table(
    document: &Document,
    edit: Vec<Operation>,
    sources: &[NodeId],
    ids: &mut ReviewIds<'_>,
    author: Option<String>,
    date: Option<String>,
) -> Result<Lowered, String> {
    validate_authored_revision_author(author.as_deref())?;
    let (first, last) = match (sources.first(), sources.last()) {
        (Some(first), Some(last)) => (*first, *last),
        _ => return Err("Select the paragraphs to convert to a table.".to_owned()),
    };
    for node in sources {
        let paragraph = document
            .paragraph(*node)
            .ok_or_else(|| "paragraph not found".to_owned())?;
        if paragraph.properties.mark_revision.is_some()
            || paragraph.properties.prop_change.is_some()
            || paragraph
                .inlines
                .iter()
                .any(|inline| matches!(inline, InlineNode::Revision(_)))
        {
            return Err(crate::refused!(
                "review.text-to-table-tracked",
                "These paragraphs already carry tracked changes. Accept or reject them first."
            )
            .to_string());
        }
    }
    let Some((container, index, mut table)) = edit.into_iter().find_map(|op| match op {
        Operation::InsertTable {
            container,
            index,
            table,
        } => Some((container, index, table)),
        _ => None,
    }) else {
        return Err("a tracked conversion needs a table".to_owned());
    };
    for row in &mut table.rows {
        row.properties.row_revision = Some(MarkRevision {
            kind: MarkRevisionKind::Insertion,
            author: author.clone(),
            date: date.clone(),
            revision_id: Some(ids.revisions.allocate()?),
        });
        for cell in &mut row.cells {
            for block in &mut cell.blocks {
                let BlockNode::Paragraph(paragraph) = block else {
                    continue;
                };
                fresh_copy(paragraph, ids)?;
                if paragraph.inlines.is_empty() {
                    continue;
                }
                let id = ids
                    .nodes
                    .next_id()
                    .map_err(|_| "id space exhausted".to_owned())?;
                let inlines = std::mem::take(&mut paragraph.inlines);
                paragraph.inlines = vec![InlineNode::Revision(Box::new(Revision {
                    id,
                    kind: RevisionKind::Insertion,
                    author: author.clone(),
                    date: date.clone(),
                    revision_id: Some(ids.revisions.allocate()?),
                    editor_group: None,
                    inlines,
                }))];
            }
        }
    }
    let mut nodes = sources.to_vec();
    let end = match crate::docs::review::body::adjacent_next_paragraph(document, last) {
        Some(next) => {
            nodes.push(next);
            Pos::new(next, 0)
        }
        None => Pos::new(
            last,
            u32::try_from(crate::docs::review::lower::paragraph_text(document, last).len())
                .map_err(|_| "paragraph too long".to_owned())?,
        ),
    };
    let mut operations = if nodes.len() > 1 {
        crate::docs::review::lower::suggest_range_edit(
            document,
            ids,
            Pos::new(first, 0),
            end,
            &nodes,
            None,
            author,
            date,
        )?
        .operations
    } else if end.offset > 0 {
        crate::docs::review::lower::suggest_delete(
            document,
            ids,
            &first.to_string(),
            0,
            end.offset,
            author,
            date,
        )?
        .operations
    } else {
        Vec::new()
    };
    let caret = first_paragraph(&table).unwrap_or(table.id);
    operations.push(Operation::InsertTable {
        container,
        index,
        table,
    });
    Ok(Lowered {
        operations,
        caret: Pos::new(caret, 0),
        group: None,
    })
}
