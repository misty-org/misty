use crate::slides::model::table::{Table, TableCell, TableProperties, TableStyleChoice};
use crate::slides::model::text::{Paragraph, TextItem, TextRun};

use crate::slides::transaction::{Applied, Document, Operation, TxnError};

pub const MAX_TABLE_SIDE: usize = 75;

pub(crate) fn apply_rich<D: Document + ?Sized>(
    doc: &mut D,
    op: &Operation,
) -> Result<Option<Applied>, TxnError> {
    let applied = match op {
        Operation::SetTable { node, table } => {
            let node = *node;
            let shape = doc
                .parts_mut()
                .get_mut(node.part)
                .and_then(|p| p.node_mut(node))
                .ok_or(TxnError::NoSuchObject(node))?;
            if shape.table.is_none() {
                return Err(TxnError::NoTable(node));
            }
            let changed = shape.table != *table;
            let before = core::mem::replace(&mut shape.table, table.clone());
            (
                Operation::SetTable {
                    node,
                    table: before,
                },
                changed,
            )
        }
        Operation::SetChart { part, chart } => {
            let slot = doc
                .chart_mut(part)
                .ok_or_else(|| TxnError::NoChart(part.clone()))?;
            let changed = *slot != **chart;
            let before = core::mem::replace(slot, (**chart).clone());
            (
                Operation::SetChart {
                    part: part.clone(),
                    chart: Box::new(before),
                },
                changed,
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(applied))
}

fn has_merges(t: &Table) -> bool {
    t.rows.iter().flat_map(|r| &r.cells).any(|c| {
        c.grid_span.is_some_and(|s| s > 1)
            || c.row_span.is_some_and(|s| s > 1)
            || c.h_merge == Some(true)
            || c.v_merge == Some(true)
    })
}

fn emptied(like: &TableCell) -> TableCell {
    let mut cell = like.clone();
    cell.id = None;
    cell.row_span = None;
    cell.grid_span = None;
    cell.h_merge = None;
    cell.v_merge = None;
    if let Some(body) = cell.tx_body.as_mut() {
        let first = body.paragraphs.first().cloned().unwrap_or_default();
        body.paragraphs = vec![Paragraph {
            items: Vec::new(),
            end_properties: first
                .end_properties
                .clone()
                .or_else(|| run_properties(&first)),
            ..first
        }];
    }
    cell
}

fn run_properties(p: &Paragraph) -> Option<Box<crate::slides::model::text::CharacterProperties>> {
    p.items.iter().find_map(|i| match i {
        TextItem::Run(r) => r.properties.clone(),
        _ => None,
    })
}

pub fn insert_row(t: &Table, at: usize) -> Result<Table, TxnError> {
    if has_merges(t) || at > t.rows.len() || t.rows.len() >= MAX_TABLE_SIDE {
        return Err(TxnError::TableShape);
    }
    let like = t
        .rows
        .get(at)
        .or_else(|| t.rows.get(at.wrapping_sub(1)))
        .ok_or(TxnError::TableShape)?;
    let mut row = like.clone();
    row.cells = like.cells.iter().map(emptied).collect();
    let mut out = t.clone();
    out.rows.insert(at, row);
    Ok(out)
}

pub fn delete_row(t: &Table, at: usize) -> Result<Table, TxnError> {
    if has_merges(t) || at >= t.rows.len() || t.rows.len() < 2 {
        return Err(TxnError::TableShape);
    }
    let mut out = t.clone();
    out.rows.remove(at);
    Ok(out)
}

pub fn insert_column(t: &Table, at: usize) -> Result<Table, TxnError> {
    let grid = t.tbl_grid.as_ref().ok_or(TxnError::TableShape)?;
    let columns = grid.grid_col.len();
    if has_merges(t) || at > columns || columns >= MAX_TABLE_SIDE {
        return Err(TxnError::TableShape);
    }
    if t.rows.iter().any(|r| r.cells.len() != columns) {
        return Err(TxnError::TableShape);
    }
    let near = |len: usize| if at < len { at } else { len.saturating_sub(1) };
    let mut out = t.clone();
    let col = grid
        .grid_col
        .get(near(columns))
        .cloned()
        .ok_or(TxnError::TableShape)?;
    if let Some(g) = out.tbl_grid.as_mut() {
        g.grid_col.insert(at, col);
    }
    for row in &mut out.rows {
        let cell = row
            .cells
            .get(near(columns))
            .map(emptied)
            .ok_or(TxnError::TableShape)?;
        row.cells.insert(at, cell);
    }
    Ok(out)
}

pub fn delete_column(t: &Table, at: usize) -> Result<Table, TxnError> {
    let grid = t.tbl_grid.as_ref().ok_or(TxnError::TableShape)?;
    let columns = grid.grid_col.len();
    if has_merges(t) || at >= columns || columns < 2 {
        return Err(TxnError::TableShape);
    }
    if t.rows.iter().any(|r| r.cells.len() != columns) {
        return Err(TxnError::TableShape);
    }
    let mut out = t.clone();
    if let Some(g) = out.tbl_grid.as_mut() {
        g.grid_col.remove(at);
    }
    for row in &mut out.rows {
        row.cells.remove(at);
    }
    Ok(out)
}

pub fn cell_text(t: &Table, row: usize, column: usize) -> Option<String> {
    let cell = t.rows.get(row)?.cells.get(column)?;
    let Some(body) = cell.tx_body.as_ref() else {
        return Some(String::new());
    };
    Some(
        body.paragraphs
            .iter()
            .map(|p| {
                p.items
                    .iter()
                    .map(|i| match i {
                        TextItem::Run(r) => r.text.clone().unwrap_or_default(),
                        TextItem::Break(_) => "\u{B}".to_owned(),
                        TextItem::Field(f) => f.text.clone().unwrap_or_default(),
                        TextItem::Math(_) | TextItem::Retained(_) => String::new(),
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub fn set_cell_text(t: &Table, row: usize, column: usize, text: &str) -> Result<Table, TxnError> {
    if cell_text(t, row, column).ok_or(TxnError::TableShape)? == text {
        return Ok(t.clone());
    }
    let mut out = t.clone();
    let cell = out
        .rows
        .get_mut(row)
        .and_then(|r| r.cells.get_mut(column))
        .ok_or(TxnError::TableShape)?;
    let body = cell.tx_body.get_or_insert_with(|| {
        Box::new(crate::slides::model::text::TextBody {
            properties: Some(Default::default()),
            list_style: Some(Default::default()),
            paragraphs: Vec::new(),
        })
    });
    let first = body.paragraphs.first().cloned().unwrap_or_default();
    let look = run_properties(&first).or_else(|| first.end_properties.clone());
    body.paragraphs = text
        .split('\n')
        .map(|line| {
            let clean: String = line
                .chars()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect();
            Paragraph {
                properties: first.properties.clone(),
                items: if clean.is_empty() {
                    Vec::new()
                } else {
                    vec![TextItem::Run(TextRun {
                        properties: look.clone(),
                        text: Some(clean),
                    })]
                },
                end_properties: first.end_properties.clone().or_else(|| look.clone()),
            }
        })
        .collect();
    Ok(out)
}

pub fn set_style(t: &Table, style_id: Option<&str>) -> Table {
    let mut out = t.clone();
    let props = out
        .tbl_pr
        .get_or_insert_with(|| Box::new(TableProperties::default()));
    props.style = style_id.map(|id| TableStyleChoice::Id(id.to_owned()));
    out
}
