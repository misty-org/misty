use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::formula::Expr;
use crate::sheets::formula::restore_at;
use crate::sheets::formula::stored::{ABSOLUTE, Origin, StoredRef};
use crate::sheets::model::{
    AutoFilter, AxisSizing, CellComment, CellRange, CellRef, CellStore, ChartView,
    ConditionalFormat, DataValidation, DefinedName, GRID_MAX_COL, GRID_MAX_ROW, Hyperlink,
    PivotTable, Sheet, Table, TableColumn, Workbook,
};

use crate::sheets::transaction::{Operation, TxnError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Row,
    Col,
}

impl Axis {
    pub(crate) const fn limit(self) -> u32 {
        match self {
            Axis::Row => GRID_MAX_ROW,
            Axis::Col => GRID_MAX_COL,
        }
    }

    pub(crate) const fn other(self) -> Self {
        match self {
            Axis::Row => Axis::Col,
            Axis::Col => Axis::Row,
        }
    }

    fn coord(self, at: CellRef) -> u32 {
        match self {
            Axis::Row => at.row,
            Axis::Col => at.col,
        }
    }

    fn with_coord(self, at: CellRef, value: u32) -> CellRef {
        match self {
            Axis::Row => CellRef::new(value, at.col),
            Axis::Col => CellRef::new(at.row, value),
        }
    }

    fn ref_coord(self, reference: &StoredRef) -> u32 {
        let raw = match self {
            Axis::Row => reference.row,
            Axis::Col => reference.col,
        };
        u32::try_from(raw).unwrap_or(0)
    }

