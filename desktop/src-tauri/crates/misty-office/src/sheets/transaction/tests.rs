use crate::sheets::formula::parse;
use crate::sheets::formula::stored::Origin;
use crate::sheets::model::{
    AutoFilter, Cell, CellComment, CellRange, CellRef, CellValue, Id, Sheet, SheetId, Style,
    StyleId, Table, TableColumn, Workbook,
};

use crate::sheets::transaction::{History, Operation, apply};

fn workbook() -> Workbook {
    let mut wb = Workbook::new(Id::from_parts(1, 1));
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
    wb
}

fn value_at(wb: &Workbook, at: CellRef) -> CellValue {
    wb.sheets[0]
        .cells
        .get(at)
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty)
}

#[test]
fn set_value_and_inverse_restores() {
    let mut wb = workbook();
    let at = CellRef::new(0, 0);

    let inverse = apply(
        &mut wb,
        Operation::SetValue {
            sheet: 0,
            at,
            value: CellValue::Number(42.0),
        },
    )
    .unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Number(42.0));

    apply(&mut wb, inverse).unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Empty);
    assert!(wb.sheets[0].cells.get(at).is_none());
}

#[test]
fn resize_ops_are_invertible() {
    let mut wb = workbook();

    let inverse = apply(
        &mut wb,
        Operation::SetColumnWidth {
            sheet: 0,
            col: 2,
            width: Some(2400),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].columns.sizes.get(&2), Some(&2400));
    assert_eq!(
        inverse,
        Operation::SetColumnWidth {
            sheet: 0,
            col: 2,
            width: None
        }
    );
    apply(&mut wb, inverse).unwrap();
    assert!(!wb.sheets[0].columns.sizes.contains_key(&2));

    apply(
        &mut wb,
        Operation::SetRowHeight {
            sheet: 0,
            row: 1,
            height: Some(300),
        },
    )
    .unwrap();
    let inverse = apply(
        &mut wb,
        Operation::SetRowHeight {
            sheet: 0,
            row: 1,
            height: Some(900),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].rows.sizes.get(&1), Some(&900));
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].rows.sizes.get(&1), Some(&300));
}

#[test]
fn set_style_preserves_value() {
    let mut wb = workbook();
    let at = CellRef::new(0, 0);
    let style = wb.intern_style(Style {
        number_format: Some("0.00".to_owned()),
        ..Style::default()
    });
    apply(
        &mut wb,
        Operation::SetValue {
            sheet: 0,
            at,
            value: CellValue::Number(3.0),
        },
    )
    .unwrap();

    apply(
        &mut wb,
        Operation::SetStyle {
            sheet: 0,
            at,
            style: Some(style),
        },
    )
    .unwrap();

    let cell = wb.sheets[0].cells.get(at).unwrap();
    assert_eq!(cell.value, CellValue::Number(3.0));
    assert_eq!(cell.style, Some(style));
}

#[test]
fn setting_a_value_clears_a_formula() {
    let mut wb = workbook();
    let at = CellRef::new(0, 0);
    let handle = wb.store_formula(crate::sheets::formula::parse("1+1").unwrap());
    let mut formula_cell = Cell::value(CellValue::Number(2.0));
    formula_cell.formula = Some(handle);
    apply(
        &mut wb,
        Operation::SetCell {
            sheet: 0,
            at,
            cell: Some(formula_cell),
        },
    )
    .unwrap();
    assert!(wb.sheets[0].cells.get(at).unwrap().formula.is_some());

    apply(
        &mut wb,
        Operation::SetValue {
            sheet: 0,
            at,
            value: CellValue::Number(9.0),
        },
    )
    .unwrap();
    let cell = wb.sheets[0].cells.get(at).unwrap();
    assert_eq!(cell.value, CellValue::Number(9.0));
    assert!(cell.formula.is_none());
}

#[test]
fn batch_is_atomic_and_invertible() {
    let mut wb = workbook();
    let batch = Operation::Batch(vec![
        Operation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(1.0),
        },
        Operation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 1),
            value: CellValue::Number(2.0),
        },
    ]);
    let inverse = apply(&mut wb, batch).unwrap();
    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(0, 1)), CellValue::Number(2.0));

    apply(&mut wb, inverse).unwrap();
    assert!(wb.sheets[0].cells.is_empty());
}

#[test]
fn batch_rolls_back_on_failure() {
    let mut wb = workbook();
    let batch = Operation::Batch(vec![
        Operation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(1.0),
        },
        Operation::SetValue {
            sheet: 9,
            at: CellRef::new(0, 0),
            value: CellValue::Number(2.0),
        },
    ]);
    assert!(apply(&mut wb, batch).is_err());
    assert!(wb.sheets[0].cells.is_empty());
}

#[test]
fn history_undo_redo_roundtrips() {
    let mut wb = workbook();
    let mut history = History::new();
    let at = CellRef::new(0, 0);

    history
        .apply(
            &mut wb,
            Operation::SetValue {
                sheet: 0,
                at,
                value: CellValue::Number(7.0),
            },
        )
        .unwrap();
    assert!(history.can_undo());
    assert_eq!(value_at(&wb, at), CellValue::Number(7.0));

    history.undo(&mut wb).unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Empty);
    assert!(history.can_redo());

    history.redo(&mut wb).unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Number(7.0));
}

#[test]
fn edit_then_recalc_updates_dependents() {
    let mut wb = workbook();
    wb.sheets[0]
        .cells
        .set(CellRef::new(0, 0), Cell::value(CellValue::Number(10.0)));
    let handle = wb.store_formula_at(
        crate::sheets::formula::parse("A1*2").unwrap(),
        Origin::at(1, 0),
    );
    let mut a2 = Cell::value(CellValue::Number(20.0));
    a2.formula = Some(handle);
    wb.sheets[0].cells.set(CellRef::new(1, 0), a2);

    apply(
        &mut wb,
        Operation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(30.0),
        },
    )
    .unwrap();
    crate::sheets::eval::recalculate(&mut wb);

    assert_eq!(value_at(&wb, CellRef::new(1, 0)), CellValue::Number(60.0));
}

fn workbook_two() -> Workbook {
    let mut wb = workbook();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 2)), "T"));
    wb
}

fn set_num(wb: &mut Workbook, sheet: usize, row: u32, col: u32, n: f64) {
    wb.sheets[sheet]
        .cells
        .set(CellRef::new(row, col), Cell::value(CellValue::Number(n)));
}

fn set_formula(wb: &mut Workbook, sheet: usize, row: u32, col: u32, text: &str) {
    let handle = wb.store_formula_at(parse(text).unwrap(), Origin::at(row, col));
    let mut cell = Cell::value(CellValue::Empty);
    cell.formula = Some(handle);
    wb.sheets[sheet].cells.set(CellRef::new(row, col), cell);
}

fn formula_text(wb: &Workbook, sheet: usize, row: u32, col: u32) -> Option<String> {
    let handle = wb.sheets[sheet]
        .cells
        .get(CellRef::new(row, col))?
        .formula?;
    Some(crate::sheets::formula::print_at(
        wb.formula(handle).unwrap(),
        Origin::at(row, col),
    ))
}

#[derive(Debug, PartialEq)]
struct StoredFormula {
    text: String,
    tree: crate::sheets::formula::Expr,
}

#[derive(Debug, PartialEq)]
struct CellSnap {
    value: CellValue,
    style: Option<StyleId>,
    formula: Option<StoredFormula>,
}

#[derive(Debug, PartialEq)]
struct SheetSnap {
    name: String,
    metadata: crate::sheets::transaction::SheetMetadata,
    cells: Vec<(CellRef, CellSnap)>,
}

fn observable(wb: &Workbook) -> Vec<SheetSnap> {
    wb.sheets
        .iter()
        .map(|s| {
            let cells = s
                .cells
                .iter()
                .map(|(addr, cell)| {
                    (
                        addr,
                        CellSnap {
                            value: cell.value.clone(),
                            style: cell.style,
                            formula: cell.formula.map(|h| {
                                let tree = wb.formula(h).unwrap();
                                StoredFormula {
                                    text: crate::sheets::formula::print_at(
                                        tree,
                                        Origin::at(addr.row, addr.col),
                                    ),
                                    tree: tree.clone(),
                                }
                            }),
                        },
                    )
                })
                .collect();
            SheetSnap {
                name: s.name.clone(),
                metadata: crate::sheets::transaction::SheetMetadata::capture(s),
                cells,
            }
        })
        .collect()
}

fn assert_round_trip(mut wb: Workbook, op: Operation) {
    let before = observable(&wb);
    let inverse = apply(&mut wb, op).unwrap();
    apply(&mut wb, inverse).unwrap();
    assert_eq!(observable(&wb), before);
}

#[test]
fn observable_distinguishes_sheets_that_differ_only_in_which_rows_are_hidden() {
    let mut base = workbook();
    set_num(&mut base, 0, 0, 0, 1.0);
    set_num(&mut base, 0, 1, 0, 2.0);

    let mut filtered = base.clone();
    filtered.sheets[0].filter_hidden.insert(1);
    assert_ne!(
        observable(&base),
        observable(&filtered),
        "a stale `filter_hidden` shows the row the filter exists to hide; \
         `observable` must not call that the same sheet"
    );

    let mut hand_hidden = base.clone();
    hand_hidden.sheets[0].hidden_rows.insert(1);
    assert_ne!(
        observable(&base),
        observable(&hand_hidden),
        "a row hidden by hand is hidden too, and is a different field"
    );

    assert_ne!(observable(&filtered), observable(&hand_hidden));
}

#[test]
fn deleting_rows_and_undoing_restores_the_hidden_set_as_well_as_the_data() {
    let mut wb = sheet_with_filter(0, 5);
    for r in 0..=5u32 {
        set_num(&mut wb, 0, r, 0, f64::from(r));
    }
    wb.sheets[0].filter_hidden.insert(2);
    wb.sheets[0].hidden_rows.insert(4);

    assert_round_trip(
        wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    );
}

fn assert_round_trip_strict(mut wb: Workbook, op: Operation) {
    let before = wb.clone();
    let inverse = apply(&mut wb, op).unwrap();
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb, before);
}

#[test]
fn insert_rows_shifts_cells_down() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 2, 0, 3.0);

    let inverse = apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
    assert!(wb.sheets[0].cells.get(CellRef::new(2, 0)).is_none());
    assert_eq!(value_at(&wb, CellRef::new(4, 0)), CellValue::Number(3.0));
    assert_eq!(
        inverse,
        Operation::DeleteRows {
            sheet: 0,
            at: 1,
            count: 2
        }
    );
}

#[test]
fn delete_rows_shifts_cells_up_and_drops_band() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 0, 2.0);
    set_num(&mut wb, 0, 3, 0, 4.0);

    let inverse = apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(1, 0)), CellValue::Empty);
    assert_eq!(value_at(&wb, CellRef::new(2, 0)), CellValue::Number(4.0));
    match inverse {
        Operation::Batch(ops) => assert_eq!(
            ops[0],
            Operation::InsertRows {
                sheet: 0,
                at: 1,
                count: 1
            }
        ),
        other => panic!("expected Batch, got {other:?}"),
    }
}

#[test]
fn insert_columns_shifts_cells_right() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 0, 2, 3.0);

    apply(
        &mut wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(0, 4)), CellValue::Number(3.0));
}

#[test]
fn delete_columns_shifts_cells_left_and_drops_band() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 0, 1, 2.0);
    set_num(&mut wb, 0, 0, 3, 4.0);

    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(0, 1)), CellValue::Empty);
    assert_eq!(value_at(&wb, CellRef::new(0, 2)), CellValue::Number(4.0));
}

#[test]
fn relative_and_absolute_refs_both_shift() {
    let mut wb = workbook();
    set_formula(&mut wb, 0, 0, 0, "A5+$A$5");

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 0,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(
        formula_text(&wb, 0, 2, 0).as_deref(),
        Some("A7+$A$7"),
        "relative and absolute row refs both shift on insert"
    );
}

#[test]
fn ref_onto_deleted_row_becomes_ref_error() {
    let mut wb = workbook();
    set_formula(&mut wb, 0, 0, 0, "A5+B1");

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 4,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 0).as_deref(), Some("#REF!+B1"));
}

#[test]
fn range_partial_overlap_shrinks() {
    let mut wb = workbook();
    set_formula(&mut wb, 0, 0, 5, "A1:A5");

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 3,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("A1:A4"));
}

#[test]
fn range_deleted_low_endpoint_clamps() {
    let mut wb = workbook();
    set_formula(&mut wb, 0, 0, 5, "A3:A6");

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("A3:A4"));
}

