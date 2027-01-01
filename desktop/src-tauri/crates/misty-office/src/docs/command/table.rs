// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::{self, GridRect, MintId};
use crate::docs::edit::{Operation, refused};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, BorderEdge, CellVerticalAlignment, Document, GridColumn, Paragraph,
    ParagraphProperties, RgbColor, Table, TableCell, TableCellProperties, TableGridMap,
    TableProperties, TableRow, TableRowProperties, TableWidth,
};
use crate::docs::selection::TableCellSelection;

#[derive(Clone, Debug)]
pub struct RowEdit {
    pub operations: Vec<Operation>,
    pub table: Table,
    pub row: usize,
}

pub fn insert_row(
    table: &Table,
    row: usize,
    below: bool,
    ids: MintId<'_>,
) -> Result<RowEdit, String> {
    let (replacement, at) = table_structure::insert_row(table, row, below, ids)?;
    let mut without = replacement.clone();
    without.rows.remove(at);
    let operations = if without == *table {
        vec![Operation::InsertRow {
            table: table.id,
            index: u32::try_from(at).map_err(|_| "the table is too long".to_owned())?,
            row: Box::new(replacement.rows[at].clone()),
        }]
    } else {
        vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement.clone()),
        }]
    };
    Ok(RowEdit {
        operations,
        table: replacement,
        row: at,
    })
}

pub fn delete_row(table: &Table, row: usize) -> Result<RowEdit, String> {
    let replacement = table_structure::delete_rows(table, row, row)?;
    let mut expected = table.clone();
    expected.rows.remove(row);
    let operations = if expected == replacement {
        vec![Operation::DeleteRow {
            table: table.id,
            index: u32::try_from(row).map_err(|_| "the table is too long".to_owned())?,
        }]
    } else {
        vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement.clone()),
        }]
    };
    let row = row.min(replacement.rows.len().saturating_sub(1));
    Ok(RowEdit {
        operations,
        table: replacement,
        row,
    })
}

#[derive(Clone, Debug)]
pub struct TableEdit {
    pub operations: Vec<Operation>,
    pub caret: Option<NodeId>,
}

#[must_use]
pub fn first_paragraph_of_cell(cell: &TableCell) -> Option<NodeId> {
    cell.blocks.iter().find_map(|block| match block {
        BlockNode::Paragraph(paragraph) => Some(paragraph.id),
        _ => None,
    })
}

fn mint(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

pub fn empty_cells(count: usize, ids: MintId<'_>) -> Result<Vec<TableCell>, String> {
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        let id = mint(ids)?;
        let paragraph = mint(ids)?;
        cells.push(TableCell {
            id,
            properties: TableCellProperties::default(),
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: paragraph,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            })],
        });
    }
    Ok(cells)
}

pub fn insert_column(
    table: &Table,
    row: usize,
    boundary: usize,
    beside: usize,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let grid = TableGridMap::build(table);
    if boundary > grid.column_count() {
        return Err("The column index is past the end of the table.".to_owned());
    }
    let width = table.grid.get(beside).and_then(|column| column.width_twips);
    if grid.is_regular() {
        let cells = empty_cells(table.rows.len(), ids)?;
        let caret = cells.get(row).and_then(first_paragraph_of_cell);
        return Ok(TableEdit {
            operations: vec![Operation::InsertColumn {
                table: table.id,
                index: u32::try_from(boundary).map_err(|_| "the table is too wide".to_owned())?,
                width,
                cells,
            }],
            caret,
        });
    }
    let replacement = table_structure::insert_column(table, boundary, width, ids)?;
    let caret = TableGridMap::build(&replacement)
        .cell_at(row, boundary)
        .and_then(|slot| replacement.rows[slot.row].cells.get(slot.cell))
        .and_then(first_paragraph_of_cell);
    Ok(TableEdit {
        operations: vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement),
        }],
        caret,
    })
}

