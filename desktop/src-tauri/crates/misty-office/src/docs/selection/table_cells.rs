use std::error::Error;
use std::fmt;

use crate::docs::model::NodeId;
use crate::docs::model::v1::{Table, TableGridMap, TableRow};

#[must_use]
pub fn cell_grid_start(row: &TableRow, cell_index: usize) -> usize {
    row.cells[..cell_index.min(row.cells.len())]
        .iter()
        .map(|cell| span_of(cell.properties.grid_span))
        .sum()
}

fn span_of(grid_span: Option<u32>) -> usize {
    grid_span.unwrap_or(1).max(1) as usize
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    row: usize,
    grid_start: usize,
    span: usize,
    cell: NodeId,
    region: usize,
}

impl Slot {
    const fn grid_end(&self) -> usize {
        self.grid_start + self.span - 1
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Rect {
    first_row: usize,
    last_row: usize,
    first_column: usize,
    last_column: usize,
}

impl Rect {
    fn union(self, other: Self) -> Self {
        Self {
            first_row: self.first_row.min(other.first_row),
            last_row: self.last_row.max(other.last_row),
            first_column: self.first_column.min(other.first_column),
            last_column: self.last_column.max(other.last_column),
        }
    }

    const fn contains(self, other: Self) -> bool {
        self.first_row <= other.first_row
            && self.last_row >= other.last_row
            && self.first_column <= other.first_column
            && self.last_column >= other.last_column
    }
}

type Region = Rect;

struct TableGrid {
    rows: Vec<Vec<Slot>>,
    regions: Vec<Region>,
    columns: usize,
}

impl TableGrid {
    fn build(table: &Table) -> Result<Self, CellSelectionError> {
        if table.rows.is_empty() {
            return Err(CellSelectionError::EmptyTable { table: table.id });
        }
        if let Some(r) = table.rows.iter().position(|row| row.cells.is_empty()) {
            return Err(CellSelectionError::EmptyRow {
                table: table.id,
                row: r,
            });
        }
        let map = TableGridMap::build(table);
        let rows = table
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                map.row(r)
                    .iter()
                    .zip(&row.cells)
                    .map(|(slot, cell)| Slot {
                        row: r,
                        grid_start: slot.first_column,
                        span: slot.span,
                        cell: cell.id,
                        region: slot.region,
                    })
                    .collect()
            })
            .collect();
        let regions = map
            .regions()
            .iter()
            .map(|region| Rect {
                first_row: region.first_row,
                last_row: region.last_row,
                first_column: region.first_column,
                last_column: region.last_column,
            })
            .collect();
        Ok(Self {
            rows,
            regions,
            columns: map.column_count(),
        })
    }

