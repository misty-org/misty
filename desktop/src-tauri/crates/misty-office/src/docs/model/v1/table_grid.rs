use std::cell::Cell;

use super::{Table, VerticalMerge};

thread_local! {
    static GRID_CELL_VISITS: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridCell {
    pub row: usize,
    pub cell: usize,
    pub first_column: usize,
    pub span: usize,
    pub region: usize,
    pub continuation: bool,
}

impl GridCell {
    #[must_use]
    pub const fn last_column(&self) -> usize {
        self.first_column + self.span - 1
    }

    #[must_use]
    pub const fn end_column(&self) -> usize {
        self.first_column + self.span
    }

    #[must_use]
    pub const fn covers(&self, column: usize) -> bool {
        self.first_column <= column && column < self.end_column()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridRegion {
    pub first_row: usize,
    pub last_row: usize,
    pub first_column: usize,
    pub last_column: usize,
    pub anchor_cell: usize,
    pub restart: bool,
}

impl GridRegion {
    #[must_use]
    pub const fn row_count(&self) -> usize {
        self.last_row - self.first_row + 1
    }

    #[must_use]
    pub const fn column_count(&self) -> usize {
        self.last_column - self.first_column + 1
    }

    #[must_use]
    pub const fn is_merged(&self) -> bool {
        self.last_row > self.first_row || self.last_column > self.first_column
    }

    #[must_use]
    pub const fn contains(&self, row: usize, column: usize) -> bool {
        self.first_row <= row
            && row <= self.last_row
            && self.first_column <= column
            && column <= self.last_column
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TableGridMap {
    rows: Vec<Vec<GridCell>>,
    skips: Vec<(usize, usize)>,
    regions: Vec<GridRegion>,
    columns: usize,
}

impl TableGridMap {
    #[must_use]
    pub fn build(table: &Table) -> Self {
        let mut rows: Vec<Vec<GridCell>> = Vec::with_capacity(table.rows.len());
        let mut skips = Vec::with_capacity(table.rows.len());
        let mut regions: Vec<GridRegion> = Vec::new();
        let mut columns = table.grid.len();
        let mut above: Vec<GridCell> = Vec::new();
        for (r, row) in table.rows.iter().enumerate() {
            let before = row.properties.grid_before.unwrap_or(0) as usize;
            let after = row.properties.grid_after.unwrap_or(0) as usize;
            skips.push((before, after));
            let mut start = before;
            let mut here = Vec::with_capacity(row.cells.len());
            for (c, cell) in row.cells.iter().enumerate() {
                let span = cell.properties.grid_span.unwrap_or(1).max(1) as usize;
                let continues = cell.properties.vertical_merge == Some(VerticalMerge::Continue);
                let joined = continues
                    .then(|| exact_match(&above, start, span))
                    .flatten()
                    .filter(|above| {
                        let region = &regions[above.region];
                        region.restart && region.last_row + 1 == r
                    });
                let (region, continuation) = if let Some(above) = joined {
                    regions[above.region].last_row = r;
                    (above.region, true)
                } else {
                    regions.push(GridRegion {
                        first_row: r,
                        last_row: r,
                        first_column: start,
                        last_column: start + span - 1,
                        anchor_cell: c,
                        restart: cell.properties.vertical_merge == Some(VerticalMerge::Restart),
                    });
                    (regions.len() - 1, false)
                };
                here.push(GridCell {
                    row: r,
                    cell: c,
                    first_column: start,
                    span,
                    region,
                    continuation,
                });
                start = start.saturating_add(span);
            }
            GRID_CELL_VISITS.with(|visits| {
                visits.set(visits.get().saturating_add(row.cells.len() as u64));
            });
            columns = columns.max(start.saturating_add(after));
            above.clone_from(&here);
            rows.push(here);
        }
        Self {
            rows,
            skips,
            regions,
            columns,
        }
    }

    #[must_use]
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub const fn column_count(&self) -> usize {
        self.columns
    }

    #[must_use]
    pub fn row(&self, row: usize) -> &[GridCell] {
        self.rows.get(row).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn row_skips(&self, row: usize) -> (usize, usize) {
        self.skips.get(row).copied().unwrap_or((0, 0))
    }

    #[must_use]
    pub fn cell(&self, row: usize, cell: usize) -> Option<&GridCell> {
        self.rows.get(row)?.get(cell)
    }

    #[must_use]
    pub fn cell_at(&self, row: usize, column: usize) -> Option<&GridCell> {
        let cells = self.rows.get(row)?;
        let index = cells.partition_point(|cell| cell.end_column() <= column);
        cells.get(index).filter(|cell| cell.covers(column))
    }

    #[must_use]
    pub fn region(&self, region: usize) -> &GridRegion {
        &self.regions[region]
    }

    #[must_use]
    pub fn regions(&self) -> &[GridRegion] {
        &self.regions
    }

    #[must_use]
    pub fn region_of(&self, row: usize, cell: usize) -> Option<&GridRegion> {
        self.cell(row, cell).map(|slot| &self.regions[slot.region])
    }

    #[must_use]
    pub fn anchor_of(&self, row: usize, cell: usize) -> Option<(usize, usize)> {
        self.region_of(row, cell)
            .map(|region| (region.first_row, region.anchor_cell))
    }

    #[must_use]
    pub fn is_regular(&self) -> bool {
        self.columns > 0
            && self.rows.iter().zip(&self.skips).all(|(cells, skips)| {
                *skips == (0, 0) && cells.len() == self.columns && cells.iter().all(|c| c.span == 1)
            })
            && self.regions.iter().all(|region| !region.is_merged())
    }

    #[must_use]
    pub fn step(&self, row: usize, cell: usize, forward: bool) -> Option<(usize, usize)> {
        let here = self.cell(row, cell)?.region;
        let order = self.reading_order();
        let at = order.iter().position(|&region| region == here)?;
        let next = if forward {
            order.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|i| order.get(i))
        }?;
        let region = &self.regions[*next];
        Some((region.first_row, region.anchor_cell))
    }

    fn reading_order(&self) -> Vec<usize> {
        (0..self.regions.len()).collect()
    }

    #[must_use]
    pub fn regions_in_columns(&self, first: usize, last: usize) -> Vec<usize> {
        let mut seen = vec![false; self.regions.len()];
        let mut out = Vec::new();
        for cell in self.rows.iter().flatten() {
            if cell.first_column <= last && cell.last_column() >= first && !seen[cell.region] {
                seen[cell.region] = true;
                out.push(cell.region);
            }
        }
        out.sort_unstable();
        out
    }

    #[must_use]
    pub fn regions_in_rows(&self, first: usize, last: usize) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.regions.len())
            .filter(|&i| {
                let region = &self.regions[i];
                region.first_row <= last && region.last_row >= first
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[must_use]
    pub fn straddles(&self, boundary: usize) -> bool {
        (0..self.rows.len()).any(|row| {
            self.cell_at(row, boundary)
                .is_some_and(|cell| cell.last_column() > boundary)
        })
    }
}

fn exact_match(cells: &[GridCell], start: usize, span: usize) -> Option<GridCell> {
    let index = cells.partition_point(|cell| cell.first_column < start);
    cells
        .get(index)
        .filter(|cell| cell.first_column == start && cell.span == span)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BlockNode, Paragraph, TableCell, TableCellProperties, TableRow, TableRowProperties,
    };

    fn table(rows: &[(usize, &[(u32, u8)])]) -> Table {
        let mut next = 1u64;
        let mut id = || {
            next += 1;
            NodeId::new(u128::from(next)).expect("id")
        };
        Table {
            id: id(),
            grid: Vec::new(),
            grid_change: None,
            properties: Default::default(),
            rows: rows
                .iter()
                .map(|(before, cells)| TableRow {
                    id: id(),
                    properties: TableRowProperties {
                        grid_before: (*before > 0).then_some(*before as u32),
                        ..Default::default()
                    },
                    cells: cells
                        .iter()
                        .map(|(span, v)| TableCell {
                            id: id(),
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
                                id: id(),
                                properties: Default::default(),
                                inlines: Vec::new(),
                            })],
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_regular_table_is_regular_and_its_cell_index_is_its_column() {
        let grid = TableGridMap::build(&table(&[(0, &[(1, 0), (1, 0)]), (0, &[(1, 0), (1, 0)])]));
        assert!(grid.is_regular());
        assert_eq!(grid.column_count(), 2);
        assert_eq!(grid.cell_at(1, 1).map(|c| c.cell), Some(1));
        assert_eq!(grid.regions().len(), 4);
    }

    #[test]
    fn a_span_moves_every_later_cell_right_and_cell_at_finds_the_owner() {
        let grid = TableGridMap::build(&table(&[(0, &[(1, 0), (2, 0), (1, 0)])]));
        assert!(!grid.is_regular());
        assert_eq!(grid.column_count(), 4);
        assert_eq!(grid.cell(0, 2).map(|c| c.first_column), Some(3));
        assert_eq!(grid.cell_at(0, 2).map(|c| c.cell), Some(1));
        assert!(grid.straddles(1));
        assert!(!grid.straddles(0));
        assert!(!grid.straddles(2));
    }

    #[test]
    fn grid_before_offsets_the_row_and_leaves_a_gap_no_cell_owns() {
        let grid = TableGridMap::build(&table(&[
            (0, &[(1, 0), (1, 0), (1, 0)]),
            (1, &[(1, 0), (1, 0)]),
        ]));
        assert_eq!(grid.cell_at(1, 0), None);
        assert_eq!(grid.cell_at(1, 1).map(|c| c.cell), Some(0));
        assert!(!grid.is_regular());
    }

    #[test]
    fn a_continuation_joins_only_an_exact_range_restart_directly_above() {
        let grid = TableGridMap::build(&table(&[
            (0, &[(1, 0), (1, 1), (1, 0), (1, 0)]),
            (0, &[(1, 0), (1, 2), (1, 0), (1, 2)]),
            (0, &[(1, 0), (1, 2), (1, 0), (1, 0)]),
        ]));
        let merged = grid.region_of(2, 1).copied().expect("region");
        assert_eq!((merged.first_row, merged.last_row), (0, 2));
        assert!(grid.cell(2, 1).expect("cell").continuation);
        assert_eq!(grid.anchor_of(2, 1), Some((0, 1)));
        let orphan = grid.region_of(1, 3).copied().expect("region");
        assert!(!orphan.is_merged());
        assert!(!grid.cell(1, 3).expect("cell").continuation);
    }

    #[test]
    fn a_continuation_with_a_different_span_does_not_join() {
        let grid = TableGridMap::build(&table(&[
            (0, &[(2, 1), (1, 0)]),
            (0, &[(1, 2), (1, 0), (1, 0)]),
        ]));
        assert_eq!(grid.region_of(0, 0).expect("region").row_count(), 1);
        assert!(!grid.cell(1, 0).expect("cell").continuation);
    }

    #[test]
    fn tab_order_visits_each_merged_cell_once_at_its_anchor() {
        let grid = TableGridMap::build(&table(&[
            (0, &[(1, 0), (1, 1), (1, 0)]),
            (0, &[(1, 0), (1, 2), (1, 0)]),
        ]));
        let mut at = (0, 0);
        let mut visited = vec![at];
        while let Some(next) = grid.step(at.0, at.1, true) {
            visited.push(next);
            at = next;
        }
        assert_eq!(visited, vec![(0, 0), (0, 1), (0, 2), (1, 0), (1, 2)]);
        assert_eq!(grid.step(1, 1, false), Some((0, 0)));
        assert_eq!(grid.step(1, 2, false), Some((1, 0)));
        assert_eq!(grid.step(1, 0, false), Some((0, 2)));
    }

    #[test]
    fn column_and_row_regions_include_a_merged_cell_once() {
        let grid = TableGridMap::build(&table(&[
            (0, &[(2, 1), (1, 0)]),
            (0, &[(2, 2), (1, 0)]),
            (0, &[(1, 0), (1, 0), (1, 0)]),
        ]));
        assert_eq!(grid.regions_in_columns(1, 1).len(), 2);
        assert_eq!(grid.regions_in_rows(1, 1).len(), 2);
    }

    #[test]
    fn building_is_linear_in_the_cells() {
        let make = |n: usize| {
            let mut rows: Vec<(usize, &[(u32, u8)])> = Vec::new();
            rows.push((0, &[(1, 1), (2, 0)]));
            for _ in 1..n {
                rows.push((0, &[(1, 2), (2, 0)]));
            }
            table(&rows)
        };
        let small = TableGridMap::build(&make(50));
        let large = TableGridMap::build(&make(100));
        assert_eq!(small.regions().len(), 51);
        assert_eq!(large.regions().len(), 101);
        assert_eq!(large.region_of(99, 0).map(|r| r.row_count()), Some(100));
    }
}
