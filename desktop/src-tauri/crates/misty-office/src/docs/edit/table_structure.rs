use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, GridColumn, Paragraph, ParagraphProperties, Table, TableCell, TableCellProperties,
    TableGridMap, TableRow, TableWidth, VerticalMerge,
};

use crate::docs::edit::refused;

pub type MintId<'a> = &'a mut dyn FnMut() -> Option<NodeId>;

const EXHAUSTED: &str = "id space exhausted";

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| EXHAUSTED.to_owned())
}

fn empty_paragraph(ids: MintId<'_>) -> Result<BlockNode, String> {
    Ok(BlockNode::Paragraph(Paragraph {
        id: next(ids)?,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    }))
}

fn formatting_of(properties: &TableCellProperties) -> TableCellProperties {
    TableCellProperties {
        grid_span: None,
        vertical_merge: None,
        width: None,
        cell_revision: None,
        cell_merge: None,
        prop_change: None,
        ..properties.clone()
    }
}

fn fresh_cell(ids: MintId<'_>, properties: TableCellProperties) -> Result<TableCell, String> {
    Ok(TableCell {
        id: next(ids)?,
        properties,
        blocks: vec![empty_paragraph(ids)?],
    })
}

fn has_content(cell: &TableCell) -> bool {
    cell.blocks.iter().any(|block| match block {
        BlockNode::Paragraph(paragraph) => !paragraph.inlines.is_empty(),
        _ => true,
    })
}

pub fn normalize_vertical_merges(table: &mut Table) {
    let grid = TableGridMap::build(table);
    for (r, row) in table.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            let Some(slot) = grid.cell(r, c) else {
                continue;
            };
            match cell.properties.vertical_merge {
                Some(VerticalMerge::Continue) if !slot.continuation => {
                    cell.properties.vertical_merge = None;
                }
                Some(VerticalMerge::Restart) if grid.region(slot.region).row_count() == 1 => {
                    cell.properties.vertical_merge = None;
                }
                _ => {}
            }
        }
    }
}

pub fn sync_cell_widths(table: &mut Table) {
    let grid = TableGridMap::build(table);
    let widths: Vec<Option<i32>> = table.grid.iter().map(|g| g.width_twips).collect();
    for (r, row) in table.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            let Some(slot) = grid.cell(r, c) else {
                continue;
            };
            let twip_or_unset = cell
                .properties
                .width
                .is_none_or(|w| w.dxa_twips().is_some());
            if !twip_or_unset {
                continue;
            }
            let total: Option<i32> = widths
                .get(slot.first_column..slot.end_column())
                .and_then(|columns| columns.iter().copied().sum());
            if let Some(total) = total {
                cell.properties.width = Some(TableWidth::dxa(total));
            }
        }
    }
}

fn finish(mut table: Table) -> Table {
    normalize_vertical_merges(&mut table);
    sync_cell_widths(&mut table);
    table
}

pub fn insert_row(
    table: &Table,
    row: usize,
    below: bool,
    ids: MintId<'_>,
) -> Result<(Table, usize), String> {
    let template = table
        .rows
        .get(row)
        .ok_or_else(|| "row is outside the table".to_owned())?;
    let grid = TableGridMap::build(table);
    let at = if below { row + 1 } else { row };
    let mut cells = Vec::with_capacity(template.cells.len());
    for (c, cell) in template.cells.iter().enumerate() {
        let slot = grid
            .cell(row, c)
            .ok_or_else(|| "row is outside the table".to_owned())?;
        let region = grid.region(slot.region);
        let inside = region.first_row < at && at <= region.last_row;
        let mut properties = formatting_of(&cell.properties);
        properties.grid_span = cell.properties.grid_span;
        properties.width = cell.properties.width;
        if inside {
            properties.vertical_merge = Some(VerticalMerge::Continue);
        }
        cells.push(fresh_cell(ids, properties)?);
    }
    let mut properties = template.properties.clone();
    properties.row_revision = None;
    properties.prop_change = None;
    let mut out = table.clone();
    out.rows.insert(
        at,
        TableRow {
            id: next(ids)?,
            properties,
            cells,
        },
    );
    Ok((finish(out), at))
}