#[test]
fn range_full_overlap_becomes_ref_error() {
    let mut wb = workbook();
    set_formula(&mut wb, 0, 0, 5, "A3:A4");

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("#REF!"));
}

#[test]
fn cross_sheet_refs_rewrite_and_others_are_left_alone() {
    let mut wb = workbook_two();
    set_formula(&mut wb, 0, 0, 0, "A5");
    set_formula(&mut wb, 1, 0, 0, "S!A5");
    set_formula(&mut wb, 1, 0, 1, "A5");

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 0,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 1, 0).as_deref(), Some("A6"));
    assert_eq!(formula_text(&wb, 1, 0, 0).as_deref(), Some("S!A6"));
    assert_eq!(formula_text(&wb, 1, 0, 1).as_deref(), Some("A5"));
}

#[test]
fn insert_rows_round_trips() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 3, 1, 4.0);
    set_num(&mut wb, 0, 7, 2, 8.0);
    assert_round_trip_strict(
        wb.clone(),
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    );
    assert_round_trip(
        wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    );
}

#[test]
fn delete_rows_round_trips() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 3, 1, 4.0);
    set_num(&mut wb, 0, 7, 2, 8.0);
    let op = Operation::DeleteRows {
        sheet: 0,
        at: 2,
        count: 3,
    };
    assert_round_trip_strict(wb.clone(), op.clone());
    assert_round_trip(wb, op);
}

#[test]
fn insert_columns_round_trips() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 3, 4.0);
    set_num(&mut wb, 0, 2, 7, 8.0);
    let op = Operation::InsertColumns {
        sheet: 0,
        at: 2,
        count: 3,
    };
    assert_round_trip_strict(wb.clone(), op.clone());
    assert_round_trip(wb, op);
}

#[test]
fn delete_columns_round_trips() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 3, 4.0);
    set_num(&mut wb, 0, 2, 7, 8.0);
    let op = Operation::DeleteColumns {
        sheet: 0,
        at: 2,
        count: 3,
    };
    assert_round_trip_strict(wb.clone(), op.clone());
    assert_round_trip(wb, op);
}

#[test]
fn insert_rows_round_trips_with_formulas() {
    let mut wb = workbook_two();
    set_num(&mut wb, 0, 0, 0, 10.0);
    set_formula(&mut wb, 0, 6, 0, "A1+A5");
    set_formula(&mut wb, 0, 6, 1, "A3:A8");
    set_formula(&mut wb, 1, 0, 0, "S!A5");
    assert_round_trip(
        wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    );
}

#[test]
fn delete_rows_round_trips_with_formulas_even_through_ref_errors() {
    let mut wb = workbook_two();
    set_num(&mut wb, 0, 0, 0, 10.0);
    set_num(&mut wb, 0, 4, 0, 50.0);
    set_formula(&mut wb, 0, 0, 1, "A5");
    set_formula(&mut wb, 0, 6, 0, "A1:A9");
    set_formula(&mut wb, 1, 0, 0, "S!A5");
    assert_round_trip(
        wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 4,
            count: 1,
        },
    );
}

#[test]
fn insert_columns_round_trips_with_formulas() {
    let mut wb = workbook_two();
    set_num(&mut wb, 0, 0, 0, 10.0);
    set_formula(&mut wb, 0, 0, 6, "A1+E1");
    set_formula(&mut wb, 1, 0, 0, "S!E1");
    assert_round_trip(
        wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 2,
            count: 2,
        },
    );
}

#[test]
fn delete_columns_round_trips_with_formulas() {
    let mut wb = workbook_two();
    set_num(&mut wb, 0, 0, 0, 10.0);
    set_num(&mut wb, 0, 0, 4, 50.0);
    set_formula(&mut wb, 0, 1, 0, "E1");
    set_formula(&mut wb, 0, 2, 0, "A1:I1");
    set_formula(&mut wb, 1, 0, 0, "S!E1");
    assert_round_trip(
        wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 4,
            count: 1,
        },
    );
}

fn merge(r0: u32, c0: u32, r1: u32, c1: u32) -> CellRange {
    CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1))
}

#[test]
fn insert_rows_shifts_merges_below_and_grows_a_straddling_one() {
    let mut wb = workbook();
    wb.sheets[0].merges.push(merge(4, 0, 5, 1));
    wb.sheets[0].merges.push(merge(0, 0, 3, 1));

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(wb.sheets[0].merges[0], merge(6, 0, 7, 1));
    assert_eq!(wb.sheets[0].merges[1], merge(0, 0, 5, 1));
}

#[test]
fn delete_rows_removes_inner_merge_and_clamps_straddling() {
    let mut wb = workbook();
    wb.sheets[0].merges.push(merge(2, 0, 3, 1));
    wb.sheets[0].merges.push(merge(1, 0, 4, 1));
    wb.sheets[0].merges.push(merge(6, 0, 7, 1));

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(wb.sheets[0].merges.len(), 2);
    assert_eq!(wb.sheets[0].merges[0], merge(1, 0, 2, 1));
    assert_eq!(wb.sheets[0].merges[1], merge(4, 0, 5, 1));
}

fn table(name: &str, r0: u32, c0: u32, r1: u32, c1: u32, cols: &[&str]) -> Table {
    Table {
        id: 1,
        name: name.to_owned(),
        display_name: name.to_owned(),
        range: merge(r0, c0, r1, c1),
        header_row_count: 1,
        totals_row_count: 0,
        columns: cols
            .iter()
            .enumerate()
            .map(|(i, n)| TableColumn {
                id: i as u32 + 1,
                name: (*n).to_owned(),
                totals_row_function: None,
                totals_row_label: None,
                calculated_column_formula: None,
                totals_row_formula: None,
            })
            .collect(),
        auto_filter: Some(AutoFilter {
            range: merge(r0, c0, r1, c1),
            rules: Default::default(),
        }),
        style: Default::default(),
        attrs: Default::default(),
    }
}

#[test]
fn inserting_rows_moves_a_table_rather_than_leaving_it_on_the_old_rows() {
    let mut wb = workbook();
    wb.sheets[0]
        .tables
        .push(table("Sales", 3, 0, 6, 1, &["Item", "Amount"]));

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    let t = &wb.sheets[0].tables[0];
    assert_eq!(
        t.range,
        merge(5, 0, 8, 1),
        "the whole table moved down by 2"
    );
    assert_eq!(
        t.auto_filter.as_ref().unwrap().range,
        merge(5, 0, 8, 1),
        "and so did the filter buttons, which are what the header row draws"
    );
    assert_eq!(t.columns.len(), 2, "a row insert changes no columns");
}

#[test]
fn inserting_rows_inside_a_table_grows_it() {
    let mut wb = workbook();
    wb.sheets[0]
        .tables
        .push(table("Sales", 0, 0, 4, 1, &["Item", "Amount"]));

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();

    assert_eq!(wb.sheets[0].tables[0].range, merge(0, 0, 7, 1));
}

#[test]
fn inserting_a_column_inside_a_table_gives_it_a_column_to_match() {
    let mut wb = workbook();
    wb.sheets[0]
        .tables
        .push(table("Sales", 0, 0, 4, 2, &["Item", "Qty", "Amount"]));

    apply(
        &mut wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();

    let t = &wb.sheets[0].tables[0];
    assert_eq!(t.range, merge(0, 0, 4, 3), "one column wider");
    assert_eq!(t.columns.len(), 4);
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Item", "Column4", "Qty", "Amount"]);
    let ids: std::collections::BTreeSet<u32> = t.columns.iter().map(|c| c.id).collect();
    assert_eq!(
        ids.len(),
        4,
        "ids stay unique: a filter refers to a column by id"
    );
}

#[test]
fn deleting_columns_takes_the_table_columns_with_them() {
    let mut wb = workbook();
    wb.sheets[0].tables.push(table(
        "Sales",
        0,
        1,
        4,
        4,
        &["Item", "Qty", "Price", "Amount"],
    ));

    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();

    let t = &wb.sheets[0].tables[0];
    assert_eq!(t.range, merge(0, 1, 4, 2));
    let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["Item", "Amount"],
        "the survivors are the ones outside the band"
    );
}

#[test]
fn deleting_every_row_of_a_table_removes_the_table() {
    let mut wb = workbook();
    wb.sheets[0]
        .tables
        .push(table("Sales", 2, 0, 5, 1, &["Item", "Amount"]));

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 4,
        },
    )
    .unwrap();

    assert!(
        wb.sheets[0].tables.is_empty(),
        "a table whose every row is gone is gone: {:?}",
        wb.sheets[0].tables
    );
}

#[test]
fn insert_and_delete_shift_a_hidden_row() {
    let mut wb = workbook();
    wb.sheets[0].hidden_rows.insert(5);

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].hidden_rows.contains(&8));

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].hidden_rows.contains(&5));
}

#[test]
fn delete_rows_drops_a_hidden_row_inside_the_band() {
    let mut wb = workbook();
    wb.sheets[0].hidden_rows.insert(3);

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].hidden_rows.is_empty());
}

#[test]
fn insert_columns_shifts_a_custom_width() {
    let mut wb = workbook();
    wb.sheets[0].columns.sizes.insert(2, 4200);

    apply(
        &mut wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].columns.sizes.get(&3), Some(&4200));
    assert!(!wb.sheets[0].columns.sizes.contains_key(&2));
}

#[test]
fn delete_columns_drops_a_custom_width_in_the_band() {
    let mut wb = workbook();
    wb.sheets[0].columns.sizes.insert(2, 4200);

    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].columns.sizes.is_empty());
}

#[test]
fn insert_before_freeze_boundary_grows_the_freeze() {
    let mut wb = workbook();
    wb.sheets[0].view.frozen_rows = 3;

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].view.frozen_rows, 5);
}

#[test]
fn insert_at_or_after_freeze_boundary_leaves_it_alone() {
    let mut wb = workbook();
    wb.sheets[0].view.frozen_rows = 3;

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 3,
            count: 2,
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].view.frozen_rows, 3);
}

#[test]
fn delete_across_freeze_boundary_shrinks_the_freeze_by_the_overlap() {
    let mut wb = workbook();
    wb.sheets[0].view.frozen_rows = 3;

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].view.frozen_rows, 2);
}

#[test]
fn insert_rows_metadata_round_trips_strictly() {
    let mut wb = workbook();
    wb.sheets[0].merges.push(merge(4, 0, 6, 2));
    wb.sheets[0].merges.push(merge(0, 0, 3, 1));
    wb.sheets[0].rows.sizes.insert(5, 900);
    wb.sheets[0].hidden_rows.insert(6);
    wb.sheets[0].view.frozen_rows = 2;
    set_num(&mut wb, 0, 7, 0, 1.0);

    assert_round_trip_strict(
        wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 3,
        },
    );
}

#[test]
fn delete_rows_metadata_round_trips_via_snapshot() {
    let mut wb = workbook();
    wb.sheets[0].merges.push(merge(2, 0, 3, 1));
    wb.sheets[0].merges.push(merge(1, 0, 4, 1));
    wb.sheets[0].merges.push(merge(6, 0, 7, 2));
    wb.sheets[0].rows.sizes.insert(2, 300);
    wb.sheets[0].rows.sizes.insert(6, 900);
    wb.sheets[0].hidden_rows.insert(3);
    wb.sheets[0].hidden_rows.insert(7);
    wb.sheets[0].view.frozen_rows = 3;
    set_num(&mut wb, 0, 8, 0, 1.0);

    assert_round_trip_strict(
        wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
    );
}

#[test]
fn set_sheet_metadata_is_self_inverse() {
    let mut wb = workbook();
    wb.sheets[0].merges.push(merge(0, 0, 1, 1));
    wb.sheets[0].view.frozen_cols = 2;
    assert_round_trip_strict(
        wb,
        Operation::set_sheet_metadata(
            0,
            crate::sheets::transaction::SheetMetadata {
                merges: vec![merge(3, 3, 4, 4)],
                ..Default::default()
            },
        ),
    );
}

#[test]
fn structural_op_on_missing_sheet_errors() {
    let mut wb = workbook();
    assert!(
        apply(
            &mut wb,
            Operation::InsertRows {
                sheet: 9,
                at: 0,
                count: 1
            }
        )
        .is_err()
    );
    assert!(
        apply(
            &mut wb,
            Operation::DeleteColumns {
                sheet: 9,
                at: 0,
                count: 1
            }
        )
        .is_err()
    );
}

fn named_sheet(ns: u64, name: &str) -> Sheet {
    Sheet::new(SheetId(Id::from_parts(ns, 1)), name)
}