pub fn insert_column_beside(
    table: &Table,
    row: usize,
    cell: usize,
    after: bool,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let slot = *TableGridMap::build(table)
        .cell(row, cell)
        .ok_or_else(|| "caret is not inside a table".to_owned())?;
    let (boundary, beside) = if after {
        (slot.end_column(), slot.last_column())
    } else {
        (slot.first_column, slot.first_column)
    };
    insert_column(table, row, boundary, beside, ids)
}

pub fn delete_columns(
    table: &Table,
    row: usize,
    first: usize,
    last: usize,
) -> Result<TableEdit, String> {
    let regular = TableGridMap::build(table).is_regular();
    let replacement = table_structure::delete_columns(table, first, last)?;
    let new_grid = TableGridMap::build(&replacement);
    let row = row.min(replacement.rows.len().saturating_sub(1));
    let column = first.min(new_grid.column_count().saturating_sub(1));
    let caret = new_grid
        .cell_at(row, column)
        .or_else(|| new_grid.row(row).last())
        .and_then(|slot| new_grid.anchor_of(slot.row, slot.cell))
        .and_then(|(r, c)| replacement.rows[r].cells.get(c))
        .and_then(first_paragraph_of_cell);
    let operations = if regular && first == last {
        vec![Operation::DeleteColumn {
            table: table.id,
            index: u32::try_from(first).map_err(|_| "the table is too wide".to_owned())?,
        }]
    } else {
        vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement),
        }]
    };
    Ok(TableEdit { operations, caret })
}

pub fn delete_column_of_cell(table: &Table, row: usize, cell: usize) -> Result<TableEdit, String> {
    let grid = TableGridMap::build(table);
    let slot = *grid
        .cell(row, cell)
        .ok_or_else(|| "caret is not inside a table".to_owned())?;
    let region = *grid.region(slot.region);
    delete_columns(table, row, region.first_column, region.last_column)
}

pub fn merge(table: &Table, rect: GridRect, ids: MintId<'_>) -> Result<TableEdit, String> {
    if rect.first_row == rect.last_row && rect.first_column == rect.last_column {
        return Err(refused!(
            "table.merge-too-few-cells",
            "Select at least two cells to merge."
        )
        .to_owned());
    }
    let (replacement, (row, cell)) = table_structure::merge_rect(table, rect, ids)?;
    let caret = replacement.rows[row]
        .cells
        .get(cell)
        .and_then(first_paragraph_of_cell);
    Ok(TableEdit {
        operations: vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement),
        }],
        caret,
    })
}

pub fn unmerge(
    table: &Table,
    row: usize,
    cell: usize,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let (row, cell) = TableGridMap::build(table)
        .anchor_of(row, cell)
        .ok_or_else(|| "caret is not inside a table".to_owned())?;
    let replacement = table_structure::unmerge(table, row, cell, ids)?;
    let caret = replacement
        .rows
        .get(row)
        .and_then(|r| r.cells.get(cell))
        .and_then(first_paragraph_of_cell);
    Ok(TableEdit {
        operations: vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(replacement),
        }],
        caret,
    })
}

#[must_use]
pub fn delete_table(table: NodeId) -> Vec<Operation> {
    vec![Operation::DeleteTable { table }]
}

fn grid_line() -> BorderEdge {
    BorderEdge {
        style: "single".to_owned(),
        size_eighth_points: Some(4),
        color: Some(RgbColor { r: 0, g: 0, b: 0 }),
        space_points: None,
        theme_color: None,
    }
}

pub(crate) fn grid_borders(properties: &mut TableProperties) {
    let borders = &mut properties.borders;
    borders.top = Some(grid_line());
    borders.bottom = Some(grid_line());
    borders.start = Some(grid_line());
    borders.end = Some(grid_line());
    borders.inside_h = Some(grid_line());
    borders.inside_v = Some(grid_line());
}

pub const MAX_NEW_TABLE: (u32, u32) = (50, 20);

