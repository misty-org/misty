use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::formula::{
    Expr, break_sheet_references, rename_sheet_references, shrink_3d_span,
};
use crate::sheets::model::{
    AutoFilter, AxisSizing, Cell, CellComment, CellRange, CellRef, CellValue, ChartView,
    ConditionalFormat, DataValidation, DefinedName, Hyperlink, MacroLibrary, PivotTable,
    PrintSetup, RetainedPart, RetainedRel, Sheet, SheetProtection, SheetView, SheetVisibility,
    SortState, StyleId, Table, Workbook,
};

#[cfg(test)]
mod block_shift_tests;
#[cfg(test)]
mod grid_edge_tests;
pub mod restore;
mod structural;
pub mod version;
#[cfg(test)]
mod version_tests;

pub use structural::{Axis, defined_names_after_move, repointed_after_move};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TxnError {
    SheetNotFound {
        index: usize,
    },
    Invariant {
        reason: String,
    },
    OffGrid {
        sheet: usize,
        axis: Axis,
        occupied: CellRef,
    },
    WouldSplit {
        sheet: usize,
        what: SplitKind,
    },
}

impl TxnError {
    pub fn code(&self) -> &'static str {
        match self {
            TxnError::SheetNotFound { .. } => "SHEETS-TXN-0001",
            TxnError::Invariant { .. } => "SHEETS-TXN-0002",
            TxnError::OffGrid { .. } => "SHEETS-TXN-0003",
            TxnError::WouldSplit { what, .. } => match what {
                SplitKind::Merge => "SHEETS-TXN-0004",
                SplitKind::Table => "SHEETS-TXN-0005",
                SplitKind::Pivot => "SHEETS-TXN-0006",
            },
        }
    }
}

impl core::fmt::Display for TxnError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TxnError::SheetNotFound { index } => {
                write!(f, "[{}] sheet {index} not found", self.code())
            }
            TxnError::Invariant { reason } => write!(f, "[{}] {reason}", self.code()),
            TxnError::OffGrid { occupied, .. } => write!(
                f,
                "[{}] can't insert new cells because it would push non-empty cells \
                 off the end of the worksheet (row {}, column {})",
                self.code(),
                occupied.row + 1,
                occupied.col + 1
            ),
            TxnError::WouldSplit { what, .. } => write!(
                f,
                "[{}] the cells would move part of a {} and not the rest",
                self.code(),
                match what {
                    SplitKind::Merge => "merged cell",
                    SplitKind::Table => "table",
                    SplitKind::Pivot => "PivotTable",
                }
            ),
        }
    }
}