#[test]
fn insert_and_remove_sheet_are_inverse() {
    let mut wb = workbook();
    let inverse = apply(
        &mut wb,
        Operation::InsertSheet {
            index: 1,
            sheet: Box::new(named_sheet(3, "Two")),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets.len(), 2);
    assert_eq!(wb.sheets[1].name, "Two");
    assert_eq!(inverse, Operation::RemoveSheet { index: 1 });

    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(wb.sheets[0].name, "S");
}

#[test]
fn insert_index_clamps_to_end() {
    let mut wb = workbook();
    let inverse = apply(
        &mut wb,
        Operation::InsertSheet {
            index: 99,
            sheet: Box::new(named_sheet(3, "End")),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[1].name, "End");
    assert_eq!(inverse, Operation::RemoveSheet { index: 1 });
}

#[test]
fn remove_sheet_restores_full_contents_on_undo() {
    let mut wb = workbook();
    let at = CellRef::new(2, 1);
    wb.sheets[0]
        .cells
        .set(at, Cell::value(CellValue::Number(7.0)));

    let inverse = apply(&mut wb, Operation::RemoveSheet { index: 0 }).unwrap();
    assert!(wb.sheets.is_empty());

    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(
        wb.sheets[0].cells.get(at).map(|c| c.value.clone()),
        Some(CellValue::Number(7.0))
    );
}

fn workbook_with_a_cross_sheet_chart() -> Workbook {
    use crate::sheets::model::{ChartKind, ChartSeries, ChartView};

    let mut wb = workbook();
    wb.sheets.push(named_sheet(3, "Other"));
    let mut chart = ChartView::new(
        CellRange::new(CellRef::new(0, 0), CellRef::new(9, 5)),
        ChartKind::Column,
    );
    chart.series.push(ChartSeries {
        name: "Rev".to_owned(),
        categories: Some("S!$A$2:$A$4".to_owned()),
        values: "S!$B$2:$B$4".to_owned(),
        ..ChartSeries::default()
    });
    chart.series.push(ChartSeries {
        name: "FromOther".to_owned(),
        categories: Some("Other!$A$1:$A$3".to_owned()),
        values: "Other!$B$1:$B$3".to_owned(),
        ..ChartSeries::default()
    });
    wb.sheets[0].charts.push(chart);
    wb
}

fn series_text(wb: &Workbook) -> Vec<(String, Option<String>)> {
    wb.sheets[0].charts[0]
        .series
        .iter()
        .map(|s| (s.values.clone(), s.categories.clone()))
        .collect()
}

#[test]
fn removing_a_sheet_breaks_the_chart_series_that_named_it() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    assert_eq!(
        series_text(&wb),
        vec![
            ("S!$B$2:$B$4".to_owned(), Some("S!$A$2:$A$4".to_owned())),
            ("#REF!".to_owned(), Some("#REF!".to_owned())),
        ],
        "the series naming the removed sheet must break, and the other must not"
    );
}

#[test]
fn a_recreated_sheet_of_the_same_name_does_not_adopt_the_old_series() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    apply(
        &mut wb,
        Operation::InsertSheet {
            index: 1,
            sheet: Box::new(named_sheet(9, "Other")),
        },
    )
    .unwrap();

    assert_eq!(wb.sheets[1].name, "Other", "the name is back");
    assert_eq!(
        series_text(&wb)[1],
        ("#REF!".to_owned(), Some("#REF!".to_owned())),
        "the series must stay broken rather than adopt the new sheet"
    );
}

#[test]
fn a_series_naming_the_removed_sheet_in_another_case_breaks_too() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    wb.sheets[0].charts[0].series[1].values = "other!$B$1:$B$3".to_owned();
    apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    assert_eq!(series_text(&wb)[1].0, "#REF!");
}

#[test]
fn undoing_the_removal_restores_the_broken_series() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    let before = series_text(&wb);
    let inverse = apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    assert!(
        matches!(inverse, Operation::Batch(_)),
        "the inverse has to carry the reference restore: {inverse:?}"
    );
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets.len(), 2);
    assert_eq!(wb.sheets[1].name, "Other");
    assert_eq!(
        series_text(&wb),
        before,
        "undo must put the references back"
    );

    let mut plain = workbook();
    plain.sheets.push(named_sheet(3, "Other"));
    let inverse = apply(&mut plain, Operation::RemoveSheet { index: 1 }).unwrap();
    assert!(
        matches!(inverse, Operation::InsertSheet { .. }),
        "{inverse:?}"
    );
}

#[test]
fn undoing_a_column_delete_restores_a_chart_on_another_sheet() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    let before = series_text(&wb);

    let inverse = apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 1,
            at: 1,
            count: 1,
        },
    )
    .unwrap();

    assert_ne!(
        series_text(&wb),
        before,
        "the premise is gone: the delete no longer touches this series at all"
    );

    apply(&mut wb, inverse).unwrap();
    assert_eq!(
        series_text(&wb),
        before,
        "undo must put the chart's series back, not only the column"
    );
}

#[test]
fn undoing_a_column_move_restores_a_chart_on_another_sheet() {
    let mut wb = workbook_with_a_cross_sheet_chart();
    let before = series_text(&wb);

    let inverse = apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 1,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();

    assert_ne!(
        series_text(&wb),
        before,
        "the premise is gone: the move no longer touches this series"
    );
    apply(&mut wb, inverse).unwrap();
    assert_eq!(
        series_text(&wb),
        before,
        "undo must put the chart's series back after a move too"
    );
}

#[test]
fn remove_missing_sheet_errors() {
    let mut wb = workbook();
    assert!(apply(&mut wb, Operation::RemoveSheet { index: 5 }).is_err());
}

#[test]
fn rename_sheet_inverse_restores_name() {
    let mut wb = workbook();
    let inverse = apply(
        &mut wb,
        Operation::RenameSheet {
            index: 0,
            name: "Renamed".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].name, "Renamed");
    assert_eq!(
        inverse,
        Operation::RenameSheet {
            index: 0,
            name: "S".to_owned()
        }
    );
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].name, "S");
}

#[test]
fn move_sheet_is_invertible() {
    let mut wb = workbook();
    apply(
        &mut wb,
        Operation::InsertSheet {
            index: 1,
            sheet: Box::new(named_sheet(3, "B")),
        },
    )
    .unwrap();
    apply(
        &mut wb,
        Operation::InsertSheet {
            index: 2,
            sheet: Box::new(named_sheet(4, "C")),
        },
    )
    .unwrap();
    let inverse = apply(&mut wb, Operation::MoveSheet { from: 0, to: 2 }).unwrap();
    assert_eq!(
        wb.sheets
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        vec!["B", "C", "S"]
    );
    assert_eq!(inverse, Operation::MoveSheet { from: 2, to: 0 });
    apply(&mut wb, inverse).unwrap();
    assert_eq!(
        wb.sheets
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        vec!["S", "B", "C"]
    );
}

#[test]
fn move_sheet_out_of_range_errors() {
    let mut wb = workbook();
    assert!(apply(&mut wb, Operation::MoveSheet { from: 0, to: 9 }).is_err());
    assert!(apply(&mut wb, Operation::MoveSheet { from: 9, to: 0 }).is_err());
}

#[test]
fn set_tab_color_inverse_restores_prior() {
    let mut wb = workbook();
    let inverse = apply(
        &mut wb,
        Operation::SetTabColor {
            sheet: 0,
            color: Some("FF0000".to_owned()),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].tab_color.as_deref(), Some("FF0000"));
    assert_eq!(
        inverse,
        Operation::SetTabColor {
            sheet: 0,
            color: None
        }
    );
    apply(
        &mut wb,
        Operation::SetTabColor {
            sheet: 0,
            color: Some("00FF00".to_owned()),
        },
    )
    .unwrap();
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].tab_color, None);
}

#[test]
fn sheet_ops_undo_redo_through_history() {
    let mut wb = workbook();
    let mut history = History::new();

    history
        .apply(
            &mut wb,
            Operation::InsertSheet {
                index: 1,
                sheet: Box::new(named_sheet(3, "Extra")),
            },
        )
        .unwrap();
    history
        .apply(
            &mut wb,
            Operation::RenameSheet {
                index: 1,
                name: "Data".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(wb.sheets[1].name, "Data");

    history.undo(&mut wb).unwrap();
    assert_eq!(wb.sheets[1].name, "Extra");
    history.undo(&mut wb).unwrap();
    assert_eq!(wb.sheets.len(), 1);

    history.redo(&mut wb).unwrap();
    assert_eq!(wb.sheets[1].name, "Extra");
    history.redo(&mut wb).unwrap();
    assert_eq!(wb.sheets[1].name, "Data");
}

#[test]
fn rename_sheet_rewrites_cross_sheet_refs_and_undoes() {
    let mut wb = Workbook::new(Id::from_parts(1, 1));
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "Data"));
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 2)), "Report"));
    set_formula(&mut wb, 1, 0, 0, "Data!A1+1");
    assert_eq!(formula_text(&wb, 1, 0, 0).as_deref(), Some("Data!A1+1"));

    let inverse = apply(
        &mut wb,
        Operation::RenameSheet {
            index: 0,
            name: "Facts".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].name, "Facts");
    assert_eq!(formula_text(&wb, 1, 0, 0).as_deref(), Some("Facts!A1+1"));

    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].name, "Data");
    assert_eq!(formula_text(&wb, 1, 0, 0).as_deref(), Some("Data!A1+1"));
}

// ---- Defined names: undoable define / rename / delete

#[test]
fn set_defined_names_is_self_inverse() {
    let mut wb = workbook();
    let named = |n: &str, f: &str| crate::sheets::model::DefinedName {
        name: n.to_owned(),
        sheet: None,
        formula: parse(f).unwrap(),
        comment: None,
        attributes: Default::default(),
    };

    let inverse = apply(
        &mut wb,
        Operation::SetDefinedNames(vec![named("Total", "A1:A3")]),
    )
    .unwrap();
    assert_eq!(wb.defined_names.len(), 1);
    assert_eq!(wb.defined_names[0].name, "Total");
    assert_eq!(inverse, Operation::SetDefinedNames(vec![]));

    apply(&mut wb, inverse).unwrap();
    assert!(wb.defined_names.is_empty());
}

#[test]
fn defined_names_undo_redo_through_history() {
    let mut wb = workbook();
    let mut history = History::new();
    let named = |n: &str, f: &str| crate::sheets::model::DefinedName {
        name: n.to_owned(),
        sheet: None,
        formula: parse(f).unwrap(),
        comment: None,
        attributes: Default::default(),
    };

    history
        .apply(
            &mut wb,
            Operation::SetDefinedNames(vec![named("Total", "A1:A3")]),
        )
        .unwrap();
    assert_eq!(wb.defined_names[0].name, "Total");

    history
        .apply(
            &mut wb,
            Operation::SetDefinedNames(vec![named("Grand", "A1:A3")]),
        )
        .unwrap();
    assert_eq!(wb.defined_names[0].name, "Grand");

    history.undo(&mut wb).unwrap();
    assert_eq!(wb.defined_names[0].name, "Total");
    history.undo(&mut wb).unwrap();
    assert!(wb.defined_names.is_empty());

    history.redo(&mut wb).unwrap();
    assert_eq!(wb.defined_names[0].name, "Total");
    history.redo(&mut wb).unwrap();
    assert_eq!(wb.defined_names[0].name, "Grand");
}

fn sheet_with_filter(r0: u32, r1: u32) -> Workbook {
    use crate::sheets::model::AutoFilter;
    let mut wb = workbook();
    wb.sheets[0].auto_filter = Some(AutoFilter::new(CellRange::new(
        CellRef::new(r0, 0),
        CellRef::new(r1, 2),
    )));
    wb
}

#[test]
fn inserting_rows_moves_the_filter_range_and_its_hidden_rows() {
    let mut wb = sheet_with_filter(0, 9);
    wb.sheets[0].filter_hidden.insert(5);
    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();
    let f = wb.sheets[0].auto_filter.as_ref().unwrap();
    assert_eq!(f.range.start.row, 0);
    assert_eq!(f.range.end.row, 12);
    assert!(wb.sheets[0].filter_hidden.contains(&8));
    assert!(!wb.sheets[0].filter_hidden.contains(&5));
}

#[test]
fn deleting_rows_drops_filtered_rows_in_the_band_and_shifts_the_rest() {
    let mut wb = sheet_with_filter(0, 9);
    wb.sheets[0].filter_hidden.extend([3, 7]);
    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 3,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[0]
            .filter_hidden
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        vec![4]
    );
    assert_eq!(wb.sheets[0].auto_filter.as_ref().unwrap().range.end.row, 6);
}