pub fn delete_rows(table: &Table, first: usize, last: usize) -> Result<Table, String> {
    if first > last || last >= table.rows.len() {
        return Err("row is outside the table".to_owned());
    }
    if first == 0 && last + 1 == table.rows.len() {
        return Err(refused!(
            "table.delete-every-row",
            "These are all the rows of the table. Delete the table instead."
        )
        .to_owned());
    }
    let grid = TableGridMap::build(table);
    let mut out = table.clone();
    for region in grid.regions() {
        let anchored_here = (first..=last).contains(&region.first_row);
        if !anchored_here || region.last_row <= last {
            continue;
        }
        let survivor = last + 1;
        let Some(slot) = grid.cell_at(survivor, region.first_column) else {
            continue;
        };
        let anchor = table.rows[region.first_row].cells[region.anchor_cell].clone();
        let cell = &mut out.rows[survivor].cells[slot.cell];
        let mut properties = anchor.properties.clone();
        properties.vertical_merge = Some(VerticalMerge::Restart);
        cell.properties = properties;
        cell.blocks = anchor.blocks;
    }
    out.rows.drain(first..=last);
    Ok(finish(out))
}

pub fn insert_column(
    table: &Table,
    boundary: usize,
    width: Option<i32>,
    ids: MintId<'_>,
) -> Result<Table, String> {
    let grid = TableGridMap::build(table);
    let columns = grid.column_count();
    if boundary > columns {
        return Err("column is outside the table".to_owned());
    }
    let mut out = table.clone();
    if out.grid.len() < columns {
        out.grid.resize(columns, GridColumn { width_twips: None });
    }
    out.grid.insert(boundary, GridColumn { width_twips: width });
    for (r, row) in out.rows.iter_mut().enumerate() {
        let (before, _) = grid.row_skips(r);
        let slots = grid.row(r);
        let row_end = slots.last().map_or(before, |slot| slot.end_column());
        if let Some(straddling) = slots
            .iter()
            .find(|slot| slot.first_column < boundary && boundary < slot.end_column())
        {
            let cell = &mut row.cells[straddling.cell];
            cell.properties.grid_span = Some(straddling.span as u32 + 1);
            continue;
        }
        if boundary < before {
            row.properties.grid_before = Some(before as u32 + 1);
            continue;
        }
        if boundary > row_end {
            let after = row.properties.grid_after.unwrap_or(0);
            row.properties.grid_after = Some(after + 1);
            continue;
        }
        let index = slots
            .iter()
            .position(|slot| slot.first_column >= boundary)
            .unwrap_or(slots.len());
        let beside = index
            .checked_sub(1)
            .and_then(|i| row.cells.get(i))
            .or_else(|| row.cells.get(index));
        let properties = beside.map_or_else(TableCellProperties::default, |cell| {
            formatting_of(&cell.properties)
        });
        row.cells.insert(index, fresh_cell(ids, properties)?);
    }
    Ok(finish(out))
}

