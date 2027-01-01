use crate::sheets::model::{CellRef, CellValue, Id, Sheet, SheetId};

use crate::sheets::sdk::{EditOperation, GridViewport, WorkbookSession};

fn session_with_formula() -> WorkbookSession {
    let mut session = WorkbookSession::blank();
    let wb = session.workbook_mut();
    let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
    sheet.cells.set(
        CellRef::new(0, 0),
        crate::sheets::model::Cell::value(CellValue::Number(10.0)),
    );
    let handle = wb.store_formula_at(
        crate::sheets::formula::parse("A1*2").unwrap(),
        crate::sheets::formula::stored::Origin::at(1, 0),
    );
    let mut a2 = crate::sheets::model::Cell::value(CellValue::Empty);
    a2.formula = Some(handle);
    sheet.cells.set(CellRef::new(1, 0), a2);
    wb.sheets.push(sheet);
    session.recalculate();
    session
}

fn value(session: &WorkbookSession, at: CellRef) -> CellValue {
    session.workbook().sheets[0]
        .cells
        .get(at)
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty)
}

#[test]
fn edit_recalculates_and_undo_redo_works() {
    let mut session = session_with_formula();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(30.0),
        })
        .unwrap();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(60.0));
    assert!(session.can_undo());

    session.undo().unwrap();
    assert_eq!(value(&session, CellRef::new(0, 0)), CellValue::Number(10.0));
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));
    assert!(session.can_redo());

    session.redo().unwrap();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(60.0));
}

#[test]
fn save_then_open_round_trips_and_recalculates() {
    let session = session_with_formula();
    let bytes = session.save().unwrap();

    let reopened = WorkbookSession::open(bytes).unwrap();
    assert_eq!(
        value(&reopened, CellRef::new(1, 0)),
        CellValue::Number(20.0)
    );
    assert_eq!(reopened.workbook().sheets[0].name, "Sheet1");
}

#[test]
fn render_produces_a_png() {
    let session = session_with_formula();
    let viewport = GridViewport {
        x: 0,
        y: 0,
        width: 4 * 960,
        height: 4 * 300,
    };
    let png = session.render_png(0, &viewport, 96).unwrap();
    assert_eq!(&png[0..4], &[0x89, b'P', b'N', b'G']);
}

#[test]
fn blank_session_saves_and_reopens_empty() {
    let session = WorkbookSession::blank();
    let bytes = session.save().unwrap();
    let reopened = WorkbookSession::open(bytes).unwrap();
    assert!(reopened.workbook().sheets.is_empty());
}

use crate::sheets::sdk::{CalculationMode, Environment, SessionConfig};

fn manual_session() -> WorkbookSession {
    let mut session = session_with_formula();
    session.set_calculation_mode(CalculationMode::Manual);
    session
}

#[test]
fn manual_mode_defers_the_calculation_but_not_the_edit() {
    let mut session = manual_session();
    assert!(!session.needs_recalculation());

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(50.0),
        })
        .unwrap();

    assert_eq!(value(&session, CellRef::new(0, 0)), CellValue::Number(50.0));
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));
    assert!(
        session.needs_recalculation(),
        "the host has to be able to say so, the way Excel says Calculate"
    );

    session.recalculate();
    assert_eq!(
        value(&session, CellRef::new(1, 0)),
        CellValue::Number(100.0)
    );
    assert!(!session.needs_recalculation());
}

#[test]
fn a_pure_formatting_edit_does_not_make_a_manual_workbook_stale() {
    let mut session = manual_session();
    session
        .edit(EditOperation::SetColumnWidth {
            sheet: 0,
            col: 0,
            width: Some(3000),
        })
        .unwrap();
    assert!(!session.needs_recalculation());
}

#[test]
fn switching_back_to_automatic_catches_up_at_once() {
    let mut session = manual_session();
    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(7.0),
        })
        .unwrap();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));

    session.set_calculation_mode(CalculationMode::Automatic);
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(14.0));
    assert!(!session.needs_recalculation());
}

#[test]
fn the_mode_is_written_back_so_it_survives_a_save() {
    let mut session = session_with_formula();
    assert!(!session.workbook().settings.calc.contains_key("calcMode"));

    session.set_calculation_mode(CalculationMode::Manual);
    assert_eq!(
        session
            .workbook()
            .settings
            .calc
            .get("calcMode")
            .map(String::as_str),
        Some("manual")
    );

    session.set_calculation_mode(CalculationMode::Automatic);
    assert!(!session.workbook().settings.calc.contains_key("calcMode"));
}

#[test]
fn a_file_saved_in_manual_mode_opens_in_manual_mode_and_is_not_recalculated() {
    let mut session = session_with_formula();
    session.set_calculation_mode(CalculationMode::Manual);
    let mut stale = session.workbook().sheets[0]
        .cells
        .get(CellRef::new(1, 0))
        .unwrap()
        .clone();
    stale.value = CellValue::Number(999.0);
    session.workbook_mut().sheets[0]
        .cells
        .set(CellRef::new(1, 0), stale);
    let bytes = session.save().unwrap();

    let reopened = WorkbookSession::open(bytes).unwrap();
    assert_eq!(reopened.calculation_mode(), CalculationMode::Manual);
    assert_eq!(
        value(&reopened, CellRef::new(1, 0)),
        CellValue::Number(999.0),
        "opening a manual workbook must not recalculate it"
    );

    let bytes = reopened.save().unwrap();
    let forced = WorkbookSession::open_with(
        bytes,
        SessionConfig::new().with_calculation(CalculationMode::Automatic),
    )
    .unwrap();
    assert_eq!(value(&forced, CellRef::new(1, 0)), CellValue::Number(20.0));
}

#[test]
fn undo_depth_bounds_what_the_history_keeps() {
    let mut session = WorkbookSession::blank_with(SessionConfig::new().with_undo_depth(2));
    session
        .workbook_mut()
        .sheets
        .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
    for n in 0..5 {
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(n, 0),
                value: CellValue::Number(f64::from(n)),
            })
            .unwrap();
    }
    assert!(session.undo().is_ok());
    assert!(session.undo().is_ok());
    assert!(!session.can_undo());
    assert_eq!(value(&session, CellRef::new(0, 0)), CellValue::Number(0.0));
    assert_eq!(value(&session, CellRef::new(2, 0)), CellValue::Number(2.0));
}

#[test]
fn the_environment_is_supplied_rather_than_sampled() {
    let mut session =
        WorkbookSession::blank_with(SessionConfig::new().with_environment(Environment {
            now: 45_000.0,
            seed: 7,
        }));
    let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
    let handle = session
        .workbook_mut()
        .store_formula(crate::sheets::formula::parse("TODAY()").unwrap());
    let mut cell = crate::sheets::model::Cell::value(CellValue::Empty);
    cell.formula = Some(handle);
    sheet.cells.set(CellRef::new(0, 0), cell);
    session.workbook_mut().sheets.push(sheet);
    session.recalculate();
    assert_eq!(
        value(&session, CellRef::new(0, 0)),
        CellValue::Number(45_000.0)
    );

    session.set_environment(Environment {
        now: 45_100.0,
        seed: 7,
    });
    assert_eq!(
        value(&session, CellRef::new(0, 0)),
        CellValue::Number(45_100.0)
    );
}

#[test]
fn a_read_only_session_refuses_every_write_path() {
    let mut session = WorkbookSession::blank_with(SessionConfig::new().read_only());
    session
        .workbook_mut()
        .sheets
        .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));

    let write = || EditOperation::SetValue {
        sheet: 0,
        at: CellRef::new(0, 0),
        value: CellValue::Number(1.0),
    };
    assert!(matches!(
        session.edit(write()),
        Err(crate::sheets::sdk::SdkError::ReadOnly)
    ));
    assert!(matches!(
        session.apply_raw(write()),
        Err(crate::sheets::sdk::SdkError::ReadOnly)
    ));
    assert!(session.is_read_only());
    assert_eq!(value(&session, CellRef::new(0, 0)), CellValue::Empty);
    assert!(!session.can_undo());
}

#[test]
fn a_read_only_session_still_reads_recalculates_and_saves() {
    let mut session = session_with_formula();
    session.config_mut().read_only = true;
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));
    session.recalculate();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));
    assert!(session.save().is_ok());
}

mod untouched_saves {
    use super::*;

    fn source_package() -> Vec<u8> {
        let mut wb =
            crate::sheets::model::Workbook::new(crate::sheets::model::Id::from_parts(1, 1));
        let mut sheet = crate::sheets::model::Sheet::new(
            crate::sheets::model::SheetId(crate::sheets::model::Id::from_parts(2, 1)),
            "S",
        );
        sheet.cells.set(
            crate::sheets::model::CellRef::new(0, 0),
            crate::sheets::model::Cell::value(crate::sheets::model::CellValue::Number(1.0)),
        );
        wb.sheets.push(sheet);
        WorkbookSession::from_workbook(wb).save().unwrap()
    }

    #[test]
    fn opening_and_saving_without_editing_returns_the_same_bytes() {
        let original = source_package();
        let session = WorkbookSession::open(original.clone()).unwrap();
        assert!(session.is_unmodified());
        assert_eq!(
            session.save().unwrap(),
            original,
            "an untouched workbook saves as the file it was opened from"
        );
    }

    #[test]
    fn an_edit_ends_the_guarantee_and_the_semantic_writer_takes_over() {
        let original = source_package();
        let mut session = WorkbookSession::open(original.clone()).unwrap();
        session
            .edit(EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(5, 5),
                cell: Some(crate::sheets::model::Cell::value(CellValue::Number(9.0))),
            })
            .unwrap();

        assert!(!session.is_unmodified());
        let saved = session.save().unwrap();
        assert_ne!(saved, original, "the edit is in the file");
        let reopened = WorkbookSession::open(saved).unwrap();
        assert_eq!(
            reopened.workbook().sheets[0]
                .cells
                .get(CellRef::new(5, 5))
                .map(|c| c.value.clone()),
            Some(CellValue::Number(9.0))
        );
    }

    #[test]
    fn undo_back_to_the_start_does_not_restore_the_guarantee() {
        let original = source_package();
        let mut session = WorkbookSession::open(original.clone()).unwrap();
        session
            .edit(EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(5, 5),
                cell: Some(crate::sheets::model::Cell::value(CellValue::Number(9.0))),
            })
            .unwrap();
        session.undo().unwrap();
        assert!(!session.is_unmodified());
    }

    #[test]
    fn reaching_for_the_workbook_directly_ends_it_too() {
        let original = source_package();
        let mut session = WorkbookSession::open(original).unwrap();
        assert!(session.is_unmodified());
        let _ = session.workbook_mut();
        assert!(!session.is_unmodified());
    }

    #[test]
    fn a_session_that_was_never_opened_from_a_package_makes_no_such_claim() {
        let session = WorkbookSession::blank();
        assert!(!session.is_unmodified());
        assert_eq!(&session.save().unwrap()[0..2], b"PK");
    }

    #[test]
    fn a_read_only_session_keeps_the_guarantee_through_a_refused_edit() {
        let original = source_package();
        let mut session =
            WorkbookSession::open_with(original.clone(), SessionConfig::new().read_only()).unwrap();
        assert!(
            session
                .edit(EditOperation::SetCell {
                    sheet: 0,
                    at: CellRef::new(0, 0),
                    cell: None,
                })
                .is_err()
        );
        assert!(
            session.is_unmodified(),
            "nothing happened, so nothing changed"
        );
        assert_eq!(session.save().unwrap(), original);
    }
}

#[test]
fn a_structural_edit_does_not_leave_a_stale_precedent_graph() {
    let mut session = session_with_formula();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(20.0));

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(5.0),
        })
        .unwrap();
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(10.0));

    session
        .edit(EditOperation::InsertRows {
            sheet: 0,
            at: 0,
            count: 1,
        })
        .unwrap();
    assert_eq!(value(&session, CellRef::new(2, 0)), CellValue::Number(10.0));

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(1, 0),
            value: CellValue::Number(7.0),
        })
        .unwrap();
    assert_eq!(
        value(&session, CellRef::new(2, 0)),
        CellValue::Number(14.0),
        "the formula must follow its precedent to the row it moved to"
    );
}

#[test]
fn undoing_a_structural_edit_does_not_leave_a_stale_precedent_graph() {
    let mut session = session_with_formula();
    session
        .edit(EditOperation::InsertRows {
            sheet: 0,
            at: 0,
            count: 1,
        })
        .unwrap();
    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(1, 0),
            value: CellValue::Number(3.0),
        })
        .unwrap();
    assert_eq!(value(&session, CellRef::new(2, 0)), CellValue::Number(6.0));

    session.undo().unwrap();
    session.undo().unwrap();

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(9.0),
        })
        .unwrap();
    assert_eq!(
        value(&session, CellRef::new(1, 0)),
        CellValue::Number(18.0),
        "after undo the graph describes the document undo produced"
    );
}