#[test]
fn deleting_the_whole_filter_range_removes_the_filter() {
    let mut wb = sheet_with_filter(2, 5);
    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 0,
            count: 8,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].auto_filter.is_none());
}

#[test]
fn set_sheet_metadata_restores_the_filter_on_undo() {
    use crate::sheets::model::{AutoFilter, FilterRule};

    let mut wb = sheet_with_filter(0, 9);
    let mut with_rule = AutoFilter::new(CellRange::new(CellRef::new(0, 0), CellRef::new(9, 2)));
    with_rule
        .rules
        .insert(1, FilterRule::Values(vec!["Apple".into()]));

    let inverse = apply(
        &mut wb,
        Operation::set_sheet_metadata(
            0,
            crate::sheets::transaction::SheetMetadata {
                auto_filter: Some(with_rule),
                filter_hidden: [4u32].into_iter().collect(),
                ..Default::default()
            },
        ),
    )
    .unwrap();
    assert!(wb.sheets[0].is_row_hidden(4));

    apply(&mut wb, inverse).unwrap();
    assert!(wb.sheets[0].filter_hidden.is_empty());
    assert!(!wb.sheets[0].is_row_hidden(4));
    assert!(
        wb.sheets[0]
            .auto_filter
            .as_ref()
            .is_some_and(|f| f.rules.is_empty())
    );
}

#[test]
fn the_operation_enum_stays_small_enough_for_the_undo_stack() {
    assert!(
        std::mem::size_of::<Operation>() <= 128,
        "Operation grew to {} bytes; box the payload of whatever was added",
        std::mem::size_of::<Operation>()
    );
}

#[test]
fn sheet_metadata_install_returns_the_exact_prior_bundle() {
    let mut wb = workbook();
    wb.sheets[0].row_outline_levels.insert(3, 2);
    wb.sheets[0].collapsed_rows.insert(5);
    wb.sheets[0].hidden_rows.insert(3);

    let replacement = crate::sheets::transaction::SheetMetadata::default();
    let inverse = apply(&mut wb, Operation::set_sheet_metadata(0, replacement)).unwrap();
    assert!(wb.sheets[0].row_outline_levels.is_empty());
    assert!(wb.sheets[0].collapsed_rows.is_empty());

    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].row_level(3), 2);
    assert!(wb.sheets[0].collapsed_rows.contains(&5));
    assert!(wb.sheets[0].is_row_hidden(3));
}

#[test]
fn apply_narrows_a_whole_bundle_to_the_fields_that_actually_changed() {
    let mut wb = workbook();
    let mut data = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);
    data.view.hide_gridlines = !data.view.hide_gridlines;

    let inverse = apply(&mut wb, Operation::set_sheet_metadata(0, data)).unwrap();

    assert_eq!(
        inverse.sheet_fields(),
        crate::sheets::transaction::SheetFields::VIEW
    );
}

#[test]
fn an_op_that_changes_nothing_narrows_to_nothing() {
    let mut wb = workbook();
    let unchanged = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);

    let inverse = apply(&mut wb, Operation::set_sheet_metadata(0, unchanged)).unwrap();

    assert!(inverse.sheet_fields().is_empty());
}

#[test]
fn the_inverse_restores_only_the_field_the_op_touched() {
    let mut wb = workbook();
    wb.sheets[0].comments.clear();

    let mut data = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);
    data.view.hide_gridlines = true;
    let inverse = apply(&mut wb, Operation::set_sheet_metadata(0, data)).unwrap();

    wb.sheets[0].hidden_rows.insert(7);

    apply(&mut wb, inverse).unwrap();
    assert!(!wb.sheets[0].view.hide_gridlines, "the view is restored");
    assert!(
        wb.sheets[0].hidden_rows.contains(&7),
        "the unrelated field survives the undo"
    );
}

#[test]
fn concurrent_edits_to_different_fields_are_distinguishable() {
    let mut wb = workbook();
    let base = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);

    let mut resize = base.clone();
    resize.columns.sizes.insert(2, 140);

    let mut comment = base.clone();
    comment
        .comments
        .push(CellComment::note(CellRef::new(0, 0), "second user", None));

    let a = apply(&mut wb.clone(), Operation::set_sheet_metadata(0, resize))
        .unwrap()
        .sheet_fields();
    let b = apply(&mut wb, Operation::set_sheet_metadata(0, comment))
        .unwrap()
        .sheet_fields();

    assert!(
        !a.intersects(b),
        "a column resize and a comment do not collide"
    );
    assert_eq!(a, crate::sheets::transaction::SheetFields::COLUMNS);
    assert_eq!(b, crate::sheets::transaction::SheetFields::COMMENTS);
}

#[test]
fn concurrent_edits_to_the_same_field_do_collide() {
    let mut wb = workbook();
    let base = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);

    let mut one = base.clone();
    one.columns.sizes.insert(2, 140);
    let mut two = base.clone();
    two.columns.sizes.insert(5, 200);

    let a = apply(&mut wb.clone(), Operation::set_sheet_metadata(0, one))
        .unwrap()
        .sheet_fields();
    let b = apply(&mut wb, Operation::set_sheet_metadata(0, two))
        .unwrap()
        .sheet_fields();

    assert!(a.intersects(b), "two column resizes are the same field");
}

#[test]
fn a_batch_reports_the_union_of_its_metadata_fields() {
    let mut wb = workbook();
    let base = crate::sheets::transaction::SheetMetadata::capture(&wb.sheets[0]);

    let mut view = base.clone();
    view.view.hide_gridlines = true;
    let mut cols = base.clone();
    cols.columns.sizes.insert(1, 99);

    let batch = Operation::Batch(vec![
        Operation::set_sheet_metadata(0, view),
        Operation::set_sheet_metadata(0, cols),
    ]);
    let inverse = apply(&mut wb, batch).unwrap();

    assert_eq!(
        inverse.sheet_fields(),
        crate::sheets::transaction::SheetFields::VIEW
            .union(crate::sheets::transaction::SheetFields::COLUMNS)
    );
}
#[test]
fn a_structural_insert_carries_the_outline_with_it() {
    let mut wb = workbook();
    wb.sheets[0].row_outline_levels.insert(5, 2);
    wb.sheets[0].collapsed_rows.insert(5);

    let inverse = apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 0,
            count: 3,
        },
    )
    .unwrap();

    assert_eq!(wb.sheets[0].row_outline_levels.get(&8), Some(&2));
    assert!(wb.sheets[0].collapsed_rows.contains(&8));

    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[0].row_outline_levels.get(&5), Some(&2));
    assert!(wb.sheets[0].collapsed_rows.contains(&5));
}

#[test]
fn a_structural_delete_drops_the_outline_it_removes_and_moves_the_rest() {
    let mut wb = workbook();
    wb.sheets[0].row_outline_levels.insert(2, 1);
    wb.sheets[0].row_outline_levels.insert(7, 3);
    wb.sheets[0].collapsed_cols.insert(4);

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 1,
            count: 3,
        },
    )
    .unwrap();

    assert!(
        !wb.sheets[0].row_outline_levels.contains_key(&2),
        "the level inside the deleted band goes with it"
    );
    assert_eq!(
        wb.sheets[0].row_outline_levels.get(&4),
        Some(&3),
        "the one below moves up by the band width"
    );
    assert!(
        wb.sheets[0].collapsed_cols.contains(&4),
        "a row delete leaves the column outline alone"
    );
}

mod no_op_edits {
    use super::*;
    use crate::sheets::transaction::{SheetFields, SheetMetadata};

    fn unchanged_bundle(wb: &Workbook) -> Operation {
        Operation::set_sheet_metadata(0, SheetMetadata::capture(&wb.sheets[0]))
    }

    #[test]
    fn a_metadata_bundle_that_differs_in_nothing_is_not_undoable() {
        let mut wb = workbook();
        let mut history = History::default();

        let current = wb.clone();
        history.apply(&mut wb, unchanged_bundle(&current)).unwrap();

        assert!(
            !history.can_undo(),
            "nothing changed, so there is nothing to undo — an entry here is \
             one the user presses Ctrl+Z for and sees no effect from"
        );
    }

    #[test]
    fn the_first_undo_after_a_real_edit_reverses_that_edit() {
        let mut wb = workbook();
        let mut history = History::default();

        history
            .apply(
                &mut wb,
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(0, 0),
                    cell: Some(Cell::value(CellValue::Number(7.0))),
                },
            )
            .unwrap();
        let after = wb.clone();
        history.apply(&mut wb, unchanged_bundle(&after)).unwrap();

        history.undo(&mut wb).unwrap();
        assert_eq!(
            value_at(&wb, CellRef::new(0, 0)),
            CellValue::Empty,
            "one undo, one edit reversed"
        );
    }

    #[test]
    fn a_no_op_does_not_discard_the_redo_stack() {
        let mut wb = workbook();
        let mut history = History::default();

        history
            .apply(
                &mut wb,
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(0, 0),
                    cell: Some(Cell::value(CellValue::Number(7.0))),
                },
            )
            .unwrap();
        history.undo(&mut wb).unwrap();
        assert!(history.can_redo());

        let current = wb.clone();
        history.apply(&mut wb, unchanged_bundle(&current)).unwrap();
        assert!(history.can_redo(), "the redo was not thrown away");

        history.redo(&mut wb).unwrap();
        assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(7.0));
    }

    #[test]
    fn a_metadata_bundle_that_does_differ_is_still_undoable() {
        let mut wb = workbook();
        let mut history = History::default();

        let mut data = SheetMetadata::capture(&wb.sheets[0]);
        data.view.frozen_rows = 2;
        history
            .apply(&mut wb, Operation::set_sheet_metadata(0, data))
            .unwrap();

        assert!(history.can_undo(), "a real change is on the stack");
        history.undo(&mut wb).unwrap();
        assert_eq!(wb.sheets[0].view.frozen_rows, 0, "and it reverses");
    }

    #[test]
    fn a_batch_of_nothing_is_nothing() {
        let mut wb = workbook();
        let mut history = History::default();
        let current = wb.clone();

        history
            .apply(
                &mut wb,
                Operation::Batch(vec![unchanged_bundle(&current), unchanged_bundle(&current)]),
            )
            .unwrap();
        assert!(!history.can_undo());

        let mut data = SheetMetadata::capture(&wb.sheets[0]);
        data.view.frozen_cols = 1;
        history
            .apply(
                &mut wb,
                Operation::Batch(vec![
                    unchanged_bundle(&current),
                    Operation::set_sheet_metadata(0, data),
                ]),
            )
            .unwrap();
        assert!(history.can_undo(), "one member did something");
    }

    #[test]
    fn the_mask_is_what_makes_it_provable() {
        let mut wb = workbook();
        let current = wb.clone();
        let inverse = apply(&mut wb, unchanged_bundle(&current)).unwrap();
        assert_eq!(inverse.sheet_fields(), SheetFields::NONE);
    }
}

mod clearing_history {
    use super::*;

    #[test]
    fn a_populated_workbook_starts_with_nothing_to_undo() {
        let mut wb = workbook();
        let mut history = History::default();
        for row in 0..5u32 {
            history
                .apply(
                    &mut wb,
                    Operation::SetCell {
                        sheet: 0,
                        at: CellRef::new(row, 0),
                        cell: Some(Cell::value(CellValue::Number(f64::from(row)))),
                    },
                )
                .unwrap();
        }
        assert!(
            history.can_undo(),
            "the seed is on the stack, as it must be"
        );

        history.clear();
        assert!(!history.can_undo(), "and then it is the starting point");
        assert!(!history.can_redo());
        assert_eq!(
            value_at(&wb, CellRef::new(4, 0)),
            CellValue::Number(4.0),
            "clearing the history keeps the document — it is not an undo"
        );
    }

    #[test]
    fn editing_after_a_clear_is_undoable_back_to_that_point_and_no_further() {
        let mut wb = workbook();
        let mut history = History::default();
        history
            .apply(
                &mut wb,
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(0, 0),
                    cell: Some(Cell::value(CellValue::Number(1.0))),
                },
            )
            .unwrap();
        history.clear();

        history
            .apply(
                &mut wb,
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(0, 0),
                    cell: Some(Cell::value(CellValue::Number(2.0))),
                },
            )
            .unwrap();
        history.undo(&mut wb).unwrap();

        assert_eq!(
            value_at(&wb, CellRef::new(0, 0)),
            CellValue::Number(1.0),
            "back to the starting point"
        );
        assert!(!history.can_undo(), "and no further back than that");
    }
}