pub fn insert_table_in(
    container: Option<NodeId>,
    index: usize,
    rows: u32,
    columns: u32,
    content_width: i32,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let rows = rows.clamp(1, MAX_NEW_TABLE.0) as usize;
    let columns = columns.clamp(1, MAX_NEW_TABLE.1) as usize;
    let count = i32::try_from(columns).unwrap_or(1);
    let width = content_width.max(count) / count;
    let grid = (0..columns)
        .map(|_| GridColumn {
            width_twips: Some(width),
        })
        .collect();
    let mut table_rows = Vec::with_capacity(rows);
    for _ in 0..rows {
        let mut cells = Vec::with_capacity(columns);
        for _ in 0..columns {
            let id = mint(ids)?;
            let paragraph = mint(ids)?;
            cells.push(TableCell {
                id,
                properties: TableCellProperties {
                    width: Some(TableWidth::dxa(width)),
                    ..TableCellProperties::default()
                },
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: paragraph,
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                })],
            });
        }
        table_rows.push(TableRow {
            id: mint(ids)?,
            properties: TableRowProperties::default(),
            cells,
        });
    }
    let mut properties = TableProperties::default();
    grid_borders(&mut properties);
    let table = Table {
        id: mint(ids)?,
        grid,
        grid_change: None,
        properties,
        rows: table_rows,
    };
    let caret = table
        .rows
        .first()
        .and_then(|row| row.cells.first())
        .and_then(first_paragraph_of_cell);
    Ok(TableEdit {
        operations: vec![Operation::InsertTable {
            container,
            index: u32::try_from(index).map_err(|_| "the body is too long".to_owned())?,
            table: Box::new(table),
        }],
        caret,
    })
}

#[must_use]
pub fn body_index_after(document: &Document, node: NodeId) -> usize {
    let blocks = document.body();
    blocks
        .iter()
        .position(|block| holds_paragraph(block, node))
        .map_or(blocks.len(), |index| index + 1)
}

#[must_use]
pub fn holds_paragraph(block: &BlockNode, node: NodeId) -> bool {
    match block {
        BlockNode::Paragraph(paragraph) => paragraph.id == node,
        BlockNode::Table(table) => table.rows.iter().any(|row| {
            row.cells
                .iter()
                .any(|cell| cell.blocks.iter().any(|b| holds_paragraph(b, node)))
        }),
        BlockNode::Sdt(sdt) => sdt.blocks.iter().any(|b| holds_paragraph(b, node)),
        BlockNode::AltChunk(_) => false,
    }
}

pub fn range_cells(
    table: &Table,
    from: (usize, usize),
    to: (usize, usize),
) -> Result<Vec<(NodeId, TableCellProperties)>, String> {
    let cell = |(row, cell): (usize, usize)| {
        table
            .rows
            .get(row)
            .and_then(|r| r.cells.get(cell))
            .map(|c| c.id)
            .ok_or_else(|| "That table has no such cell.".to_owned())
    };
    let range = TableCellSelection::new(table.id, cell(from)?, cell(to)?)
        .normalised(table)
        .map_err(|error| error.to_string())?;
    Ok(range
        .cells()
        .iter()
        .filter_map(|id| {
            table
                .rows
                .iter()
                .flat_map(|row| row.cells.iter())
                .find(|candidate| candidate.id == *id)
                .map(|found| (found.id, found.properties.clone()))
        })
        .collect())
}

#[must_use]
pub fn set_cell_properties(
    cells: Vec<(NodeId, TableCellProperties)>,
    change: impl Fn(&mut TableCellProperties),
) -> Vec<Operation> {
    cells
        .into_iter()
        .map(|(cell, mut properties)| {
            change(&mut properties);
            Operation::SetTableCellProperties {
                cell,
                properties: Box::new(properties),
            }
        })
        .collect()
}

#[must_use]
pub fn cell_vertical_alignment(name: &str) -> CellVerticalAlignment {
    match name {
        "center" => CellVerticalAlignment::Center,
        "bottom" => CellVerticalAlignment::Bottom,
        _ => CellVerticalAlignment::Top,
    }
}