#[test]
fn moving_a_sheet_does_not_leave_a_graph_keyed_to_the_old_order() {
    let mut session = WorkbookSession::blank();
    {
        let wb = session.workbook_mut();
        let mut first = Sheet::new(SheetId(Id::from_parts(9, 1)), "First");
        first.cells.set(
            CellRef::new(0, 0),
            crate::sheets::model::Cell::value(CellValue::Number(1.0)),
        );
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("A1*2").unwrap(),
            crate::sheets::formula::stored::Origin::at(0, 1),
        );
        let mut b1 = crate::sheets::model::Cell::value(CellValue::Empty);
        b1.formula = Some(handle);
        first.cells.set(CellRef::new(0, 1), b1);
        wb.sheets.push(first);
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 2)), "Second"));
    }
    session.recalculate();

    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(2.0),
        })
        .expect("edit");

    session
        .edit(EditOperation::MoveSheet { from: 0, to: 1 })
        .expect("drag the tab");
    assert_eq!(
        session.workbook().sheets[1].name,
        "First",
        "the move happened"
    );

    session
        .edit(EditOperation::SetValue {
            sheet: 1,
            at: CellRef::new(0, 0),
            value: CellValue::Number(100.0),
        })
        .expect("edit after the move");

    let kept = session.workbook().sheets[1]
        .cells
        .get(CellRef::new(0, 1))
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty);

    let mut truth = session.workbook().clone();
    crate::sheets::eval::recalculate(&mut truth);
    let full = truth.sheets[1]
        .cells
        .get(CellRef::new(0, 1))
        .map(|c| c.value.clone())
        .unwrap_or(CellValue::Empty);

    assert_eq!(
        kept, full,
        "the kept graph disagrees with a full recalculation after a tab drag"
    );
    assert_eq!(
        kept,
        CellValue::Number(200.0),
        "and the answer is the right one"
    );
}

#[test]
fn moving_a_sheet_recomputes_a_formula_that_reads_its_position() {
    let mut session = WorkbookSession::blank();
    {
        let wb = session.workbook_mut();
        let mut first = Sheet::new(SheetId(Id::from_parts(9, 1)), "First");
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("SHEET()").unwrap(),
            crate::sheets::formula::stored::Origin::at(0, 0),
        );
        let mut a1 = crate::sheets::model::Cell::value(CellValue::Empty);
        a1.formula = Some(handle);
        first.cells.set(CellRef::new(0, 0), a1);
        wb.sheets.push(first);
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 2)), "Second"));
    }
    session.recalculate();
    assert_eq!(
        session.workbook().sheets[0]
            .cells
            .get(CellRef::new(0, 0))
            .map(|c| c.value.clone()),
        Some(CellValue::Number(1.0)),
        "First is the first sheet"
    );

    session
        .edit(EditOperation::MoveSheet { from: 0, to: 1 })
        .expect("drag the tab");

    assert_eq!(
        session.workbook().sheets[1]
            .cells
            .get(CellRef::new(0, 0))
            .map(|c| c.value.clone()),
        Some(CellValue::Number(2.0)),
        "SHEET() must report the new position, not the old one"
    );
}

#[test]
fn hiding_a_row_recomputes_a_subtotal_that_ignores_hidden_rows() {
    let mut session = WorkbookSession::blank();
    {
        let wb = session.workbook_mut();
        let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
        for (row, n) in [(0u32, 1.0), (1, 2.0), (2, 3.0)] {
            sheet.cells.set(
                CellRef::new(row, 0),
                crate::sheets::model::Cell::value(CellValue::Number(n)),
            );
        }
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("SUBTOTAL(109,A1:A3)").unwrap(),
            crate::sheets::formula::stored::Origin::at(3, 0),
        );
        let mut total = crate::sheets::model::Cell::value(CellValue::Empty);
        total.formula = Some(handle);
        sheet.cells.set(CellRef::new(3, 0), total);
        wb.sheets.push(sheet);
    }
    session.recalculate();
    assert_eq!(
        session.workbook().sheets[0]
            .cells
            .get(CellRef::new(3, 0))
            .map(|c| c.value.clone()),
        Some(CellValue::Number(6.0)),
        "nothing hidden yet"
    );

    let mut data = crate::sheets::sdk::SheetMetadata::capture(&session.workbook().sheets[0]);
    data.filter_hidden.insert(1);
    session
        .edit(EditOperation::SetSheetMetadata {
            sheet: 0,
            data: Box::new(data),
            changed: crate::sheets::transaction::SheetFields::FILTER_HIDDEN,
            restore: Default::default(),
        })
        .expect("apply the filter");

    assert_eq!(
        session.workbook().sheets[0]
            .cells
            .get(CellRef::new(3, 0))
            .map(|c| c.value.clone()),
        Some(CellValue::Number(4.0)),
        "SUBTOTAL(109) must drop the row the filter hid"
    );
}

mod collaborative_undo {
    use super::*;
    use crate::sheets::sdk::SdkError;

    fn blank_sheet() -> WorkbookSession {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        session
    }

    fn a_peer_writes(session: &mut WorkbookSession, at: CellRef, mark: f64) {
        session.workbook_mut().sheets[0].cells.set(
            at,
            crate::sheets::model::Cell::value(CellValue::Number(mark)),
        );
    }

    fn number_at(session: &WorkbookSession, at: CellRef) -> Option<f64> {
        match session.workbook().sheets[0].cells.get(at).map(|c| &c.value) {
            Some(CellValue::Number(n)) => Some(*n),
            _ => None,
        }
    }

    #[test]
    fn undoing_an_insert_a_peer_has_filled_is_refused() {
        let mut session = blank_sheet();
        session
            .edit(EditOperation::InsertRows {
                sheet: 0,
                at: 9,
                count: 1,
            })
            .expect("inserted");

        a_peer_writes(&mut session, CellRef::new(9, 1), 250.0);

        let refused = session.undo().expect_err("undo must not run");
        let SdkError::UndoWouldDiscard(what) = &refused else {
            panic!("expected a refusal naming the band, got {refused:?}");
        };
        assert_eq!(what.at, 9);
        assert_eq!(what.count, 1);
        assert_eq!(what.cells, 1);
        assert_eq!(what.occupied, CellRef::new(9, 1));

        let said = refused.to_string();
        assert!(said.contains("row"), "{said}");
        assert!(
            said.contains("10"),
            "the message does not name the line: {said}"
        );

        assert_eq!(
            number_at(&session, CellRef::new(9, 1)),
            Some(250.0),
            "the refusal did not leave the document alone"
        );
    }

    #[test]
    fn undoing_an_untouched_insert_still_works() {
        let mut session = blank_sheet();
        a_peer_writes(&mut session, CellRef::new(20, 0), 7.0);
        session
            .edit(EditOperation::InsertRows {
                sheet: 0,
                at: 9,
                count: 1,
            })
            .expect("inserted");

        session.undo().expect("an empty band undoes");
        assert_eq!(number_at(&session, CellRef::new(20, 0)), Some(7.0));
    }

    #[test]
    fn a_sessions_own_writes_do_not_block_its_undo() {
        let mut session = blank_sheet();
        session
            .edit(EditOperation::InsertRows {
                sheet: 0,
                at: 9,
                count: 1,
            })
            .expect("inserted");
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(9, 0),
                value: CellValue::Number(1.0),
            })
            .expect("typed");

        session
            .undo()
            .expect("her own typing comes back off the stack first");
        session
            .undo()
            .expect("and then the insert, against an empty band");
    }

    #[test]
    fn undoing_a_delete_is_not_refused() {
        let mut session = blank_sheet();
        a_peer_writes(&mut session, CellRef::new(9, 0), 42.0);
        session
            .edit(EditOperation::DeleteRows {
                sheet: 0,
                at: 9,
                count: 1,
            })
            .expect("deleted");

        a_peer_writes(&mut session, CellRef::new(9, 0), 99.0);

        session
            .undo()
            .expect("undoing a delete restores, it does not destroy");
        assert_eq!(
            number_at(&session, CellRef::new(9, 0)),
            Some(42.0),
            "the deleted row did not come back"
        );
        assert_eq!(
            number_at(&session, CellRef::new(10, 0)),
            Some(99.0),
            "the peer's edit was not carried down by the re-inserted row"
        );
    }

    #[test]
    fn a_cell_undo_still_overwrites_a_peers_value() {
        let mut session = blank_sheet();
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(100.0),
            })
            .expect("typed");

        a_peer_writes(&mut session, CellRef::new(0, 0), 250.0);

        session.undo().expect("a cell undo is never refused");
        assert_ne!(
            number_at(&session, CellRef::new(0, 0)),
            Some(250.0),
            "the undo did not run"
        );
    }
}

mod escapes {
    use super::*;
    use crate::sheets::sdk::SdkError;

    #[test]
    fn an_invalid_workbook_is_refused_rather_than_written() {
        let mut session = WorkbookSession::blank();
        let id = SheetId(Id::from_parts(9, 1));
        {
            let wb = session.workbook_mut();
            wb.sheets.push(Sheet::new(id, "First"));
            wb.sheets.push(Sheet::new(id, "Second"));
        }

        match session.save() {
            Err(SdkError::Model(e)) => {
                assert_eq!(e.code(), "SHEETS-MDL-0001");
                assert!(e.to_string().contains("duplicate sheet id"), "{e}");
            }
            Err(other) => panic!("expected the invariant to be named, got {other}"),
            Ok(bytes) => panic!("wrote {} bytes of invalid workbook", bytes.len()),
        }
    }

    #[test]
    fn an_ordinary_workbook_still_saves() {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(1.0),
            })
            .expect("edited");

        let bytes = session.save().expect("a valid workbook saves");
        assert!(bytes.len() > 100, "the package is suspiciously small");
    }

    #[test]
    fn taking_a_mutable_reference_gives_up_the_untouched_original() {
        let mut source = WorkbookSession::blank();
        source
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        let bytes = source.save().expect("saved");

        let mut opened = WorkbookSession::open(bytes.clone()).expect("opened");
        assert!(opened.is_unmodified(), "a freshly opened file is untouched");
        assert_eq!(
            opened.save().expect("saves"),
            bytes,
            "the original bytes did not come back unchanged"
        );

        let _ = opened.workbook_mut();
        assert!(
            !opened.is_unmodified(),
            "the session still believes it holds the file's own bytes, while a \
             host has had the right to change anything in it"
        );
    }
}

mod delimited_sessions {
    use crate::sheets::io::{COMMA, PIPE, TAB, read_delimited};
    use crate::sheets::model::{Cell, CellRange, CellRef, CellValue, Id, Sheet, SheetId, Style};

    use crate::sheets::sdk::{EditOperation, SessionFormat, WorkbookSession};

    const CSV: &[u8] = b"Item,Qty\r\nWidget,3\r\n";