    fn set_ref_coord(self, reference: &mut StoredRef, value: u32) {
        match self {
            Axis::Row => reference.row = i64::from(value),
            Axis::Col => reference.col = i64::from(value),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum ShiftKind {
    Insert,
    Delete,
    Move { landing: u32 },
}

pub(crate) type Cross = Option<(u32, u32)>;

fn in_cross(cross: Cross, axis: Axis, at: CellRef) -> bool {
    cross.is_none_or(|(c0, c1)| {
        let x = axis.other().coord(at);
        x >= c0 && x <= c1
    })
}

fn range_in_cross(cross: Cross, axis: Axis, range: &CellRange) -> bool {
    cross.is_none_or(|(c0, c1)| {
        let (a, b) = (
            axis.other().coord(range.start),
            axis.other().coord(range.end),
        );
        a.min(b) >= c0 && a.max(b) <= c1
    })
}

fn range_meets_cross(cross: Cross, axis: Axis, range: &CellRange) -> bool {
    cross.is_none_or(|(c0, c1)| {
        let (a, b) = (
            axis.other().coord(range.start),
            axis.other().coord(range.end),
        );
        a.max(b) >= c0 && a.min(b) <= c1
    })
}

pub(crate) fn shift_block(
    workbook: &mut Workbook,
    sheet: usize,
    range: CellRange,
    shift: crate::sheets::transaction::CellShift,
) -> Result<Operation, TxnError> {
    use crate::sheets::transaction::CellShift;
    let (r0, r1) = (
        range.start.row.min(range.end.row),
        range.start.row.max(range.end.row),
    );
    let (c0, c1) = (
        range.start.col.min(range.end.col),
        range.start.col.max(range.end.col),
    );
    if r1 > GRID_MAX_ROW || c1 > GRID_MAX_COL {
        return Err(TxnError::Invariant {
            reason: "the block to shift lies outside the grid".to_owned(),
        });
    }
    let (axis, at, count, cross) = match shift {
        CellShift::Down | CellShift::Up => (Axis::Row, r0, r1 - r0 + 1, (c0, c1)),
        CellShift::Right | CellShift::Left => (Axis::Col, c0, c1 - c0 + 1, (r0, r1)),
    };
    let target = workbook
        .sheets
        .get(sheet)
        .ok_or(TxnError::SheetNotFound { index: sheet })?;
    if let Some(what) = block_splits(target, axis, at, cross) {
        return Err(TxnError::WouldSplit { sheet, what });
    }
    match shift {
        CellShift::Down | CellShift::Right => insert(workbook, sheet, axis, at, count, Some(cross)),
        CellShift::Up | CellShift::Left => delete(workbook, sheet, axis, at, count, Some(cross)),
    }
}

pub(crate) fn block_splits(
    sheet: &Sheet,
    axis: Axis,
    at: u32,
    cross: (u32, u32),
) -> Option<crate::sheets::transaction::SplitKind> {
    use crate::sheets::transaction::SplitKind;
    let cross = Some(cross);
    let cut = |range: &CellRange| {
        range_meets_cross(cross, axis, range)
            && !range_in_cross(cross, axis, range)
            && axis.coord(range.start).max(axis.coord(range.end)) >= at
    };
    if sheet.merges.iter().any(cut) {
        return Some(SplitKind::Merge);
    }
    if sheet.tables.iter().any(|t| cut(&t.range)) {
        return Some(SplitKind::Table);
    }
    let pivot_cut = |p: &PivotTable| {
        let anchor = CellRange::new(p.anchor, p.anchor);
        let output = p.output.unwrap_or(anchor);
        let whole = CellRange::new(
            CellRef::new(
                anchor.start.row.min(output.start.row),
                anchor.start.col.min(output.start.col),
            ),
            CellRef::new(
                anchor.end.row.max(output.end.row),
                anchor.end.col.max(output.end.col),
            ),
        );
        cut(&whole)
    };
    if sheet.pivots.iter().any(pivot_cut) {
        return Some(SplitKind::Pivot);
    }
    None
}

fn opposite_op(
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
    inserting: bool,
) -> Operation {
    let Some((c0, c1)) = cross else {
        return if inserting {
            delete_op(sheet, axis, at, count)
        } else {
            insert_op(sheet, axis, at, count)
        };
    };
    let last = at + count - 1;
    let (range, shift) = match axis {
        Axis::Row => (
            CellRange::new(CellRef::new(at, c0), CellRef::new(last, c1)),
            if inserting {
                crate::sheets::transaction::CellShift::Up
            } else {
                crate::sheets::transaction::CellShift::Down
            },
        ),
        Axis::Col => (
            CellRange::new(CellRef::new(c0, at), CellRef::new(c1, last)),
            if inserting {
                crate::sheets::transaction::CellShift::Left
            } else {
                crate::sheets::transaction::CellShift::Right
            },
        ),
    };
    Operation::ShiftCells {
        sheet,
        range,
        shift,
    }
}

fn shift_metadata_scoped(
    sheet: &mut impl Positional,
    axis: Axis,
    inserting: bool,
    at: u32,
    count: u32,
    cross: Cross,
) {
    match (cross, inserting) {
        (None, true) => shift_metadata_insert(sheet, axis, at, count),
        (None, false) => shift_metadata_delete(sheet, axis, at, count),
        (Some(_), _) => shift_metadata_block(sheet, axis, inserting, at, count, cross),
    }
}

fn shift_alone<T>(
    item: T,
    field: fn(&mut crate::sheets::transaction::SheetMetadata) -> &mut Vec<T>,
    run: &dyn Fn(&mut crate::sheets::transaction::SheetMetadata),
) -> Vec<T> {
    let mut alone = crate::sheets::transaction::SheetMetadata::default();
    field(&mut alone).push(item);
    run(&mut alone);
    std::mem::take(field(&mut alone))
}

fn shift_items_in_band<T>(
    items: &mut Vec<T>,
    inside: impl Fn(&T) -> bool,
    field: fn(&mut crate::sheets::transaction::SheetMetadata) -> &mut Vec<T>,
    run: &dyn Fn(&mut crate::sheets::transaction::SheetMetadata),
) {
    let taken = std::mem::take(items);
    for item in taken {
        if inside(&item) {
            items.extend(shift_alone(item, field, run));
        } else {
            items.push(item);
        }
    }
}

fn shift_metadata_block(
    sheet: &mut impl Positional,
    axis: Axis,
    inserting: bool,
    at: u32,
    count: u32,
    cross: Cross,
) {
    let run = move |m: &mut crate::sheets::transaction::SheetMetadata| {
        if inserting {
            shift_metadata_insert(m, axis, at, count);
        } else {
            shift_metadata_delete(m, axis, at, count);
        }
    };
    let inside = |r: &CellRange| range_in_cross(cross, axis, r);
    shift_items_in_band(sheet.merges_mut(), |r| inside(r), |m| &mut m.merges, &run);
    shift_items_in_band(
        sheet.validations_mut(),
        |v| inside(&v.range),
        |m| &mut m.validations,
        &run,
    );
    shift_items_in_band(
        sheet.conditional_formats_mut(),
        |f| inside(&f.range),
        |m| &mut m.conditional_formats,
        &run,
    );
    shift_items_in_band(
        sheet.hyperlinks_mut(),
        |l| inside(&l.range),
        |m| &mut m.hyperlinks,
        &run,
    );
    shift_items_in_band(
        sheet.comments_mut(),
        |c| in_cross(cross, axis, c.at),
        |m| &mut m.comments,
        &run,
    );
    shift_items_in_band(
        sheet.charts_mut(),
        |c| inside(&c.anchor),
        |m| &mut m.charts,
        &run,
    );
    shift_items_in_band(
        sheet.tables_mut(),
        |t| inside(&t.range),
        |m| &mut m.tables,
        &run,
    );
    shift_items_in_band(
        sheet.pivots_mut(),
        |p| in_cross(cross, axis, p.anchor) && p.output.as_ref().is_none_or(inside),
        |m| &mut m.pivots,
        &run,
    );
    let filter = sheet.auto_filter_mut();
    if let Some(current) = filter.take() {
        if inside(&current.range) {
            let mut alone = crate::sheets::transaction::SheetMetadata {
                auto_filter: Some(current),
                ..Default::default()
            };
            run(&mut alone);
            *filter = alone.auto_filter;
        } else {
            *filter = Some(current);
        }
    }
}

pub(crate) fn insert(
    workbook: &mut Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
) -> Result<Operation, TxnError> {
    let target = sheet_name(workbook, sheet)?;
    if let Some(occupied) = edge_loss(&workbook.sheets[sheet], axis, at, count, cross) {
        return Err(TxnError::OffGrid {
            sheet,
            axis,
            occupied,
        });
    }
    let metadata_before =
        crate::sheets::transaction::SheetMetadata::capture(&workbook.sheets[sheet]);
    let names_before = workbook.defined_names.clone();
    let mut others = sheets_sourcing(workbook, sheet);
    others.extend(sheets_charting(workbook, &target));
    others.retain(|other| *other != sheet);
    others.sort_unstable();
    others.dedup();
    let others_before: Vec<Operation> = others
        .into_iter()
        .map(|other| snapshot_metadata(workbook, other))
        .collect();

    let shift = Shift {
        axis,
        kind: ShiftKind::Insert,
        at,
        count,
        cross,
    };
    shift_cells_insert(workbook, sheet, axis, at, count, cross);
    shift_metadata_scoped(&mut workbook.sheets[sheet], axis, true, at, count, cross);
    let clipped_formulas = rewrite_all_formulas(workbook, &target, shift);
    let names_clipped = rewrite_defined_names(workbook, &target, shift);
    let sources_clipped = shift_drawings_and_pivot_sources(workbook, sheet, shift);
    let series_clipped = rewrite_chart_series(workbook, &target, shift);

    let mut probe = crate::sheets::transaction::SheetMetadata::capture(&workbook.sheets[sheet]);
    shift_metadata_scoped(&mut probe, axis, false, at, count, cross);
    let metadata_clipped = probe != metadata_before;

    let delete = opposite_op(sheet, axis, at, count, cross, true);
    if !metadata_clipped
        && !names_clipped
        && !sources_clipped
        && !series_clipped
        && clipped_formulas.is_empty()
    {
        return Ok(delete);
    }
    let mut ops = vec![delete];
    if metadata_clipped {
        ops.push(Operation::set_sheet_metadata(sheet, metadata_before));
    }
    if sources_clipped || series_clipped {
        ops.extend(others_before);
    }
    if names_clipped {
        ops.push(Operation::SetDefinedNames(names_before));
    }
    for (home, now, original) in clipped_formulas {
        let was = if home == sheet
            && axis.coord(now) >= at.saturating_add(count)
            && in_cross(cross, axis, now)
        {
            axis.with_coord(now, axis.coord(now) - count)
        } else {
            now
        };
        let Some(mut cell) = workbook.sheets[home].cells.get(now).cloned() else {
            continue;
        };
        let expr = restore_at(
            &original,
            Origin::at(now.row, now.col),
            Origin::at(was.row, was.col),
        );
        cell.formula = Some(workbook.store_formula(expr));
        ops.push(Operation::SetCell {
            sheet: home,
            at: was,
            cell: Some(cell),
        });
    }
    Ok(Operation::Batch(ops))
}

pub(crate) fn edge_loss(
    sheet: &Sheet,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
) -> Option<CellRef> {
    let limit = axis.limit();
    let first_lost = (limit + 1).saturating_sub(count).max(at);
    if count == 0 || first_lost > limit {
        return None;
    }
    let mut found: Option<CellRef> = None;
    let mut note = |cell: CellRef| {
        if found.is_none_or(|best| (cell.row, cell.col) < (best.row, best.col)) {
            found = Some(cell);
        }
    };
    let lo = |range: &CellRange| axis.coord(range.start).min(axis.coord(range.end));
    let hi = |range: &CellRange| axis.coord(range.start).max(axis.coord(range.end));
    let lost_corner = |range: &CellRange| axis.with_coord(range.start, lo(range).max(first_lost));

    for (addr, cell) in sheet.cells.iter() {
        if axis.coord(addr) >= first_lost && in_cross(cross, axis, addr) && !cell.is_blank() {
            note(addr);
        }
    }
    let solid = sheet
        .merges
        .iter()
        .chain(sheet.tables.iter().map(|t| &t.range))
        .chain(sheet.hyperlinks.iter().map(|h| &h.range))
        .chain(sheet.charts.iter().map(|c| &c.anchor))
        .chain(sheet.images.iter().map(|i| &i.anchor))
        .chain(sheet.pivots.iter().filter_map(|p| p.output.as_ref()));
    for range in solid {
        if hi(range) >= first_lost && range_in_cross(cross, axis, range) {
            note(lost_corner(range));
        }
    }
    for comment in &sheet.comments {
        if axis.coord(comment.at) >= first_lost && in_cross(cross, axis, comment.at) {
            note(comment.at);
        }
    }
    for pivot in &sheet.pivots {
        if axis.coord(pivot.anchor) >= first_lost && in_cross(cross, axis, pivot.anchor) {
            note(pivot.anchor);
        }
    }
    let rules = sheet
        .validations
        .iter()
        .map(|v| &v.range)
        .chain(sheet.conditional_formats.iter().map(|f| &f.range))
        .chain(sheet.auto_filter.iter().map(|f| &f.range));
    for range in rules {
        if lo(range) >= first_lost && range_in_cross(cross, axis, range) {
            note(lost_corner(range));
        }
    }
    found
}

pub(crate) fn delete(
    workbook: &mut Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
) -> Result<Operation, TxnError> {
    let target = sheet_name(workbook, sheet)?;
    let restores = snapshot_for_delete(workbook, sheet, axis, at, cross);
    let names_restore = Some(Operation::SetDefinedNames(workbook.defined_names.clone()));
    let metadata_restore = snapshot_metadata(workbook, sheet);
    let mut others = sheets_sourcing(workbook, sheet);
    others.extend(
        sheets_charting(workbook, &target)
            .into_iter()
            .filter(|other| *other != sheet),
    );
    others.sort_unstable();
    others.dedup();
    let sourcing_restores: Vec<Operation> = others
        .into_iter()
        .map(|other| snapshot_metadata(workbook, other))
        .collect();
    let shift = Shift {
        axis,
        kind: ShiftKind::Delete,
        at,
        count,
        cross,
    };
    shift_cells_delete(workbook, sheet, axis, at, count, cross);
    shift_metadata_scoped(&mut workbook.sheets[sheet], axis, false, at, count, cross);
    rewrite_all_formulas(workbook, &target, shift);
    rewrite_defined_names(workbook, &target, shift);
    shift_drawings_and_pivot_sources(workbook, sheet, shift);
    rewrite_chart_series(workbook, &target, shift);

    let mut ops = Vec::with_capacity(restores.len() + sourcing_restores.len() + 2);
    ops.push(opposite_op(sheet, axis, at, count, cross, false));
    ops.push(metadata_restore);
    ops.extend(names_restore);
    ops.extend(sourcing_restores);
    ops.extend(restores);
    Ok(Operation::Batch(ops))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineMove {
    at: u32,
    count: u32,
    landing: u32,
}

impl LineMove {
    pub(crate) fn plan(at: u32, count: u32, before: u32) -> Option<Self> {
        if count == 0 {
            return None;
        }
        let end = at.saturating_add(count);
        if before > at && before < end {
            return None;
        }
        let landing = if before <= at { before } else { before - count };
        (landing != at).then_some(Self { at, count, landing })
    }

    fn inside(self, x: u32) -> bool {
        x >= self.at && x < self.at.saturating_add(self.count)
    }

    fn map(self, x: u32) -> u32 {
        if self.inside(x) {
            return (x - self.at).saturating_add(self.landing);
        }
        let removed = if x < self.at {
            x
        } else {
            x.saturating_sub(self.count)
        };
        if removed >= self.landing {
            removed.saturating_add(self.count)
        } else {
            removed
        }
    }

    fn inverse(self) -> (u32, u32, u32) {
        let before = if self.landing < self.at {
            self.at.saturating_add(self.count)
        } else {
            self.at
        };
        (self.landing, self.count, before)
    }
}

fn move_image_bounds(lo: u32, hi: u32, mv: LineMove) -> (u32, u32) {
    let band_end = mv.at.saturating_add(mv.count);
    let pieces = [
        (lo < mv.at).then(|| (lo, hi.min(mv.at.saturating_sub(1)))),
        (hi >= mv.at && lo < band_end).then(|| (lo.max(mv.at), hi.min(band_end - 1))),
        (hi >= band_end).then(|| (lo.max(band_end), hi)),
    ];
    let mut bounds: Option<(u32, u32)> = None;
    for (a, b) in pieces.into_iter().flatten() {
        let (ia, ib) = (mv.map(a), mv.map(b));
        let (piece_lo, piece_hi) = (ia.min(ib), ia.max(ib));
        bounds = Some(match bounds {
            None => (piece_lo, piece_hi),
            Some((l, h)) => (l.min(piece_lo), h.max(piece_hi)),
        });
    }
    bounds.unwrap_or((mv.map(lo), mv.map(hi)))
}

fn map_span_move(lo: u32, hi: u32, mv: LineMove) -> (u32, u32) {
    let (image_lo, image_hi) = move_image_bounds(lo, hi, mv);
    if image_hi - image_lo == hi - lo {
        return (image_lo, image_hi);
    }
    let (removed_lo, removed_hi) =
        map_range_delete(lo, hi, mv.at, mv.count).unwrap_or((mv.map(lo), mv.map(hi)));
    let reinsert = |v: u32| {
        if v >= mv.landing {
            v.saturating_add(mv.count)
        } else {
            v
        }
    };
    (reinsert(removed_lo), reinsert(removed_hi))
}

fn move_op(sheet: usize, axis: Axis, at: u32, count: u32, before: u32) -> Operation {
    match axis {
        Axis::Row => Operation::MoveRows {
            sheet,
            at,
            count,
            before,
        },
        Axis::Col => Operation::MoveColumns {
            sheet,
            at,
            count,
            before,
        },
    }
}

pub(crate) fn move_lines(
    workbook: &mut Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    before: u32,
) -> Result<Operation, TxnError> {
    let target = sheet_name(workbook, sheet)?;
    let Some(mv) = LineMove::plan(at, count, before) else {
        return Ok(Operation::Batch(Vec::new()));
    };

    let restores = snapshot_formula_cells(workbook);
    let metadata_restore = snapshot_metadata(workbook, sheet);
    let names_restore = Operation::SetDefinedNames(workbook.defined_names.clone());

    move_cells(workbook, sheet, axis, mv);
    move_metadata(&mut workbook.sheets[sheet], axis, mv);
    let kind = ShiftKind::Move {
        landing: mv.landing,
    };
    let shift = Shift {
        axis,
        kind,
        at: mv.at,
        count: mv.count,
        cross: None,
    };
    rewrite_all_formulas(workbook, &target, shift);
    rewrite_defined_names(workbook, &target, shift);
    shift_drawings_and_pivot_sources(workbook, sheet, shift);
    rewrite_chart_series(workbook, &target, shift);

    let (inv_at, inv_count, inv_before) = mv.inverse();
    let mut ops = Vec::with_capacity(restores.len() + 3);
    ops.push(move_op(sheet, axis, inv_at, inv_count, inv_before));
    ops.push(metadata_restore);
    ops.push(names_restore);
    ops.extend(restores);
    Ok(Operation::Batch(ops))
}

fn snapshot_formula_cells(workbook: &Workbook) -> Vec<Operation> {
    let mut restores = Vec::new();
    for (idx, s) in workbook.sheets.iter().enumerate() {
        for (addr, cell) in s.cells.iter() {
            if cell.formula.is_some() {
                restores.push(Operation::SetCell {
                    sheet: idx,
                    at: addr,
                    cell: Some(cell.clone()),
                });
            }
        }
    }
    restores
}

fn move_cells(workbook: &mut Workbook, sheet: usize, axis: Axis, mv: LineMove) {
    let destination = |addr: CellRef| axis.with_coord(addr, mv.map(axis.coord(addr)));
    let moves: Vec<(CellRef, CellRef)> = workbook.sheets[sheet]
        .cells
        .iter()
        .map(|(addr, _)| (addr, destination(addr)))
        .collect();
    let restored = restore_moved_formulas(workbook, sheet, &moves);

    let store = &mut workbook.sheets[sheet].cells;
    let old = std::mem::take(store);
    let mut rebuilt = CellStore::new();
    for (addr, cell) in old.iter() {
        let mut cell = cell.clone();
        if let Some(handle) = restored.get(&addr) {
            cell.formula = Some(*handle);
        }
        rebuilt.set(destination(addr), cell);
    }
    *store = rebuilt;
}

pub(crate) fn move_metadata(sheet: &mut impl Positional, axis: Axis, mv: LineMove) {
    let move_range = |range: &mut CellRange| {
        let (lo, hi) = map_span_move(axis.coord(range.start), axis.coord(range.end), mv);
        range.start = axis.with_coord(range.start, lo);
        range.end = axis.with_coord(range.end, hi);
    };
    for merge in sheet.merges_mut().iter_mut() {
        move_range(merge);
    }
    for validation in sheet.validations_mut() {
        move_range(&mut validation.range);
    }
    for format in sheet.conditional_formats_mut() {
        move_range(&mut format.range);
    }
    for link in sheet.hyperlinks_mut() {
        move_range(&mut link.range);
    }
    for comment in sheet.comments_mut() {
        comment.at = axis.with_coord(comment.at, mv.map(axis.coord(comment.at)));
    }
    if let Some(filter) = sheet.auto_filter_mut() {
        move_range(&mut filter.range);
    }
    for chart in sheet.charts_mut().iter_mut() {
        move_range(&mut chart.anchor);
    }
    for pivot in sheet.pivots_mut().iter_mut() {
        pivot.anchor = axis.with_coord(pivot.anchor, mv.map(axis.coord(pivot.anchor)));
        if let Some(output) = pivot.output.as_mut() {
            move_range(output);
        }
    }
    for table in sheet.tables_mut().iter_mut() {
        let start = axis.coord(table.range.start);
        let end = axis.coord(table.range.end);
        move_range(&mut table.range);
        if let Some(filter) = table.auto_filter.as_mut() {
            move_range(&mut filter.range);
        }
        if axis == Axis::Col {
            let width = (end - start + 1) as usize;
            let new_start = axis.coord(table.range.start);
            let new_end = axis.coord(table.range.end);
            if table.columns.len() == width && (new_end - new_start + 1) as usize == width {
                let mut slots: Vec<Option<TableColumn>> = vec![None; width];
                let placed = (start..=end).enumerate().all(|(i, old_col)| {
                    let image = mv.map(old_col);
                    if image < new_start || image > new_end {
                        return false;
                    }
                    let slot = &mut slots[(image - new_start) as usize];
                    if slot.is_some() {
                        return false;
                    }
                    *slot = Some(table.columns[i].clone());
                    true
                });
                if placed && slots.iter().all(Option::is_some) {
                    table.columns = slots.into_iter().flatten().collect();
                }
            }
        }
    }
    if axis == Axis::Row {
        reindex_set(sheet.filter_hidden_mut(), |k| Some(mv.map(k)));
    }
    let (sizing, hidden, _frozen, outline, collapsed) = sheet.axis_mut(axis);
    reindex_map(&mut sizing.sizes, |k| Some(mv.map(k)));
    reindex_set(hidden, |k| Some(mv.map(k)));
    reindex_map(outline, |k| Some(mv.map(k)));
    reindex_set(collapsed, |k| Some(mv.map(k)));
}

fn sheet_name(workbook: &Workbook, sheet: usize) -> Result<String, TxnError> {
    workbook
        .sheets
        .get(sheet)
        .map(|s| s.name.clone())
        .ok_or(TxnError::SheetNotFound { index: sheet })
}

fn insert_op(sheet: usize, axis: Axis, at: u32, count: u32) -> Operation {
    match axis {
        Axis::Row => Operation::InsertRows { sheet, at, count },
        Axis::Col => Operation::InsertColumns { sheet, at, count },
    }
}

fn delete_op(sheet: usize, axis: Axis, at: u32, count: u32) -> Operation {
    match axis {
        Axis::Row => Operation::DeleteRows { sheet, at, count },
        Axis::Col => Operation::DeleteColumns { sheet, at, count },
    }
}

fn restore_moved_formulas(
    workbook: &mut Workbook,
    sheet: usize,
    moves: &[(CellRef, CellRef)],
) -> BTreeMap<CellRef, crate::sheets::model::FormulaHandle> {
    let planned: Vec<(CellRef, Expr)> = moves
        .iter()
        .filter(|(from, to)| from != to)
        .filter_map(|(from, to)| {
            let handle = workbook.sheets[sheet].cells.get(*from)?.formula?;
            let expr = workbook.formula(handle)?;
            Some((
                *from,
                restore_at(
                    expr,
                    Origin::at(from.row, from.col),
                    Origin::at(to.row, to.col),
                ),
            ))
        })
        .collect();

    planned
        .into_iter()
        .map(|(from, expr)| (from, workbook.store_formula(expr)))
        .collect()
}

fn shift_cells_insert(
    workbook: &mut Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
) {
    let destination = |addr: CellRef| {
        let coord = axis.coord(addr);
        if coord >= at && in_cross(cross, axis, addr) {
            axis.with_coord(addr, coord.saturating_add(count))
        } else {
            addr
        }
    };
    let moves: Vec<(CellRef, CellRef)> = workbook.sheets[sheet]
        .cells
        .iter()
        .map(|(addr, _)| (addr, destination(addr)))
        .collect();
    let restored = restore_moved_formulas(workbook, sheet, &moves);

    let store = &mut workbook.sheets[sheet].cells;
    let old = std::mem::take(store);
    let mut rebuilt = CellStore::new();
    for (addr, cell) in old.iter() {
        let to = destination(addr);
        if axis.coord(to) > axis.limit() {
            continue;
        }
        let mut cell = cell.clone();
        if let Some(handle) = restored.get(&addr) {
            cell.formula = Some(*handle);
        }
        rebuilt.set(to, cell);
    }
    *store = rebuilt;
}

fn shift_cells_delete(
    workbook: &mut Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    count: u32,
    cross: Cross,
) {
    let end = at.saturating_add(count);
    let moves: Vec<(CellRef, CellRef)> = workbook.sheets[sheet]
        .cells
        .iter()
        .filter(|(addr, _)| axis.coord(*addr) >= end && in_cross(cross, axis, *addr))
        .map(|(addr, _)| (addr, axis.with_coord(addr, axis.coord(addr) - count)))
        .collect();
    let restored = restore_moved_formulas(workbook, sheet, &moves);

    let store = &mut workbook.sheets[sheet].cells;
    let old = std::mem::take(store);
    let mut rebuilt = CellStore::new();
    for (addr, cell) in old.iter() {
        let coord = axis.coord(addr);
        if coord < at || !in_cross(cross, axis, addr) {
            rebuilt.set(addr, cell.clone());
        } else if coord >= end {
            let mut cell = cell.clone();
            if let Some(handle) = restored.get(&addr) {
                cell.formula = Some(*handle);
            }
            rebuilt.set(axis.with_coord(addr, coord - count), cell);
        }
    }
    *store = rebuilt;
}

pub(crate) fn snapshot_metadata(workbook: &Workbook, sheet: usize) -> Operation {
    Operation::set_sheet_metadata(
        sheet,
        crate::sheets::transaction::SheetMetadata::capture(&workbook.sheets[sheet]),
    )
}

pub(crate) trait Positional {
    fn merges_mut(&mut self) -> &mut Vec<CellRange>;
    fn tables_mut(&mut self) -> &mut Vec<Table>;
    fn auto_filter_mut(&mut self) -> &mut Option<AutoFilter>;
    fn filter_hidden_mut(&mut self) -> &mut BTreeSet<u32>;
    fn validations_mut(&mut self) -> &mut Vec<DataValidation>;
    fn conditional_formats_mut(&mut self) -> &mut Vec<ConditionalFormat>;
    fn comments_mut(&mut self) -> &mut Vec<CellComment>;
    fn hyperlinks_mut(&mut self) -> &mut Vec<Hyperlink>;
    fn charts_mut(&mut self) -> &mut Vec<ChartView>;
    fn pivots_mut(&mut self) -> &mut Vec<PivotTable>;
    fn axis_mut(
        &mut self,
        axis: Axis,
    ) -> (
        &mut AxisSizing,
        &mut BTreeSet<u32>,
        &mut u32,
        &mut BTreeMap<u32, u8>,
        &mut BTreeSet<u32>,
    );
}

macro_rules! impl_positional {
    ($t:ty) => {
        impl Positional for $t {
            fn merges_mut(&mut self) -> &mut Vec<CellRange> {
                &mut self.merges
            }
            fn tables_mut(&mut self) -> &mut Vec<Table> {
                &mut self.tables
            }
            fn auto_filter_mut(&mut self) -> &mut Option<AutoFilter> {
                &mut self.auto_filter
            }
            fn filter_hidden_mut(&mut self) -> &mut BTreeSet<u32> {
                &mut self.filter_hidden
            }
            fn validations_mut(&mut self) -> &mut Vec<DataValidation> {
                &mut self.validations
            }
            fn conditional_formats_mut(&mut self) -> &mut Vec<ConditionalFormat> {
                &mut self.conditional_formats
            }
            fn comments_mut(&mut self) -> &mut Vec<CellComment> {
                &mut self.comments
            }
            fn hyperlinks_mut(&mut self) -> &mut Vec<Hyperlink> {
                &mut self.hyperlinks
            }
            fn charts_mut(&mut self) -> &mut Vec<ChartView> {
                &mut self.charts
            }
            fn pivots_mut(&mut self) -> &mut Vec<PivotTable> {
                &mut self.pivots
            }
            fn axis_mut(
                &mut self,
                axis: Axis,
            ) -> (
                &mut AxisSizing,
                &mut BTreeSet<u32>,
                &mut u32,
                &mut BTreeMap<u32, u8>,
                &mut BTreeSet<u32>,
            ) {
                match axis {
                    Axis::Row => (
                        &mut self.rows,
                        &mut self.hidden_rows,
                        &mut self.view.frozen_rows,
                        &mut self.row_outline_levels,
                        &mut self.collapsed_rows,
                    ),
                    Axis::Col => (
                        &mut self.columns,
                        &mut self.hidden_cols,
                        &mut self.view.frozen_cols,
                        &mut self.col_outline_levels,
                        &mut self.collapsed_cols,
                    ),
                }
            }
        }
    };
}

impl_positional!(Sheet);
impl_positional!(crate::sheets::transaction::SheetMetadata);

fn insert_coord(axis: Axis, cell: &mut CellRef, at: u32, count: u32) {
    let coord = axis.coord(*cell);
    if coord >= at {
        *cell = axis.with_coord(*cell, coord.saturating_add(count).min(axis.limit()));
    }
}

pub(crate) fn shift_metadata_insert(sheet: &mut impl Positional, axis: Axis, at: u32, count: u32) {
    for merge in sheet.merges_mut().iter_mut() {
        insert_coord(axis, &mut merge.start, at, count);
        insert_coord(axis, &mut merge.end, at, count);
    }
    for validation in sheet.validations_mut() {
        insert_coord(axis, &mut validation.range.start, at, count);
        insert_coord(axis, &mut validation.range.end, at, count);
    }
    for format in sheet.conditional_formats_mut() {
        insert_coord(axis, &mut format.range.start, at, count);
        insert_coord(axis, &mut format.range.end, at, count);
    }
    for link in sheet.hyperlinks_mut() {
        insert_coord(axis, &mut link.range.start, at, count);
        insert_coord(axis, &mut link.range.end, at, count);
    }
    for comment in sheet.comments_mut() {
        insert_coord(axis, &mut comment.at, at, count);
    }
    if let Some(filter) = sheet.auto_filter_mut() {
        insert_coord(axis, &mut filter.range.start, at, count);
        insert_coord(axis, &mut filter.range.end, at, count);
    }
    if axis == Axis::Row {
        reindex_set(sheet.filter_hidden_mut(), |k| {
            let moved = if k >= at { k.saturating_add(count) } else { k };
            (moved <= GRID_MAX_ROW).then_some(moved)
        });
    }
    for chart in sheet.charts_mut().iter_mut() {
        insert_coord(axis, &mut chart.anchor.start, at, count);
        insert_coord(axis, &mut chart.anchor.end, at, count);
    }
    for pivot in sheet.pivots_mut().iter_mut() {
        insert_coord(axis, &mut pivot.anchor, at, count);
        if let Some(output) = pivot.output.as_mut() {
            insert_coord(axis, &mut output.start, at, count);
            insert_coord(axis, &mut output.end, at, count);
        }
    }
    for table in sheet.tables_mut().iter_mut() {
        let start = axis.coord(table.range.start);
        let end_before = axis.coord(table.range.end);
        insert_coord(axis, &mut table.range.start, at, count);
        insert_coord(axis, &mut table.range.end, at, count);
        if let Some(filter) = table.auto_filter.as_mut() {
            insert_coord(axis, &mut filter.range.start, at, count);
            insert_coord(axis, &mut filter.range.end, at, count);
        }
        if axis == Axis::Col && at > start && at <= end_before {
            let offset = (at - start) as usize;
            let first_id = table.columns.iter().map(|c| c.id).max().unwrap_or(0) + 1;
            for (i, id) in (first_id..).take(count as usize).enumerate() {
                let name = unused_column_name(&table.columns);
                table.columns.insert(
                    offset + i,
                    TableColumn {
                        id,
                        name,
                        totals_row_function: None,
                        totals_row_label: None,
                        calculated_column_formula: None,
                        totals_row_formula: None,
                    },
                );
            }
        }
    }
    let (sizing, hidden, frozen, outline, collapsed) = sheet.axis_mut(axis);
    let limit = axis.limit();
    let shift = |k: u32| {
        let moved = if k >= at { k.saturating_add(count) } else { k };
        (moved <= limit).then_some(moved)
    };
    reindex_map(&mut sizing.sizes, shift);
    reindex_set(hidden, shift);
    reindex_map(outline, shift);
    reindex_set(collapsed, shift);
    if at < *frozen {
        *frozen = frozen.saturating_add(count).min(limit);
    }
}

pub(crate) fn shift_metadata_delete(sheet: &mut impl Positional, axis: Axis, at: u32, count: u32) {
    sheet.merges_mut().retain_mut(|merge| {
        let lo = axis.coord(merge.start);
        let hi = axis.coord(merge.end);
        match map_range_delete(lo, hi, at, count) {
            None => false,
            Some((new_lo, new_hi)) => {
                merge.start = axis.with_coord(merge.start, new_lo);
                merge.end = axis.with_coord(merge.end, new_hi);
                true
            }
        }
    });
    let clamp_range = |range: &mut crate::sheets::model::CellRange| {
        let lo = axis.coord(range.start);
        let hi = axis.coord(range.end);
        match map_range_delete(lo, hi, at, count) {
            None => false,
            Some((new_lo, new_hi)) => {
                range.start = axis.with_coord(range.start, new_lo);
                range.end = axis.with_coord(range.end, new_hi);
                true
            }
        }
    };
    sheet
        .validations_mut()
        .retain_mut(|v| clamp_range(&mut v.range));
    sheet
        .conditional_formats_mut()
        .retain_mut(|f| clamp_range(&mut f.range));
    sheet
        .hyperlinks_mut()
        .retain_mut(|l| clamp_range(&mut l.range));
    let band_end = at.saturating_add(count);
    sheet.comments_mut().retain_mut(|comment| {
        let coord = axis.coord(comment.at);
        if coord >= at && coord < band_end {
            return false;
        }
        if coord >= band_end {
            comment.at = axis.with_coord(comment.at, coord - count);
        }
        true
    });

    let end = at.saturating_add(count);
    if let Some(filter) = sheet.auto_filter_mut() {
        let lo = axis.coord(filter.range.start);
        let hi = axis.coord(filter.range.end);
        match map_range_delete(lo, hi, at, count) {
            Some((new_lo, new_hi)) => {
                filter.range.start = axis.with_coord(filter.range.start, new_lo);
                filter.range.end = axis.with_coord(filter.range.end, new_hi);
            }
            None => *sheet.auto_filter_mut() = None,
        }
    }
    let clamp = |range: &mut CellRange| -> bool {
        let lo = axis.coord(range.start);
        let hi = axis.coord(range.end);
        match map_range_delete(lo, hi, at, count) {
            None => false,
            Some((new_lo, new_hi)) => {
                range.start = axis.with_coord(range.start, new_lo);
                range.end = axis.with_coord(range.end, new_hi);
                true
            }
        }
    };
    sheet
        .charts_mut()
        .retain_mut(|chart| clamp(&mut chart.anchor));
    for pivot in sheet.pivots_mut().iter_mut() {
        let coord = axis.coord(pivot.anchor);
        if coord >= end {
            pivot.anchor = axis.with_coord(pivot.anchor, coord - count);
        } else if coord >= at {
            pivot.anchor = axis.with_coord(pivot.anchor, at);
        }
        if let Some(output) = pivot.output.as_mut()
            && !clamp(output)
        {
            pivot.output = None;
        }
    }
    sheet.tables_mut().retain_mut(|table| {
        let start = axis.coord(table.range.start);
        let end_before = axis.coord(table.range.end);
        let Some((new_lo, new_hi)) = map_range_delete(start, end_before, at, count) else {
            return false;
        };
        table.range.start = axis.with_coord(table.range.start, new_lo);
        table.range.end = axis.with_coord(table.range.end, new_hi);
        if let Some(filter) = table.auto_filter.as_mut() {
            let lo = axis.coord(filter.range.start);
            let hi = axis.coord(filter.range.end);
            match map_range_delete(lo, hi, at, count) {
                Some((lo, hi)) => {
                    filter.range.start = axis.with_coord(filter.range.start, lo);
                    filter.range.end = axis.with_coord(filter.range.end, hi);
                }
                None => table.auto_filter = None,
            }
        }
        if axis == Axis::Col {
            let mut column = start;
            table.columns.retain(|_| {
                let keep = !(column >= at && column < end);
                column += 1;
                keep
            });
        }
        true
    });
    if axis == Axis::Row {
        reindex_set(sheet.filter_hidden_mut(), |k| {
            map_index_delete(k, at, end, count)
        });
    }
    let (sizing, hidden, frozen, outline, collapsed) = sheet.axis_mut(axis);
    let shift = |k: u32| map_index_delete(k, at, end, count);
    reindex_map(&mut sizing.sizes, shift);
    reindex_set(hidden, shift);
    reindex_map(outline, shift);
    reindex_set(collapsed, shift);
    if at < *frozen {
        let removed = end.min(*frozen).saturating_sub(at);
        *frozen = frozen.saturating_sub(removed);
    }
}

fn unused_column_name(existing: &[TableColumn]) -> String {
    let mut n = existing.len() + 1;
    loop {
        let candidate = format!("Column{n}");
        if !existing.iter().any(|c| c.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn map_index_delete(index: u32, at: u32, end: u32, count: u32) -> Option<u32> {
    if index < at {
        Some(index)
    } else if index >= end {
        Some(index - count)
    } else {
        None
    }
}

fn reindex_map<V>(map: &mut BTreeMap<u32, V>, remap: impl Fn(u32) -> Option<u32>) {
    let taken = std::mem::take(map);
    for (key, value) in taken {
        if let Some(new_key) = remap(key) {
            map.insert(new_key, value);
        }
    }
}

fn reindex_set(set: &mut BTreeSet<u32>, remap: impl Fn(u32) -> Option<u32>) {
    let taken = std::mem::take(set);
    for key in taken {
        if let Some(new_key) = remap(key) {
            set.insert(new_key);
        }
    }
}

fn snapshot_for_delete(
    workbook: &Workbook,
    sheet: usize,
    axis: Axis,
    at: u32,
    cross: Cross,
) -> Vec<Operation> {
    let mut restores = Vec::new();
    for (idx, s) in workbook.sheets.iter().enumerate() {
        for (addr, cell) in s.cells.iter() {
            let touched = if idx == sheet {
                (axis.coord(addr) >= at && in_cross(cross, axis, addr)) || cell.formula.is_some()
            } else {
                cell.formula.is_some()
            };
            if touched {
                restores.push(Operation::SetCell {
                    sheet: idx,
                    at: addr,
                    cell: Some(cell.clone()),
                });
            }
        }
    }
    restores
}

struct RewriteJob {
    sheet: usize,
    at: CellRef,
    home: String,
    expr: Expr,
}

struct RewriteCtx<'a> {
    target: &'a str,
    home: &'a str,
    axis: Axis,
    kind: ShiftKind,
    at: u32,
    count: u32,
    clipped: std::cell::Cell<bool>,
    cross: Cross,
}

#[derive(Debug, Clone, Copy)]
struct Shift {
    axis: Axis,
    kind: ShiftKind,
    at: u32,
    count: u32,
    cross: Cross,
}

fn rewrite_all_formulas(
    workbook: &mut Workbook,
    target: &str,
    shift: Shift,
) -> Vec<(usize, CellRef, Expr)> {
    let Shift {
        axis,
        kind,
        at,
        count,
        cross,
    } = shift;
    let mut clipped = Vec::new();
    let mut jobs: Vec<RewriteJob> = Vec::new();
    for (idx, s) in workbook.sheets.iter().enumerate() {
        for (addr, cell) in s.cells.iter() {
            if let Some(handle) = cell.formula
                && let Some(expr) = workbook.formula(handle)
            {
                jobs.push(RewriteJob {
                    sheet: idx,
                    at: addr,
                    home: s.name.clone(),
                    expr: expr.clone(),
                });
            }
        }
    }

    for job in jobs {
        let ctx = RewriteCtx {
            target,
            home: &job.home,
            axis,
            kind,
            at,
            count,
            clipped: std::cell::Cell::new(false),
            cross,
        };
        let origin = Origin::at(job.at.row, job.at.col);
        let absolute = restore_at(&job.expr, origin, ABSOLUTE);
        let rewritten = restore_at(&rewrite_expr(&absolute, &ctx), ABSOLUTE, origin);
        if rewritten != job.expr {
            let handle = workbook.store_formula(rewritten);
            let store = &mut workbook.sheets[job.sheet].cells;
            if let Some(existing) = store.get(job.at) {
                let mut updated = existing.clone();
                updated.formula = Some(handle);
                store.set(job.at, updated);
            }
        }
        if ctx.clipped.get() {
            clipped.push((job.sheet, job.at, job.expr));
        }
    }
    clipped
}

fn rewrite_defined_names(workbook: &mut Workbook, target: &str, shift: Shift) -> bool {
    let Shift {
        axis,
        kind,
        at,
        count,
        cross,
    } = shift;
    let mut clipped = false;
    let jobs: Vec<(usize, Expr, String)> = workbook
        .defined_names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let home = name
                .sheet
                .and_then(|id| workbook.sheets.iter().find(|s| s.id == id))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            (i, name.formula.clone(), home)
        })
        .collect();

    for (i, expr, home) in jobs {
        let ctx = RewriteCtx {
            target,
            home: &home,
            axis,
            kind,
            at,
            count,
            clipped: std::cell::Cell::new(false),
            cross,
        };
        let rewritten = rewrite_expr(&expr, &ctx);
        if rewritten != expr {
            workbook.defined_names[i].formula = rewritten;
        }
        clipped |= ctx.clipped.get();
    }
    clipped
}

fn shift_drawings_and_pivot_sources(workbook: &mut Workbook, sheet: usize, shift: Shift) -> bool {
    let Shift {
        axis,
        kind,
        at,
        count,
        cross,
    } = shift;
    let mut clipped = false;
    let target_id = workbook.sheets[sheet].id;

    let images = &mut workbook.sheets[sheet].images;
    match kind {
        ShiftKind::Insert => {
            for image in images.iter_mut() {
                if !range_in_cross(cross, axis, &image.anchor) {
                    continue;
                }
                insert_coord(axis, &mut image.anchor.start, at, count);
                insert_coord(axis, &mut image.anchor.end, at, count);
            }
        }
        ShiftKind::Delete => images.retain_mut(|image| {
            if !range_in_cross(cross, axis, &image.anchor) {
                return true;
            }
            let lo = axis.coord(image.anchor.start);
            let hi = axis.coord(image.anchor.end);
            match map_range_delete(lo, hi, at, count) {
                None => false,
                Some((new_lo, new_hi)) => {
                    image.anchor.start = axis.with_coord(image.anchor.start, new_lo);
                    image.anchor.end = axis.with_coord(image.anchor.end, new_hi);
                    true
                }
            }
        }),
        ShiftKind::Move { landing } => {
            let mv = LineMove { at, count, landing };
            for image in images.iter_mut() {
                let (lo, hi) = map_span_move(
                    axis.coord(image.anchor.start),
                    axis.coord(image.anchor.end),
                    mv,
                );
                image.anchor.start = axis.with_coord(image.anchor.start, lo);
                image.anchor.end = axis.with_coord(image.anchor.end, hi);
            }
        }
    }

    for other in workbook.sheets.iter_mut() {
        for pivot in other.pivots.iter_mut() {
            if pivot.source_sheet != target_id || !range_in_cross(cross, axis, &pivot.source) {
                continue;
            }
            let was_start = axis.coord(pivot.source.start);
            let mut moved = true;
            match kind {
                ShiftKind::Insert => {
                    clipped |= axis
                        .coord(pivot.source.end)
                        .max(axis.coord(pivot.source.start))
                        >= at
                        && axis
                            .coord(pivot.source.end)
                            .max(axis.coord(pivot.source.start))
                            .saturating_add(count)
                            > axis.limit();
                    insert_coord(axis, &mut pivot.source.start, at, count);
                    insert_coord(axis, &mut pivot.source.end, at, count);
                }
                ShiftKind::Delete => {
                    let lo = axis.coord(pivot.source.start);
                    let hi = axis.coord(pivot.source.end);
                    if let Some((new_lo, new_hi)) = map_range_delete(lo, hi, at, count) {
                        pivot.source.start = axis.with_coord(pivot.source.start, new_lo);
                        pivot.source.end = axis.with_coord(pivot.source.end, new_hi);
                    } else {
                        moved = false;
                    }
                }
                ShiftKind::Move { landing } => {
                    let mv = LineMove { at, count, landing };
                    let (lo, hi) = map_span_move(
                        axis.coord(pivot.source.start),
                        axis.coord(pivot.source.end),
                        mv,
                    );
                    pivot.source.start = axis.with_coord(pivot.source.start, lo);
                    pivot.source.end = axis.with_coord(pivot.source.end, hi);
                }
            }
            if moved && axis == Axis::Col {
                renumber_pivot_fields(pivot, was_start, kind, at, count);
            }
        }
    }
    clipped
}

fn renumber_pivot_fields(
    pivot: &mut PivotTable,
    was_start: u32,
    kind: ShiftKind,
    at: u32,
    count: u32,
) {
    let now_start = pivot.source.start.col;
    let now_end = pivot.source.end.col;
    let follow = |offset: u32| -> Option<u32> {
        let was = was_start.saturating_add(offset);
        let now = match kind {
            ShiftKind::Insert => {
                if was >= at {
                    was.saturating_add(count)
                } else {
                    was
                }
            }
            ShiftKind::Delete => {
                let end = at.saturating_add(count);
                if was >= at && was < end {
                    return None;
                } else if was < at {
                    was
                } else {
                    was - count
                }
            }
            ShiftKind::Move { landing } => LineMove { at, count, landing }.map(was),
        };
        (now >= now_start && now <= now_end).then(|| now - now_start)
    };
    pivot.rows.retain_mut(|f| match follow(f.source_column) {
        Some(next) => {
            f.source_column = next;
            true
        }
        None => false,
    });
    pivot.cols.retain_mut(|f| match follow(f.source_column) {
        Some(next) => {
            f.source_column = next;
            true
        }
        None => false,
    });
    pivot.filters.retain_mut(|f| match follow(f.source_column) {
        Some(next) => {
            f.source_column = next;
            true
        }
        None => false,
    });
    pivot.values.retain_mut(|f| match follow(f.source_column) {
        Some(next) => {
            f.source_column = next;
            true
        }
        None => false,
    });
}

fn sheets_sourcing(workbook: &Workbook, sheet: usize) -> Vec<usize> {
    let target_id = workbook.sheets[sheet].id;
    workbook
        .sheets
        .iter()
        .enumerate()
        .filter(|(index, other)| {
            *index != sheet && other.pivots.iter().any(|p| p.source_sheet == target_id)
        })
        .map(|(index, _)| index)
        .collect()
}

fn rewrite_chart_series(workbook: &mut Workbook, target: &str, shift: Shift) -> bool {
    let Shift {
        axis,
        kind,
        at,
        count,
        cross,
    } = shift;
    let mut clipped = false;
    for sheet in workbook.sheets.iter_mut() {
        let home = sheet.name.clone();
        let ctx = RewriteCtx {
            target,
            home: &home,
            axis,
            kind,
            at,
            count,
            clipped: std::cell::Cell::new(false),
            cross,
        };
        for chart in sheet.charts.iter_mut() {
            for series in chart.series.iter_mut() {
                if let Some(shifted) = shift_reference_text(&series.values, &ctx) {
                    series.values = shifted;
                }
                if let Some(text) = series.categories.as_ref()
                    && let Some(shifted) = shift_reference_text(text, &ctx)
                {
                    series.categories = Some(shifted);
                }
            }
        }
        clipped |= ctx.clipped.get();
    }
    clipped
}

pub(crate) fn sheets_charting(workbook: &Workbook, gone: &str) -> Vec<usize> {
    workbook
        .sheets
        .iter()
        .enumerate()
        .filter(|(_, sheet)| {
            sheet.charts.iter().any(|chart| {
                chart.series.iter().any(|series| {
                    names_sheet(&series.values, gone)
                        || series
                            .categories
                            .as_deref()
                            .is_some_and(|text| names_sheet(text, gone))
                })
            })
        })
        .map(|(index, _)| index)
        .collect()
}

pub(crate) fn break_series_naming(workbook: &mut Workbook, gone: &str) {
    for sheet in workbook.sheets.iter_mut() {
        for chart in sheet.charts.iter_mut() {
            for series in chart.series.iter_mut() {
                if names_sheet(&series.values, gone) {
                    series.values = ref_error().to_string();
                }
                if let Some(text) = series.categories.as_deref()
                    && names_sheet(text, gone)
                {
                    series.categories = Some(ref_error().to_string());
                }
            }
        }
    }
}

pub(crate) fn sheets_with_rules_naming(workbook: &Workbook, gone: &str) -> Vec<usize> {
    workbook
        .sheets
        .iter()
        .enumerate()
        .filter(|(_, sheet)| {
            sheet.conditional_formats.iter().any(|f| match &f.rule {
                crate::sheets::model::CfRule::Expression(text) => broken_text(text, gone).is_some(),
                _ => false,
            }) || sheet.validations.iter().any(|v| {
                broken_text(&v.formula1, gone).is_some() || broken_text(&v.formula2, gone).is_some()
            })
        })
        .map(|(index, _)| index)
        .collect()
}

pub(crate) fn break_rules_naming(sheet: &mut Sheet, gone: &str) {
    for format in &mut sheet.conditional_formats {
        if let crate::sheets::model::CfRule::Expression(text) = &mut format.rule
            && let Some(broken) = broken_text(text, gone)
        {
            *text = broken;
        }
    }
    for validation in &mut sheet.validations {
        for text in [&mut validation.formula1, &mut validation.formula2] {
            if let Some(broken) = broken_text(text, gone) {
                *text = broken;
            }
        }
    }
}

fn broken_text(text: &str, gone: &str) -> Option<String> {
    let mut expr = crate::sheets::formula::parse(text).ok()?;
    crate::sheets::formula::break_sheet_references(&mut expr, gone).then(|| expr.to_string())
}

fn names_sheet(text: &str, sheet: &str) -> bool {
    fn walk(expr: &Expr, sheet: &str) -> bool {
        let named = |r: &StoredRef| {
            r.sheet
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(sheet))
        };
        match expr {
            Expr::Reference(r) => named(r),
            Expr::Range(a, b) => named(a) || named(b),
            Expr::Unary { operand, .. } => walk(operand, sheet),
            Expr::Binary { left, right, .. } => walk(left, sheet) || walk(right, sheet),
            Expr::Function { args, .. } => args.iter().any(|arg| walk(arg, sheet)),
            Expr::Call { callee, args } => {
                walk(callee, sheet) || args.iter().any(|arg| walk(arg, sheet))
            }
            _ => false,
        }
    }
    crate::sheets::formula::parse(text).is_ok_and(|expr| walk(&expr, sheet))
}

fn shift_reference_text(text: &str, ctx: &RewriteCtx) -> Option<String> {
    let expr = crate::sheets::formula::parse(text).ok()?;
    let rewritten = rewrite_expr(&expr, ctx);
    (rewritten != expr).then(|| rewritten.to_string())
}

fn rewrite_expr(expr: &Expr, ctx: &RewriteCtx) -> Expr {
    match expr {
        Expr::StructuredRef { .. } => expr.clone(),
        Expr::Raw(_) | Expr::Empty | Expr::Array(_) => expr.clone(),
        Expr::Reference3d(_) => expr.clone(),
        Expr::Reference(reference) => rewrite_reference(reference, ctx),
        Expr::Range(a, b) => rewrite_range(a, b, ctx),
        Expr::Unary { op, operand } => Expr::Unary {
            op: *op,
            operand: Box::new(rewrite_expr(operand, ctx)),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op: *op,
            left: Box::new(rewrite_expr(left, ctx)),
            right: Box::new(rewrite_expr(right, ctx)),
        },
        Expr::Function { name, args } => {
            let rewritten: Vec<Expr> = args.iter().map(|arg| rewrite_expr(arg, ctx)).collect();
            if name == crate::sheets::formula::parse::ANCHORARRAY
                && matches!(args[..], [Expr::Reference(_)])
                && matches!(rewritten[..], [Expr::Error(_)])
            {
                return ref_error();
            }
            Expr::Function {
                name: name.clone(),
                args: rewritten,
            }
        }
        Expr::Call { callee, args } => Expr::Call {
            callee: Box::new(rewrite_expr(callee, ctx)),
            args: args.iter().map(|arg| rewrite_expr(arg, ctx)).collect(),
        },
        Expr::Number(_) | Expr::Bool(_) | Expr::Text(_) | Expr::Error(_) | Expr::Name(_) => {
            expr.clone()
        }
    }
}

fn targets(reference: &StoredRef, ctx: &RewriteCtx) -> bool {
    match &reference.sheet {
        Some(name) => name == ctx.target,
        None => ctx.home == ctx.target,
    }
}

fn ref_error() -> Expr {
    Expr::Error("#REF!".to_owned())
}

fn rewrite_reference(reference: &StoredRef, ctx: &RewriteCtx) -> Expr {
    if !targets(reference, ctx) {
        return Expr::Reference(reference.clone());
    }
    if let Some((c0, c1)) = ctx.cross {
        let across = ctx.axis.other().ref_coord(reference);
        if across < c0 || across > c1 {
            return Expr::Reference(reference.clone());
        }
    }
    let coord = ctx.axis.ref_coord(reference);
    match ctx.kind {
        ShiftKind::Insert => {
            let mut shifted = reference.clone();
            if coord >= ctx.at {
                let moved = coord.saturating_add(ctx.count);
                if moved > ctx.axis.limit() {
                    ctx.clipped.set(true);
                    return ref_error();
                }
                ctx.axis.set_ref_coord(&mut shifted, moved);
            }
            Expr::Reference(shifted)
        }
        ShiftKind::Delete => {
            let end = ctx.at.saturating_add(ctx.count);
            if coord >= ctx.at && coord < end {
                ref_error()
            } else if coord >= end {
                let mut shifted = reference.clone();
                ctx.axis.set_ref_coord(&mut shifted, coord - ctx.count);
                Expr::Reference(shifted)
            } else {
                Expr::Reference(reference.clone())
            }
        }
        ShiftKind::Move { landing } => {
            let mv = LineMove {
                at: ctx.at,
                count: ctx.count,
                landing,
            };
            let mut moved = reference.clone();
            ctx.axis.set_ref_coord(&mut moved, mv.map(coord));
            Expr::Reference(moved)
        }
    }
}

fn rewrite_range(a: &StoredRef, b: &StoredRef, ctx: &RewriteCtx) -> Expr {
    if !targets(a, ctx) {
        return Expr::Range(a.clone(), b.clone());
    }
    let open_on_axis = match ctx.axis {
        Axis::Row => a.row_implicit || b.row_implicit,
        Axis::Col => a.col_implicit || b.col_implicit,
    };
    if open_on_axis {
        return Expr::Range(a.clone(), b.clone());
    }
    if let Some((c0, c1)) = ctx.cross {
        let other = ctx.axis.other();
        let open_across = match other {
            Axis::Row => a.row_implicit || b.row_implicit,
            Axis::Col => a.col_implicit || b.col_implicit,
        };
        let (lo, hi) = if open_across {
            (0, other.limit())
        } else {
            let (x, y) = (other.ref_coord(a), other.ref_coord(b));
            (x.min(y), x.max(y))
        };
        if lo < c0 || hi > c1 {
            return Expr::Range(a.clone(), b.clone());
        }
    }
    match ctx.kind {
        ShiftKind::Insert => {
            let limit = ctx.axis.limit();
            let lo = ctx.axis.ref_coord(a).min(ctx.axis.ref_coord(b));
            if lo >= ctx.at && lo.saturating_add(ctx.count) > limit {
                ctx.clipped.set(true);
                return ref_error();
            }
            Expr::Range(shift_endpoint_insert(a, ctx), shift_endpoint_insert(b, ctx))
        }
        ShiftKind::Delete => rewrite_range_delete(a, b, ctx),
        ShiftKind::Move { landing } => rewrite_range_move(
            a,
            b,
            ctx,
            LineMove {
                at: ctx.at,
                count: ctx.count,
                landing,
            },
        ),
    }
}

fn rewrite_range_move(a: &StoredRef, b: &StoredRef, ctx: &RewriteCtx, mv: LineMove) -> Expr {
    let ca = ctx.axis.ref_coord(a);
    let cb = ctx.axis.ref_coord(b);
    let (lo, hi, a_is_lo) = if ca <= cb {
        (ca, cb, true)
    } else {
        (cb, ca, false)
    };
    let (new_lo, new_hi) = map_span_move(lo, hi, mv);
    let mut na = a.clone();
    let mut nb = b.clone();
    let (lo_ref, hi_ref) = if a_is_lo {
        (&mut na, &mut nb)
    } else {
        (&mut nb, &mut na)
    };
    ctx.axis.set_ref_coord(lo_ref, new_lo);
    ctx.axis.set_ref_coord(hi_ref, new_hi);
    Expr::Range(na, nb)
}

fn shift_endpoint_insert(endpoint: &StoredRef, ctx: &RewriteCtx) -> StoredRef {
    let mut shifted = endpoint.clone();
    let coord = ctx.axis.ref_coord(endpoint);
    if coord >= ctx.at {
        let moved = coord.saturating_add(ctx.count);
        if moved > ctx.axis.limit() {
            ctx.clipped.set(true);
        }
        ctx.axis
            .set_ref_coord(&mut shifted, moved.min(ctx.axis.limit()));
    }
    shifted
}

fn rewrite_range_delete(a: &StoredRef, b: &StoredRef, ctx: &RewriteCtx) -> Expr {
    let ca = ctx.axis.ref_coord(a);
    let cb = ctx.axis.ref_coord(b);
    let (lo, hi, a_is_lo) = if ca <= cb {
        (ca, cb, true)
    } else {
        (cb, ca, false)
    };
    match map_range_delete(lo, hi, ctx.at, ctx.count) {
        None => ref_error(),
        Some((new_lo, new_hi)) => {
            let mut na = a.clone();
            let mut nb = b.clone();
            let (lo_ref, hi_ref) = if a_is_lo {
                (&mut na, &mut nb)
            } else {
                (&mut nb, &mut na)
            };
            ctx.axis.set_ref_coord(lo_ref, new_lo);
            ctx.axis.set_ref_coord(hi_ref, new_hi);
            Expr::Range(na, nb)
        }
    }
}

fn map_range_delete(lo: u32, hi: u32, at: u32, count: u32) -> Option<(u32, u32)> {
    let end = at.saturating_add(count);
    let lo_deleted = lo >= at && lo < end;
    let hi_deleted = hi >= at && hi < end;
    if lo_deleted && hi_deleted {
        return None;
    }
    let new_lo = if lo < at {
        lo
    } else if lo_deleted {
        at
    } else {
        lo - count
    };
    let new_hi = if hi < at {
        hi
    } else if hi_deleted {
        at - 1
    } else {
        hi - count
    };
    if new_lo > new_hi {
        return None;
    }
    Some((new_lo, new_hi))
}

#[must_use]
pub fn repointed_after_move(
    workbook: &Workbook,
    moved_sheet: &str,
    block: (u32, u32, u32, u32),
    delta: (i64, i64),
) -> Vec<(usize, CellRef, Expr)> {
    let mut out = Vec::new();
    for (index, sheet) in workbook.sheets.iter().enumerate() {
        for (at, cell) in sheet.cells.iter() {
            let Some(handle) = cell.formula else { continue };
            let Some(expr) = workbook.formula(handle) else {
                continue;
            };
            let origin = Origin::at(at.row, at.col);
            let absolute = restore_at(expr, origin, ABSOLUTE);
            let moved = restore_at(
                &move_expr(&absolute, moved_sheet, &sheet.name, block, delta),
                ABSOLUTE,
                origin,
            );
            if moved != *expr {
                out.push((index, at, moved));
            }
        }
    }
    out
}

fn move_expr(
    expr: &Expr,
    moved_sheet: &str,
    home: &str,
    block: (u32, u32, u32, u32),
    delta: (i64, i64),
) -> Expr {
    match expr {
        Expr::StructuredRef { .. } | Expr::Raw(_) | Expr::Empty | Expr::Array(_) => expr.clone(),
        Expr::Reference(reference) => {
            match moved_reference(reference, moved_sheet, home, block, delta) {
                Some(moved) => Expr::Reference(moved),
                None => expr.clone(),
            }
        }
        Expr::Range(a, b) => {
            let (Some(a2), Some(b2)) = (
                moved_reference(a, moved_sheet, home, block, delta),
                moved_reference(b, moved_sheet, home, block, delta),
            ) else {
                return expr.clone();
            };
            Expr::Range(a2, b2)
        }
        Expr::Unary { op, operand } => Expr::Unary {
            op: *op,
            operand: Box::new(move_expr(operand, moved_sheet, home, block, delta)),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op: *op,
            left: Box::new(move_expr(left, moved_sheet, home, block, delta)),
            right: Box::new(move_expr(right, moved_sheet, home, block, delta)),
        },
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| move_expr(a, moved_sheet, home, block, delta))
                .collect(),
        },
        Expr::Call { callee, args } => Expr::Call {
            callee: Box::new(move_expr(callee, moved_sheet, home, block, delta)),
            args: args
                .iter()
                .map(|a| move_expr(a, moved_sheet, home, block, delta))
                .collect(),
        },
        _ => expr.clone(),
    }
}

fn moved_reference(
    reference: &StoredRef,
    moved_sheet: &str,
    home: &str,
    (r0, c0, r1, c1): (u32, u32, u32, u32),
    (dr, dc): (i64, i64),
) -> Option<StoredRef> {
    let reaches = match reference.sheet.as_deref() {
        Some(named) => named == moved_sheet,
        None => home == moved_sheet,
    };
    if !reaches {
        return None;
    }
    if reference.row_implicit || reference.col_implicit {
        return None;
    }
    let (rrow, rcol) = (reference.row, reference.col);
    if rrow < i64::from(r0) || rrow > i64::from(r1) || rcol < i64::from(c0) || rcol > i64::from(c1)
    {
        return None;
    }
    let mut moved = reference.clone();
    moved.row = i64::from(u32::try_from(rrow + dr).ok()?);
    moved.col = i64::from(u32::try_from(rcol + dc).ok()?);
    Some(moved)
}

#[must_use]
pub fn defined_names_after_move(
    workbook: &Workbook,
    moved_sheet: &str,
    block: (u32, u32, u32, u32),
    delta: (i64, i64),
) -> Option<Vec<DefinedName>> {
    let mut names = workbook.defined_names.clone();
    let mut changed = false;
    for name in &mut names {
        let home = name
            .sheet
            .and_then(|id| workbook.sheets.iter().find(|s| s.id == id))
            .map(|s| s.name.as_str())
            .unwrap_or_default();
        let moved = move_expr(&name.formula, moved_sheet, home, block, delta);
        if moved != name.formula {
            name.formula = moved;
            changed = true;
        }
    }
    changed.then_some(names)
}

fn rect_holds(rect: &CellRange, at: CellRef) -> bool {
    at.row >= rect.start.row
        && at.row <= rect.end.row
        && at.col >= rect.start.col
        && at.col <= rect.end.col
}

fn rects_meet(a: &CellRange, b: &CellRange) -> bool {
    !(a.end.row < b.start.row
        || a.start.row > b.end.row
        || a.end.col < b.start.col
        || a.start.col > b.end.col)
}

pub(crate) fn move_range(
    workbook: &mut Workbook,
    sheet: usize,
    from: CellRange,
    to: CellRef,
) -> Result<Operation, TxnError> {
    let target = sheet_name(workbook, sheet)?;
    let block = CellRange::new(from.start, from.end);
    let (r0, c0) = (block.start.row, block.start.col);
    let height = block.end.row - r0;
    let width = block.end.col - c0;
    let dr = i64::from(to.row) - i64::from(r0);
    let dc = i64::from(to.col) - i64::from(c0);
    let (Some(end_row), Some(end_col)) = (to.row.checked_add(height), to.col.checked_add(width))
    else {
        return Ok(Operation::Batch(Vec::new()));
    };
    let landing = CellRange::new(to, CellRef::new(end_row, end_col));
    if (dr == 0 && dc == 0) || !block.in_grid() || !landing.in_grid() {
        return Ok(Operation::Batch(Vec::new()));
    }

    let shift = |at: CellRef| {
        CellRef::new(
            u32::try_from(i64::from(at.row) + dr).unwrap_or(0),
            u32::try_from(i64::from(at.col) + dc).unwrap_or(0),
        )
    };
    let lifted: Vec<(CellRef, CellRef, crate::sheets::model::Cell, Option<Expr>)> = workbook.sheets
        [sheet]
        .cells
        .iter()
        .filter(|(at, _)| rect_holds(&block, *at))
        .map(|(at, cell)| {
            let expr = cell.formula.and_then(|h| workbook.formula(h)).map(|expr| {
                restore_at(expr, Origin::at(at.row, at.col), {
                    let dst = shift(at);
                    Origin::at(dst.row, dst.col)
                })
            });
            (at, shift(at), cell.clone(), expr)
        })
        .collect();
    let arriving: BTreeSet<CellRef> = lifted.iter().map(|(_, dst, _, _)| *dst).collect();
    let overwritten: Vec<CellRef> = workbook.sheets[sheet]
        .cells
        .iter()
        .map(|(at, _)| at)
        .filter(|at| rect_holds(&landing, *at) && !arriving.contains(at))
        .collect();

    let repointed = repointed_after_move(
        workbook,
        &target,
        (r0, c0, block.end.row, block.end.col),
        (dr, dc),
    );
    let renamed = defined_names_after_move(
        workbook,
        &target,
        (r0, c0, block.end.row, block.end.col),
        (dr, dc),
    );

    let mut touched: BTreeSet<CellRef> = BTreeSet::new();
    for (src, dst, _, _) in &lifted {
        touched.insert(*src);
        touched.insert(*dst);
    }
    touched.extend(overwritten.iter().copied());
    let mut restores: Vec<Operation> = touched
        .iter()
        .map(|at| Operation::SetCell {
            sheet,
            at: *at,
            cell: workbook.sheets[sheet].cells.get(*at).cloned(),
        })
        .collect();
    for op in snapshot_formula_cells(workbook) {
        if let Operation::SetCell { sheet: idx, at, .. } = &op
            && *idx == sheet
            && touched.contains(at)
        {
            continue;
        }
        restores.push(op);
    }
    let metadata_restore = snapshot_metadata(workbook, sheet);
    let names_restore = Operation::SetDefinedNames(workbook.defined_names.clone());

    for (idx, at, expr) in repointed {
        if idx == sheet && rect_holds(&block, at) {
            continue;
        }
        let Some(mut cell) = workbook.sheets[idx].cells.get(at).cloned() else {
            continue;
        };
        cell.formula = Some(workbook.store_formula(expr));
        workbook.sheets[idx].cells.set(at, cell);
    }
    if let Some(names) = renamed {
        workbook.defined_names = names;
    }
    move_range_metadata(&mut workbook.sheets[sheet], &block, &landing, dr, dc);
    for (src, _, _, _) in &lifted {
        workbook.sheets[sheet].cells.clear(*src);
    }
    for at in overwritten {
        workbook.sheets[sheet].cells.clear(at);
    }
    for (_, dst, cell, expr) in lifted {
        let mut cell = cell;
        if let Some(expr) = expr {
            cell.formula = Some(workbook.store_formula(expr));
        }
        workbook.sheets[sheet].cells.set(dst, cell);
    }

    let mut ops = Vec::with_capacity(restores.len() + 2);
    ops.push(metadata_restore);
    ops.push(names_restore);
    ops.extend(restores);
    Ok(Operation::Batch(ops))
}

fn move_range_metadata(
    sheet: &mut impl Positional,
    block: &CellRange,
    landing: &CellRange,
    dr: i64,
    dc: i64,
) {
    let shifted = |range: &CellRange| {
        CellRange::new(
            CellRef::new(
                u32::try_from(i64::from(range.start.row) + dr).unwrap_or(0),
                u32::try_from(i64::from(range.start.col) + dc).unwrap_or(0),
            ),
            CellRef::new(
                u32::try_from(i64::from(range.end.row) + dr).unwrap_or(0),
                u32::try_from(i64::from(range.end.col) + dc).unwrap_or(0),
            ),
        )
    };
    let within = |range: &CellRange| rect_holds(block, range.start) && rect_holds(block, range.end);

    let travelling: Vec<CellRange> = sheet
        .merges_mut()
        .iter()
        .filter(|m| within(m))
        .map(&shifted)
        .collect();
    sheet
        .merges_mut()
        .retain(|m| !within(m) && !rects_meet(m, landing));
    sheet.merges_mut().extend(travelling);

    for validation in sheet.validations_mut() {
        if within(&validation.range) {
            validation.range = shifted(&validation.range);
        }
    }
    for format in sheet.conditional_formats_mut() {
        if within(&format.range) {
            format.range = shifted(&format.range);
        }
    }
    for link in sheet.hyperlinks_mut() {
        if within(&link.range) {
            link.range = shifted(&link.range);
        }
    }
    for comment in sheet.comments_mut() {
        if rect_holds(block, comment.at) {
            comment.at = shifted(&CellRange::new(comment.at, comment.at)).start;
        }
    }
}