#[test]
fn the_retained_bytes_field_is_not_a_wire_break() {
    use crate::sheets::model::{Id, Sheet, SheetId};
    use crate::sheets::transaction::SheetMetadata;

    let sheet = Sheet::new(SheetId(Id::from_parts(0x5348, 1)), "Sheet1");
    let forward = Operation::set_sheet_metadata(0, SheetMetadata::capture(&sheet));

    let json = serde_json::to_string(&forward).expect("serialises");
    assert!(
        !json.contains("restore"),
        "a forward edit grew a field: {json}"
    );

    let from_v5 = json.clone();
    let parsed: Operation = serde_json::from_str(&from_v5).expect("an older message still parses");
    assert_eq!(parsed, forward);

    let with_field = json.replace(
        r#""changed":"#,
        r#""restore":{"parts":[],"rels":[]},"changed":"#,
    );
    assert_ne!(with_field, json, "the substitution found nothing to do");
    let parsed: Operation = serde_json::from_str(&with_field).expect("parses with the field");
    assert_eq!(parsed, forward);
}

fn a_library(names: &[&str]) -> crate::sheets::model::MacroLibrary {
    crate::sheets::model::MacroLibrary {
        macros: names
            .iter()
            .map(|n| crate::sheets::model::Macro {
                guid: format!("g-{n}"),
                name: (*n).to_owned(),
                source: format!("Api.GetActiveSheet().GetRange(\"A1\").SetValue(\"{n}\");"),
                autostart: *n == "auto",
            })
            .collect(),
        custom_functions: vec![crate::sheets::model::CustomFunctionSource {
            guid: "cf".to_owned(),
            name: "Function 1".to_owned(),
            source: "Api.AddCustomFunction(function F(){return 1;});".to_owned(),
        }],
    }
}

#[test]
fn an_oversized_macro_library_is_refused_by_apply() {
    let mut wb = workbook();
    let mut library = a_library(&["a"]);
    library.macros[0].source = "x".repeat(crate::sheets::model::MAX_MACRO_SOURCE_BYTES + 1);
    let err = apply(&mut wb, Operation::SetMacros(library)).unwrap_err();
    assert_eq!(err.code(), "SHEETS-TXN-0002");
    assert!(wb.macros.is_empty());
}

mod defined_names_shift {
    use super::*;
    use crate::sheets::model::DefinedName;

    fn named(refers_to: &str, scoped: bool) -> Workbook {
        let mut wb = workbook();
        let sheet = wb.sheets[0].id;
        wb.defined_names.push(DefinedName {
            name: "Total".to_owned(),
            sheet: scoped.then_some(sheet),
            formula: parse(refers_to).expect("parses"),
            comment: None,
            attributes: Default::default(),
        });
        wb
    }

    fn refers_to(wb: &Workbook, expected: &str) -> bool {
        wb.defined_names[0].formula == parse(expected).expect("parses")
    }

    #[test]
    fn a_name_below_an_insert_follows_its_target() {
        let mut wb = named("S!$A$10", false);
        apply(
            &mut wb,
            Operation::InsertRows {
                sheet: 0,
                at: 2,
                count: 5,
            },
        )
        .expect("inserted");

        assert!(
            refers_to(&wb, "S!$A$15"),
            "the name stayed where the data no longer is: {:?}",
            wb.defined_names[0].formula
        );
    }

    #[test]
    fn a_name_below_a_delete_follows_its_target() {
        let mut wb = named("S!$A$10", false);
        apply(
            &mut wb,
            Operation::DeleteRows {
                sheet: 0,
                at: 2,
                count: 3,
            },
        )
        .expect("deleted");

        assert!(
            refers_to(&wb, "S!$A$7"),
            "{:?}",
            wb.defined_names[0].formula
        );
    }

    #[test]
    fn a_name_above_the_insert_is_left_alone() {
        let mut wb = named("S!$A$1", false);
        apply(
            &mut wb,
            Operation::InsertRows {
                sheet: 0,
                at: 5,
                count: 3,
            },
        )
        .expect("inserted");

        assert!(
            refers_to(&wb, "S!$A$1"),
            "{:?}",
            wb.defined_names[0].formula
        );
    }

    #[test]
    fn a_sheet_scoped_name_follows_too() {
        let mut wb = named("S!$B$8:$B$12", true);
        apply(
            &mut wb,
            Operation::InsertRows {
                sheet: 0,
                at: 0,
                count: 2,
            },
        )
        .expect("inserted");

        assert!(
            refers_to(&wb, "S!$B$10:$B$14"),
            "{:?}",
            wb.defined_names[0].formula
        );
    }
}

fn validation_over(r0: u32, r1: u32) -> crate::sheets::model::DataValidation {
    crate::sheets::model::DataValidation {
        range: merge(r0, 0, r1, 0),
        values: Vec::new(),
        kind: Default::default(),
        operator: Default::default(),
        formula1: String::new(),
        formula2: String::new(),
        allow_blank: true,
        error_style: None,
        hide_dropdown: false,
        ime_mode: None,
        error_title: String::new(),
        error_text: String::new(),
        prompt_title: String::new(),
        prompt_text: String::new(),
    }
}

#[test]
fn inserting_rows_moves_a_data_validation() {
    let mut wb = workbook();
    wb.sheets[0]
        .validations
        .push(crate::sheets::model::DataValidation {
            range: merge(4, 0, 7, 0),
            values: Vec::new(),
            kind: Default::default(),
            operator: Default::default(),
            formula1: String::new(),
            formula2: String::new(),
            allow_blank: true,
            error_style: None,
            hide_dropdown: false,
            ime_mode: None,
            error_title: String::new(),
            error_text: String::new(),
            prompt_title: String::new(),
            prompt_text: String::new(),
        });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();

    let moved = &wb.sheets[0].validations[0].range;
    assert_eq!(
        (moved.start.row, moved.end.row),
        (5, 8),
        "the validation stayed on the rows its data left"
    );
}

#[test]
fn inserting_rows_moves_a_conditional_format() {
    let mut wb = workbook();
    wb.sheets[0]
        .conditional_formats
        .push(crate::sheets::model::ConditionalFormat {
            range: merge(4, 0, 7, 0),
            rule: crate::sheets::model::CfRule::GreaterThan(1.0),
            fill: String::new(),
            font_color: None,
            bold: false,
            priority: 1,
            stop_if_true: false,
        });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();

    let moved = &wb.sheets[0].conditional_formats[0].range;
    assert_eq!(
        (moved.start.row, moved.end.row),
        (5, 8),
        "the highlight stayed on the rows its data left"
    );
}

#[test]
fn deleting_rows_moves_them_back() {
    let mut wb = workbook();
    wb.sheets[0]
        .validations
        .push(crate::sheets::model::DataValidation {
            range: merge(4, 0, 7, 0),
            values: Vec::new(),
            kind: Default::default(),
            operator: Default::default(),
            formula1: String::new(),
            formula2: String::new(),
            allow_blank: true,
            error_style: None,
            hide_dropdown: false,
            ime_mode: None,
            error_title: String::new(),
            error_text: String::new(),
            prompt_title: String::new(),
            prompt_text: String::new(),
        });
    wb.sheets[0]
        .conditional_formats
        .push(crate::sheets::model::ConditionalFormat {
            range: merge(4, 0, 7, 0),
            rule: crate::sheets::model::CfRule::GreaterThan(1.0),
            fill: String::new(),
            font_color: None,
            bold: false,
            priority: 1,
            stop_if_true: false,
        });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();
    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();

    assert_eq!(
        (
            wb.sheets[0].validations[0].range.start.row,
            wb.sheets[0].conditional_formats[0].range.start.row
        ),
        (4, 4),
        "a round trip left them somewhere else"
    );
}

#[test]
fn inserting_rows_moves_a_comment_and_deleting_takes_it_with_the_row() {
    let mut wb = workbook();
    wb.sheets[0]
        .comments
        .push(crate::sheets::model::CellComment {
            at: CellRef::new(5, 0),
            text: "check this".to_owned(),
            author: None,
            created: None,
            resolved: false,
            replies: Vec::new(),
        });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[0].comments[0].at.row, 6,
        "the note stayed on the row its cell left"
    );

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 6,
            count: 1,
        },
    )
    .unwrap();
    assert!(
        wb.sheets[0].comments.is_empty(),
        "the note outlived the cell it annotates"
    );
}

#[test]
fn inserting_rows_moves_a_hyperlink_and_a_delete_can_remove_it() {
    let mut wb = workbook();
    wb.sheets[0]
        .hyperlinks
        .push(crate::sheets::model::Hyperlink {
            range: merge(4, 0, 4, 0),
            target: Some("https://example.invalid/".to_owned()),
            location: None,
            tooltip: None,
            display: None,
        });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[0].hyperlinks[0].range.start.row, 5,
        "the link stayed on the row its cell left"
    );

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 5,
            count: 1,
        },
    )
    .unwrap();
    assert!(
        wb.sheets[0].hyperlinks.is_empty(),
        "a link survived the cells it covered"
    );
}

#[test]
fn a_delete_that_drops_a_validation_is_undone_by_its_inverse() {
    let mut wb = workbook();
    wb.sheets[0].validations.push(validation_over(4, 7));

    let inverse = apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 4,
            count: 4,
        },
    )
    .unwrap();
    assert!(wb.sheets[0].validations.is_empty(), "the delete kept it");

    apply(&mut wb, inverse).unwrap();
    assert_eq!(
        wb.sheets[0]
            .validations
            .first()
            .map(|v| (v.range.start.row, v.range.end.row)),
        Some((4, 7)),
        "undo did not bring the validation back"
    );
}

fn rows(top: u32, bottom: u32, col: u32) -> CellRange {
    CellRange::new(CellRef::new(top, col), CellRef::new(bottom, col))
}

#[test]
fn insert_rows_moves_charts_images_and_pivots() {
    use crate::sheets::model::{ChartKind, ChartSeries, ChartView, Emu, ImageView};

    let mut wb = workbook();
    let sheet = &mut wb.sheets[0];
    let mut chart = ChartView::new(rows(4, 9, 5), ChartKind::Column);
    chart.series.push(ChartSeries {
        name: "Amount".into(),
        categories: Some("S!$A$2:$A$11".into()),
        values: "S!$D$2:$D$11".into(),
        ..ChartSeries::default()
    });
    sheet.charts.push(chart);
    sheet.images.push(ImageView {
        anchor: rows(4, 9, 8),
        from_offset: Emu::default(),
        to_offset: Emu::default(),
        part: "xl/media/image1.png".into(),
        extent: None,
    });

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    let sheet = &wb.sheets[0];
    assert_eq!(
        sheet.charts[0].anchor,
        rows(6, 11, 5),
        "a chart's frame must follow the rows it sits on"
    );
    assert_eq!(
        sheet.charts[0].series[0].values, "S!$D$4:$D$13",
        "a series must follow the data it plots"
    );
    assert_eq!(
        sheet.charts[0].series[0].categories.as_deref(),
        Some("S!$A$4:$A$13"),
        "a series' categories must follow their data too"
    );
    assert_eq!(
        sheet.images[0].anchor,
        rows(6, 11, 8),
        "an image's frame must follow the rows it sits on"
    );
}

#[test]
fn insert_rows_moves_a_pivot_source_and_output_independently() {
    use crate::sheets::model::PivotTable;

    let mut wb = workbook();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(3, 1)), "Report"));
    let data_sheet = wb.sheets[0].id;
    let mut pivot = PivotTable::new(
        1,
        "P".into(),
        data_sheet,
        CellRange::new(CellRef::new(4, 0), CellRef::new(9, 3)),
        CellRef::new(4, 0),
    );
    pivot.output = Some(CellRange::new(CellRef::new(4, 0), CellRef::new(8, 2)));
    wb.sheets[1].pivots.push(pivot);

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();
    let pivot = &wb.sheets[1].pivots[0];
    assert_eq!(
        pivot.source,
        CellRange::new(CellRef::new(6, 0), CellRef::new(11, 3)),
        "an insert on the source sheet must move the source rectangle"
    );
    assert_eq!(
        pivot.anchor,
        CellRef::new(4, 0),
        "it must not move the report, which is on another sheet"
    );

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 1,
            at: 0,
            count: 1,
        },
    )
    .unwrap();
    let pivot = &wb.sheets[1].pivots[0];
    assert_eq!(
        pivot.anchor,
        CellRef::new(5, 0),
        "an insert above the report must move the report"
    );
    assert_eq!(
        pivot.output.unwrap(),
        CellRange::new(CellRef::new(5, 0), CellRef::new(9, 2)),
        "and the extent the last refresh wrote, so the next one clears it"
    );
    assert_eq!(
        pivot.source,
        CellRange::new(CellRef::new(6, 0), CellRef::new(11, 3)),
        "it must not move the source, which is on another sheet"
    );
}