    #[test]
    fn an_edited_csv_session_saves_csv_that_reads_back_with_the_edit() {
        let mut session =
            WorkbookSession::open_delimited(CSV.to_vec(), COMMA).expect("the csv opens");
        assert_eq!(session.format(), SessionFormat::Delimited(COMMA));

        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(1, 1),
                value: CellValue::Number(7.0),
            })
            .expect("edited");

        let saved = session.save().expect("saves");
        assert_ne!(
            &saved[..2],
            b"PK",
            "a csv session saved an OOXML package: {}",
            String::from_utf8_lossy(&saved[..saved.len().min(40)])
        );
        assert_eq!(
            String::from_utf8(saved.clone()).unwrap(),
            "Item,Qty\r\nWidget,7\r\n"
        );

        let reread = read_delimited(&saved, COMMA).expect("the saved bytes are delimited text");
        assert_eq!(
            reread.sheets[0]
                .cells
                .get(CellRef::new(1, 1))
                .unwrap()
                .value,
            CellValue::Number(7.0),
        );
    }

    #[test]
    fn an_untouched_csv_saves_byte_for_byte() {
        const AS_WRITTEN: &[u8] = b"Item,Qty\nWidget,\"3\"\n";
        let session = WorkbookSession::open_delimited(AS_WRITTEN.to_vec(), COMMA).expect("opens");
        assert_eq!(
            String::from_utf8(session.save().expect("saves")).unwrap(),
            String::from_utf8(AS_WRITTEN.to_vec()).unwrap(),
            "opening a csv and saving it rewrote the author's file"
        );
        assert!(session.is_unmodified());
    }

    #[test]
    fn a_tsv_session_saves_tabs_and_a_psv_pipes() {
        for (delimiter, source) in [(TAB, "a\tb\r\n"), (PIPE, "a|b\r\n")] {
            let mut session =
                WorkbookSession::open_delimited(source.as_bytes().to_vec(), delimiter)
                    .expect("opens");
            session
                .edit(EditOperation::SetValue {
                    sheet: 0,
                    at: CellRef::new(1, 0),
                    value: CellValue::Number(1.0),
                })
                .expect("edited");
            let saved = String::from_utf8(session.save().expect("saves")).unwrap();
            assert_eq!(
                saved,
                format!("a{d}b\r\n1\r\n", d = delimiter as char),
                "delimiter {delimiter} was not the one written back"
            );
        }
    }

    #[test]
    fn an_edited_xlsx_session_still_saves_a_package() {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        assert_eq!(session.format(), SessionFormat::Xlsx);
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(1.0),
            })
            .expect("edited");

        let saved = session.save().expect("saves");
        assert_eq!(
            &saved[..2],
            b"PK",
            "an xlsx session stopped writing a package"
        );
        let reopened = WorkbookSession::open(saved).expect("the package reopens");
        assert_eq!(
            reopened.workbook().sheets[0]
                .cells
                .get(CellRef::new(0, 0))
                .unwrap()
                .value,
            CellValue::Number(1.0),
        );
        assert!(
            reopened.format_loss().is_empty(),
            "an xlsx session claimed its format loses something"
        );
    }

    #[test]
    fn a_delimited_save_names_everything_it_cannot_carry() {
        let mut session = WorkbookSession::open_delimited(CSV.to_vec(), COMMA).expect("opens");
        let wb = session.workbook_mut();

        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("1+1").unwrap(),
            crate::sheets::formula::stored::Origin::at(2, 1),
        );
        let mut b3 = Cell::value(CellValue::Number(2.0));
        b3.formula = Some(handle);
        let bold = wb.intern_style(Style {
            bold: true,
            ..Style::default()
        });
        let dated = wb.intern_style(Style {
            number_format: Some("yyyy-mm-dd".to_owned()),
            ..Style::default()
        });
        let money = wb.intern_style(Style {
            number_format: Some("#,##0.00".to_owned()),
            ..Style::default()
        });
        let text = wb.intern_string("note");
        let sheet = &mut wb.sheets[0];
        sheet.cells.set(CellRef::new(2, 1), b3);
        let mut a3 = Cell::value(CellValue::SharedString(text));
        a3.style = Some(bold);
        sheet.cells.set(CellRef::new(2, 0), a3);
        let mut c1 = Cell::value(CellValue::Number(45356.0));
        c1.style = Some(dated);
        sheet.cells.set(CellRef::new(0, 2), c1);
        let mut c2 = Cell::value(CellValue::Number(1234.5));
        c2.style = Some(money);
        sheet.cells.set(CellRef::new(1, 2), c2);
        sheet
            .merges
            .push(CellRange::new(CellRef::new(4, 0), CellRef::new(4, 1)));
        sheet.view.frozen_rows = 1;
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 2)), "Notes"));

        let loss = session.format_loss();
        let named: std::collections::BTreeMap<String, (crate::sheets::sdk::ModelOutcome, u64)> =
            loss.entries()
                .into_iter()
                .map(|e| (e.feature, (e.model, e.count)))
                .collect();

        assert_eq!(
            named.get("other sheets").map(|e| e.1),
            Some(1),
            "the second sheet is not written and was not reported: {named:?}"
        );
        assert_eq!(
            named.get("formulas"),
            Some(&(crate::sheets::sdk::ModelOutcome::Degraded, 1)),
            "a formula written as its value is a degradation, and must be said: {named:?}"
        );
        assert_eq!(
            named.get("cell formatting").map(|e| e.1),
            Some(2),
            "bold and a currency format are lost, a date format is not — exactly \
             two cells are reportable: {named:?}"
        );
        assert_eq!(named.get("merged cells").map(|e| e.1), Some(1), "{named:?}");
        assert_eq!(named.get("frozen panes").map(|e| e.1), Some(1), "{named:?}");
    }

    #[test]
    fn a_plain_csv_reports_no_loss_at_all() {
        let session = WorkbookSession::open_delimited(CSV.to_vec(), COMMA).expect("opens");
        assert!(
            session.format_loss().is_empty(),
            "a plain csv was reported as lossy: {:?}",
            session.format_loss().entries()
        );
    }

    #[test]
    fn the_active_tab_is_not_a_frozen_pane_lost() {
        let mut session = WorkbookSession::open_delimited(CSV.to_vec(), COMMA).expect("opens");
        session.workbook_mut().sheets[0].view.tab_selected = true;
        assert!(
            session.format_loss().is_empty(),
            "the active tab was reported as lost: {:?}",
            session.format_loss().entries()
        );
        session.workbook_mut().sheets[0].view.frozen_rows = 1;
        session.workbook_mut().sheets[0].view.zoom = 150;
        let named: std::collections::BTreeMap<_, _> = session
            .format_loss()
            .entries()
            .iter()
            .map(|e| (e.feature.clone(), e.count))
            .collect();
        assert_eq!(named.get("frozen panes"), Some(&1), "{named:?}");
        assert_eq!(named.get("sheet view settings"), Some(&1), "{named:?}");
    }

    #[test]
    fn a_format_names_its_own_extension_and_type() {
        assert_eq!(
            SessionFormat::for_extension("CSV"),
            Some(SessionFormat::Delimited(COMMA))
        );
        assert_eq!(
            SessionFormat::for_extension("tab"),
            Some(SessionFormat::Delimited(TAB))
        );
        assert_eq!(
            SessionFormat::for_extension("xlsx"),
            Some(SessionFormat::Xlsx)
        );
        assert_eq!(
            SessionFormat::for_extension("ods"),
            Some(SessionFormat::Ods)
        );
        assert_eq!(SessionFormat::for_extension("xls"), None);
        assert_eq!(SessionFormat::for_extension("numbers"), None);
        assert_eq!(SessionFormat::Delimited(PIPE).extension(), "psv");
        assert!(
            SessionFormat::Delimited(COMMA)
                .content_type()
                .starts_with("text/csv")
        );
    }

    #[test]
    fn converting_an_untouched_session_does_not_return_the_original_bytes() {
        let session = WorkbookSession::open_delimited(CSV.to_vec(), COMMA).expect("opens");
        assert!(session.is_unmodified(), "nothing was edited");

        let package = session
            .save_as(crate::sheets::sdk::SessionFormat::Xlsx)
            .expect("converts to a package");
        assert_eq!(
            &package[..2],
            b"PK",
            "asked for a package and got the csv back: {}",
            String::from_utf8_lossy(&package[..package.len().min(40)])
        );
        let reopened = WorkbookSession::open(package).expect("the package opens");
        assert_eq!(
            reopened.workbook().sheets[0]
                .cells
                .get(CellRef::new(1, 0))
                .unwrap()
                .value,
            reread_first_column(),
        );

        assert_eq!(session.save().expect("saves"), CSV.to_vec());
    }

    fn reread_first_column() -> CellValue {
        let wb = read_delimited(CSV, COMMA).expect("reads");
        wb.sheets[0]
            .cells
            .get(CellRef::new(1, 0))
            .unwrap()
            .value
            .clone()
    }

    #[test]
    fn a_conversion_can_ask_what_another_format_would_cost() {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 2)), "Notes"));

        assert!(
            session.format_loss().is_empty(),
            "an xlsx session loses nothing writing xlsx"
        );
        let loss = session.loss_writing(SessionFormat::Delimited(COMMA));
        assert_eq!(
            loss.entries()
                .into_iter()
                .find(|e| e.feature == "other sheets")
                .map(|e| e.count),
            Some(1),
            "converting to csv would drop a sheet and said nothing: {:?}",
            loss.entries()
        );
    }

    #[test]
    fn a_csv_that_is_not_utf8_is_refused() {
        let err = WorkbookSession::open_delimited(vec![0xff, 0xfe, b'a'], COMMA)
            .expect_err("invalid utf-8 must not open");
        assert!(
            matches!(err, crate::sheets::sdk::SdkError::Io(_)),
            "{err:?}"
        );
    }
}

use std::collections::BTreeSet;

fn sheet_with_subtotal() -> WorkbookSession {
    let mut session = WorkbookSession::blank();
    {
        let wb = session.workbook_mut();
        let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
        for (row, n) in [(0u32, 1.0), (1, 2.0), (2, 3.0)] {
            sheet.cells.set(
                CellRef::new(row, 0),
                crate::sheets::model::Cell::value(CellValue::Number(n)),
            );
        }
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("SUBTOTAL(109,A1:A3)").unwrap(),
            crate::sheets::formula::stored::Origin::at(3, 0),
        );
        let mut total = crate::sheets::model::Cell::value(CellValue::Empty);
        total.formula = Some(handle);
        sheet.cells.set(CellRef::new(3, 0), total);
        wb.sheets.push(sheet);
    }
    session.recalculate();
    session
}

fn subtotal(session: &WorkbookSession) -> Option<CellValue> {
    session.workbook().sheets[0]
        .cells
        .get(CellRef::new(3, 0))
        .map(|c| c.value.clone())
}

#[test]
fn a_personal_view_does_not_move_a_subtotal() {
    let mut session = sheet_with_subtotal();
    assert_eq!(subtotal(&session), Some(CellValue::Number(6.0)));

    session.set_personal_filter(0, BTreeSet::from([1]));
    session.recalculate();
    assert_eq!(
        subtotal(&session),
        Some(CellValue::Number(6.0)),
        "a personal view changed a cell value, so two participants now disagree"
    );
    assert!(
        !session.is_row_visible(0, 1),
        "the view did not hide the row"
    );
    assert!(session.is_row_visible(0, 0));

    let mut data = crate::sheets::sdk::SheetMetadata::capture(&session.workbook().sheets[0]);
    data.filter_hidden.insert(1);
    session
        .edit(EditOperation::SetSheetMetadata {
            sheet: 0,
            data: Box::new(data),
            changed: crate::sheets::transaction::SheetFields::FILTER_HIDDEN,
            restore: Default::default(),
        })
        .expect("apply the shared filter");
    assert_eq!(
        subtotal(&session),
        Some(CellValue::Number(4.0)),
        "the shared filter did not move the subtotal, so this test proves nothing"
    );
}

#[test]
fn a_personal_view_is_not_in_the_history() {
    let mut session = sheet_with_subtotal();
    session
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 1),
            value: CellValue::Number(42.0),
        })
        .expect("an ordinary edit");

    session.set_personal_filter(0, BTreeSet::from([1]));
    session.undo().expect("undo");

    assert_eq!(
        session.workbook().sheets[0]
            .cells
            .get(CellRef::new(0, 1))
            .map(|c| c.value.clone())
            .unwrap_or(CellValue::Empty),
        CellValue::Empty,
        "undo did not reverse the document edit"
    );
    assert!(
        session.views().has_view(0),
        "undo cleared a personal view, so it had entered the history"
    );
}

#[test]
fn a_personal_view_does_not_reach_the_saved_file() {
    let mut session = sheet_with_subtotal();

    let mut data = crate::sheets::sdk::SheetMetadata::capture(&session.workbook().sheets[0]);
    data.filter_hidden.insert(2);
    session
        .edit(EditOperation::SetSheetMetadata {
            sheet: 0,
            data: Box::new(data),
            changed: crate::sheets::transaction::SheetFields::FILTER_HIDDEN,
            restore: Default::default(),
        })
        .expect("apply the shared filter");
    session.set_personal_filter(0, BTreeSet::from([0]));

    let bytes = session.save().expect("save");
    let reopened = WorkbookSession::open(bytes).expect("reopen");

    assert!(
        reopened.workbook().sheets[0].is_row_hidden(2),
        "the shared filter was lost, so this test cannot see the personal one either"
    );
    assert!(
        !reopened.workbook().sheets[0].is_row_hidden(0),
        "a personal view was written into the file"
    );
    assert!(
        !reopened.views().has_view(0),
        "a personal view survived a round trip; it is meant to survive nothing"
    );
}

#[test]
fn a_subtotal_over_an_autofiltered_list_is_right_straight_after_open() {
    use crate::sheets::model::{AutoFilter, Cell, CellRange, FilterRule};
    let mut session = WorkbookSession::blank();
    {
        let wb = session.workbook_mut();
        let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
        let header = wb.intern_string("N");
        sheet.cells.set(
            CellRef::new(0, 0),
            Cell::value(CellValue::SharedString(header)),
        );
        for (row, n) in [(1u32, 1.0), (2, 2.0), (3, 3.0)] {
            sheet
                .cells
                .set(CellRef::new(row, 0), Cell::value(CellValue::Number(n)));
        }
        let mut filter = AutoFilter::new(CellRange {
            start: CellRef::new(0, 0),
            end: CellRef::new(3, 0),
        });
        filter
            .rules
            .insert(0, FilterRule::Values(vec!["1".to_owned(), "3".to_owned()]));
        sheet.auto_filter = Some(filter);
        sheet.filter_hidden.insert(2);
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("SUBTOTAL(9,A2:A4)").unwrap(),
            crate::sheets::formula::stored::Origin::at(5, 0),
        );
        let mut total = Cell::value(CellValue::Empty);
        total.formula = Some(handle);
        sheet.cells.set(CellRef::new(5, 0), total);
        wb.sheets.push(sheet);
    }
    session.recalculate();
    let total = |s: &WorkbookSession| {
        s.workbook().sheets[0]
            .cells
            .get(CellRef::new(5, 0))
            .map(|c| c.value.clone())
    };
    assert_eq!(total(&session), Some(CellValue::Number(4.0)), "the control");

    let reopened = WorkbookSession::open(session.save().expect("save")).expect("reopen");
    assert_eq!(
        total(&reopened),
        Some(CellValue::Number(4.0)),
        "SUBTOTAL(9) counted the filtered-out row on open"
    );
    let sheet = &reopened.workbook().sheets[0];
    assert!(
        sheet.filter_hidden.contains(&2) && !sheet.hidden_rows.contains(&2),
        "the filtered-out row came back as hidden by hand"
    );
}