    fn slot_of(&self, cell: NodeId) -> Option<Slot> {
        self.rows
            .iter()
            .flatten()
            .find(|slot| slot.cell == cell)
            .copied()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellMerge {
    pub merged: bool,
    pub grid_column: u32,
    pub first_row: u32,
    pub first_column: u32,
    pub rows: u32,
    pub columns: u32,
}

#[must_use]
pub fn cell_merge(table: &Table, row_index: usize, cell_index: usize) -> Option<CellMerge> {
    let grid = TableGrid::build(table).ok()?;
    let slot = *grid.rows.get(row_index)?.get(cell_index)?;
    let region = grid.regions[slot.region];
    Some(CellMerge {
        merged: region.last_row > region.first_row || region.last_column > region.first_column,
        grid_column: slot.grid_start as u32,
        first_row: region.first_row as u32,
        first_column: region.first_column as u32,
        rows: (region.last_row - region.first_row + 1) as u32,
        columns: (region.last_column - region.first_column + 1) as u32,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableCellSelection {
    table: NodeId,
    anchor: NodeId,
    focus: NodeId,
}

impl TableCellSelection {
    #[must_use]
    pub const fn new(table: NodeId, anchor: NodeId, focus: NodeId) -> Self {
        Self {
            table,
            anchor,
            focus,
        }
    }

    pub fn normalised(&self, table: &Table) -> Result<CellRange, CellSelectionError> {
        if table.id != self.table {
            return Err(CellSelectionError::WrongTable {
                expected: self.table,
                given: table.id,
            });
        }
        let grid = TableGrid::build(table)?;
        let anchor = grid
            .slot_of(self.anchor)
            .ok_or(CellSelectionError::CellNotInTable {
                table: table.id,
                cell: self.anchor,
            })?;
        let focus = grid
            .slot_of(self.focus)
            .ok_or(CellSelectionError::CellNotInTable {
                table: table.id,
                cell: self.focus,
            })?;

        let requested = Rect {
            first_row: anchor.row.min(focus.row),
            last_row: anchor.row.max(focus.row),
            first_column: anchor.grid_start.min(focus.grid_start),
            last_column: anchor.grid_end().max(focus.grid_end()),
        };
        let mut rect = requested;
        let cap = grid.rows.len() + grid.columns + 2;
        let mut passes = 0usize;
        loop {
            passes += 1;
            if passes > cap {
                return Err(CellSelectionError::DidNotConverge { table: table.id });
            }
            let mut grew = false;
            for r in rect.first_row..=rect.last_row {
                for slot in &grid.rows[r] {
                    if slot.grid_start > rect.last_column || slot.grid_end() < rect.first_column {
                        continue;
                    }
                    let region = grid.regions[slot.region];
                    if !rect.contains(region) {
                        rect = rect.union(region);
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }

        let mut cells = Vec::new();
        let mut seen = vec![false; grid.regions.len()];
        for r in rect.first_row..=rect.last_row {
            for slot in &grid.rows[r] {
                if slot.grid_start < rect.first_column || slot.grid_end() > rect.last_column {
                    continue;
                }
                if !seen[slot.region] {
                    seen[slot.region] = true;
                    cells.push(slot.cell);
                }
            }
        }

        Ok(CellRange {
            first_row: rect.first_row,
            last_row: rect.last_row,
            first_column: rect.first_column,
            last_column: rect.last_column,
            expanded: rect != requested,
            passes,
            cells,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellRange {
    first_row: usize,
    last_row: usize,
    first_column: usize,
    last_column: usize,
    expanded: bool,
    passes: usize,
    cells: Vec<NodeId>,
}

impl CellRange {
    #[must_use]
    pub const fn first_row(&self) -> usize {
        self.first_row
    }

    #[must_use]
    pub const fn last_row(&self) -> usize {
        self.last_row
    }

    #[must_use]
    pub const fn first_column(&self) -> usize {
        self.first_column
    }

    #[must_use]
    pub const fn last_column(&self) -> usize {
        self.last_column
    }

    #[must_use]
    pub const fn expanded(&self) -> bool {
        self.expanded
    }

    #[must_use]
    pub const fn row_count(&self) -> usize {
        self.last_row - self.first_row + 1
    }

    #[must_use]
    pub const fn column_count(&self) -> usize {
        self.last_column - self.first_column + 1
    }

    #[must_use]
    pub fn cells(&self) -> &[NodeId] {
        &self.cells
    }

    #[must_use]
    pub fn is_single_cell(&self) -> bool {
        self.cells.len() < 2
    }

    #[must_use]
    pub const fn passes(&self) -> usize {
        self.passes
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellSelectionError {
    WrongTable { expected: NodeId, given: NodeId },
    CellNotInTable { table: NodeId, cell: NodeId },
    EmptyTable { table: NodeId },
    EmptyRow { table: NodeId, row: usize },
    DidNotConverge { table: NodeId },
}

impl fmt::Display for CellSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongTable { expected, given } => write!(
                formatter,
                "cell selection belongs to table {expected}, not {given}"
            ),
            Self::CellNotInTable { table, cell } => {
                write!(formatter, "cell {cell} is not in table {table}")
            }
            Self::EmptyTable { table } => write!(formatter, "table {table} has no rows"),
            Self::EmptyRow { table, row } => {
                write!(formatter, "row {row} of table {table} has no cells")
            }
            Self::DidNotConverge { table } => write!(
                formatter,
                "cell range in table {table} did not reach a stable rectangle"
            ),
        }
    }
}

impl Error for CellSelectionError {}

#[cfg(test)]
mod tests {
    use crate::docs::model::v1::VerticalMerge;
    use crate::docs::model::v1::{
        BlockNode, Paragraph, ParagraphProperties, Table, TableCell, TableCellProperties, TableRow,
    };
    use crate::docs::model::{IdGenerator, NodeId};

    use super::*;

    struct Built {
        table: Table,
        ids: Vec<Vec<NodeId>>,
    }

    fn build(rows: &[Vec<(u32, Option<VerticalMerge>)>]) -> Built {
        build_in(1, rows)
    }

    fn build_in(namespace: u64, rows: &[Vec<(u32, Option<VerticalMerge>)>]) -> Built {
        let mut idgen = IdGenerator::new(namespace);
        let table_id = idgen.next_id().unwrap();
        let mut table_rows = Vec::new();
        let mut ids = Vec::new();
        for spec in rows {
            let mut cells = Vec::new();
            let mut row_ids = Vec::new();
            for (span, vmerge) in spec {
                let cell_id = idgen.next_id().unwrap();
                let para_id = idgen.next_id().unwrap();
                row_ids.push(cell_id);
                cells.push(TableCell {
                    id: cell_id,
                    properties: TableCellProperties {
                        grid_span: (*span > 1).then_some(*span),
                        vertical_merge: *vmerge,
                        ..TableCellProperties::default()
                    },
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: para_id,
                        properties: ParagraphProperties::default().into(),
                        inlines: Vec::new(),
                    })],
                });
            }
            ids.push(row_ids);
            table_rows.push(TableRow {
                id: idgen.next_id().unwrap(),
                properties: Default::default(),
                cells,
            });
        }
        Built {
            table: Table {
                id: table_id,
                grid: Vec::new(),
                grid_change: None,
                properties: Default::default(),
                rows: table_rows,
            },
            ids,
        }
    }

    fn plain(rows: usize, columns: usize) -> Built {
        build(&vec![vec![(1, None); columns]; rows])
    }

    fn range(built: &Built, a: (usize, usize), f: (usize, usize)) -> CellRange {
        TableCellSelection::new(built.table.id, built.ids[a.0][a.1], built.ids[f.0][f.1])
            .normalised(&built.table)
            .unwrap()
    }

    #[test]
    fn cell_grid_start_counts_spans_not_indices() {
        let built = build(&[vec![(1, None), (3, None), (1, None)]]);
        let row = &built.table.rows[0];
        assert_eq!(cell_grid_start(row, 0), 0);
        assert_eq!(cell_grid_start(row, 1), 1);
        assert_eq!(cell_grid_start(row, 2), 4);
        assert_eq!(cell_grid_start(row, 99), 5);
    }

    #[test]
    fn a_dragged_rectangle_on_a_regular_grid_is_exactly_what_was_dragged() {
        let built = plain(4, 5);
        let r = range(&built, (0, 0), (2, 2));
        assert_eq!(
            (
                r.first_row(),
                r.last_row(),
                r.first_column(),
                r.last_column()
            ),
            (0, 2, 0, 2)
        );
        assert_eq!(r.cells().len(), 9);
        assert!(!r.expanded());
        assert_eq!(r.passes(), 1, "a regular grid must settle in one pass");
    }

    #[test]
    fn the_rectangle_is_the_same_whichever_corner_the_drag_started_in() {
        let built = plain(4, 5);
        let forward = range(&built, (0, 1), (2, 3));
        let backward = range(&built, (2, 3), (0, 1));
        assert_eq!(forward, backward);
    }

    #[test]
    fn a_horizontal_merge_at_the_edge_pulls_the_whole_merged_cell_in() {
        let built = build(&[
            vec![(1, None), (1, None), (1, None), (1, None), (1, None)],
            vec![(1, None), (3, None), (1, None)],
        ]);
        let r = range(&built, (0, 2), (1, 0));
        assert!(
            r.expanded(),
            "a clipped merged cell must expand the rectangle"
        );
        assert_eq!(
            (r.first_column(), r.last_column()),
            (0, 3),
            "the span-3 cell starts at grid column 1, so the rectangle must reach 3"
        );
        assert_eq!(r.cells().len(), 6);
    }

    #[test]
    fn a_vertical_merge_at_the_edge_pulls_the_whole_run_in() {
        let built = build(&[
            vec![(1, None), (1, Some(VerticalMerge::Restart)), (1, None)],
            vec![(1, None), (1, Some(VerticalMerge::Continue)), (1, None)],
            vec![(1, None), (1, Some(VerticalMerge::Continue)), (1, None)],
        ]);
        let r = range(&built, (1, 0), (1, 1));
        assert!(r.expanded());
        assert_eq!((r.first_row(), r.last_row()), (0, 2));
        assert_eq!((r.first_column(), r.last_column()), (0, 1));
        assert_eq!(r.cells().len(), 4);
    }

    #[test]
    fn expansion_iterates_to_a_fixed_point_across_a_vertical_and_a_horizontal_merge() {
        let built = build(&[
            vec![
                (1, None),
                (1, None),
                (1, None),
                (1, Some(VerticalMerge::Restart)),
                (1, None),
            ],
            vec![
                (1, None),
                (1, None),
                (1, None),
                (1, Some(VerticalMerge::Continue)),
                (1, None),
            ],
            vec![(1, None), (3, None), (1, None)],
        ]);
        let r = range(&built, (2, 0), (1, 1));
        assert!(r.expanded());
        assert_eq!(
            (
                r.first_row(),
                r.last_row(),
                r.first_column(),
                r.last_column()
            ),
            (0, 2, 0, 3),
            "the fixed point must contain the vertical merge the widened band exposed"
        );
        assert_eq!(
            r.passes(),
            3,
            "two rounds of growth plus the confirming pass; one round loses row 0"
        );
        assert_eq!(r.cells().len(), 9);
    }

    #[test]
    fn a_merged_cell_is_one_entry_however_many_rows_it_spans() {
        let built = build(&[
            vec![(2, Some(VerticalMerge::Restart))],
            vec![(2, Some(VerticalMerge::Continue))],
        ]);
        let r = range(&built, (0, 0), (1, 0));
        assert_eq!(r.cells().len(), 1);
        assert!(r.is_single_cell(), "one merged cell cannot be merged again");
    }

    #[test]
    fn a_single_cell_range_is_reported_as_single() {
        let built = plain(3, 3);
        let r = range(&built, (1, 1), (1, 1));
        assert!(r.is_single_cell());
        assert_eq!(r.cells().len(), 1);
        assert!(!r.expanded());
    }

    #[test]
    fn an_endpoint_outside_the_table_refuses_with_a_reason() {
        let built = plain(2, 2);
        let stranger = NodeId::new(0xdead_beef).unwrap();
        let error = TableCellSelection::new(built.table.id, built.ids[0][0], stranger)
            .normalised(&built.table)
            .unwrap_err();
        assert_eq!(
            error,
            CellSelectionError::CellNotInTable {
                table: built.table.id,
                cell: stranger
            }
        );
        assert!(error.to_string().contains("is not in table"));
    }

    #[test]
    fn the_wrong_table_refuses_rather_than_guessing() {
        let a = plain(2, 2);
        let b = build_in(2, &vec![vec![(1, None); 2]; 2]);
        let error = TableCellSelection::new(a.table.id, a.ids[0][0], a.ids[1][1])
            .normalised(&b.table)
            .unwrap_err();
        assert!(matches!(error, CellSelectionError::WrongTable { .. }));
    }

    #[test]
    fn a_continuation_with_nothing_above_it_degrades_to_an_unmerged_cell() {
        let built = build(&[
            vec![(1, Some(VerticalMerge::Continue)), (1, None)],
            vec![(1, None), (1, None)],
        ]);
        let r = range(&built, (0, 0), (0, 0));
        assert_eq!((r.first_row(), r.last_row()), (0, 0));
        assert_eq!(r.cells().len(), 1);
    }

    #[test]
    fn a_misaligned_continuation_does_not_join_the_cell_above() {
        let built = build(&[
            vec![(2, None), (1, None)],
            vec![(1, None), (1, Some(VerticalMerge::Continue)), (1, None)],
        ]);
        let r = range(&built, (1, 1), (1, 1));
        assert_eq!((r.first_row(), r.last_row()), (1, 1));
        assert!(!r.expanded());
    }
}