#[test]
fn delete_rows_clamps_charts_and_images_and_breaks_lost_series() {
    use crate::sheets::model::{ChartKind, ChartSeries, ChartView, Emu, ImageView};

    let mut wb = workbook();
    let sheet = &mut wb.sheets[0];
    let mut straddling = ChartView::new(rows(0, 9, 5), ChartKind::Column);
    straddling.series.push(ChartSeries {
        name: "kept".into(),
        categories: None,
        values: "S!$D$1:$D$20".into(),
        ..ChartSeries::default()
    });
    sheet.charts.push(straddling);
    let mut doomed = ChartView::new(rows(4, 5, 9), ChartKind::Pie);
    doomed.series.push(ChartSeries {
        name: "gone".into(),
        categories: None,
        values: "S!$E$5:$E$6".into(),
        ..ChartSeries::default()
    });
    sheet.charts.push(doomed);
    sheet.images.push(ImageView {
        anchor: rows(4, 5, 12),
        from_offset: Emu::default(),
        to_offset: Emu::default(),
        part: "xl/media/image1.png".into(),
        extent: None,
    });
    sheet.images.push(ImageView {
        anchor: rows(8, 12, 13),
        from_offset: Emu::default(),
        to_offset: Emu::default(),
        part: "xl/media/image2.png".into(),
        extent: None,
    });

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 4,
            count: 3,
        },
    )
    .unwrap();

    let sheet = &wb.sheets[0];
    assert_eq!(
        sheet.charts.len(),
        1,
        "a chart whose whole frame is deleted goes with it"
    );
    assert_eq!(
        sheet.charts[0].anchor,
        rows(0, 6, 5),
        "a chart straddling the band shrinks by the rows it lost"
    );
    assert_eq!(
        sheet.charts[0].series[0].values, "S!$D$1:$D$17",
        "a series spanning the band shrinks by the rows it lost"
    );
    assert_eq!(
        sheet.images.len(),
        1,
        "an image whose whole frame is deleted goes with it"
    );
    assert_eq!(
        sheet.images[0].anchor,
        rows(5, 9, 13),
        "an image below the band moves up"
    );
}

#[test]
fn deleting_a_pivot_output_band_keeps_the_pivot() {
    use crate::sheets::model::PivotTable;

    let mut wb = workbook();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(3, 1)), "Report"));
    let data_sheet = wb.sheets[0].id;
    let mut pivot = PivotTable::new(
        1,
        "P".into(),
        data_sheet,
        CellRange::new(CellRef::new(0, 0), CellRef::new(9, 3)),
        CellRef::new(4, 0),
    );
    pivot.output = Some(CellRange::new(CellRef::new(4, 0), CellRef::new(6, 2)));
    wb.sheets[1].pivots.push(pivot);

    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 1,
            at: 4,
            count: 3,
        },
    )
    .unwrap();

    let pivot = &wb.sheets[1].pivots[0];
    assert_eq!(pivot.output, None, "the extent it wrote is gone");
    assert_eq!(
        pivot.anchor,
        CellRef::new(4, 0),
        "but the pivot itself survives, ready to refresh again"
    );
    assert_eq!(
        pivot.source,
        CellRange::new(CellRef::new(0, 0), CellRef::new(9, 3)),
        "and its source, on another sheet, is untouched"
    );
}

#[test]
fn a_shifted_series_keeps_the_quoting_its_sheet_name_needs() {
    use crate::sheets::model::{ChartKind, ChartSeries, ChartView};

    let mut wb = Workbook::new(Id::from_parts(1, 1));
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "My Data"));
    let mut chart = ChartView::new(rows(0, 4, 5), ChartKind::Column);
    chart.series.push(ChartSeries {
        name: "Amount".into(),
        categories: None,
        values: "'My Data'!$D$2:$D$11".into(),
        ..ChartSeries::default()
    });
    wb.sheets[0].charts.push(chart);

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(
        wb.sheets[0].charts[0].series[0].values,
        "'My Data'!$D$4:$D$13"
    );
}

#[test]
fn a_series_on_another_sheet_is_not_touched_or_reformatted() {
    use crate::sheets::model::{ChartKind, ChartSeries, ChartView};

    let mut wb = workbook();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(3, 1)), "Other"));
    let mut chart = ChartView::new(rows(0, 4, 5), ChartKind::Column);
    chart.series.push(ChartSeries {
        name: "Amount".into(),
        categories: None,
        values: "Other!$D$2:$D$11".into(),
        ..ChartSeries::default()
    });
    wb.sheets[0].charts.push(chart);

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();

    assert_eq!(
        wb.sheets[0].charts[0].series[0].values, "Other!$D$2:$D$11",
        "an insert on S must not move a series reading Other"
    );
}

fn lettered_columns() -> Workbook {
    let mut wb = workbook();
    for c in 0..5u32 {
        set_num(&mut wb, 0, 0, c, f64::from(c) + 1.0);
    }
    wb
}

fn row_one(wb: &Workbook, width: u32) -> Vec<Option<f64>> {
    (0..width)
        .map(|c| match value_at(wb, CellRef::new(0, c)) {
            CellValue::Number(n) => Some(n),
            _ => None,
        })
        .collect()
}

#[test]
fn moving_a_column_relocates_its_data() {
    let mut wb = lettered_columns();
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(
        row_one(&wb, 5),
        vec![Some(1.0), Some(3.0), Some(4.0), Some(2.0), Some(5.0)],
        "cut-and-insert, not a swap"
    );
}

#[test]
fn moving_a_band_of_columns_left_relocates_its_data() {
    let mut wb = lettered_columns();
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 3,
            count: 2,
            before: 1,
        },
    )
    .unwrap();
    assert_eq!(
        row_one(&wb, 5),
        vec![Some(1.0), Some(4.0), Some(5.0), Some(2.0), Some(3.0)]
    );
}

#[test]
fn a_drop_onto_the_band_itself_changes_nothing() {
    for before in [1u32, 2, 3] {
        let mut wb = lettered_columns();
        let before_state = observable(&wb);
        let inverse = apply(
            &mut wb,
            Operation::MoveColumns {
                sheet: 0,
                at: 1,
                count: 2,
                before,
            },
        )
        .unwrap();
        assert_eq!(observable(&wb), before_state, "drop before {before}");
        assert_eq!(inverse, Operation::Batch(Vec::new()));
        assert!(crate::sheets::transaction::changes_nothing(&inverse));
    }
}

#[test]
fn a_formula_outside_the_moved_columns_follows_them() {
    let mut wb = lettered_columns();
    for r in 0..3u32 {
        set_num(&mut wb, 0, r, 1, f64::from(r) + 10.0);
    }
    set_formula(&mut wb, 0, 0, 5, "SUM(B1:B3)");

    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();

    assert_eq!(
        formula_text(&wb, 0, 0, 5).as_deref(),
        Some("SUM(D1:D3)"),
        "a reference to a moved column must follow it"
    );
}

#[test]
fn an_anchored_reference_follows_a_moved_column_too() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 5, "$B$1*2");
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("$D$1*2"));
}

#[test]
fn a_formula_inside_a_moved_column_keeps_its_meaning() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 1, "C1+A1");

    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 2,
            before: 4,
        },
    )
    .unwrap();

    assert_eq!(
        formula_text(&wb, 0, 0, 2).as_deref(),
        Some("D1+A1"),
        "a formula that moves means what it always meant"
    );
    assert!(formula_text(&wb, 0, 0, 1).is_none(), "B1 is empty now");
}

#[test]
fn a_moved_formulas_relative_reference_does_not_drift() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 1, "A1*2");

    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 3).as_deref(), Some("A1*2"));
}

#[test]
fn a_range_the_moved_column_is_taken_out_of_shrinks() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 5, "SUM(A1:C1)");
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("SUM(A1:B1)"));
}

#[test]
fn a_range_the_moved_column_is_dropped_into_grows() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 5, "SUM(B1:E1)");
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 0,
            count: 1,
            before: 3,
        },
    )
    .unwrap();
    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("SUM(A1:E1)"));
}

#[test]
fn a_move_never_produces_a_ref_error() {
    for at in 0..5u32 {
        for count in 1..3u32 {
            for before in 0..6u32 {
                for lo in 0..5u32 {
                    for hi in lo..5u32 {
                        let mut wb = lettered_columns();
                        let text = format!(
                            "SUM({}1:{}1)",
                            crate::sheets::formula::column_to_letters(lo),
                            crate::sheets::formula::column_to_letters(hi)
                        );
                        set_formula(&mut wb, 0, 0, 8, &text);
                        apply(
                            &mut wb,
                            Operation::MoveColumns {
                                sheet: 0,
                                at,
                                count,
                                before,
                            },
                        )
                        .unwrap();
                        let after = formula_text(&wb, 0, 0, 8).unwrap_or_default();
                        assert!(
                            !after.contains("#REF!"),
                            "{text} became {after} moving {count} at {at} before {before}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn round_trips_hold_for_references_read_in_every_direction() {
    let ops = [
        Operation::InsertRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
        Operation::DeleteRows {
            sheet: 0,
            at: 2,
            count: 2,
        },
        Operation::InsertColumns {
            sheet: 0,
            at: 2,
            count: 2,
        },
        Operation::DeleteColumns {
            sheet: 0,
            at: 2,
            count: 2,
        },
        Operation::MoveRows {
            sheet: 0,
            at: 1,
            count: 2,
            before: 6,
        },
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 2,
            before: 6,
        },
        Operation::MoveRows {
            sheet: 0,
            at: 4,
            count: 1,
            before: 0,
        },
        Operation::MoveColumns {
            sheet: 0,
            at: 4,
            count: 1,
            before: 0,
        },
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(2, 2), CellRef::new(3, 3)),
            to: CellRef::new(5, 5),
        },
        Operation::RenameSheet {
            index: 0,
            name: "Renamed".to_owned(),
        },
    ];
    let texts = [
        "A1*2",
        "D5+F5",
        "E4+E6",
        "SUM(A1:C3)",
        "SUM(C3:G7)",
        "SUM(G7:H8)",
        "$B$2+C3",
        "SUM(B:B)",
        "SUM(A1:A100)",
        "T!B2+A1",
    ];

    for text in texts {
        for op in &ops {
            let mut wb = workbook_two();
            for r in 0..8u32 {
                for c in 0..8u32 {
                    set_num(&mut wb, 0, r, c, f64::from(r * 8 + c));
                    set_num(&mut wb, 1, r, c, f64::from(r));
                }
            }
            set_formula(&mut wb, 0, 4, 4, text);
            let before = observable(&wb);
            let inverse = apply(&mut wb, op.clone()).unwrap();
            apply(&mut wb, inverse).unwrap();
            assert_eq!(observable(&wb), before, "{text} through {op:?}");
        }
    }
}

#[test]
fn a_defined_name_follows_a_moved_column() {
    let mut wb = lettered_columns();
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "Rate".to_owned(),
        sheet: None,
        formula: parse("S!$B$1").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(wb.defined_names[0].formula.to_string(), "S!$D$1");
}

#[test]
fn a_moved_column_takes_its_width_and_hidden_flag_with_it() {
    let mut wb = lettered_columns();
    wb.sheets[0].columns.sizes.insert(1, 2400);
    wb.sheets[0].hidden_cols.insert(1);
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(wb.sheets[0].columns.sizes.get(&3), Some(&2400));
    assert!(!wb.sheets[0].columns.sizes.contains_key(&1));
    assert!(wb.sheets[0].hidden_cols.contains(&3));
    assert!(!wb.sheets[0].hidden_cols.contains(&1));
}

#[test]
fn a_merge_inside_a_moved_column_travels_with_it() {
    let mut wb = lettered_columns();
    wb.sheets[0]
        .merges
        .push(CellRange::new(CellRef::new(0, 1), CellRef::new(2, 1)));
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[0].merges,
        vec![CellRange::new(CellRef::new(0, 3), CellRef::new(2, 3))]
    );
}

#[test]
fn moving_columns_undoes_exactly() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 5, "SUM(A1:C1)");
    set_formula(&mut wb, 0, 0, 7, "SUM(B1:C1)");
    set_formula(&mut wb, 0, 0, 1, "A1*2");
    set_formula(&mut wb, 0, 1, 6, "B1+$C$1");
    wb.sheets[0].columns.sizes.insert(1, 2400);
    wb.sheets[0]
        .merges
        .push(CellRange::new(CellRef::new(0, 1), CellRef::new(2, 1)));
    wb.sheets[0]
        .merges
        .push(CellRange::new(CellRef::new(4, 1), CellRef::new(4, 2)));
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "Rate".to_owned(),
        sheet: None,
        formula: parse("S!$B$1:$C$1").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    let before = wb.clone();

    let inverse = apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_ne!(observable(&wb), observable(&before));
    apply(&mut wb, inverse).unwrap();

    assert_eq!(observable(&wb), observable(&before));
    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("SUM(A1:C1)"));
    assert_eq!(formula_text(&wb, 0, 0, 7).as_deref(), Some("SUM(B1:C1)"));
    assert_eq!(formula_text(&wb, 0, 0, 1).as_deref(), Some("A1*2"));
    assert_eq!(formula_text(&wb, 0, 1, 6).as_deref(), Some("B1+$C$1"));
    assert_eq!(wb.sheets[0].columns.sizes, before.sheets[0].columns.sizes);
    assert_eq!(wb.sheets[0].merges, before.sheets[0].merges);
    assert_eq!(wb.defined_names, before.defined_names);
}

