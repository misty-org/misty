use std::mem::size_of;

use misty_office::sheets::model::{Cell, CellRef, CellValue, FormulaHandle, StringId, StyleId};

const CELL_CEILING: usize = 32;

const ENTRY_CEILING: usize = 40;

/// The capacity target.
const TARGET_CELLS: usize = 1_000_000;

const BUDGET_BYTES: usize = 64 * 1024 * 1024;

#[test]
fn a_cell_record_stays_within_its_ceiling() {
    assert!(
        size_of::<Cell>() <= CELL_CEILING,
        "a cell is {} bytes against a ceiling of {CELL_CEILING}. At the 1M-cell \
         target every byte added here is a megabyte of the budget.",
        size_of::<Cell>()
    );
}

#[test]
fn a_million_cells_fit_the_budget() {
    let per_entry = size_of::<CellRef>() + size_of::<Cell>();
    let total = per_entry * TARGET_CELLS;

    assert!(
        per_entry <= ENTRY_CEILING,
        "one stored cell is {per_entry} bytes against {ENTRY_CEILING}"
    );
    assert!(
        total <= BUDGET_BYTES,
        "a million cells cost {} MB of payload against a budget of {} MB",
        total / 1_048_576,
        BUDGET_BYTES / 1_048_576
    );
}

#[test]
fn the_interned_ids_are_indices_and_cost_what_an_index_costs() {
    assert_eq!(size_of::<StringId>(), 4, "a shared-string id is an index");
    assert_eq!(
        size_of::<Option<StyleId>>(),
        4,
        "and `NonZeroU32` leaves a spare bit pattern, so the option is free — \
         which is why the tables number from one"
    );
    assert_eq!(
        size_of::<Option<FormulaHandle>>(),
        8,
        "the formula handle is a plain u32, so its option still costs a word"
    );
    assert!(
        size_of::<CellValue>() <= 16,
        "the value slot is {} bytes; it is the f64 plus a tag now, not an id",
        size_of::<CellValue>()
    );
}

#[test]
fn a_million_cells_can_actually_be_held() {
    use misty_office::sheets::model::{Id, Sheet, SheetId};

    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "Big");
    let side = 1_000u32;
    for row in 0..side {
        for col in 0..side {
            sheet.cells.set(
                CellRef::new(row, col),
                Cell::value(CellValue::Number(f64::from(row) + f64::from(col))),
            );
        }
    }

    assert_eq!(
        sheet.cells.len(),
        TARGET_CELLS,
        "the store did not hold the target it is budgeted for"
    );

    let payload = (size_of::<CellRef>() + size_of::<Cell>()) * sheet.cells.len();
    assert!(
        payload <= BUDGET_BYTES,
        "a million real cells account for {} MB of payload against {} MB",
        payload / 1_048_576,
        BUDGET_BYTES / 1_048_576
    );
}