#[test]
fn one_participants_view_does_not_reach_another() {
    let mut mine = sheet_with_subtotal();
    let bytes = mine.save().expect("save");
    let theirs = WorkbookSession::open(bytes).expect("open a second session");

    mine.set_personal_filter(0, BTreeSet::from([1]));

    assert!(
        !mine.is_row_visible(0, 1),
        "my own view did not take effect"
    );
    assert!(
        theirs.is_row_visible(0, 1),
        "my personal view hid a row for another participant"
    );
    assert_eq!(
        subtotal(&theirs),
        subtotal(&mine),
        "the two disagree about a cell"
    );
}

#[test]
fn a_view_follows_its_sheet_through_an_insert() {
    let mut session = sheet_with_subtotal();
    session.set_personal_filter(0, BTreeSet::from([1]));

    session
        .edit(EditOperation::InsertSheet {
            index: 0,
            sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 2)), "Ahead")),
        })
        .expect("insert a sheet in front");

    assert!(
        !session.views().has_view(0),
        "the view stayed on index 0, which is now a sheet nobody filtered"
    );
    assert!(
        session.views().hides(1, 1),
        "the view did not follow its sheet"
    );
    assert!(!session.is_row_visible(1, 1));
    assert!(
        session.is_row_visible(0, 1),
        "the new sheet inherited a filter"
    );
}

#[test]
fn a_view_follows_its_sheet_back_through_an_undo() {
    let mut session = sheet_with_subtotal();
    session.set_personal_filter(0, BTreeSet::from([1]));

    session
        .edit(EditOperation::InsertSheet {
            index: 0,
            sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 2)), "Ahead")),
        })
        .expect("insert a sheet in front");
    assert!(session.views().hides(1, 1), "the insert did not resequence");

    session.undo().expect("undo the insert");

    assert!(
        session.views().hides(0, 1),
        "undoing the insert left the view on index 1: it hides rows on a sheet \
         that is gone, and the sheet it belongs to is unfiltered"
    );
    assert!(!session.is_row_visible(0, 1));
}

#[test]
fn a_view_follows_its_sheet_forward_through_a_redo() {
    let mut session = sheet_with_subtotal();
    session.set_personal_filter(0, BTreeSet::from([1]));

    session
        .edit(EditOperation::InsertSheet {
            index: 0,
            sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 2)), "Ahead")),
        })
        .expect("insert a sheet in front");
    session.undo().expect("undo the insert");
    session.redo().expect("redo the insert");

    assert!(
        session.views().hides(1, 1),
        "redo re-inserted the sheet without renumbering the view"
    );
    assert!(
        session.is_row_visible(0, 1),
        "the re-inserted sheet inherited a filter"
    );
}

#[test]
fn a_view_follows_its_sheet_through_a_batched_insert() {
    let mut session = sheet_with_subtotal();
    session.set_personal_filter(0, BTreeSet::from([1]));

    session
        .edit(EditOperation::Batch(vec![
            EditOperation::InsertSheet {
                index: 0,
                sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 2)), "Ahead")),
            },
            EditOperation::InsertSheet {
                index: 0,
                sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 3)), "Also ahead")),
            },
        ]))
        .expect("insert two sheets in front, atomically");

    assert!(
        session.views().hides(2, 1),
        "a batch of two inserts moved the sheet two places and the view none"
    );
    assert!(session.is_row_visible(0, 1) && session.is_row_visible(1, 1));
}

#[test]
fn a_view_follows_its_sheet_through_apply_raw() {
    let mut session = sheet_with_subtotal();
    session.set_personal_filter(0, BTreeSet::from([1]));

    session
        .apply_raw(EditOperation::InsertSheet {
            index: 0,
            sheet: Box::new(Sheet::new(SheetId(Id::from_parts(9, 2)), "Ahead")),
        })
        .expect("insert a sheet without recording history");

    assert!(
        session.views().hides(1, 1),
        "apply_raw moved the sheet and left the view behind"
    );
}

mod ods_sessions {
    use crate::sheets::model::{CellRange, CellRef, CellValue, Id, Sheet, SheetId};

    use crate::sheets::sdk::{EditOperation, SessionFormat, WorkbookSession};

    const ODS: &[u8] = include_bytes!("../../../tests/sheets/ods/fixtures/libreoffice-basic.ods");

    fn ods() -> SessionFormat {
        SessionFormat::for_extension("ods")
            .expect("`.ods` must name a format, or nothing downstream can save one back")
    }

    fn is_odf_package(bytes: &[u8]) -> bool {
        const MARKER: &[u8] = b"mimetypeapplication/vnd.oasis.opendocument.spreadsheet";
        bytes.starts_with(b"PK")
            && bytes
                .windows(MARKER.len())
                .take(128)
                .any(|window| window == MARKER)
    }

    #[test]
    fn an_edited_ods_session_saves_an_ods_that_reads_back_with_the_edit() {
        let mut session = WorkbookSession::open_as(ODS.to_vec(), ods()).expect("the ods opens");
        assert_eq!(
            session.format(),
            ods(),
            "the session forgot what it was opened from"
        );

        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(1, 1),
                value: CellValue::Number(9.0),
            })
            .expect("edited");

        let saved = session.save().expect("saves");
        assert!(
            is_odf_package(&saved),
            "a .ods session saved something that is not an ODF package: {:?}",
            String::from_utf8_lossy(&saved[..saved.len().min(64)])
        );

        let again = WorkbookSession::open_as(saved, ods()).expect("what we wrote must open");
        assert_eq!(
            again.workbook().sheets[0]
                .cells
                .get(CellRef::new(1, 1))
                .map(|c| c.value.clone()),
            Some(CellValue::Number(9.0)),
            "the edit did not survive the save"
        );
        assert_eq!(again.workbook().sheets[0].name, "seed");
    }

    #[test]
    fn an_untouched_ods_saves_as_itself() {
        let session = WorkbookSession::open_as(ODS.to_vec(), ods()).expect("opens");
        assert!(session.is_unmodified());
        assert_eq!(
            session.save().expect("saves"),
            ODS.to_vec(),
            "an untouched .ods was rewritten"
        );
    }

    #[test]
    fn the_format_names_its_own_extension_and_type() {
        assert_eq!(ods().extension(), "ods");
        assert_eq!(
            ods().content_type(),
            "application/vnd.oasis.opendocument.spreadsheet"
        );
        assert_eq!(SessionFormat::for_extension("ODS"), Some(ods()));
    }

    #[test]
    fn saving_as_ods_names_what_that_format_costs() {
        let mut session = WorkbookSession::open_as(ODS.to_vec(), ods()).expect("opens");
        assert!(
            session.format_loss().is_empty(),
            "a document of nothing but values and formulas was reported as lossy: {:?}",
            session.format_loss().entries()
        );

        let workbook = session.workbook_mut();
        workbook.sheets[0]
            .merges
            .push(CellRange::new(CellRef::new(0, 0), CellRef::new(0, 1)));
        workbook
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 7)), "Notes"));

        let loss = session.format_loss();
        let named: Vec<(String, u64)> = loss
            .entries()
            .into_iter()
            .map(|e| (e.feature.to_string(), e.count))
            .collect();
        assert!(
            named.contains(&("merged cells".to_owned(), 1)),
            "a merge is not written and was not named: {named:?}"
        );
        assert!(
            !named.iter().any(|(feature, _)| feature == "other sheets"),
            "a .ods holds every sheet, and this claimed one was dropped: {named:?}"
        );
    }

    #[test]
    fn ods_bytes_are_not_read_as_a_package() {
        assert!(WorkbookSession::open(ODS.to_vec()).is_err());
    }
}

mod macro_enabled_sessions {
    use crate::sheets::model::{
        Cell, CellRef, CellValue, Id, RetainedPart, RetainedRel, Sheet, SheetId, Workbook,
    };

    use crate::sheets::sdk::{EditOperation, ModelOutcome, SessionFormat, WorkbookSession};

    const VBA_REL: &str = "http://schemas.microsoft.com/office/2006/relationships/vbaProject";
    const VBA_CT: &str = "application/vnd.ms-office.vbaProject";
    const CT_MACRO_MAIN: &str = "application/vnd.ms-excel.sheet.macroEnabled.main+xml";
    const CT_PLAIN_MAIN: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
    const VBA_PART: &str = "xl/vbaProject.bin";

    const VBA_BYTES: &[u8] =
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1 stand-in macro project, never parsed and never run";

    fn xlsm() -> SessionFormat {
        SessionFormat::for_extension("xlsm")
            .expect("`.xlsm` must name a format, or nothing below can open one")
    }

    fn xlsm_bytes() -> Vec<u8> {
        let mut workbook = Workbook::new(Id::from_parts(9, 0));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1");
        sheet
            .cells
            .set(CellRef::new(0, 0), Cell::value(CellValue::Number(41.0)));
        workbook.sheets.push(sheet);
        workbook.retained_parts.push(RetainedPart {
            path: VBA_PART.to_owned(),
            bytes: VBA_BYTES.to_vec(),
            content_type: Some(VBA_CT.to_owned()),
        });
        workbook.retained_rels.push(RetainedRel {
            source: "xl/workbook.xml".to_owned(),
            id: "rId99".to_owned(),
            rel_type: VBA_REL.to_owned(),
            target: "vbaProject.bin".to_owned(),
            external: false,
        });
        crate::sheets::export::write_workbook(&workbook).expect("a macro workbook writes")
    }

    fn part_of(package: &[u8], path: &str) -> Option<Vec<u8>> {
        let mut opened = crate::sheets::ooxml::SpreadsheetPackage::open(
            package.to_vec(),
            crate::sheets::ooxml::OoxmlLimits::default(),
        )
        .expect("the bytes are an admissible package");
        if !opened.contains(path) {
            return None;
        }
        Some(opened.read_part(path).expect("a part that is there reads"))
    }

    fn workbook_content_type(package: &[u8]) -> String {
        let mut opened = crate::sheets::ooxml::SpreadsheetPackage::open(
            package.to_vec(),
            crate::sheets::ooxml::OoxmlLimits::default(),
        )
        .expect("the bytes are an admissible package");
        opened
            .content_types()
            .expect("a package declares its parts")
            .resolve("xl/workbook.xml")
            .expect("the workbook part is always declared")
            .to_owned()
    }

    #[test]
    fn xls_is_refused_by_name_and_by_content_alike() {
        assert_eq!(SessionFormat::for_extension("xls"), None);
        let mut biff8 = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
        biff8.extend(std::iter::repeat_n(0u8, 512));
        assert_eq!(
            SessionFormat::for_bytes(&biff8),
            None,
            "a legacy workbook must not be guessed into some format this engine \
             does read"
        );
    }

    #[test]
    fn xlsm_names_a_format_with_its_own_extension_and_type() {
        assert_eq!(SessionFormat::for_extension("xlsm"), Some(xlsm()));
        assert_eq!(SessionFormat::for_extension("XLSM"), Some(xlsm()));
        assert_eq!(xlsm().extension(), "xlsm");
        assert_eq!(
            xlsm().content_type(),
            "application/vnd.ms-excel.sheet.macroEnabled.12"
        );
    }

    #[test]
    fn an_xlsm_opens_and_its_sheets_are_read() {
        let session = WorkbookSession::open_as(xlsm_bytes(), xlsm()).expect("an `.xlsm` opens");
        assert_eq!(session.format(), xlsm());
        assert_eq!(
            session.workbook().sheets[0]
                .cells
                .get(CellRef::new(0, 0))
                .map(|c| c.value.clone()),
            Some(CellValue::Number(41.0)),
            "the sheets of a macro-enabled package read like any other"
        );
    }

    #[test]
    fn an_untouched_xlsm_saves_as_itself_byte_for_byte() {
        let bytes = xlsm_bytes();
        let session = WorkbookSession::open_as(bytes.clone(), xlsm()).expect("opens");
        assert_eq!(session.save().expect("saves"), bytes);
    }