#[test]
fn moving_columns_undoes_a_span_read_from_the_left() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 7, "SUM(B1:C1)");
    assert_round_trip(
        wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    );
}

#[test]
fn moving_columns_redoes_what_it_undid() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 0, 5, "SUM(B1:B1)");
    let mut history = History::new();
    let op = Operation::MoveColumns {
        sheet: 0,
        at: 1,
        count: 1,
        before: 4,
    };
    let original = observable(&wb);
    history.apply(&mut wb, op).unwrap();
    let moved = observable(&wb);
    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("SUM(D1:D1)"));

    history.undo(&mut wb).unwrap();
    assert_eq!(observable(&wb), original);
    history.redo(&mut wb).unwrap();
    assert_eq!(observable(&wb), moved);
}

#[test]
fn moving_rows_relocates_data_and_follows_references() {
    let mut wb = workbook();
    for r in 0..5u32 {
        set_num(&mut wb, 0, r, 0, f64::from(r) + 1.0);
    }
    set_formula(&mut wb, 0, 0, 3, "SUM(A2:A2)");
    set_formula(&mut wb, 0, 1, 1, "A2*2");

    apply(
        &mut wb,
        Operation::MoveRows {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();

    let column: Vec<Option<f64>> = (0..5)
        .map(|r| match value_at(&wb, CellRef::new(r, 0)) {
            CellValue::Number(n) => Some(n),
            _ => None,
        })
        .collect();
    assert_eq!(
        column,
        vec![Some(1.0), Some(3.0), Some(4.0), Some(2.0), Some(5.0)]
    );
    assert_eq!(formula_text(&wb, 0, 0, 3).as_deref(), Some("SUM(A4:A4)"));
    assert_eq!(formula_text(&wb, 0, 3, 1).as_deref(), Some("A4*2"));
}

#[test]
fn moving_rows_undoes_exactly() {
    let mut wb = workbook();
    for r in 0..5u32 {
        set_num(&mut wb, 0, r, 0, f64::from(r) + 1.0);
    }
    set_formula(&mut wb, 0, 0, 3, "SUM(A1:A3)");
    wb.sheets[0].rows.sizes.insert(1, 400);
    assert_round_trip(
        wb,
        Operation::MoveRows {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    );
}

#[test]
fn moving_a_range_leaves_the_source_empty() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 0, 2.0);
    set_num(&mut wb, 0, 1, 1, 4.0);
    set_num(&mut wb, 0, 2, 2, 99.0);
    set_num(&mut wb, 0, 2, 3, 77.0);

    apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(2, 2),
        },
    )
    .unwrap();

    for at in [CellRef::new(0, 0), CellRef::new(1, 0), CellRef::new(1, 1)] {
        assert!(
            wb.sheets[0].cells.get(at).is_none(),
            "source {at:?} must be empty"
        );
    }
    assert_eq!(value_at(&wb, CellRef::new(2, 2)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(3, 2)), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, CellRef::new(3, 3)), CellValue::Number(4.0));
    assert!(wb.sheets[0].cells.get(CellRef::new(2, 3)).is_none());
}

#[test]
fn a_formula_outside_a_moved_range_follows_it() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 1, 4.0);
    set_formula(&mut wb, 0, 0, 5, "A1+$B$2");

    apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(2, 2),
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 0, 5).as_deref(), Some("C3+$D$4"));
}

#[test]
fn a_formula_inside_a_moved_range_keeps_its_meaning() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 5, 7.0);
    set_formula(&mut wb, 0, 0, 0, "F1*2");

    apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(2, 2),
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 0, 2, 2).as_deref(), Some("F1*2"));
}

#[test]
fn moving_a_range_undoes_exactly() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 1, 1, 4.0);
    set_num(&mut wb, 0, 2, 2, 99.0);
    set_formula(&mut wb, 0, 0, 5, "A1+$B$2");
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "Rate".to_owned(),
        sheet: None,
        formula: parse("S!$A$1").unwrap(),
        comment: None,
        attributes: Default::default(),
    });
    let before = wb.clone();

    let inverse = apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(2, 2),
        },
    )
    .unwrap();
    assert_eq!(wb.defined_names[0].formula.to_string(), "S!$C$3");
    apply(&mut wb, inverse).unwrap();

    assert_eq!(observable(&wb), observable(&before));
    assert_eq!(wb.defined_names, before.defined_names);
    assert_eq!(value_at(&wb, CellRef::new(2, 2)), CellValue::Number(99.0));
}

#[test]
fn a_range_move_to_where_it_already_is_changes_nothing() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    let inverse = apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(0, 0),
        },
    )
    .unwrap();
    assert_eq!(inverse, Operation::Batch(Vec::new()));
    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
}

#[test]
fn a_merge_inside_a_moved_range_travels_and_one_it_lands_on_is_destroyed() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    wb.sheets[0]
        .merges
        .push(CellRange::new(CellRef::new(0, 0), CellRef::new(0, 1)));
    wb.sheets[0]
        .merges
        .push(CellRange::new(CellRef::new(2, 2), CellRef::new(2, 3)));

    apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(2, 2),
        },
    )
    .unwrap();

    assert_eq!(
        wb.sheets[0].merges,
        vec![CellRange::new(CellRef::new(2, 2), CellRef::new(2, 3))],
        "the source merge travels onto exactly where the destination one was"
    );
}

#[test]
fn a_cross_sheet_reference_follows_a_moved_column() {
    let mut wb = lettered_columns();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(3, 1)), "T"));
    set_formula(&mut wb, 1, 0, 0, "S!B1*2");
    set_formula(&mut wb, 1, 1, 0, "B1*2");

    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();

    assert_eq!(formula_text(&wb, 1, 0, 0).as_deref(), Some("S!D1*2"));
    assert_eq!(formula_text(&wb, 1, 1, 0).as_deref(), Some("B1*2"));
}

#[test]
fn dragging_a_column_inside_a_table_reorders_its_column_list() {
    let mut wb = lettered_columns();
    wb.sheets[0]
        .tables
        .push(table("Sales", 0, 1, 4, 3, &["Region", "Amount", "Date"]));

    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 2,
            count: 1,
            before: 1,
        },
    )
    .unwrap();

    let names: Vec<&str> = wb.sheets[0].tables[0]
        .columns
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, vec!["Amount", "Region", "Date"]);
    assert_eq!(wb.sheets[0].tables[0].range, merge(0, 1, 4, 3));
}

#[test]
fn a_range_move_that_overlaps_its_own_source_keeps_every_cell() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    set_num(&mut wb, 0, 0, 1, 2.0);
    set_num(&mut wb, 0, 1, 0, 3.0);
    set_num(&mut wb, 0, 1, 1, 4.0);

    apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(1, 1),
        },
    )
    .unwrap();

    assert_eq!(value_at(&wb, CellRef::new(1, 1)), CellValue::Number(1.0));
    assert_eq!(value_at(&wb, CellRef::new(1, 2)), CellValue::Number(2.0));
    assert_eq!(value_at(&wb, CellRef::new(2, 1)), CellValue::Number(3.0));
    assert_eq!(value_at(&wb, CellRef::new(2, 2)), CellValue::Number(4.0));
    assert!(wb.sheets[0].cells.get(CellRef::new(0, 0)).is_none());
    assert!(wb.sheets[0].cells.get(CellRef::new(0, 1)).is_none());
    assert!(wb.sheets[0].cells.get(CellRef::new(1, 0)).is_none());
}

#[test]
fn an_overlapping_range_move_undoes_exactly() {
    let mut wb = workbook();
    for r in 0..2u32 {
        for c in 0..2u32 {
            set_num(&mut wb, 0, r, c, f64::from(r * 2 + c) + 1.0);
        }
    }
    assert_round_trip(
        wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(1, 1),
        },
    );
}

#[test]
fn a_range_move_off_the_end_of_the_grid_does_nothing() {
    let mut wb = workbook();
    set_num(&mut wb, 0, 0, 0, 1.0);
    let inverse = apply(
        &mut wb,
        Operation::MoveRange {
            sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 1)),
            to: CellRef::new(u32::MAX, 0),
        },
    )
    .unwrap();
    assert_eq!(inverse, Operation::Batch(Vec::new()));
    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));
}

#[test]
fn a_whole_column_reference_follows_a_column_move_and_ignores_a_row_move() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 4, 7, "SUM(B:B)");
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 1,
            count: 1,
            before: 4,
        },
    )
    .unwrap();
    assert_eq!(formula_text(&wb, 0, 4, 7).as_deref(), Some("SUM(D:D)"));

    apply(
        &mut wb,
        Operation::MoveRows {
            sheet: 0,
            at: 0,
            count: 1,
            before: 3,
        },
    )
    .unwrap();
    assert_eq!(formula_text(&wb, 0, 4, 7).as_deref(), Some("SUM(D:D)"));
}

#[test]
fn three_d_references_follow_sheet_edits_as_excel_does() {
    let mut wb = workbook();
    for (i, name) in ["Jan", "Feb", "Mar", "Apr"].iter().enumerate() {
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(10 + i as u64, 1)), *name));
    }
    set_formula(&mut wb, 0, 0, 0, "SUM(Jan:Mar!B5)");
    let text = |wb: &Workbook| formula_text(wb, 0, 0, 0);

    apply(&mut wb, Operation::RemoveSheet { index: 2 }).unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Jan:Mar!B5)"));

    let undo = apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Mar!B5)"));
    apply(&mut wb, undo).unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Jan:Mar!B5)"));
    assert_eq!(wb.sheets[1].name, "Jan");

    apply(
        &mut wb,
        Operation::RenameSheet {
            index: 2,
            name: "March".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Jan:March!B5)"));

    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 1,
            at: 0,
            count: 3,
        },
    )
    .unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Jan:March!B5)"));

    apply(&mut wb, Operation::RemoveSheet { index: 2 }).unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(Jan!B5)"));
    apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    assert_eq!(text(&wb).as_deref(), Some("SUM(#REF!)"));
}

#[test]
fn spill_and_intersection_operators_shift_with_their_operands() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 9, 7, "SUM(B2#)+@B2:B9");
    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 0,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        formula_text(&wb, 0, 10, 7).as_deref(),
        Some("SUM(B3#)+@B3:B10")
    );
    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        formula_text(&wb, 0, 10, 6).as_deref(),
        Some("SUM(#REF!)+@#REF!")
    );
}

#[test]
fn a_whole_row_reference_shifts_with_rows_and_ignores_columns() {
    let mut wb = lettered_columns();
    set_formula(&mut wb, 0, 9, 7, "SUM(3:3)+SUM($4:$5)");
    let insert_rows = |at| Operation::InsertRows {
        sheet: 0,
        at,
        count: 2,
    };
    apply(&mut wb, insert_rows(0)).unwrap();
    assert_eq!(
        formula_text(&wb, 0, 11, 7).as_deref(),
        Some("SUM(5:5)+SUM($6:$7)")
    );
    apply(
        &mut wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 0,
            count: 3,
        },
    )
    .unwrap();
    assert_eq!(
        formula_text(&wb, 0, 11, 10).as_deref(),
        Some("SUM(5:5)+SUM($6:$7)")
    );
    apply(
        &mut wb,
        Operation::DeleteRows {
            sheet: 0,
            at: 4,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        formula_text(&wb, 0, 10, 10).as_deref(),
        Some("SUM(#REF!)+SUM($5:$6)")
    );
}