impl std::error::Error for TxnError {}

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetMetadata {
    pub merges: Vec<CellRange>,
    pub columns: AxisSizing,
    pub rows: AxisSizing,
    pub hidden_rows: BTreeSet<u32>,
    pub hidden_cols: BTreeSet<u32>,
    pub view: SheetView,
    pub auto_filter: Option<AutoFilter>,
    pub filter_hidden: BTreeSet<u32>,
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub row_outline_levels: BTreeMap<u32, u8>,
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub col_outline_levels: BTreeMap<u32, u8>,
    pub collapsed_rows: BTreeSet<u32>,
    pub collapsed_cols: BTreeSet<u32>,
    pub validations: Vec<DataValidation>,
    pub conditional_formats: Vec<ConditionalFormat>,
    pub comments: Vec<CellComment>,
    pub visibility: SheetVisibility,
    pub protection: Option<SheetProtection>,
    pub hyperlinks: Vec<Hyperlink>,
    pub tables: Vec<Table>,
    pub charts: Vec<ChartView>,
    pub pivots: Vec<PivotTable>,
    pub print: PrintSetup,
    pub sort_state: Option<SortState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct SheetFields(u32);

impl SheetFields {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(u32::MAX);

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

macro_rules! sheet_fields {
    ($($bit:expr, $konst:ident, $field:ident;)+) => {
        impl SheetFields {
            $(
                #[doc = concat!("The `", stringify!($field), "` field.")]
                pub const $konst: Self = Self(1 << $bit);
            )+
        }

        impl SheetMetadata {
            #[must_use]
            pub fn diff(&self, base: &Self) -> SheetFields {
                let mut changed = SheetFields::NONE;
                $(
                    if self.$field != base.$field {
                        changed = changed.union(SheetFields::$konst);
                    }
                )+
                changed
            }

            pub fn install_masked(self, sheet: &mut Sheet, mask: SheetFields) -> Self {
                let previous = Self::capture(sheet);
                $(
                    if mask.contains(SheetFields::$konst) {
                        sheet.$field = self.$field;
                    }
                )+
                previous
            }
        }
    };
}

sheet_fields! {
    0,  MERGES,              merges;
    1,  COLUMNS,             columns;
    2,  ROWS,                rows;
    3,  HIDDEN_ROWS,         hidden_rows;
    4,  HIDDEN_COLS,         hidden_cols;
    5,  VIEW,                view;
    6,  AUTO_FILTER,         auto_filter;
    7,  FILTER_HIDDEN,       filter_hidden;
    8,  ROW_OUTLINE_LEVELS,  row_outline_levels;
    9,  COL_OUTLINE_LEVELS,  col_outline_levels;
    10, COLLAPSED_ROWS,      collapsed_rows;
    11, COLLAPSED_COLS,      collapsed_cols;
    12, VALIDATIONS,         validations;
    13, CONDITIONAL_FORMATS, conditional_formats;
    14, COMMENTS,            comments;
    15, VISIBILITY,          visibility;
    16, PROTECTION,          protection;
    17, HYPERLINKS,          hyperlinks;
    18, TABLES,              tables;
    19, CHARTS,              charts;
    20, PIVOTS,              pivots;
    21, PRINT,               print;
    22, SORT_STATE,          sort_state;
}

impl SheetMetadata {
    pub fn capture(sheet: &Sheet) -> Self {
        Self {
            merges: sheet.merges.clone(),
            columns: sheet.columns.clone(),
            rows: sheet.rows.clone(),
            hidden_rows: sheet.hidden_rows.clone(),
            hidden_cols: sheet.hidden_cols.clone(),
            view: sheet.view,
            auto_filter: sheet.auto_filter.clone(),
            filter_hidden: sheet.filter_hidden.clone(),
            row_outline_levels: sheet.row_outline_levels.clone(),
            col_outline_levels: sheet.col_outline_levels.clone(),
            collapsed_rows: sheet.collapsed_rows.clone(),
            collapsed_cols: sheet.collapsed_cols.clone(),
            validations: sheet.validations.clone(),
            conditional_formats: sheet.conditional_formats.clone(),
            comments: sheet.comments.clone(),
            visibility: sheet.visibility,
            protection: sheet.protection.clone(),
            hyperlinks: sheet.hyperlinks.clone(),
            tables: sheet.tables.clone(),
            charts: sheet.charts.clone(),
            pivots: sheet.pivots.clone(),
            print: sheet.print.clone(),
            sort_state: sheet.sort_state.clone(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetainedBytes {
    pub parts: Vec<RetainedPart>,
    pub rels: Vec<RetainedRel>,
}

impl RetainedBytes {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.rels.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WouldDiscard {
    pub sheet: usize,
    pub axis: Axis,
    pub at: u32,
    pub count: u32,
    pub occupied: CellRef,
    pub cells: usize,
}

#[must_use]
pub fn undo_would_discard(workbook: &Workbook, op: &Operation) -> Option<WouldDiscard> {
    if let Operation::ShiftCells {
        sheet,
        range,
        shift: shift @ (CellShift::Up | CellShift::Left),
    } = op
    {
        let target = workbook.sheets.get(*sheet)?;
        let (r0, r1) = (
            range.start.row.min(range.end.row),
            range.start.row.max(range.end.row),
        );
        let (c0, c1) = (
            range.start.col.min(range.end.col),
            range.start.col.max(range.end.col),
        );
        let mut found: Option<CellRef> = None;
        let mut cells = 0usize;
        for (at, cell) in target.cells.iter() {
            if at.row >= r0 && at.row <= r1 && at.col >= c0 && at.col <= c1 && !cell.is_blank() {
                cells += 1;
                if found.is_none_or(|best| (at.row, at.col) < (best.row, best.col)) {
                    found = Some(at);
                }
            }
        }
        let (axis, at, count) = match shift {
            CellShift::Up => (Axis::Row, r0, r1 - r0 + 1),
            _ => (Axis::Col, c0, c1 - c0 + 1),
        };
        return found.map(|occupied| WouldDiscard {
            sheet: *sheet,
            axis,
            at,
            count,
            occupied,
            cells,
        });
    }
    let (sheet, axis, at, count) = match op {
        Operation::DeleteRows { sheet, at, count } => (*sheet, Axis::Row, *at, *count),
        Operation::DeleteColumns { sheet, at, count } => (*sheet, Axis::Col, *at, *count),
        Operation::Batch(ops) => {
            return ops.iter().find_map(|op| undo_would_discard(workbook, op));
        }
        _ => return None,
    };
    if count == 0 {
        return None;
    }
    let target = workbook.sheets.get(sheet)?;
    let end = at.saturating_add(count);
    let inside = |at_ref: CellRef| match axis {
        Axis::Row => at_ref.row >= at && at_ref.row < end,
        Axis::Col => at_ref.col >= at && at_ref.col < end,
    };

    let mut found: Option<CellRef> = None;
    let mut cells = 0usize;
    for (at_ref, cell) in target.cells.iter() {
        if inside(at_ref) && !cell.is_blank() {
            cells += 1;
            if found.is_none_or(|best| (at_ref.row, at_ref.col) < (best.row, best.col)) {
                found = Some(at_ref);
            }
        }
    }
    found.map(|occupied| WouldDiscard {
        sheet,
        axis,
        at,
        count,
        occupied,
        cells,
    })
}

fn take_retained(workbook: &mut Workbook, paths: &BTreeSet<String>) -> RetainedBytes {
    if paths.is_empty() {
        return RetainedBytes::default();
    }
    let files: BTreeSet<&str> = paths
        .iter()
        .map(|p| p.rsplit('/').next().unwrap_or(p.as_str()))
        .collect();

    let mut taken = RetainedBytes::default();
    let mut keep = Vec::with_capacity(workbook.retained_parts.len());
    for part in std::mem::take(&mut workbook.retained_parts) {
        if paths.contains(&part.path) {
            taken.parts.push(part);
        } else {
            keep.push(part);
        }
    }
    workbook.retained_parts = keep;

    let mut keep = Vec::with_capacity(workbook.retained_rels.len());
    for rel in std::mem::take(&mut workbook.retained_rels) {
        let names = rel
            .target
            .rsplit('/')
            .next()
            .is_some_and(|file| files.contains(file));
        if names {
            taken.rels.push(rel);
        } else {
            keep.push(rel);
        }
    }
    workbook.retained_rels = keep;
    taken
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CellShift {
    Down,
    Right,
    Up,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitKind {
    Merge,
    Table,
    Pivot,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    SetCell {
        sheet: usize,
        at: CellRef,
        cell: Option<Cell>,
    },
    SetValue {
        sheet: usize,
        at: CellRef,
        value: CellValue,
    },
    SetStyle {
        sheet: usize,
        at: CellRef,
        style: Option<StyleId>,
    },
    ClearCell {
        sheet: usize,
        at: CellRef,
    },
    SetColumnWidth {
        sheet: usize,
        col: u32,
        width: Option<i64>,
    },
    SetRowHeight {
        sheet: usize,
        row: u32,
        height: Option<i64>,
    },
    InsertRows {
        sheet: usize,
        at: u32,
        count: u32,
    },
    DeleteRows {
        sheet: usize,
        at: u32,
        count: u32,
    },
    InsertColumns {
        sheet: usize,
        at: u32,
        count: u32,
    },
    DeleteColumns {
        sheet: usize,
        at: u32,
        count: u32,
    },
    MoveColumns {
        sheet: usize,
        at: u32,
        count: u32,
        before: u32,
    },
    MoveRows {
        sheet: usize,
        at: u32,
        count: u32,
        before: u32,
    },
    MoveRange {
        sheet: usize,
        from: CellRange,
        to: CellRef,
    },
    ShiftCells {
        sheet: usize,
        range: CellRange,
        shift: CellShift,
    },
    SetSheetMetadata {
        sheet: usize,
        data: Box<SheetMetadata>,
        changed: SheetFields,
        #[serde(default, skip_serializing_if = "RetainedBytes::is_empty")]
        restore: RetainedBytes,
    },
    InsertSheet {
        index: usize,
        sheet: Box<Sheet>,
    },
    RemoveSheet {
        index: usize,
    },
    RenameSheet {
        index: usize,
        name: String,
    },
    MoveSheet {
        from: usize,
        to: usize,
    },
    SetTabColor {
        sheet: usize,
        color: Option<String>,
    },
    SetDefinedNames(Vec<DefinedName>),
    SetMacros(MacroLibrary),
    Batch(Vec<Operation>),
}

impl Operation {
    #[must_use]
    pub fn set_sheet_metadata(sheet: usize, data: SheetMetadata) -> Self {
        Self::SetSheetMetadata {
            sheet,
            data: Box::new(data),
            changed: SheetFields::ALL,
            restore: RetainedBytes::default(),
        }
    }

    #[must_use]
    pub fn sheet_fields(&self) -> SheetFields {
        match self {
            Self::SetSheetMetadata { changed, .. } => *changed,
            Self::SetColumnWidth { .. } => SheetFields::COLUMNS,
            Self::SetRowHeight { .. } => SheetFields::ROWS,
            Self::Batch(ops) => ops
                .iter()
                .fold(SheetFields::NONE, |acc, op| acc.union(op.sheet_fields())),
            _ => SheetFields::NONE,
        }
    }
}

fn changes_nothing(op: &Operation) -> bool {
    match op {
        Operation::SetSheetMetadata { changed, .. } => *changed == SheetFields::NONE,
        Operation::Batch(ops) => ops.iter().all(changes_nothing),
        _ => false,
    }
}

fn describe_op(op: &Operation) -> &'static str {
    match op {
        Operation::SetCell { .. } | Operation::SetValue { .. } => "cell edit",
        Operation::ClearCell { .. } => "clear cells",
        Operation::SetStyle { .. } => "formatting",
        Operation::SetColumnWidth { .. } => "column width",
        Operation::SetRowHeight { .. } => "row height",
        Operation::SetTabColor { .. } => "tab colour",
        Operation::SetSheetMetadata { .. } => "sheet change",
        Operation::InsertRows { .. } => "insert rows",
        Operation::DeleteRows { .. } => "delete rows",
        Operation::InsertColumns { .. } => "insert columns",
        Operation::DeleteColumns { .. } => "delete columns",
        Operation::MoveColumns { .. } => "move columns",
        Operation::MoveRows { .. } => "move rows",
        Operation::MoveRange { .. } => "move cells",
        Operation::ShiftCells { shift, .. } => match shift {
            CellShift::Down | CellShift::Right => "insert cells",
            CellShift::Up | CellShift::Left => "delete cells",
        },
        Operation::InsertSheet { .. } => "add sheet",
        Operation::RemoveSheet { .. } => "remove sheet",
        Operation::RenameSheet { .. } => "rename sheet",
        Operation::MoveSheet { .. } => "move sheet",
        Operation::SetDefinedNames(_) => "defined names",
        Operation::SetMacros(_) => "macros",
        Operation::Batch(ops) => ops.first().map_or("change", describe_op),
    }
}

pub fn apply(workbook: &mut Workbook, op: Operation) -> Result<Operation, TxnError> {
    match op {
        Operation::SetCell { sheet, at, cell } => {
            let previous = replace_cell(workbook, sheet, at, cell)?;
            Ok(inverse_of(sheet, at, previous))
        }
        Operation::SetValue { sheet, at, value } => {
            let previous = current_cell(workbook, sheet, at)?;
            let new_cell = Cell {
                value,
                style: previous.as_ref().and_then(|c| c.style),
                formula: None,
                ..Cell::default()
            };
            let cell = (!new_cell.is_blank()).then_some(new_cell);
            let restored = replace_cell(workbook, sheet, at, cell)?;
            Ok(inverse_of(sheet, at, restored))
        }
        Operation::SetStyle { sheet, at, style } => {
            let previous = current_cell(workbook, sheet, at)?;
            let mut new_cell = previous.unwrap_or_default();
            new_cell.style = style;
            let cell = (!new_cell.is_blank()).then_some(new_cell);
            let restored = replace_cell(workbook, sheet, at, cell)?;
            Ok(inverse_of(sheet, at, restored))
        }
        Operation::ClearCell { sheet, at } => {
            let previous = replace_cell(workbook, sheet, at, None)?;
            Ok(inverse_of(sheet, at, previous))
        }
        Operation::SetColumnWidth { sheet, col, width } => {
            let target = workbook
                .sheets
                .get_mut(sheet)
                .ok_or(TxnError::SheetNotFound { index: sheet })?;
            let previous = set_axis_override(&mut target.columns, col, width);
            Ok(Operation::SetColumnWidth {
                sheet,
                col,
                width: previous,
            })
        }
        Operation::SetRowHeight { sheet, row, height } => {
            let target = workbook
                .sheets
                .get_mut(sheet)
                .ok_or(TxnError::SheetNotFound { index: sheet })?;
            let previous = set_axis_override(&mut target.rows, row, height);
            Ok(Operation::SetRowHeight {
                sheet,
                row,
                height: previous,
            })
        }
        Operation::InsertRows { sheet, at, count } => {
            structural::insert(workbook, sheet, Axis::Row, at, count, None)
        }
        Operation::DeleteRows { sheet, at, count } => {
            structural::delete(workbook, sheet, Axis::Row, at, count, None)
        }
        Operation::InsertColumns { sheet, at, count } => {
            structural::insert(workbook, sheet, Axis::Col, at, count, None)
        }
        Operation::DeleteColumns { sheet, at, count } => {
            structural::delete(workbook, sheet, Axis::Col, at, count, None)
        }
        Operation::MoveColumns {
            sheet,
            at,
            count,
            before,
        } => structural::move_lines(workbook, sheet, Axis::Col, at, count, before),
        Operation::MoveRows {
            sheet,
            at,
            count,
            before,
        } => structural::move_lines(workbook, sheet, Axis::Row, at, count, before),
        Operation::MoveRange { sheet, from, to } => {
            structural::move_range(workbook, sheet, from, to)
        }
        Operation::ShiftCells {
            sheet,
            range,
            shift,
        } => structural::shift_block(workbook, sheet, range, shift),
        Operation::SetSheetMetadata {
            sheet,
            data,
            changed,
            restore,
        } => {
            let target = workbook
                .sheets
                .get_mut(sheet)
                .ok_or(TxnError::SheetNotFound { index: sheet })?;
            let held: BTreeSet<String> = target
                .charts
                .iter()
                .filter_map(|c| c.part.clone())
                .collect();
            let effective = changed.intersection(data.diff(&SheetMetadata::capture(target)));
            let previous = data.install_masked(target, effective);

            for part in restore.parts {
                if !workbook.retained_parts.iter().any(|p| p.path == part.path) {
                    workbook.retained_parts.push(part);
                }
            }
            for rel in restore.rels {
                if !workbook
                    .retained_rels
                    .iter()
                    .any(|r| r.source == rel.source && r.id == rel.id)
                {
                    workbook.retained_rels.push(rel);
                }
            }

            let live: BTreeSet<&str> = workbook
                .sheets
                .iter()
                .flat_map(|s| s.charts.iter())
                .filter_map(|c| c.part.as_deref())
                .collect();
            let dead: BTreeSet<String> = held
                .into_iter()
                .filter(|path| !live.contains(path.as_str()))
                .collect();
            let dropped = take_retained(workbook, &dead);

            Ok(Operation::SetSheetMetadata {
                sheet,
                data: Box::new(previous),
                changed: effective,
                restore: dropped,
            })
        }
        Operation::InsertSheet { index, sheet } => {
            let at = index.min(workbook.sheets.len());
            workbook.sheets.insert(at, *sheet);
            Ok(Operation::RemoveSheet { index: at })
        }
        Operation::RemoveSheet { index } => {
            if index >= workbook.sheets.len() {
                return Err(TxnError::SheetNotFound { index });
            }
            let gone = workbook.sheets[index].name.clone();
            let mut touched: BTreeSet<usize> = structural::sheets_charting(workbook, &gone)
                .into_iter()
                .collect();
            touched.extend(structural::sheets_with_rules_naming(workbook, &gone));
            touched.remove(&index);
            let mut restores: Vec<Operation> = touched
                .iter()
                .map(|&at| structural::snapshot_metadata(workbook, at))
                .collect();
            restores.extend(unlink_sheet_from_formulas(workbook, index));
            for &at in &touched {
                structural::break_rules_naming(&mut workbook.sheets[at], &gone);
            }
            let removed = workbook.sheets.remove(index);
            structural::break_series_naming(workbook, &gone);
            let reinsert = Operation::InsertSheet {
                index,
                sheet: Box::new(removed),
            };
            if restores.is_empty() {
                return Ok(reinsert);
            }
            let mut ops = Vec::with_capacity(restores.len() + 1);
            ops.push(reinsert);
            ops.extend(restores);
            Ok(Operation::Batch(ops))
        }
        Operation::RenameSheet { index, name } => {
            let previous = {
                let target = workbook
                    .sheets
                    .get_mut(index)
                    .ok_or(TxnError::SheetNotFound { index })?;
                std::mem::replace(&mut target.name, name.clone())
            };
            if previous != name {
                rename_sheet_in_formulas(workbook, &previous, &name);
            }
            Ok(Operation::RenameSheet {
                index,
                name: previous,
            })
        }
        Operation::MoveSheet { from, to } => {
            let count = workbook.sheets.len();
            if from >= count {
                return Err(TxnError::SheetNotFound { index: from });
            }
            if to >= count {
                return Err(TxnError::SheetNotFound { index: to });
            }
            let sheet = workbook.sheets.remove(from);
            workbook.sheets.insert(to, sheet);
            Ok(Operation::MoveSheet { from: to, to: from })
        }
        Operation::SetTabColor { sheet, color } => {
            let target = workbook
                .sheets
                .get_mut(sheet)
                .ok_or(TxnError::SheetNotFound { index: sheet })?;
            let previous = std::mem::replace(&mut target.tab_color, color);
            Ok(Operation::SetTabColor {
                sheet,
                color: previous,
            })
        }
        Operation::SetDefinedNames(names) => {
            let previous = std::mem::replace(&mut workbook.defined_names, names);
            Ok(Operation::SetDefinedNames(previous))
        }
        Operation::SetMacros(library) => {
            library.check().map_err(|e| TxnError::Invariant {
                reason: e.to_string(),
            })?;
            let previous = std::mem::replace(&mut workbook.macros, library);
            if previous.custom_functions != workbook.macros.custom_functions {
                workbook.custom.note_library_changed();
            }
            Ok(Operation::SetMacros(previous))
        }
        Operation::Batch(ops) => {
            let mut inverses = Vec::with_capacity(ops.len());
            for member in ops {
                match apply(workbook, member) {
                    Ok(inverse) => inverses.push(inverse),
                    Err(err) => {
                        while let Some(inv) = inverses.pop() {
                            let _ = apply(workbook, inv);
                        }
                        return Err(err);
                    }
                }
            }
            inverses.reverse();
            Ok(Operation::Batch(inverses))
        }
    }
}

fn set_axis_override(axis: &mut AxisSizing, index: u32, size: Option<i64>) -> Option<i64> {
    let previous = axis.sizes.get(&index).copied();
    match size {
        Some(value) => {
            axis.sizes.insert(index, value);
        }
        None => {
            axis.sizes.remove(&index);
        }
    }
    previous
}

fn unlink_sheet_from_formulas(workbook: &mut Workbook, index: usize) -> Vec<Operation> {
    let gone = workbook.sheets[index].name.clone();
    let gone_id = workbook.sheets[index].id;
    let order: Vec<String> = workbook.sheets.iter().map(|s| s.name.clone()).collect();
    let order: Vec<&str> = order.iter().map(String::as_str).collect();
    let unlink = |expr: &mut Expr| {
        let shrunk = shrink_3d_span(expr, &gone, &order);
        let broken = break_sheet_references(expr, &gone);
        shrunk || broken
    };
    let mut jobs: Vec<(usize, CellRef, Cell, Expr)> = Vec::new();
    for (idx, sheet) in workbook.sheets.iter().enumerate() {
        if idx == index {
            continue;
        }
        for (addr, cell) in sheet.cells.iter() {
            if let Some(handle) = cell.formula
                && let Some(expr) = workbook.formula(handle)
            {
                let mut rewritten = expr.clone();
                if unlink(&mut rewritten) {
                    jobs.push((idx, addr, cell.clone(), rewritten));
                }
            }
        }
    }
    let mut restores = Vec::with_capacity(jobs.len() + 1);
    for (idx, addr, previous, expr) in jobs {
        let mut updated = previous.clone();
        updated.formula = Some(workbook.store_formula(expr));
        workbook.sheets[idx].cells.set(addr, updated);
        restores.push(Operation::SetCell {
            sheet: idx,
            at: addr,
            cell: Some(previous),
        });
    }
    let names_before = workbook.defined_names.clone();
    let held = workbook.defined_names.len();
    workbook
        .defined_names
        .retain(|name| name.sheet != Some(gone_id));
    let mut names_changed = workbook.defined_names.len() != held;
    for name in &mut workbook.defined_names {
        names_changed |= unlink(&mut name.formula);
    }
    if names_changed {
        restores.push(Operation::SetDefinedNames(names_before));
    }
    restores
}

fn rename_sheet_in_formulas(workbook: &mut Workbook, old: &str, new: &str) {
    let mut jobs: Vec<(usize, CellRef, Expr)> = Vec::new();
    for (idx, sheet) in workbook.sheets.iter().enumerate() {
        for (addr, cell) in sheet.cells.iter() {
            if let Some(handle) = cell.formula
                && let Some(expr) = workbook.formula(handle)
            {
                let mut rewritten = expr.clone();
                if rename_sheet_references(&mut rewritten, old, new) {
                    jobs.push((idx, addr, rewritten));
                }
            }
        }
    }
    for (idx, addr, expr) in jobs {
        let handle = workbook.store_formula(expr);
        let store = &mut workbook.sheets[idx].cells;
        if let Some(existing) = store.get(addr) {
            let mut updated = existing.clone();
            updated.formula = Some(handle);
            store.set(addr, updated);
        }
    }
    for name in &mut workbook.defined_names {
        rename_sheet_references(&mut name.formula, old, new);
    }
}

fn inverse_of(sheet: usize, at: CellRef, previous: Option<Cell>) -> Operation {
    Operation::SetCell {
        sheet,
        at,
        cell: previous,
    }
}

fn current_cell(workbook: &Workbook, sheet: usize, at: CellRef) -> Result<Option<Cell>, TxnError> {
    let sheet = workbook
        .sheets
        .get(sheet)
        .ok_or(TxnError::SheetNotFound { index: sheet })?;
    Ok(sheet.cells.get(at).cloned())
}

fn replace_cell(
    workbook: &mut Workbook,
    sheet: usize,
    at: CellRef,
    cell: Option<Cell>,
) -> Result<Option<Cell>, TxnError> {
    let sheet = workbook
        .sheets
        .get_mut(sheet)
        .ok_or(TxnError::SheetNotFound { index: sheet })?;
    let previous = sheet.cells.get(at).cloned();
    match cell {
        Some(cell) => sheet.cells.set(at, cell),
        None => {
            sheet.cells.clear(at);
        }
    }
    Ok(previous)
}

#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Operation>,
    redo: Vec<Operation>,
    depth: Option<usize>,
    applied: u64,
    pushes: u64,
    sealed: u64,
    held_from: std::cell::Cell<Option<u64>>,
}

const HOLD_CEILING: usize = 100_000;

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_depth(depth: Option<usize>) -> Self {
        Self {
            depth,
            ..Self::default()
        }
    }

    pub fn set_depth(&mut self, depth: Option<usize>) {
        self.depth = depth;
        if let Some(depth) = depth {
            let excess = self.undo.len().saturating_sub(depth);
            self.undo.drain(..excess);
        }
    }

    fn trim(&mut self) {
        let Some(depth) = self.depth else { return };
        let held = match self.held_from.get() {
            Some(mark) if mark >= self.sealed => usize::try_from(self.pushes.saturating_sub(mark))
                .unwrap_or(usize::MAX)
                .min(HOLD_CEILING),
            _ => 0,
        };
        let keep = depth.saturating_add(held);
        let excess = self.undo.len().saturating_sub(keep);
        self.undo.drain(..excess);
    }

    pub fn apply(&mut self, workbook: &mut Workbook, op: Operation) -> Result<(), TxnError> {
        let inverse = apply(workbook, op)?;
        if changes_nothing(&inverse) {
            return Ok(());
        }
        self.applied += 1;
        self.pushes += 1;
        self.undo.push(inverse);
        self.trim();
        self.redo.clear();
        Ok(())
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.seal();
    }

    fn seal(&mut self) {
        self.pushes += 1;
        self.sealed = self.pushes;
    }

    #[must_use]
    pub fn undo_mark(&self) -> u64 {
        self.held_from.set(Some(self.pushes));
        self.pushes
    }

    pub fn group_since(&mut self, mark: u64) -> bool {
        let grouped = self.fold_since(mark);
        self.held_from.set(None);
        self.trim();
        grouped
    }

    fn fold_since(&mut self, mark: u64) -> bool {
        if self.sealed > mark || mark > self.pushes {
            return false;
        }
        let Ok(n) = usize::try_from(self.pushes - mark) else {
            return false;
        };
        if n > self.undo.len() {
            return false;
        }
        if n < 2 {
            return true;
        }
        let mut members = self.undo.split_off(self.undo.len() - n);
        members.reverse();
        self.undo.push(Operation::Batch(members));
        self.pushes -= n as u64 - 1;
        self.sealed = self.sealed.min(self.pushes);
        true
    }

    pub fn edits_applied(&self) -> u64 {
        self.applied
    }

    pub fn note_foreign_change(&mut self) {
        self.applied += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        self.undo.last().map(describe_op)
    }

    #[must_use]
    pub fn peek_undo(&self) -> Option<&Operation> {
        self.undo.last()
    }

    pub fn redo_label(&self) -> Option<&'static str> {
        self.redo.last().map(describe_op)
    }

    pub fn undo(&mut self, workbook: &mut Workbook) -> Result<Option<Operation>, TxnError> {
        let Some(op) = self.undo.pop() else {
            return Ok(None);
        };
        let applied = op.clone();
        let inverse = apply(workbook, op)?;
        self.seal();
        self.applied += 1;
        self.redo.push(inverse);
        Ok(Some(applied))
    }

    pub fn redo(&mut self, workbook: &mut Workbook) -> Result<Option<Operation>, TxnError> {
        let Some(op) = self.redo.pop() else {
            return Ok(None);
        };
        let applied = op.clone();
        let inverse = apply(workbook, op)?;
        self.seal();
        self.applied += 1;
        self.undo.push(inverse);
        Ok(Some(applied))
    }
}

#[cfg(test)]
mod tests;

#[must_use]
pub fn written_cells(op: &Operation) -> Vec<(usize, CellRef)> {
    let mut out = Vec::new();
    collect_written(op, &mut out);
    out
}

fn collect_written(op: &Operation, out: &mut Vec<(usize, CellRef)>) {
    match op {
        Operation::SetCell { sheet, at, .. }
        | Operation::SetValue { sheet, at, .. }
        | Operation::ClearCell { sheet, at, .. } => out.push((*sheet, *at)),
        Operation::SetStyle { sheet, at, .. } => out.push((*sheet, *at)),
        Operation::Batch(ops) => {
            for inner in ops {
                collect_written(inner, out);
            }
        }
        _ => {}
    }
}