    #[test]
    fn an_edited_xlsm_keeps_its_macro_project_byte_for_byte() {
        let mut session = WorkbookSession::open_as(xlsm_bytes(), xlsm()).expect("opens");
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(42.0),
            })
            .expect("edits");
        assert!(
            !session.is_unmodified(),
            "the semantic writer has to be the one that runs, or this proves nothing"
        );

        let saved = session.save().expect("an edited `.xlsm` saves");
        assert_eq!(
            part_of(&saved, VBA_PART).as_deref(),
            Some(VBA_BYTES),
            "the macro project was not carried through the write unchanged"
        );
        assert_eq!(
            workbook_content_type(&saved),
            CT_MACRO_MAIN,
            "a package holding a VBA project must declare itself macro-enabled"
        );
        assert!(
            session.format_loss().is_empty(),
            "an `.xlsm` written as an `.xlsm` loses nothing, and must not claim to: {:?}",
            session.format_loss().entries()
        );
    }

    #[test]
    fn saving_a_macro_workbook_as_xlsx_drops_the_macros_and_says_so() {
        let mut session = WorkbookSession::open_as(xlsm_bytes(), xlsm()).expect("opens");
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(42.0),
            })
            .expect("edits");

        let loss = session.loss_writing(SessionFormat::Xlsx);
        let entry = loss
            .entries()
            .into_iter()
            .find(|e| e.feature == "macros (VBA project)")
            .expect("converting a macro workbook to `.xlsx` must name what it costs");
        assert_eq!(entry.model, ModelOutcome::Omitted);

        let saved = session
            .save_as(SessionFormat::Xlsx)
            .expect("converts to a plain package");
        assert_eq!(
            part_of(&saved, VBA_PART),
            None,
            "the macro project was carried into a package that declares itself macro-free"
        );
        assert_eq!(
            workbook_content_type(&saved),
            CT_PLAIN_MAIN,
            "asking for an `.xlsx` and getting a macro-enabled declaration is the \
             same lie as a `.csv` inside an `.xlsx` name"
        );
    }

    #[test]
    fn an_untouched_xlsm_is_not_reported_as_losing_its_own_macros() {
        let session = WorkbookSession::open_as(xlsm_bytes(), xlsm()).expect("opens");
        assert!(session.is_unmodified());
        assert!(
            session.format_loss().is_empty(),
            "{:?}",
            session.format_loss().entries()
        );
    }

    #[test]
    fn a_save_that_returns_the_opened_bytes_reports_no_macro_loss() {
        let bytes = xlsm_bytes();

        let session = WorkbookSession::open(bytes.clone()).expect("a package reads either way");
        assert_eq!(
            session.format(),
            SessionFormat::Xlsx,
            "the premise of this test is a macro package opened under the plain format"
        );
        assert_eq!(
            session.save().expect("saves"),
            bytes,
            "untouched, these are the bytes that were opened"
        );
        assert!(
            session.format_loss().is_empty(),
            "a save that returns the opened file has lost nothing: {:?}",
            session.format_loss().entries()
        );

        let mut edited = WorkbookSession::open(bytes).expect("opens");
        edited
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(0, 0),
                value: CellValue::Number(42.0),
            })
            .expect("edits");
        assert!(
            edited
                .format_loss()
                .entries()
                .iter()
                .any(|e| e.feature == "macros (VBA project)"),
            "once the writer runs the macros really do go, and that has to be said: {:?}",
            edited.format_loss().entries()
        );
    }
}

mod vba_viewer {
    use crate::sheets::sdk::WorkbookSession;

    #[test]
    fn a_workbook_without_vba_has_no_project() {
        assert!(WorkbookSession::blank().vba_project().is_none());
    }
}

mod images {
    use crate::sheets::model::{
        Cell, CellRange, CellRef, CellValue, Emu, Id, ImageView, RetainedPart, Sheet, SheetId,
        Workbook,
    };

    use crate::sheets::sdk::{
        GridViewport, UndrawnReason, WorkbookSession, render_sheet_png_with_report,
    };

    const PART: &str = "xl/media/image1.png";
    const RED: (u8, u8, u8) = (220, 20, 20);

    fn red_png() -> Vec<u8> {
        let mut src = tiny_skia::Pixmap::new(40, 40).unwrap();
        src.fill(tiny_skia::Color::from_rgba8(RED.0, RED.1, RED.2, 255));
        src.encode_png().unwrap()
    }

    fn workbook_with_picture(media: Option<Vec<u8>>) -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        sheet
            .cells
            .set(CellRef::new(0, 0), Cell::value(CellValue::Number(8.0)));
        sheet.images.push(ImageView {
            anchor: CellRange::new(CellRef::new(0, 0), CellRef::new(2, 2)),
            from_offset: Emu::default(),
            to_offset: Emu::default(),
            part: PART.to_owned(),
            extent: None,
        });
        wb.sheets.push(sheet);
        if let Some(bytes) = media {
            wb.retained_parts.push(RetainedPart {
                path: PART.to_owned(),
                bytes,
                content_type: Some("image/png".to_owned()),
            });
        }
        wb
    }

    fn viewport() -> GridViewport {
        GridViewport {
            x: 0,
            y: 0,
            width: 4 * 960,
            height: 4 * 300,
        }
    }

    #[track_caller]
    fn pixel(png: &[u8], x: u32, y: u32) -> (u8, u8, u8) {
        let map = tiny_skia::Pixmap::decode_png(png).expect("the session returned a readable PNG");
        let p = map.pixel(x, y).expect("pixel out of surface");
        (p.red(), p.green(), p.blue())
    }

    #[test]
    fn a_session_render_draws_the_workbooks_own_media() {
        let session = WorkbookSession::from_workbook(workbook_with_picture(Some(red_png())));
        let png = session.render_png(0, &viewport(), 96).unwrap();

        let close = |a: u8, b: u8| a.abs_diff(b) <= 3;
        let got = pixel(&png, 96, 30);
        assert!(
            close(got.0, RED.0) && close(got.1, RED.1) && close(got.2, RED.2),
            "the middle of the picture's frame is {got:?}, not the picture: \
             the session rendered without its media"
        );
        assert_eq!(
            pixel(&png, 230, 70),
            (255, 255, 255),
            "the picture painted outside its own frame"
        );
    }

    #[test]
    fn a_picture_with_no_media_is_named_in_the_report() {
        let wb = workbook_with_picture(None);
        let geometry = crate::sheets::layout::GridGeometry::for_sheet(&wb.sheets[0]);
        let (_, images) = render_sheet_png_with_report(&wb, 0, &geometry, &viewport(), 96).unwrap();

        assert_eq!(images.drawn, 0);
        assert!(!images.is_complete(), "a missing picture reported complete");
        assert_eq!(images.undrawn.len(), 1);
        assert_eq!(images.undrawn[0].part, PART, "the part is named");
        assert_eq!(images.undrawn[0].reason, UndrawnReason::NotSupplied);
    }
}

#[test]
fn a_saved_workbook_is_recognised_from_its_bytes_in_every_format_we_write() {
    use crate::sheets::sdk::SessionFormat;

    for format in [SessionFormat::Xlsx, SessionFormat::Ods] {
        let session = session_with_formula();
        let bytes = session
            .save_as(format)
            .unwrap_or_else(|e| panic!("save as {format:?}: {e}"));
        assert_eq!(
            SessionFormat::for_bytes(&bytes),
            Some(format),
            "a {format:?} this engine wrote was not recognised from its own bytes"
        );
    }
}

#[test]
fn bytes_with_no_filename_can_be_opened_by_what_they_are() {
    use crate::sheets::sdk::SessionFormat;

    let session = session_with_formula();
    let bytes = session.save().unwrap();
    let format = SessionFormat::for_bytes(&bytes).expect("a saved workbook is recognisable");
    let reopened = WorkbookSession::open_as(bytes, format).expect("opened by detected format");
    assert_eq!(
        value(&reopened, CellRef::new(1, 0)),
        CellValue::Number(20.0),
        "the formula did not survive an open by detected format"
    );
}

#[test]
fn bytes_that_are_not_a_spreadsheet_are_refused() {
    use crate::sheets::sdk::SessionFormat;

    assert_eq!(SessionFormat::for_bytes(&[0u8, 1, 2, 3, 0xff]), None);
    assert_eq!(
        SessionFormat::for_bytes(b"a sentence with no separators"),
        None
    );
}

#[test]
fn a_new_session_can_be_asked_for_a_sheet_to_open_on() {
    let bare = WorkbookSession::blank();
    assert_eq!(
        bare.workbook().sheets.len(),
        0,
        "`blank` stays empty — thirty-six callers add their own sheets"
    );

    let ready = WorkbookSession::with_sheet();
    assert_eq!(
        ready.workbook().sheets.len(),
        1,
        "`with_sheet` gives a host something to draw"
    );
    assert_eq!(
        ready.workbook().sheets[0].name,
        "Sheet1",
        "named what both hosts named it, and what every spreadsheet does"
    );
}

#[test]
fn the_opening_sheet_is_a_sheet_you_can_type_into() {
    let mut session = WorkbookSession::with_sheet();
    let at = CellRef::new(0, 0);
    let op = session.input_edit(0, at, "=1+1");
    session.edit(op).expect("typing into the opening sheet");

    assert_eq!(session.cell_input(0, at), "=1+1", "it reads back as typed");
    let before = session.workbook().sheets[0].id;
    session
        .workbook_mut()
        .sheets
        .push(crate::sheets::model::Sheet::new(
            crate::sheets::model::SheetId(crate::sheets::model::Id::from_parts(0x5344, 9)),
            "Sheet2",
        ));
    assert_ne!(
        before,
        session.workbook().sheets[1].id,
        "the opening sheet's id is its own"
    );
}

#[test]
fn the_history_bypasses_still_move_the_dirty_counter() {
    let mut session = session_with_formula();

    let before_raw = session.edits_applied();
    session
        .apply_raw(crate::sheets::transaction::Operation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(1.0),
        })
        .unwrap();
    assert_ne!(
        session.edits_applied(),
        before_raw,
        "apply_raw changed the document without moving edits_applied, so a host \
         comparing it against its save point reports no unsaved work"
    );

    let before_mut = session.edits_applied();
    session.workbook_mut();
    assert_eq!(
        session.edits_applied(),
        before_mut,
        "workbook_mut moved the dirty counter — it is used as a plain accessor \
         inside edits, so counting here double-counts every one of them"
    );
}

mod pdf_export {
    use crate::sheets::formula::Expr;
    use crate::sheets::model::{CellRef, DefinedName, Id, Sheet, SheetId};

    use crate::sheets::sdk::WorkbookSession;

    fn write(session: &mut WorkbookSession, row: u32, col: u32, text: &str) {
        let op = session.input_edit(0, CellRef::new(row, col), text);
        session.edit(op).unwrap();
    }

    fn session(rows: u32, cols: u32) -> WorkbookSession {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Report"));
        for row in 0..rows {
            for col in 0..cols {
                write(&mut session, row, col, &format!("r{row}c{col}"));
            }
        }
        session
    }

    fn text_per_page(pdf: &[u8]) -> Vec<String> {
        let body = String::from_utf8_lossy(pdf);
        let mut map = std::collections::BTreeMap::new();
        let mut rest = &body[..];
        while let Some(at) = rest.find("beginbfchar") {
            rest = &rest[at + "beginbfchar".len()..];
            let end = rest.find("endbfchar").unwrap();
            for line in rest[..end].lines().map(str::trim).filter(|l| !l.is_empty()) {
                let mut parts = line.split_whitespace();
                let gid = u32::from_str_radix(parts.next().unwrap().trim_matches(['<', '>']), 16)
                    .unwrap();
                let uni = parts.next().unwrap().trim_matches(['<', '>']);
                let units: Vec<u16> = uni
                    .as_bytes()
                    .chunks(4)
                    .map(|c| u16::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
                    .collect();
                map.insert(gid, String::from_utf16(&units).unwrap());
            }
            rest = &rest[end..];
        }

        let mut pages = Vec::new();
        for chunk in body.split("endstream") {
            let Some(at) = chunk.rfind("stream\n") else {
                continue;
            };
            let stream = &chunk[at + "stream\n".len()..];
            if !stream.contains(" cm") {
                continue;
            }
            let mut page = String::new();
            for token in stream.split_whitespace() {
                if token == "Tm" {
                    page.push(' ');
                    continue;
                }
                let chars: Vec<char> = token.chars().collect();
                let mut at = 0;
                while at < chars.len() {
                    if chars[at] == '<' && chars.get(at + 1) != Some(&'<') {
                        let mut hex = String::new();
                        at += 1;
                        while at < chars.len() && chars[at] != '>' {
                            hex.push(chars[at]);
                            at += 1;
                        }
                        if hex.len().is_multiple_of(4) && hex.chars().all(|c| c.is_ascii_hexdigit())
                        {
                            for chunk in hex.as_bytes().chunks(4) {
                                let gid =
                                    u32::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16)
                                        .unwrap();
                                page.push_str(
                                    map.get(&gid).map(String::as_str).unwrap_or("\u{fffd}"),
                                );
                            }
                        }
                    }
                    at += 1;
                }
            }
            pages.push(page);
        }
        pages
    }

    fn page_count(pdf: &[u8]) -> usize {
        let body = String::from_utf8_lossy(pdf);
        let at = body.find("/Type /Pages").expect("a page tree");
        let count = body[at..].find("/Count ").expect("a count") + at + 7;
        body[count..]
            .split_whitespace()
            .next()
            .unwrap()
            .trim_end_matches('>')
            .parse()
            .unwrap()
    }