fn pivot_over_three_columns() -> Workbook {
    use crate::sheets::model::{
        PivotAggregate, PivotAxisField, PivotSort, PivotTable, PivotValueField,
    };

    let mut wb = workbook();
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(3, 1)), "Report"));
    let data_sheet = wb.sheets[0].id;
    let mut pivot = PivotTable::new(
        1,
        "P".into(),
        data_sheet,
        CellRange::new(CellRef::new(0, 0), CellRef::new(9, 2)),
        CellRef::new(0, 0),
    );
    pivot.rows.push(PivotAxisField {
        source_column: 0,
        sort: PivotSort::Ascending,
        subtotal: true,
    });
    pivot.cols.push(PivotAxisField {
        source_column: 1,
        sort: PivotSort::Ascending,
        subtotal: true,
    });
    pivot.values.push(PivotValueField {
        source_column: 2,
        aggregate: PivotAggregate::Sum,
        name: "Amount".into(),
        number_format: None,
    });
    wb.sheets[1].pivots.push(pivot);
    wb
}

fn pivot_fields(wb: &Workbook) -> (u32, Vec<u32>, Vec<u32>, Vec<u32>) {
    let p = &wb.sheets[1].pivots[0];
    (
        p.source.end.col - p.source.start.col + 1,
        p.rows.iter().map(|f| f.source_column).collect(),
        p.cols.iter().map(|f| f.source_column).collect(),
        p.values.iter().map(|f| f.source_column).collect(),
    )
}

#[test]
fn deleting_a_source_column_renumbers_a_pivots_fields_and_drops_the_lost_one() {
    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 0,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        pivot_fields(&wb),
        (2, vec![], vec![0], vec![1]),
        "the field on the deleted column goes with it; the other two follow their columns"
    );

    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        pivot_fields(&wb),
        (2, vec![0], vec![], vec![1]),
        "a field before the delete stays put and one after it moves down"
    );

    let p = &wb.sheets[1].pivots[0];
    let width = p.source.end.col - p.source.start.col + 1;
    for column in p
        .rows
        .iter()
        .map(|f| f.source_column)
        .chain(p.cols.iter().map(|f| f.source_column))
        .chain(p.filters.iter().map(|f| f.source_column))
        .chain(p.values.iter().map(|f| f.source_column))
    {
        assert!(
            column < width,
            "source_column {column} is outside a {width}-column source: Excel opens that as damaged"
        );
    }
}

#[test]
fn inserting_and_dragging_source_columns_renumber_a_pivots_fields() {
    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::InsertColumns {
            sheet: 0,
            at: 1,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        pivot_fields(&wb),
        (4, vec![0], vec![2], vec![3]),
        "the measure must follow its column rather than adopt the blank one inserted in front of it"
    );

    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::MoveColumns {
            sheet: 0,
            at: 0,
            count: 1,
            before: 3,
        },
    )
    .unwrap();
    assert_eq!(
        pivot_fields(&wb),
        (3, vec![2], vec![0], vec![1]),
        "a drag permutes the fields exactly as it permutes the columns"
    );
}

#[test]
fn a_row_insert_under_a_pivot_source_leaves_its_fields_alone() {
    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::InsertRows {
            sheet: 0,
            at: 1,
            count: 2,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[1].pivots[0].source,
        CellRange::new(CellRef::new(0, 0), CellRef::new(11, 2)),
        "the rectangle grows by the inserted rows"
    );
    assert_eq!(
        pivot_fields(&wb),
        (3, vec![0], vec![1], vec![2]),
        "and the fields are untouched, because none of them is a row"
    );
}

#[test]
fn a_source_deleted_out_of_existence_keeps_its_fields_with_its_rectangle() {
    let mut wb = pivot_over_three_columns();
    apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 0,
            count: 3,
        },
    )
    .unwrap();
    assert_eq!(
        wb.sheets[1].pivots[0].source,
        CellRange::new(CellRef::new(0, 0), CellRef::new(9, 2)),
        "the rectangle is left alone rather than removing a pivot the user still sees"
    );
    assert_eq!(
        pivot_fields(&wb),
        (3, vec![0], vec![1], vec![2]),
        "so the offsets into it are left alone too"
    );
}

#[test]
fn undoing_a_column_delete_restores_a_pivot_that_lives_on_another_sheet() {
    let mut wb = pivot_over_three_columns();
    let before = wb.sheets[1].pivots[0].clone();

    let inverse = apply(
        &mut wb,
        Operation::DeleteColumns {
            sheet: 0,
            at: 0,
            count: 1,
        },
    )
    .unwrap();
    assert_eq!(
        pivot_fields(&wb),
        (2, vec![], vec![0], vec![1]),
        "the delete really did drop and renumber, so the undo below has something to restore"
    );

    apply(&mut wb, inverse).unwrap();
    assert_eq!(
        wb.sheets[1].pivots[0], before,
        "undo restores the pivot whole: the rectangle, the dropped field and every offset"
    );
}

#[test]
fn undoing_a_saved_edit_is_visible_to_a_host_watching_edits_applied() {
    let mut wb = workbook();
    let mut history = History::new();
    let at = CellRef::new(0, 0);

    history
        .apply(
            &mut wb,
            Operation::SetValue {
                sheet: 0,
                at,
                value: CellValue::Number(7.0),
            },
        )
        .unwrap();

    let at_save = history.edits_applied();
    let saved_value = value_at(&wb, at);

    history.undo(&mut wb).unwrap();

    assert_ne!(
        value_at(&wb, at),
        saved_value,
        "the undo did not change the document, so this test proves nothing"
    );
    assert_ne!(
        history.edits_applied(),
        at_save,
        "edits_applied did not move across an undo, so a host comparing it \
         against its save point reports the document clean while it differs \
         from what was written to disk — the exact failure edits_applied's own \
         doc comment says cannot happen"
    );
}

#[test]
fn group_since_folds_a_gesture_into_one_undo_step() {
    let mut wb = workbook();
    let mut history = History::new();
    let at = CellRef::new(1, 1);
    let set = |v: f64| Operation::SetValue {
        sheet: 0,
        at,
        value: CellValue::Number(v),
    };
    let widen = |w: i64| Operation::SetColumnWidth {
        sheet: 0,
        col: 1,
        width: Some(w),
    };
    history.apply(&mut wb, set(1.0)).unwrap();

    let mark = history.undo_mark();
    history.apply(&mut wb, set(2.0)).unwrap();
    history.apply(&mut wb, widen(2400)).unwrap();
    assert!(history.group_since(mark));

    history.undo(&mut wb).unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Number(1.0));
    assert!(!wb.sheets[0].columns.sizes.contains_key(&1));
    history.redo(&mut wb).unwrap();
    assert_eq!(value_at(&wb, at), CellValue::Number(2.0));
    assert_eq!(wb.sheets[0].columns.sizes.get(&1), Some(&2400));

    let stale = history.undo_mark();
    history.undo(&mut wb).unwrap();
    history.apply(&mut wb, set(3.0)).unwrap();
    history.apply(&mut wb, widen(3000)).unwrap();
    assert!(!history.group_since(stale));
    history.undo(&mut wb).unwrap();
    assert_eq!(
        value_at(&wb, at),
        CellValue::Number(3.0),
        "ungrouped: width only"
    );
}

#[test]
fn a_gesture_longer_than_the_undo_bound_is_still_one_step() {
    let mut wb = workbook();
    let mut history = History::with_depth(Some(3));
    let set = |row: u32, v: f64| Operation::SetValue {
        sheet: 0,
        at: CellRef::new(row, 0),
        value: CellValue::Number(v),
    };
    history.apply(&mut wb, set(0, 1.0)).unwrap();
    let mark = history.undo_mark();
    for row in 1..=5 {
        history.apply(&mut wb, set(row, 9.0)).unwrap();
    }
    assert!(
        history.group_since(mark),
        "five pushes past a bound of three"
    );
    history.undo(&mut wb).unwrap();
    for row in 1..=5 {
        assert_eq!(
            value_at(&wb, CellRef::new(row, 0)),
            CellValue::Empty,
            "row {row}"
        );
    }
    assert_eq!(value_at(&wb, CellRef::new(0, 0)), CellValue::Number(1.0));

    for row in 10..20 {
        history.apply(&mut wb, set(row, 1.0)).unwrap();
    }
    let mut undone = 0;
    while history.undo(&mut wb).unwrap().is_some() {
        undone += 1;
    }
    assert_eq!(undone, 3);
}

fn workbook_naming_a_sheet_to_be_removed() -> Workbook {
    let mut wb = workbook();
    wb.sheets.push(named_sheet(3, "Gone"));
    set_formula(&mut wb, 0, 0, 0, "Gone!A1*2");
    set_formula(&mut wb, 0, 1, 0, "SUM(gone!A1:B2)+1");
    set_formula(&mut wb, 0, 3, 0, "S!B1+1");
    let named = |n: &str, sheet: Option<SheetId>, f: &str| crate::sheets::model::DefinedName {
        name: n.to_owned(),
        sheet,
        formula: parse(f).unwrap(),
        comment: None,
        attributes: Default::default(),
    };
    let gone_id = wb.sheets[1].id;
    wb.defined_names = vec![
        named("Rate", None, "Gone!$B$1"),
        named("Kept", None, "S!$C$1"),
        named("Local", Some(gone_id), "Gone!$C$1"),
    ];
    wb.sheets[0]
        .conditional_formats
        .push(crate::sheets::model::ConditionalFormat {
            range: merge(0, 0, 3, 0),
            rule: crate::sheets::model::CfRule::Expression("Gone!$A$1>0".to_owned()),
            fill: "FF0000".to_owned(),
            font_color: None,
            bold: false,
            priority: 1,
            stop_if_true: false,
        });
    let mut list = validation_over(0, 3);
    list.kind = crate::sheets::model::DvKind::List;
    list.formula1 = "Gone!$A$1:$A$3".to_owned();
    wb.sheets[0].validations.push(list);
    wb
}

type FormulaSurface = (Vec<Option<String>>, Vec<(String, String)>, String, String);

fn formulas_naming(wb: &Workbook) -> FormulaSurface {
    let cells = (0..4).map(|row| formula_text(wb, 0, row, 0)).collect();
    let names = wb
        .defined_names
        .iter()
        .map(|n| (n.name.clone(), n.formula.to_string()))
        .collect();
    let cf = match &wb.sheets[0].conditional_formats[0].rule {
        crate::sheets::model::CfRule::Expression(text) => text.clone(),
        other => format!("{other:?}"),
    };
    let dv = wb.sheets[0].validations[0].formula1.clone();
    (cells, names, cf, dv)
}

#[test]
fn a_recreated_sheet_does_not_revive_formulas_naming_the_removed_one() {
    let mut wb = workbook_naming_a_sheet_to_be_removed();
    apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    apply(
        &mut wb,
        Operation::InsertSheet {
            index: 1,
            sheet: Box::new(named_sheet(9, "Gone")),
        },
    )
    .unwrap();

    let (cells, names, cf, dv) = formulas_naming(&wb);
    assert_eq!(
        cells,
        vec![
            Some("#REF!*2".to_owned()),
            Some("SUM(#REF!)+1".to_owned()),
            None,
            Some("S!B1+1".to_owned()),
        ],
        "cell formulas must not name the removed sheet"
    );
    assert_eq!(
        names,
        vec![
            ("Rate".to_owned(), "#REF!".to_owned()),
            ("Kept".to_owned(), "S!$C$1".to_owned()),
        ],
        "a name pointing at the sheet breaks; a name scoped to it leaves with it"
    );
    assert_eq!(cf, "#REF!>0", "a conditional format's formula breaks too");
    assert_eq!(dv, "#REF!", "and so does a validation's");
}

#[test]
fn undoing_a_sheet_removal_restores_every_formula_that_named_it() {
    let mut wb = workbook_naming_a_sheet_to_be_removed();
    let before = formulas_naming(&wb);
    let inverse = apply(&mut wb, Operation::RemoveSheet { index: 1 }).unwrap();
    apply(&mut wb, inverse).unwrap();
    assert_eq!(wb.sheets[1].name, "Gone");
    assert_eq!(formulas_naming(&wb), before);
    let local = wb.defined_names.iter().find(|n| n.name == "Local").unwrap();
    assert_eq!(
        local.sheet,
        Some(wb.sheets[1].id),
        "the scoped name is back on its sheet"
    );
}