pub fn delete_columns(table: &Table, first: usize, last: usize) -> Result<Table, String> {
    let grid = TableGridMap::build(table);
    let columns = grid.column_count();
    if first > last || last >= columns {
        return Err("column is outside the table".to_owned());
    }
    if first == 0 && last + 1 == columns {
        return Err(refused!(
            "table.delete-every-column",
            "These are all the columns of the table. Delete the table instead."
        )
        .to_owned());
    }
    let overlap = |start: usize, end: usize| -> usize {
        let lo = start.max(first);
        let hi = end.min(last + 1);
        hi.saturating_sub(lo)
    };
    let mut out = table.clone();
    if out.grid.len() > last {
        out.grid.drain(first..=last);
    } else if out.grid.len() > first {
        out.grid.truncate(first);
    }
    for (r, row) in out.rows.iter_mut().enumerate() {
        let (before, after) = grid.row_skips(r);
        let slots = grid.row(r);
        let row_end = slots.last().map_or(before, |slot| slot.end_column());
        let mut kept = Vec::with_capacity(row.cells.len());
        for (cell, slot) in std::mem::take(&mut row.cells).into_iter().zip(slots) {
            let lost = overlap(slot.first_column, slot.end_column());
            if lost >= slot.span {
                continue;
            }
            let mut cell = cell;
            let span = slot.span - lost;
            cell.properties.grid_span = (span > 1).then_some(span as u32);
            kept.push(cell);
        }
        row.cells = kept;
        let before = before - overlap(0, before);
        let after = after - overlap(row_end, row_end + after);
        row.properties.grid_before = (before > 0).then_some(before as u32);
        row.properties.grid_after = (after > 0).then_some(after as u32);
    }
    out.rows.retain(|row| !row.cells.is_empty());
    if out.rows.is_empty() {
        return Err(refused!(
            "table.delete-every-column",
            "These are all the columns of the table. Delete the table instead."
        )
        .to_owned());
    }
    Ok(finish(out))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridRect {
    pub first_row: usize,
    pub last_row: usize,
    pub first_column: usize,
    pub last_column: usize,
}

pub fn merge_rect(
    table: &Table,
    rect: GridRect,
    ids: MintId<'_>,
) -> Result<(Table, (usize, usize)), String> {
    let grid = TableGridMap::build(table);
    if rect.first_row > rect.last_row
        || rect.first_column > rect.last_column
        || rect.last_row >= grid.row_count()
        || rect.last_column >= grid.column_count()
    {
        return Err("selection is outside the table".to_owned());
    }
    let not_rectangular = || {
        refused!(
            "table.range-not-rectangular",
            "A cell range has to be a full rectangle of cells, and this selection is not one."
        )
        .to_owned()
    };
    let mut runs = Vec::with_capacity(rect.last_row - rect.first_row + 1);
    for r in rect.first_row..=rect.last_row {
        let slots = grid.row(r);
        let start = slots
            .iter()
            .position(|slot| slot.first_column == rect.first_column)
            .ok_or_else(not_rectangular)?;
        let end = slots
            .iter()
            .position(|slot| slot.last_column() == rect.last_column)
            .ok_or_else(not_rectangular)?;
        if end < start {
            return Err(not_rectangular());
        }
        runs.push((start, end));
    }
    let mut inside: Vec<usize> = runs
        .iter()
        .enumerate()
        .flat_map(|(offset, &(start, end))| {
            grid.row(rect.first_row + offset)[start..=end]
                .iter()
                .map(|slot| slot.region)
        })
        .collect();
    inside.sort_unstable();
    inside.dedup();
    if inside.iter().any(|&region| {
        let region = grid.region(region);
        region.first_row < rect.first_row || region.last_row > rect.last_row
    }) {
        return Err(refused!(
            "table.range-clips-merged-cell",
            "This range cuts through a merged cell. Include the whole merged cell, or unmerge \
             it first."
        )
        .to_owned());
    }
    if inside.len() < 2 {
        return Err(refused!(
            "table.merge-too-few-cells",
            "Select at least two cells to merge."
        )
        .to_owned());
    }
    let mut blocks = Vec::new();
    for &region in &inside {
        let region = grid.region(region);
        let anchor = &table.rows[region.first_row].cells[region.anchor_cell];
        if has_content(anchor) {
            blocks.extend(anchor.blocks.iter().cloned());
        }
    }
    let top_left = &table.rows[rect.first_row].cells[runs[0].0];
    if blocks.is_empty() {
        blocks.clone_from(&top_left.blocks);
    }
    let mut properties = formatting_of(&top_left.properties);
    let span = rect.last_column - rect.first_column + 1;
    properties.grid_span = (span > 1).then_some(span as u32);
    let tall = rect.last_row > rect.first_row;
    let mut out = table.clone();
    for (offset, &(start, end)) in runs.iter().enumerate() {
        let r = rect.first_row + offset;
        let row = &mut out.rows[r];
        let mut kept = row.cells[start].clone();
        kept.properties = properties.clone();
        kept.properties.vertical_merge = match (tall, offset) {
            (false, _) => None,
            (true, 0) => Some(VerticalMerge::Restart),
            (true, _) => Some(VerticalMerge::Continue),
        };
        kept.blocks = if offset == 0 {
            blocks.clone()
        } else {
            vec![empty_paragraph(ids)?]
        };
        row.cells.splice(start..=end, std::iter::once(kept));
    }
    let caret = (rect.first_row, runs[0].0);
    Ok((finish(out), caret))
}

pub fn unmerge(table: &Table, row: usize, cell: usize, ids: MintId<'_>) -> Result<Table, String> {
    let grid = TableGridMap::build(table);
    let region = *grid
        .region_of(row, cell)
        .ok_or_else(|| "cell is outside the table".to_owned())?;
    if !region.is_merged() {
        return Err(refused!(
            "table.unmerge-not-merged",
            "This cell is not merged, so there is nothing to unmerge."
        )
        .to_owned());
    }
    let formatting =
        formatting_of(&table.rows[region.first_row].cells[region.anchor_cell].properties);
    let mut out = table.clone();
    for r in region.first_row..=region.last_row {
        let slot = *grid
            .cell_at(r, region.first_column)
            .ok_or_else(|| "merged row is outside the table".to_owned())?;
        let mut first = out.rows[r].cells[slot.cell].clone();
        first.properties = formatting.clone();
        if r != region.first_row {
            first.blocks = vec![empty_paragraph(ids)?];
        }
        let mut cells = vec![first];
        for _ in 1..region.column_count() {
            cells.push(fresh_cell(ids, formatting.clone())?);
        }
        out.rows[r].cells.splice(slot.cell..=slot.cell, cells);
    }
    Ok(finish(out))
}

#[must_use]
pub fn row_bands(table: &Table) -> Vec<(usize, usize)> {
    let grid = TableGridMap::build(table);
    let mut bottom_of = vec![0usize; grid.row_count()];
    for (r, bottom) in bottom_of.iter_mut().enumerate() {
        *bottom = r;
    }
    for region in grid.regions() {
        let bottom = &mut bottom_of[region.first_row];
        *bottom = (*bottom).max(region.last_row);
    }
    let mut bands = Vec::new();
    let mut r = 0;
    while r < grid.row_count() {
        let start = r;
        let mut end = bottom_of[r];
        while r < end {
            r += 1;
            end = end.max(bottom_of[r]);
        }
        bands.push((start, end));
        r = end + 1;
    }
    bands
}

#[must_use]
pub fn column_bands(table: &Table) -> Vec<(usize, usize)> {
    let grid = TableGridMap::build(table);
    let columns = grid.column_count();
    let mut bands = Vec::new();
    let mut start = 0;
    for boundary in 0..columns {
        if boundary + 1 == columns || !grid.straddles(boundary) {
            bands.push((start, boundary));
            start = boundary + 1;
        }
    }
    bands
}

pub fn band_target(bands: &[(usize, usize)], from: usize, to: usize) -> Result<usize, String> {
    let at = bands
        .iter()
        .position(|(a, b)| (*a..=*b).contains(&from))
        .ok_or_else(|| "outside the table".to_owned())?;
    let (first, last) = bands[at];
    let len = last - first + 1;
    let containing = |index: usize| {
        bands
            .iter()
            .copied()
            .find(|(a, b)| (*a..=*b).contains(&index))
    };
    if to > from {
        let after = if to <= last {
            bands
                .get(at + 1)
                .map(|(_, b)| *b)
                .ok_or_else(|| "already at the end".to_owned())?
        } else {
            containing(to).map_or(to, |(_, b)| b)
        };
        Ok(after + 1 - len)
    } else {
        if to >= first {
            return at
                .checked_sub(1)
                .map(|i| bands[i].0)
                .ok_or_else(|| "already at the start".to_owned());
        }
        Ok(containing(to).map_or(to, |(a, _)| a))
    }
}

fn band_refusal_row() -> String {
    refused!(
        "table.move-would-split-merge",
        "That spot is inside a merged cell, so the rows cannot be moved there. Drop them \
         above or below the merged cell."
    )
    .to_owned()
}

pub fn move_row_band(
    table: &Table,
    from: usize,
    to: usize,
) -> Result<(Table, (usize, usize)), String> {
    let bands = row_bands(table);
    let (a, b) = *bands
        .iter()
        .find(|(a, b)| (*a..=*b).contains(&from))
        .ok_or_else(|| "row is outside the table".to_owned())?;
    let len = b - a + 1;
    let remaining = table.rows.len() - len;
    if to > remaining {
        return Err("row is outside the table".to_owned());
    }
    let mut starts: Vec<usize> = bands
        .iter()
        .filter(|band| **band != (a, b))
        .map(|(start, _)| if *start > b { start - len } else { *start })
        .collect();
    starts.push(remaining);
    if !starts.contains(&to) {
        return Err(band_refusal_row());
    }
    let mut out = table.clone();
    let moved: Vec<TableRow> = out.rows.drain(a..=b).collect();
    out.rows.splice(to..to, moved);
    Ok((finish(out), (to, to + len - 1)))
}

pub fn move_column_band(
    table: &Table,
    from: usize,
    to: usize,
) -> Result<(Table, (usize, usize)), String> {
    let grid = TableGridMap::build(table);
    let bands = column_bands(table);
    let (a, b) = *bands
        .iter()
        .find(|(a, b)| (*a..=*b).contains(&from))
        .ok_or_else(|| "column is outside the table".to_owned())?;
    let len = b - a + 1;
    let remaining = grid.column_count() - len;
    if to > remaining {
        return Err("column is outside the table".to_owned());
    }
    let mut starts: Vec<usize> = bands
        .iter()
        .filter(|band| **band != (a, b))
        .map(|(start, _)| if *start > b { start - len } else { *start })
        .collect();
    starts.push(remaining);
    if !starts.contains(&to) {
        return Err(refused!(
            "table.move-would-split-merge",
            "That spot is inside a merged cell, so the columns cannot be moved there. Drop \
             them beside the merged cell."
        )
        .to_owned());
    }
    for r in 0..grid.row_count() {
        if grid.row_skips(r) != (0, 0) {
            return Err(refused!(
                "table.move-ragged-row",
                "A row of this table is shorter than the others, so its columns cannot be \
                 moved. Fill the row out first."
            )
            .to_owned());
        }
    }
    let mut out = table.clone();
    if out.grid.len() == grid.column_count() {
        let moved: Vec<GridColumn> = out.grid.drain(a..=b).collect();
        out.grid.splice(to..to, moved);
    }
    for (r, row) in out.rows.iter_mut().enumerate() {
        let slots = grid.row(r);
        let start = slots
            .iter()
            .position(|slot| slot.first_column == a)
            .ok_or_else(|| "a merged cell crosses the band".to_owned())?;
        let end = slots
            .iter()
            .position(|slot| slot.last_column() == b)
            .ok_or_else(|| "a merged cell crosses the band".to_owned())?;
        let moved: Vec<TableCell> = row.cells.drain(start..=end).collect();
        let target_column = to;
        let mut column = 0;
        let mut index = 0;
        for cell in &row.cells {
            if column >= target_column {
                break;
            }
            column += cell.properties.grid_span.unwrap_or(1).max(1) as usize;
            index += 1;
        }
        row.cells.splice(index..index, moved);
    }
    Ok((finish(out), (to, to + len - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::v1::{InlineNode, Run, RunProperties, TableRowProperties};

    struct Ids(u64);
    impl Ids {
        fn mint(&mut self) -> Option<NodeId> {
            self.0 += 1;
            NodeId::new(u128::from(self.0)).ok()
        }
    }

    type Spec<'a> = (&'a str, u32, u8);

    fn build(rows: &[&[Spec<'_>]], ids: &mut Ids) -> Table {
        let columns = rows
            .iter()
            .map(|row| row.iter().map(|c| c.1 as usize).sum::<usize>())
            .max()
            .unwrap_or(0);
        Table {
            id: ids.mint().unwrap(),
            grid: vec![
                GridColumn {
                    width_twips: Some(1_000)
                };
                columns
            ],
            grid_change: None,
            properties: Default::default(),
            rows: rows
                .iter()
                .map(|cells| TableRow {
                    id: ids.mint().unwrap(),
                    properties: TableRowProperties::default(),
                    cells: cells
                        .iter()
                        .map(|(text, span, v)| TableCell {
                            id: ids.mint().unwrap(),
                            properties: TableCellProperties {
                                grid_span: (*span > 1).then_some(*span),
                                vertical_merge: match v {
                                    1 => Some(VerticalMerge::Restart),
                                    2 => Some(VerticalMerge::Continue),
                                    _ => None,
                                },
                                ..Default::default()
                            },
                            blocks: vec![BlockNode::Paragraph(Paragraph {
                                id: ids.mint().unwrap(),
                                properties: Default::default(),
                                inlines: if text.is_empty() {
                                    Vec::new()
                                } else {
                                    vec![InlineNode::Run(Run {
                                        id: ids.mint().unwrap(),
                                        properties: RunProperties::default().into(),
                                        text: (*text).to_owned(),
                                    })]
                                },
                            })],
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn text(cell: &TableCell) -> String {
        cell.blocks
            .iter()
            .filter_map(|b| match b {
                BlockNode::Paragraph(p) => Some(
                    p.inlines
                        .iter()
                        .filter_map(|i| match i {
                            InlineNode::Run(r) => Some(r.text.clone()),
                            _ => None,
                        })
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    fn dump(table: &Table) -> Vec<String> {
        table
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|cell| {
                        let role = match cell.properties.vertical_merge {
                            Some(VerticalMerge::Restart) => "R",
                            Some(VerticalMerge::Continue) => "C",
                            None => "",
                        };
                        format!(
                            "{}:{}{}",
                            text(cell),
                            cell.properties.grid_span.unwrap_or(1),
                            role
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    fn vertical(ids: &mut Ids) -> Table {
        build(
            &[
                &[("a", 1, 0), ("M", 1, 1)],
                &[("b", 1, 0), ("", 1, 2)],
                &[("c", 1, 0), ("", 1, 2)],
                &[("d", 1, 0), ("e", 1, 0)],
            ],
            ids,
        )
    }

    #[test]
    fn a_row_inserted_inside_a_vertical_merge_extends_it_and_one_outside_does_not() {
        let mut ids = Ids(1_000);
        let t = vertical(&mut Ids(0));
        let (below_top, at) = insert_row(&t, 0, true, &mut || ids.mint()).unwrap();
        assert_eq!(at, 1);
        assert_eq!(
            dump(&below_top),
            ["a:1 M:1R", ":1 :1C", "b:1 :1C", "c:1 :1C", "d:1 e:1"]
        );
        let (below_bottom, _) = insert_row(&t, 2, true, &mut || ids.mint()).unwrap();
        assert_eq!(
            dump(&below_bottom),
            ["a:1 M:1R", "b:1 :1C", "c:1 :1C", ":1 :1", "d:1 e:1"]
        );
        let (above_top, _) = insert_row(&t, 0, false, &mut || ids.mint()).unwrap();
        assert_eq!(dump(&above_top)[0], ":1 :1");
        assert_eq!(dump(&above_top)[1], "a:1 M:1R");
    }

    #[test]
    fn deleting_the_top_row_of_a_merge_moves_its_content_to_the_new_top() {
        let t = vertical(&mut Ids(0));
        let out = delete_rows(&t, 0, 0).unwrap();
        assert_eq!(dump(&out), ["b:1 M:1R", "c:1 :1C", "d:1 e:1"]);
        let out = delete_rows(&t, 0, 1).unwrap();
        assert_eq!(dump(&out), ["c:1 M:1", "d:1 e:1"]);
        let out = delete_rows(&t, 1, 1).unwrap();
        assert_eq!(dump(&out), ["a:1 M:1R", "c:1 :1C", "d:1 e:1"]);
        assert!(delete_rows(&t, 0, 3).is_err(), "every row is refused");
    }

    #[test]
    fn a_column_inserted_through_a_horizontal_merge_widens_it() {
        let mut ids = Ids(1_000);
        let t = build(
            &[
                &[("a", 1, 0), ("M", 2, 0)],
                &[("b", 1, 0), ("c", 1, 0), ("d", 1, 0)],
            ],
            &mut Ids(0),
        );
        let out = insert_column(&t, 2, Some(1_000), &mut || ids.mint()).unwrap();
        assert_eq!(dump(&out), ["a:1 M:3", "b:1 c:1 :1 d:1"]);
        assert_eq!(out.grid.len(), 4);
        assert_eq!(
            out.rows[0].cells[1]
                .properties
                .width
                .and_then(|w| w.dxa_twips()),
            Some(3_000)
        );
        let out = insert_column(&t, 1, Some(1_000), &mut || ids.mint()).unwrap();
        assert_eq!(dump(&out), ["a:1 :1 M:2", "b:1 :1 c:1 d:1"]);
    }

    #[test]
    fn a_column_inserted_beside_a_vertical_merge_keeps_it_whole() {
        let mut ids = Ids(1_000);
        let t = vertical(&mut Ids(0));
        let out = insert_column(&t, 1, Some(1_000), &mut || ids.mint()).unwrap();
        assert_eq!(
            dump(&out),
            ["a:1 :1 M:1R", "b:1 :1 :1C", "c:1 :1 :1C", "d:1 :1 e:1"]
        );
    }

    #[test]
    fn deleting_a_column_shrinks_a_merge_across_it_and_removes_cells_inside_it() {
        let t = build(
            &[
                &[("a", 1, 0), ("M", 2, 0)],
                &[("b", 1, 0), ("c", 1, 0), ("d", 1, 0)],
            ],
            &mut Ids(0),
        );
        let out = delete_columns(&t, 1, 1).unwrap();
        assert_eq!(dump(&out), ["a:1 M:1", "b:1 d:1"]);
        let out = delete_columns(&t, 1, 2).unwrap();
        assert_eq!(dump(&out), ["a:1", "b:1"]);
        assert!(delete_columns(&t, 0, 2).is_err());
        let v = vertical(&mut Ids(0));
        assert_eq!(
            dump(&delete_columns(&v, 1, 1).unwrap()),
            ["a:1", "b:1", "c:1", "d:1"]
        );
        assert_eq!(
            dump(&delete_columns(&v, 0, 0).unwrap()),
            ["M:1R", ":1C", ":1C", "e:1"]
        );
    }

    #[test]
    fn a_merge_runs_on_a_table_that_already_has_merges_and_keeps_every_text() {
        let mut ids = Ids(1_000);
        let t = vertical(&mut Ids(0));
        let rect = GridRect {
            first_row: 0,
            last_row: 1,
            first_column: 0,
            last_column: 0,
        };
        let (out, caret) = merge_rect(&t, rect, &mut || ids.mint()).unwrap();
        assert_eq!(caret, (0, 0));
        assert_eq!(dump(&out), ["a|b:1R M:1R", ":1C :1C", "c:1 :1C", "d:1 e:1"]);
        let rect = GridRect {
            first_row: 0,
            last_row: 3,
            first_column: 0,
            last_column: 1,
        };
        let (out, _) = merge_rect(&t, rect, &mut || ids.mint()).unwrap();
        assert_eq!(dump(&out)[0], "a|M|b|c|d|e:2R");
        let rect = GridRect {
            first_row: 0,
            last_row: 0,
            first_column: 0,
            last_column: 1,
        };
        assert!(
            merge_rect(&t, rect, &mut || ids.mint()).is_err(),
            "the row-0 rectangle holds only the top of M"
        );
        let rect = GridRect {
            first_row: 1,
            last_row: 1,
            first_column: 0,
            last_column: 1,
        };
        assert!(
            merge_rect(&t, rect, &mut || ids.mint()).is_err(),
            "the row-1 rectangle cuts through M"
        );
    }

    #[test]
    fn unmerge_from_any_row_of_a_merged_cell_restores_its_grid_cells() {
        let mut ids = Ids(1_000);
        let t = build(
            &[&[("a", 1, 0), ("M", 2, 1)], &[("b", 1, 0), ("", 2, 2)]],
            &mut Ids(0),
        );
        let out = unmerge(&t, 1, 1, &mut || ids.mint()).unwrap();
        assert_eq!(dump(&out), ["a:1 M:1 :1", "b:1 :1 :1"]);
        assert!(unmerge(&t, 0, 0, &mut || ids.mint()).is_err());
    }

    #[test]
    fn a_row_band_moves_a_merged_cell_whole() {
        let t = vertical(&mut Ids(0));
        assert_eq!(row_bands(&t), [(0, 2), (3, 3)]);
        let (out, moved) = move_row_band(&t, 1, 1).unwrap();
        assert_eq!(moved, (1, 3));
        assert_eq!(dump(&out), ["d:1 e:1", "a:1 M:1R", "b:1 :1C", "c:1 :1C"]);
        assert!(move_row_band(&t, 3, 1).is_err());
        assert!(move_row_band(&t, 3, 0).is_ok());
    }

    #[test]
    fn a_band_drop_snaps_past_a_merged_cell_instead_of_refusing() {
        let bands = [(0, 2), (3, 3), (4, 4)];
        assert_eq!(band_target(&bands, 1, 2), Ok(1));
        assert_eq!(band_target(&bands, 3, 1), Ok(0));
        assert_eq!(band_target(&bands, 4, 3), Ok(3));
        assert!(band_target(&bands, 1, 0).is_err());
        assert!(band_target(&[(0, 1), (2, 4)], 3, 4).is_err());
    }

    #[test]
    fn a_column_band_moves_a_horizontal_merge_whole() {
        let t = build(
            &[
                &[("a", 1, 0), ("M", 2, 0)],
                &[("b", 1, 0), ("c", 1, 0), ("d", 1, 0)],
            ],
            &mut Ids(0),
        );
        assert_eq!(column_bands(&t), [(0, 0), (1, 2)]);
        let (out, moved) = move_column_band(&t, 2, 0).unwrap();
        assert_eq!(moved, (0, 1));
        assert_eq!(dump(&out), ["M:2 a:1", "c:1 d:1 b:1"]);
        assert!(
            move_column_band(&t, 0, 1).is_err(),
            "inside the merged band"
        );
    }
}