    #[test]
    fn a_small_sheet_exports_one_page_carrying_its_cells() {
        let session = session(4, 3);
        let (pdf, report) = session.export_pdf_with_report(0).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(page_count(&pdf), 1);
        assert!(report.entries().is_empty(), "nothing was lost: {report:?}");

        let pages = text_per_page(&pdf);
        assert_eq!(pages.len(), 1);
        for row in 0..4 {
            for col in 0..3 {
                assert!(
                    pages[0].contains(&format!("r{row}c{col}")),
                    "cell r{row}c{col} is missing from the page"
                );
            }
        }
    }

    #[test]
    fn a_tall_sheet_splits_and_every_row_lands_on_exactly_one_page() {
        let session = session(120, 2);
        let (pdf, _) = session.export_pdf_with_report(0).unwrap();
        let pages = text_per_page(&pdf);
        assert!(pages.len() > 1, "120 rows do not fit on one page");
        assert_eq!(page_count(&pdf), pages.len());

        for row in 0..120 {
            let needle = format!("r{row}c0");
            let on: Vec<usize> = pages
                .iter()
                .enumerate()
                .filter(|(_, p)| p.split_whitespace().any(|w| w == needle))
                .map(|(i, _)| i)
                .collect();
            assert_eq!(on.len(), 1, "row {row} appears on pages {on:?}");
        }
    }

    #[test]
    fn a_repeated_header_row_is_on_every_page() {
        let mut session = session(120, 2);
        let sheet_id = session.workbook().sheets[0].id;
        write(&mut session, 0, 0, "HEADER");
        session.workbook_mut().defined_names.push(DefinedName {
            name: "Print_Titles".to_owned(),
            sheet: Some(sheet_id),
            formula: Expr::Raw("'Report'!$1:$1".to_owned()),
            comment: None,
            attributes: Default::default(),
        });

        let (pdf, _) = session.export_pdf_with_report(0).unwrap();
        let pages = text_per_page(&pdf);
        assert!(pages.len() > 1);
        for (index, page) in pages.iter().enumerate() {
            assert!(
                page.contains("HEADER"),
                "page {index} lost the repeated header row"
            );
        }
        assert_eq!(
            pages[0]
                .split_whitespace()
                .filter(|w| *w == "HEADER")
                .count(),
            1,
            "the header was printed twice on page one"
        );
    }

    #[test]
    fn a_sheet_with_nothing_on_it_exports_a_document_with_no_pages() {
        let mut session = WorkbookSession::blank();
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 2)), "Empty"));
        let (pdf, _) = session.export_pdf_with_report(0).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(page_count(&pdf), 0);
    }

    #[test]
    fn the_same_workbook_exports_the_same_bytes() {
        let session = session(30, 3);
        assert_eq!(
            session.export_pdf(0).unwrap(),
            session.export_pdf(0).unwrap()
        );
    }

    #[test]
    fn every_page_carries_its_own_number_and_the_total() {
        let mut session = session(120, 2);
        let print = &mut session.workbook_mut().sheets[0].print;
        print
            .header_footer_text
            .insert("oddHeader".to_owned(), "&LQuarterly".to_owned());
        print
            .header_footer_text
            .insert("oddFooter".to_owned(), "&CPage &P of &N".to_owned());

        let (pdf, report) = session.export_pdf_with_report(0).unwrap();
        let pages = text_per_page(&pdf);
        assert!(pages.len() > 1, "120 rows do not fit on one page");
        assert!(report.entries().is_empty(), "nothing was lost: {report:?}");

        let total = pages.len();
        for (index, page) in pages.iter().enumerate() {
            let joined: String = page.chars().filter(|c| !c.is_whitespace()).collect();
            assert!(
                joined.contains(&format!("Page{}of{total}", index + 1)),
                "page {index} does not number itself: {joined:?}"
            );
            assert!(
                joined.contains("Quarterly"),
                "page {index} lost its header: {joined:?}"
            );
        }
    }

    #[test]
    fn a_header_code_that_cannot_be_drawn_is_named_in_the_report() {
        let mut session = session(4, 2);
        session.workbook_mut().sheets[0]
            .print
            .header_footer_text
            .insert("oddHeader".to_owned(), "&L&GAcme&RPrinted &D".to_owned());

        let (_, report) = session.export_pdf_with_report(0).unwrap();
        let named: Vec<String> = report.entries().iter().map(|e| e.feature.clone()).collect();
        assert!(
            named.iter().any(|n| n == "header/footer picture (&G)"),
            "the picture was dropped without being named: {named:?}"
        );
        assert!(
            named.iter().any(|n| n == "header/footer date (&D)"),
            "no clock was given, so the date must be refused rather than blank: {named:?}"
        );

        let ctx = crate::sheets::layout::print::PrintContext {
            file: "",
            now: Some(45_000.0),
        };
        let (pdf, report) = session.export_pdf_with_context(0, &ctx).unwrap();
        let named: Vec<String> = report.entries().iter().map(|e| e.feature.clone()).collect();
        assert!(
            !named.iter().any(|n| n == "header/footer date (&D)"),
            "{named:?}"
        );
        assert!(
            text_per_page(&pdf)[0].contains("2023-03-15"),
            "the date the host supplied is on the paper"
        );
    }
}

mod versions {
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId};

    use crate::sheets::sdk::{SdkError, SessionConfig, VersionKind, WorkbookSession};

    fn seeded() -> WorkbookSession {
        let mut session = WorkbookSession::with_sheet();
        for row in 0..4u32 {
            session
                .edit(crate::sheets::sdk::EditOperation::SetCell {
                    sheet: 0,
                    at: CellRef::new(row, 0),
                    cell: Some(Cell::value(CellValue::Number(f64::from(row)))),
                })
                .expect("edit");
        }
        session.clear_history();
        session
    }

    fn number(session: &WorkbookSession, row: u32) -> CellValue {
        session.workbook().sheets[0]
            .cells
            .get(CellRef::new(row, 0))
            .map_or(CellValue::Empty, |cell| cell.value.clone())
    }

    #[test]
    fn a_version_is_captured_named_and_listed_with_the_time_the_host_gave() {
        let mut session = seeded();
        let captured = session
            .capture_version(
                VersionKind::Named,
                Some("first draft".to_owned()),
                1_700_000_000_000,
            )
            .expect("captures");
        assert!(captured.stored);

        let listed: Vec<_> = session.versions().visible().cloned().collect();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name.as_deref(), Some("first draft"));
        assert_eq!(listed[0].kind, VersionKind::Named);
        assert_eq!(listed[0].captured_at_ms, 1_700_000_000_000);
        assert!(listed[0].byte_len > 0);
    }

    #[test]
    fn capturing_a_version_is_a_read_and_does_not_dirty_the_document() {
        let mut session = seeded();
        let before = session.edits_applied();
        session
            .capture_version(VersionKind::Autosave, None, 1_000)
            .expect("captures");
        assert_eq!(
            session.edits_applied(),
            before,
            "an autosave that dirtied the document it was recording would make \
             the dirty flag useless"
        );
        assert!(!session.can_undo(), "and it is not on the undo stack");
    }

    #[test]
    fn a_restore_is_one_undo_step_and_leaves_the_earlier_stack_alone() {
        let mut session = seeded();
        let version = session
            .capture_version(VersionKind::Named, Some("before".to_owned()), 1_000)
            .expect("captures")
            .id;

        for row in 0..2u32 {
            session
                .edit(crate::sheets::sdk::EditOperation::SetCell {
                    sheet: 0,
                    at: CellRef::new(row, 0),
                    cell: Some(Cell::value(CellValue::Number(900.0 + f64::from(row)))),
                })
                .expect("edit");
        }
        assert_eq!(number(&session, 0), CellValue::Number(900.0));

        let restored = session.restore_version(version, 2_000).expect("restores");
        assert_eq!(restored.report.cells_changed, 2);
        assert_eq!(number(&session, 0), CellValue::Number(0.0));

        session.undo().expect("undo");
        assert_eq!(
            number(&session, 0),
            CellValue::Number(900.0),
            "a batch has one combined inverse"
        );
        session.undo().expect("undo");
        assert_eq!(number(&session, 1), CellValue::Number(1.0));
        session.undo().expect("undo");
        assert_eq!(number(&session, 0), CellValue::Number(0.0));
        assert!(
            !session.can_undo(),
            "the stack was not rewritten, only added to"
        );
    }

    #[test]
    fn a_restore_clears_the_redo_stack_because_it_is_a_new_edit() {
        let mut session = seeded();
        let version = session
            .capture_version(VersionKind::Named, Some("before".to_owned()), 1_000)
            .expect("captures")
            .id;
        session
            .edit(crate::sheets::sdk::EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(0, 0),
                cell: Some(Cell::value(CellValue::Number(900.0))),
            })
            .expect("edit");
        session.undo().expect("undo");
        assert!(session.can_redo());

        session
            .edit(crate::sheets::sdk::EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(3, 0),
                cell: Some(Cell::value(CellValue::Number(77.0))),
            })
            .expect("edit");
        session.restore_version(version, 2_000).expect("restores");
        assert!(
            !session.can_redo(),
            "every new edit clears redo, and a restore is a new edit"
        );
    }

    #[test]
    fn a_restore_preserves_the_present_as_a_version_first() {
        let mut session = seeded();
        let version = session
            .capture_version(VersionKind::Named, Some("before".to_owned()), 1_000)
            .expect("captures")
            .id;
        session
            .edit(crate::sheets::sdk::EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(0, 0),
                cell: Some(Cell::value(CellValue::Number(900.0))),
            })
            .expect("edit");

        let restored = session.restore_version(version, 2_000).expect("restores");
        let preserved = restored.preserved.expect("the present was kept");
        assert_ne!(preserved, version);

        session.restore_version(preserved, 3_000).expect("restores");
        assert_eq!(
            number(&session, 0),
            CellValue::Number(900.0),
            "reaching the past never costs what the user had"
        );
    }

    #[test]
    fn restoring_a_version_the_document_already_matches_changes_nothing() {
        let mut session = seeded();
        let version = session
            .capture_version(VersionKind::Named, Some("now".to_owned()), 1_000)
            .expect("captures")
            .id;
        let held = session.versions().len();
        let applied = session.edits_applied();

        let restored = session.restore_version(version, 2_000).expect("restores");
        assert!(restored.report.is_empty());
        assert_eq!(restored.preserved, None, "nothing was departed from");
        assert_eq!(session.versions().len(), held, "and nothing was stored");
        assert_eq!(session.edits_applied(), applied);
        assert!(
            !session.can_undo(),
            "an edit that changed nothing leaves no entry"
        );
    }

    #[test]
    fn a_restore_brings_back_a_deleted_sheet() {
        let mut session = seeded();
        session
            .edit(crate::sheets::sdk::EditOperation::InsertSheet {
                index: 1,
                sheet: Box::new(Sheet::new(SheetId(Id::from_parts(77, 1)), "Data")),
            })
            .expect("edit");
        let version = session
            .capture_version(VersionKind::Named, Some("with Data".to_owned()), 1_000)
            .expect("captures")
            .id;
        session
            .edit(crate::sheets::sdk::EditOperation::RemoveSheet { index: 1 })
            .expect("edit");
        assert_eq!(session.workbook().sheets.len(), 1);

        let restored = session.restore_version(version, 2_000).expect("restores");
        assert_eq!(restored.report.sheets_added, 1);
        assert_eq!(session.workbook().sheets[1].name, "Data");
    }

    #[test]
    fn a_read_only_session_refuses_a_restore_before_it_touches_anything() {
        let mut session = seeded();
        let version = session
            .capture_version(VersionKind::Named, Some("before".to_owned()), 1_000)
            .expect("captures")
            .id;
        session
            .edit(crate::sheets::sdk::EditOperation::SetCell {
                sheet: 0,
                at: CellRef::new(0, 0),
                cell: Some(Cell::value(CellValue::Number(900.0))),
            })
            .expect("edit");

        *session.config_mut() = SessionConfig::new().read_only();
        let held = session.versions().len();
        let refused = session.restore_version(version, 2_000);
        assert!(matches!(refused, Err(SdkError::ReadOnly)), "{refused:?}");
        assert_eq!(number(&session, 0), CellValue::Number(900.0));
        assert_eq!(
            session.versions().len(),
            held,
            "a session that was always going to refuse must not have grown a version on the way"
        );
    }

    #[test]
    fn restoring_a_version_this_document_does_not_hold_says_so() {
        let mut session = seeded();
        let refused = session.restore_version(crate::sheets::sdk::VersionId(999), 1_000);
        assert!(
            matches!(refused, Err(SdkError::NoSuchVersion(id)) if id == crate::sheets::sdk::VersionId(999)),
            "{refused:?}"
        );
    }
}

mod attribution {
    use super::*;
    use crate::sheets::model::Author;

    fn who(name: &str, id: &str) -> Author {
        Author {
            id: id.to_owned(),
            name: name.to_owned(),
        }
    }

    #[test]
    fn a_session_with_no_author_attributes_nothing() {
        let mut s = WorkbookSession::with_sheet();
        let op = s.input_edit(0, CellRef::new(0, 0), "hello");
        s.edit(op).expect("edit");
        assert!(
            s.workbook().sheets[0].attribution.is_empty(),
            "a local session wrote attribution, which every unshared workbook \
             would then pay for"
        );
    }

    #[test]
    fn an_edit_is_attributed_to_the_session_author() {
        let mut s = WorkbookSession::with_sheet();
        s.set_author(Some(who("Priya", "u_1")));
        let op = s.input_edit(0, CellRef::new(2, 3), "42");
        s.edit(op).expect("edit");

        let id = s.workbook().sheets[0]
            .attribution
            .get(&CellRef::new(2, 3))
            .copied()
            .expect("the edited cell is not attributed");
        assert_eq!(
            s.workbook().authors.get(id).map(|a| a.name.as_str()),
            Some("Priya")
        );
    }

    #[test]
    fn a_refused_edit_attributes_nothing() {
        let mut s = WorkbookSession::with_sheet_from(SessionConfig::default().read_only());
        s.set_author(Some(who("Priya", "u_1")));
        let op = s.input_edit(0, CellRef::new(0, 0), "nope");
        assert!(s.edit(op).is_err(), "a read-only session accepted an edit");
        assert!(
            s.workbook().sheets[0].attribution.is_empty(),
            "a refused edit left an author behind"
        );
    }

    #[test]
    fn two_people_sharing_a_name_are_two_authors() {
        let mut wb =
            crate::sheets::model::Workbook::new(crate::sheets::model::Id::from_parts(1, 1));
        let a = wb.authors.intern(who("Alex", "u_1"));
        let b = wb.authors.intern(who("Alex", "u_2"));
        assert_ne!(
            a, b,
            "two ids collapsed into one author because they share a name"
        );
        assert_eq!(wb.authors.len(), 2);
    }

    #[test]
    fn renaming_yourself_does_not_make_you_a_second_author() {
        let mut wb =
            crate::sheets::model::Workbook::new(crate::sheets::model::Id::from_parts(1, 1));
        let first = wb.authors.intern(who("Alex", "u_1"));
        let after = wb.authors.intern(who("Alex Chen", "u_1"));
        assert_eq!(first, after, "a rename created a second author");
        assert_eq!(wb.authors.len(), 1);
        assert_eq!(
            wb.authors.get(first).map(|a| a.name.as_str()),
            Some("Alex Chen")
        );
    }

    #[test]
    fn without_an_id_the_name_is_the_identity() {
        let mut wb =
            crate::sheets::model::Workbook::new(crate::sheets::model::Id::from_parts(1, 1));
        let a = wb.authors.intern(who("Alex", ""));
        let b = wb.authors.intern(who("Alex", ""));
        assert_eq!(a, b);
        assert_eq!(wb.authors.len(), 1);
    }

    #[test]
    fn a_dependent_formula_is_not_attributed_to_whoever_moved_its_precedent() {
        let mut s = WorkbookSession::with_sheet();
        let op = s.input_edit(0, CellRef::new(1, 0), "=A1*2");
        s.edit(op).expect("formula");
        s.set_author(Some(who("Priya", "u_1")));
        let op = s.input_edit(0, CellRef::new(0, 0), "10");
        s.edit(op).expect("edit");

        let sheet = &s.workbook().sheets[0];
        assert!(
            sheet.attribution.contains_key(&CellRef::new(0, 0)),
            "the edited cell is not attributed"
        );
        assert!(
            !sheet.attribution.contains_key(&CellRef::new(1, 0)),
            "the dependent formula was attributed to somebody who never touched it"
        );
    }
}

mod typed_entry {
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Style};

    use crate::sheets::sdk::{Environment, WorkbookSession};

    const TODAY: f64 = 46309.0;

    fn session() -> WorkbookSession {
        let mut s = WorkbookSession::blank();
        s.workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        s.set_environment(Environment {
            now: TODAY,
            seed: 0,
        });
        s
    }

    fn format_of(s: &WorkbookSession, at: CellRef) -> Option<String> {
        let wb = s.workbook();
        let id = wb.sheets[0].cells.get(at)?.style?;
        wb.styles.get(id)?.number_format.clone()
    }

    fn read(s: &WorkbookSession, at: CellRef) -> (CellValue, Option<String>) {
        let value = s.workbook().sheets[0]
            .cells
            .get(at)
            .map(|c| c.value.clone())
            .unwrap_or(CellValue::Empty);
        (value, format_of(s, at))
    }

    fn text_of(s: &WorkbookSession, v: &CellValue) -> Option<String> {
        match v {
            CellValue::SharedString(id) | CellValue::InlineString(id) => {
                s.workbook().strings.get(*id).map(str::to_owned)
            }
            _ => None,
        }
    }

    fn type_into(s: &mut WorkbookSession, at: CellRef, input: &str) {
        let op = s.input_edit(0, at, input);
        s.edit(op).unwrap();
    }

    fn typed(input: &str) -> (CellValue, Option<String>) {
        let mut s = session();
        type_into(&mut s, CellRef::new(0, 0), input);
        read(&s, CellRef::new(0, 0))
    }

    #[track_caller]
    fn number(input: &str, expected: f64, format: Option<&str>) {
        let (value, code) = typed(input);
        match value {
            CellValue::Number(n) => assert!(
                (n - expected).abs() < 1e-9,
                "{input:?}: stored {n}, expected {expected}"
            ),
            other => panic!("{input:?}: expected the number {expected}, stored {other:?}"),
        }
        assert_eq!(code.as_deref(), format, "{input:?}: number format");
    }

    #[track_caller]
    fn text(input: &str) {
        let mut s = session();
        type_into(&mut s, CellRef::new(0, 0), input);
        let (value, _) = read(&s, CellRef::new(0, 0));
        assert_eq!(
            text_of(&s, &value).as_deref(),
            Some(input.trim()),
            "{input:?} should have stayed text, stored {value:?}"
        );
    }

    #[test]
    fn booleans() {
        for (input, b) in [
            ("TRUE", true),
            ("false", false),
            ("True", true),
            ("FALSE", false),
        ] {
            let (value, code) = typed(input);
            assert_eq!(value, CellValue::Bool(b), "{input:?}");
            assert_eq!(code, None, "{input:?}");
        }
    }

    #[test]
    fn thousands_separators() {
        number("1,234.5", 1234.5, Some("#,##0.00"));
        number("-1,234", -1234.0, Some("#,##0"));
        number("12,345,678", 12_345_678.0, Some("#,##0"));
        number("+1,000", 1000.0, Some("#,##0"));
        text("1,23");
        text("1,2345");
        text(",123");
        text("1,,234");
    }

    #[test]
    fn percentages() {
        number("50%", 0.5, Some("0%"));
        number("12.5%", 0.125, Some("0.00%"));
        number("-5%", -0.05, Some("0%"));
        number("1,000%", 10.0, Some("0%"));
        text("%");
        text("5%%");
    }

    #[test]
    fn currency() {
        number("$5", 5.0, Some("\"$\"#,##0"));
        number("$5.00", 5.0, Some("\"$\"#,##0.00"));
        number("-$5", -5.0, Some("\"$\"#,##0"));
        number("$-5", -5.0, Some("\"$\"#,##0"));
        number("$1,234.56", 1234.56, Some("\"$\"#,##0.00"));
        text("€5");
        text("£5");
        text("$");
        text("5$");
    }

    #[test]
    fn accounting_negatives() {
        number("(5)", -5.0, None);
        number("(1,234.50)", -1234.5, Some("#,##0.00"));
        number("($5)", -5.0, Some("\"$\"#,##0"));
        number("(5%)", -0.05, Some("0%"));
        text("(-5)");
        text("(5");
        text("()");
    }

    #[test]
    fn slash_and_dash_dates() {
        number("12/31/2026", 46387.0, Some("m/d/yyyy"));
        number("1/2/2026", 46024.0, Some("m/d/yyyy"));
        number("12/31/26", 46387.0, Some("m/d/yyyy"));
        number("1/1/30", 10959.0, Some("m/d/yyyy"));
        number("1/1/29", 47119.0, Some("m/d/yyyy"));
        number("12-31-2026", 46387.0, Some("m/d/yyyy"));
        number("2026/12/31", 46387.0, Some("m/d/yyyy"));
        number("2/29/2028", 46812.0, Some("m/d/yyyy"));
        text("13/40/2026");
        text("2/29/2026");
        text("0/1/2026");
        text("1/2/3/4");
    }

    #[test]
    fn named_month_dates() {
        number("31-Dec-2026", 46387.0, Some("d-mmm-yy"));
        number("31 Dec 2026", 46387.0, Some("d-mmm-yy"));
        number("Dec 31, 2026", 46387.0, Some("d-mmm-yy"));
        number("December 31, 2026", 46387.0, Some("d-mmm-yy"));
        number("dec 31 2026", 46387.0, Some("d-mmm-yy"));
        number("Dec-2026", 46357.0, Some("mmm-yy"));
        number("Dec-40", 14946.0, Some("mmm-yy"));
        text("31-Foo-2026");
        text("32-Dec-2026");
    }

    #[test]
    fn year_less_dates_take_the_session_year() {
        number("1/2", 46024.0, Some("d-mmm"));
        number("31-Dec", 46387.0, Some("d-mmm"));
        number("Dec-26", 46382.0, Some("d-mmm"));
        number("Dec 31", 46387.0, Some("d-mmm"));
    }

    #[test]
    fn year_less_dates_without_a_clock_stay_text() {
        let mut s = WorkbookSession::blank();
        s.workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
        for input in ["1/2", "31-Dec"] {
            type_into(&mut s, CellRef::new(0, 0), input);
            let (value, _) = read(&s, CellRef::new(0, 0));
            assert_eq!(text_of(&s, &value).as_deref(), Some(input), "{input:?}");
        }
    }

    #[test]
    fn times() {
        number("1:30 PM", 13.5 / 24.0, Some("h:mm AM/PM"));
        number("1:30 pm", 13.5 / 24.0, Some("h:mm AM/PM"));
        number("12:00 AM", 0.0, Some("h:mm AM/PM"));
        number("12:30 PM", 12.5 / 24.0, Some("h:mm AM/PM"));
        number(
            "1:30:15 AM",
            (3600.0 + 1800.0 + 15.0) / 86400.0,
            Some("h:mm:ss AM/PM"),
        );
        number("13:45", 13.75 / 24.0, Some("h:mm"));
        number(
            "13:45:10",
            (13.0 * 3600.0 + 45.0 * 60.0 + 10.0) / 86400.0,
            Some("h:mm:ss"),
        );
        number(
            "12/31/2026 13:45",
            46387.0 + 13.75 / 24.0,
            Some("m/d/yyyy h:mm"),
        );
        number(
            "12/31/2026 1:45 PM",
            46387.0 + 13.75 / 24.0,
            Some("m/d/yyyy h:mm AM/PM"),
        );
        text("13:30 PM");
        text("1:60");
        text("1:30 XM");
    }

    #[test]
    fn fractions_and_the_date_they_are_not() {
        number("0 1/2", 0.5, Some("# ?/?"));
        number("1 3/4", 1.75, Some("# ?/?"));
        number("-1 1/2", -1.5, Some("# ?/?"));
        number("2 1/16", 2.0625, Some("# ??/??"));
        number("1 1/100", 1.01, None);
        text("1 1/0");
        text("1 1/2/3");
    }

    #[test]
    fn scientific_and_plain_numbers() {
        number("1e3", 1000.0, Some("0.00E+00"));
        number("1.5E-2", 0.015, Some("0.00E+00"));
        number("42", 42.0, None);
        number("-0.5", -0.5, None);
        text("007");
    }

    #[test]
    fn apostrophe_still_forces_text() {
        for input in ["'TRUE", "'50%", "'12/31/2026", "'$5"] {
            let mut s = session();
            type_into(&mut s, CellRef::new(0, 0), input);
            let (value, _) = read(&s, CellRef::new(0, 0));
            assert_eq!(
                text_of(&s, &value).as_deref(),
                Some(&input[1..]),
                "{input:?}"
            );
        }
    }

    fn session_with_format(code: &str) -> WorkbookSession {
        let mut s = session();
        let style = s.workbook_mut().intern_style(Style {
            number_format: Some(code.to_owned()),
            ..Style::default()
        });
        let mut cell = Cell::value(CellValue::Empty);
        cell.style = Some(style);
        s.workbook_mut().sheets[0]
            .cells
            .set(CellRef::new(0, 0), cell);
        s
    }

    #[test]
    fn a_text_formatted_cell_keeps_every_entry_as_text() {
        for input in [
            "TRUE",
            "50%",
            "$5.00",
            "1,234.5",
            "(5)",
            "12/31/2026",
            "1:30 PM",
            "0 1/2",
        ] {
            let mut s = session_with_format("@");
            type_into(&mut s, CellRef::new(0, 0), input);
            let (value, code) = read(&s, CellRef::new(0, 0));
            assert_eq!(text_of(&s, &value).as_deref(), Some(input), "{input:?}");
            assert_eq!(code.as_deref(), Some("@"), "{input:?}");
        }
    }

    #[test]
    fn an_explicit_format_of_the_same_kind_is_kept() {
        for (existing, input) in [
            ("0.000", "1,234"),
            ("0.000", "(5)"),
            ("dd/mm/yyyy", "12/31/2026"),
            ("0.00%", "50%"),
            ("\"$\"#,##0.000", "$5"),
            ("hh:mm:ss", "1:30 PM"),
        ] {
            let mut s = session_with_format(existing);
            type_into(&mut s, CellRef::new(0, 0), input);
            let (value, code) = read(&s, CellRef::new(0, 0));
            assert!(
                matches!(value, CellValue::Number(_)),
                "{input:?} into {existing:?}"
            );
            assert_eq!(
                code.as_deref(),
                Some(existing),
                "{input:?} into {existing:?}"
            );
        }
    }

    #[test]
    fn an_explicit_format_of_another_kind_gives_way() {
        for (existing, input, expected) in [
            ("0.00", "50%", "0%"),
            ("0.00", "12/31/2026", "m/d/yyyy"),
            ("0.00", "$5", "\"$\"#,##0"),
        ] {
            let mut s = session_with_format(existing);
            type_into(&mut s, CellRef::new(0, 0), input);
            let (_, code) = read(&s, CellRef::new(0, 0));
            assert_eq!(
                code.as_deref(),
                Some(expected),
                "{input:?} into {existing:?}"
            );
        }
    }

    #[test]
    fn value_and_format_are_one_undo_step() {
        let mut s = session();
        type_into(&mut s, CellRef::new(0, 0), "$5.00");
        assert_eq!(read(&s, CellRef::new(0, 0)).0, CellValue::Number(5.0));
        s.undo().unwrap();
        let (value, code) = read(&s, CellRef::new(0, 0));
        assert_eq!(value, CellValue::Empty);
        assert_eq!(code, None);
    }

    #[test]
    fn every_applied_format_renders_what_was_typed() {
        for (input, shown) in [
            ("1,234.5", "1,234.50"),
            ("50%", "50%"),
            ("12.5%", "12.50%"),
            ("$1,234.56", "$1,234.56"),
            ("-$5", "-$5"),
            ("12/31/2026", "12/31/2026"),
            ("31-Dec-2026", "31-Dec-26"),
            ("Dec-2026", "Dec-26"),
            ("1/2", "2-Jan"),
            ("1:30 PM", "1:30 PM"),
            ("13:45:10", "13:45:10"),
            ("12/31/2026 13:45", "12/31/2026 13:45"),
            ("1e3", "1.00E+03"),
        ] {
            let (value, code) = typed(input);
            let CellValue::Number(n) = value else {
                panic!("{input:?} stored {value:?}");
            };
            let code = code.unwrap_or_else(|| panic!("{input:?} has no format"));
            assert_eq!(
                crate::sheets::layout::format_number(n, &code).trim(),
                shown,
                "{input:?} as {code:?}"
            );
        }
    }
}

#[test]
fn cell_display_applies_the_number_format() {
    let mut session = WorkbookSession::with_sheet();
    let at = CellRef::new(0, 0);
    let op = session.input_edit(0, at, "50%");
    session.edit(op).unwrap();
    assert_eq!(session.cell_input(0, at), "0.5");
    assert_eq!(session.cell_display(0, at), "50%");
    let op = session.input_edit(0, CellRef::new(1, 0), "1234.5");
    session.edit(op).unwrap();
    assert_eq!(session.cell_display(0, CellRef::new(1, 0)), "1234.5");
    assert_eq!(session.cell_display(0, CellRef::new(5, 5)), "");
    assert_eq!(session.cell_display(9, at), "");
}

/// A date is edited as a date, never as its serial, and what is shown must mean
/// the same day when it is entered again.
#[test]
fn dates_and_quoted_text_are_edited_as_they_are_typed() {
    use crate::sheets::model::{Cell, Style};
    use crate::sheets::transaction::Operation;

    let mut session = WorkbookSession::with_sheet();
    let mut put = |row: u32, text: &str, code: Option<&str>| {
        let at = CellRef::new(row, 0);
        if let Some(code) = code {
            let style = session.workbook_mut().intern_style(Style {
                number_format: Some(code.to_owned()),
                ..Style::default()
            });
            let mut cell = Cell::value(CellValue::Empty);
            cell.style = Some(style);
            session
                .edit(Operation::SetCell {
                    sheet: 0,
                    at,
                    cell: Some(cell),
                })
                .unwrap();
        }
        let op = session.input_edit(0, at, text);
        session.edit(op).unwrap();
        let shown = session.cell_input(0, at);
        let before = session.workbook().sheets[0]
            .cells
            .get(at)
            .unwrap()
            .value
            .clone();
        let op = session.input_edit(0, at, &shown);
        session.edit(op).unwrap();
        let after = session.workbook().sheets[0]
            .cells
            .get(at)
            .unwrap()
            .value
            .clone();
        match (before, after) {
            (CellValue::Number(a), CellValue::Number(b)) => assert!((a - b).abs() < 1e-8),
            _ => assert_eq!(session.cell_input(0, at), shown),
        }
        shown
    };
    assert_eq!(put(0, "2024-03-05", None), "2024-03-05");
    assert_eq!(put(1, "13:45", None), "13:45");
    assert_eq!(put(2, "2024-03-05", Some("dd/mm/yyyy")), "2024-03-05");
    assert_eq!(put(3, "2024-03-05", Some("mmm d")), "2024-03-05");
    assert_eq!(
        put(4, "2024-03-05 13:45", Some("m/d/yyyy")),
        "2024-03-05 13:45:00"
    );
    assert_eq!(put(5, "'0123", None), "'0123");
    assert_eq!(put(6, "1234.5", None), "1234.5");
}

#[test]
fn typed_text_keeps_its_spaces_as_excel_does() {
    let mut s = session_with_formula();
    let put = |s: &mut WorkbookSession, row: u32, text: &str| {
        let op = s.input_edit(0, CellRef::new(row, 7), text);
        s.edit(op).unwrap();
        s.cell_input(0, CellRef::new(row, 7))
    };
    assert_eq!(
        put(&mut s, 0, "  abc "),
        "  abc ",
        "spaces around text are part of the value"
    );
    assert_eq!(
        put(&mut s, 1, " 42 "),
        "42",
        "a number is read through its spaces"
    );
    assert_eq!(
        put(&mut s, 2, " =1+1"),
        " =1+1",
        "a leading space makes `=` text, as in Excel"
    );
    assert_eq!(
        put(&mut s, 3, "   "),
        "   ",
        "a cell of spaces is a value, not cleared"
    );
    assert_eq!(
        put(&mut s, 4, "=1+1"),
        "=1+1",
        "a formula is still a formula"
    );
    assert_eq!(put(&mut s, 5, ""), "", "an empty entry still clears");
}

#[test]
fn a_session_opened_elsewhere_is_the_session_opened_here() {
    let mut s = WorkbookSession::with_sheet();
    for (row, text) in [(0, "=NOW()"), (1, "=RAND()"), (2, "=A1+A2"), (3, "7")] {
        let op = s.input_edit(0, CellRef::new(row, 0), text);
        s.edit(op).unwrap();
    }
    let bytes = s.save_as(crate::sheets::sdk::SessionFormat::Xlsx).unwrap();
    let env = Environment {
        now: 46_000.25,
        seed: 99,
    };

    let mut here = WorkbookSession::open(bytes.clone()).unwrap();
    here.set_environment(env);

    let mut worker = WorkbookSession::open(bytes.clone()).unwrap();
    worker.set_environment(env);
    let mut writer = crate::sheets::model::transfer::TransferWriter::new(worker.workbook().clone());
    let mut reader = crate::sheets::model::transfer::TransferReader::new(Default::default());
    while let Some(part) = writer.next_part(2).unwrap() {
        reader.push(&part).unwrap();
    }
    let mut there = WorkbookSession::from_opened(
        reader.finish().unwrap(),
        worker.format(),
        worker.compatibility_report().clone(),
        Some(bytes.clone()),
        SessionConfig::new(),
    );
    there.adopt_environment(env);

    for row in 0..4 {
        assert_eq!(
            there.workbook().sheets[0].cells.get(CellRef::new(row, 0)),
            here.workbook().sheets[0].cells.get(CellRef::new(row, 0)),
            "row {row}"
        );
    }
    assert_eq!(there.workbook().volatile_now, here.workbook().volatile_now);
    assert_eq!(there.calculation_mode(), here.calculation_mode());
    assert_eq!(there.needs_recalculation(), here.needs_recalculation());
    assert_eq!(
        there.compatibility_report().entries(),
        here.compatibility_report().entries()
    );
    assert_eq!(there.save().unwrap(), here.save().unwrap());
    assert_eq!(
        there.save().unwrap(),
        bytes,
        "an untouched save is the file"
    );
}

#[test]
fn a_new_sheet_with_a_deleted_sheets_name_does_not_revive_its_formulas() {
    use crate::sheets::model::{CellRef, Id, Sheet, SheetId};

    let mut s = WorkbookSession::with_sheet();
    s.edit(crate::sheets::sdk::EditOperation::InsertSheet {
        index: 1,
        sheet: Box::new(Sheet::new(SheetId(Id::from_parts(70, 1)), "Gone")),
    })
    .unwrap();
    let a1 = CellRef::new(0, 0);
    let op = s.input_edit(1, a1, "5");
    s.edit(op).unwrap();
    let op = s.input_edit(0, a1, "=Gone!A1*2");
    s.edit(op).unwrap();
    s.recalculate();
    assert_eq!(s.cell_display(0, a1), "10");

    s.edit(crate::sheets::sdk::EditOperation::RemoveSheet { index: 1 })
        .unwrap();
    s.edit(crate::sheets::sdk::EditOperation::InsertSheet {
        index: 1,
        sheet: Box::new(Sheet::new(SheetId(Id::from_parts(71, 1)), "Gone")),
    })
    .unwrap();
    let op = s.input_edit(1, a1, "99");
    s.edit(op).unwrap();
    s.recalculate();

    assert_eq!(
        s.cell_input(0, a1),
        "=#REF!*2",
        "the break is in the formula"
    );
    assert_eq!(
        s.cell_display(0, a1),
        "#REF!",
        "and the new sheet is not read"
    );
}

#[test]
fn the_active_sheet_is_saved_without_being_an_edit() {
    use crate::sheets::sdk::SessionFormat;
    let mut session = WorkbookSession::blank();
    for (i, name) in ["One", "Two", "Three"].into_iter().enumerate() {
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, i as u64 + 1)), name));
    }
    let bytes = session.save_as(SessionFormat::Xlsx).unwrap();
    let mut opened = WorkbookSession::open(bytes).unwrap();
    let applied = opened.edits_applied();

    assert!(opened.set_active_sheet(2));
    assert!(!opened.can_undo(), "a sheet switch is not an undo step");
    assert_eq!(opened.edits_applied(), applied, "nor unsaved work");
    assert!(opened.is_unmodified(), "nor the end of the original");
    assert!(!opened.set_active_sheet(2));
    assert!(!opened.set_active_sheet(7));

    opened
        .edit(EditOperation::SetValue {
            sheet: 0,
            at: CellRef::new(0, 0),
            value: CellValue::Number(1.0),
        })
        .unwrap();
    let back = WorkbookSession::open(opened.save_as(SessionFormat::Xlsx).unwrap()).unwrap();
    let selected: Vec<bool> = back
        .workbook()
        .sheets
        .iter()
        .map(|s| s.view.tab_selected)
        .collect();
    assert_eq!(selected, [false, false, true]);
}

#[test]
fn a_hidden_sheet_is_not_made_active() {
    let mut session = WorkbookSession::blank();
    for (i, name) in ["One", "Two"].into_iter().enumerate() {
        session
            .workbook_mut()
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(9, i as u64 + 1)), name));
    }
    session.workbook_mut().sheets[1].visibility = crate::sheets::model::SheetVisibility::Hidden;
    session.workbook_mut().sheets[0].view.tab_selected = true;
    assert!(!session.set_active_sheet(1));
    assert!(session.workbook().sheets[0].view.tab_selected);
}

#[test]
fn undo_depth_can_be_bounded_after_construction() {
    let mut session = WorkbookSession::blank();
    session
        .workbook_mut()
        .sheets
        .push(Sheet::new(SheetId(Id::from_parts(9, 1)), "Sheet1"));
    for n in 0..5 {
        session
            .edit(EditOperation::SetValue {
                sheet: 0,
                at: CellRef::new(n, 0),
                value: CellValue::Number(f64::from(n)),
            })
            .unwrap();
    }
    session.set_undo_depth(Some(3));
    assert_eq!(session.config().undo_depth, Some(3));
    let mut steps = 0;
    while session.can_undo() && steps < 10 {
        session.undo().unwrap();
        steps += 1;
    }
    assert_eq!(steps, 3);
    assert_eq!(value(&session, CellRef::new(1, 0)), CellValue::Number(1.0));
    assert_eq!(value(&session, CellRef::new(2, 0)), CellValue::Empty);
}
