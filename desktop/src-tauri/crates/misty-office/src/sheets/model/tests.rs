use crate::sheets::model::{
    Cell, CellRange, CellRef, CellValue, ChartKind, ChartView, CustomFilter, DataValidation,
    DvKind, DvOperator, FilterOp, FilterRule, Id, IdGenerator, SCHEMA_VERSION, Sheet, SheetId,
    StringId, StringTable, Workbook,
};

fn wb_id() -> Id {
    Id::from_parts(1, 1)
}

#[test]
fn id_is_nonzero_and_hex_roundtrips() {
    assert!(Id::new(0).is_none());
    let id = Id::from_parts(0xABCD, 0x1234);
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, "\"000000000000abcd0000000000001234\"");
    let back: Id = serde_json::from_str(&json).unwrap();
    assert_eq!(id, back);
}

#[test]
fn id_generator_produces_unique_nonzero_ids() {
    let mut generator = IdGenerator::new(7);
    let a = generator.next_id();
    let b = generator.next_id();
    assert_ne!(a, b);
    assert_ne!(a.get(), 0);
}

#[test]
fn empty_workbook_snapshot_is_byte_stable() {
    let wb = Workbook::new(wb_id());
    let first = wb.to_snapshot().unwrap();
    let reopened = Workbook::from_snapshot(&first).unwrap();
    assert_eq!(wb, reopened);
    let second = reopened.to_snapshot().unwrap();
    assert_eq!(
        first, second,
        "snapshot must be byte-identical across a round-trip"
    );
    assert_eq!(
        String::from_utf8(first).unwrap(),
        r#"{"schemaVersion":1,"workbookId":"00000000000000010000000000000001"}"#
    );
}

#[test]
fn populated_workbook_roundtrips_byte_stably() {
    let mut wb = Workbook::new(wb_id());
    let hello = wb.intern_string("hello");
    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1");
    sheet
        .cells
        .set(CellRef::new(0, 0), Cell::value(CellValue::Number(42.0)));
    sheet.cells.set(
        CellRef::new(3, 1),
        Cell::value(CellValue::SharedString(hello)),
    );
    wb.sheets.push(sheet);

    let first = wb.to_snapshot().unwrap();
    let reopened = Workbook::from_snapshot(&first).unwrap();
    assert_eq!(wb, reopened);
    let second = reopened.to_snapshot().unwrap();
    assert_eq!(first, second);
    assert_eq!(reopened.schema_version, SCHEMA_VERSION);
}

#[test]
fn blank_cells_are_not_stored() {
    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
    sheet
        .cells
        .set(CellRef::new(0, 0), Cell::value(CellValue::Number(1.0)));
    assert_eq!(sheet.cells.len(), 1);
    sheet.cells.set(CellRef::new(0, 0), Cell::default());
    assert_eq!(sheet.cells.len(), 0);
    assert!(sheet.cells.is_empty());
}

#[test]
fn cells_iterate_in_row_major_order() {
    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
    sheet
        .cells
        .set(CellRef::new(5, 0), Cell::value(CellValue::Number(1.0)));
    sheet
        .cells
        .set(CellRef::new(0, 9), Cell::value(CellValue::Number(2.0)));
    sheet
        .cells
        .set(CellRef::new(0, 1), Cell::value(CellValue::Number(3.0)));
    let order: Vec<CellRef> = sheet.cells.iter().map(|(r, _)| r).collect();
    assert_eq!(
        order,
        vec![CellRef::new(0, 1), CellRef::new(0, 9), CellRef::new(5, 0)]
    );
}

#[test]
fn strings_intern_dedupe_and_resolve() {
    let mut table = StringTable::new();
    let a = table.intern("hello");
    let b = table.intern("world");
    let a2 = table.intern("hello");
    assert_eq!(a, a2);
    assert_ne!(a, b);
    assert_eq!(table.len(), 2);
    assert_eq!(table.get(a), Some("hello"));
    assert_eq!(table.get(b), Some("world"));
    assert_eq!(table.get(StringId::at(99)), None);
}

#[test]
fn dangling_string_reference_is_rejected() {
    let mut wb = Workbook::new(wb_id());
    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
    sheet.cells.set(
        CellRef::new(0, 0),
        Cell::value(CellValue::SharedString(StringId::at(99))),
    );
    wb.sheets.push(sheet);
    let err = wb.validate().unwrap_err();
    assert_eq!(err.code(), "SHEETS-MDL-0001");
}

#[test]
fn duplicate_sheet_ids_are_rejected() {
    let mut wb = Workbook::new(wb_id());
    let dup = SheetId(Id::from_parts(2, 1));
    wb.sheets.push(Sheet::new(dup, "A"));
    wb.sheets.push(Sheet::new(dup, "B"));
    let err = wb.validate().unwrap_err();
    assert_eq!(err.code(), "SHEETS-MDL-0001");
}

#[test]
fn unknown_snapshot_fields_are_rejected() {
    let bytes = br#"{"schemaVersion":0,"workbookId":"00000000000000010000000000000001","bogus":1}"#;
    assert!(Workbook::from_snapshot(bytes).is_err());
}

fn eq(value: &str) -> CustomFilter {
    CustomFilter {
        op: FilterOp::Equal,
        value: value.into(),
    }
}

#[test]
fn wildcards_cover_the_contains_begins_ends_shapes() {
    assert!(eq("*ap*").matches("Grape", None));
    assert!(eq("Gr*").matches("Grape", None));
    assert!(eq("*pe").matches("Grape", None));
    assert!(!eq("*pe").matches("Grapes", None));
    assert!(eq("Gr?pe").matches("Grape", None));
    assert!(!eq("Gr?pe").matches("Grpe", None));
    assert!(eq("grape").matches("GRAPE", None));
    assert!(eq("*").matches("", None));
}

#[test]
fn wildcard_backtracks_instead_of_committing_to_the_first_guess() {
    assert!(eq("*ab").matches("abab", None));
    assert!(eq("*a*b*c").matches("xaybzc", None));
    assert!(!eq("*a*b*c").matches("xaybz", None));
}

#[test]
fn wildcard_stays_linear_on_a_pathological_pattern() {
    let text = "a".repeat(200);
    assert!(!eq("*a*a*a*a*a*a*a*a*b").matches(&text, None));
}

#[test]
fn ordering_filters_compare_numerically_when_both_sides_are_numbers() {
    let gt = CustomFilter {
        op: FilterOp::GreaterThan,
        value: "9".into(),
    };
    assert!(gt.matches("10", Some(10.0)));
    assert!(!gt.matches("9", Some(9.0)));
    assert!(gt.matches("beta", None));
}

#[test]
fn nan_fails_every_ordering_comparison() {
    for op in [
        FilterOp::GreaterThan,
        FilterOp::GreaterThanOrEqual,
        FilterOp::LessThan,
        FilterOp::LessThanOrEqual,
    ] {
        let f = CustomFilter {
            op,
            value: "1".into(),
        };
        assert!(!f.matches("NaN", Some(f64::NAN)), "{op:?} let NaN through");
    }
}

#[test]
fn two_comparisons_join_with_and_or_or() {
    let between = FilterRule::Custom {
        first: CustomFilter {
            op: FilterOp::GreaterThanOrEqual,
            value: "10".into(),
        },
        second: Some(CustomFilter {
            op: FilterOp::LessThanOrEqual,
            value: "20".into(),
        }),
        and: true,
    };
    assert!(between.matches("15", Some(15.0)));
    assert!(!between.matches("25", Some(25.0)));

    let outside = FilterRule::Custom {
        first: CustomFilter {
            op: FilterOp::LessThan,
            value: "10".into(),
        },
        second: Some(CustomFilter {
            op: FilterOp::GreaterThan,
            value: "20".into(),
        }),
        and: false,
    };
    assert!(outside.matches("25", Some(25.0)));
    assert!(!outside.matches("15", Some(15.0)));
}

#[test]
fn value_lists_match_blanks_through_the_empty_string() {
    let rule = FilterRule::Values(vec!["Apple".into(), String::new()]);
    assert!(rule.matches("Apple", None));
    assert!(rule.matches("apple", None));
    assert!(rule.matches("", None));
    assert!(!rule.matches("Pear", None));
}

#[test]
fn filter_hidden_is_separate_from_hand_hidden_rows() {
    let mut sheet = Sheet::new(SheetId(Id::from_parts(1, 1)), "S");
    sheet.hidden_rows.insert(3);
    sheet.filter_hidden.insert(5);
    assert!(sheet.is_row_hidden(3));
    assert!(sheet.is_row_hidden(5));
    assert!(!sheet.is_row_hidden(4));

    sheet.filter_hidden.clear();
    assert!(sheet.is_row_hidden(3));
    assert!(!sheet.is_row_hidden(5));
}

fn outlined(levels: &[(u32, u8)]) -> Sheet {
    let mut sheet = Sheet::new(SheetId(Id::from_parts(1, 1)), "S");
    for &(row, level) in levels {
        sheet.row_outline_levels.insert(row, level);
    }
    sheet
}

#[test]
fn outline_band_walks_back_to_the_summary_below() {
    let sheet = outlined(&[(1, 1), (2, 1), (3, 1)]);
    assert_eq!(sheet.outline_band(4, false), Some((1, 3)));
    assert!(!(1..=3).contains(&4));
}

#[test]
fn outline_band_walks_forward_when_the_summary_is_above() {
    let mut sheet = outlined(&[(5, 1), (6, 1)]);
    sheet.outline.summary_below = false;
    assert_eq!(sheet.outline_band(4, false), Some((5, 6)));
}

#[test]
fn a_line_with_no_deeper_neighbours_has_no_band() {
    let sheet = outlined(&[(1, 1), (2, 1)]);
    assert_eq!(sheet.outline_band(0, false), None);
    assert_eq!(sheet.outline_band(1, false), None);
}

#[test]
fn nested_groups_resolve_to_their_own_depth() {
    let sheet = outlined(&[(1, 1), (2, 2), (3, 2), (4, 1)]);
    assert_eq!(sheet.outline_band(4, false), Some((2, 3)));
    assert_eq!(sheet.outline_band(5, false), Some((1, 4)));
}

#[test]
fn forward_band_stops_at_the_deepest_recorded_line() {
    let mut sheet = outlined(&[(1, 1), (2, 1)]);
    sheet.outline.summary_below = false;
    assert_eq!(sheet.outline_band(0, false), Some((1, 2)));
}

#[test]
fn column_bands_follow_summary_right() {
    let mut sheet = Sheet::new(SheetId(Id::from_parts(1, 1)), "S");
    for c in 1..=3 {
        sheet.col_outline_levels.insert(c, 1);
    }
    assert_eq!(sheet.outline_band(4, true), Some((1, 3)));
    sheet.outline.summary_right = false;
    assert_eq!(sheet.outline_band(0, true), Some((1, 3)));
}

fn dv(kind: DvKind, op: DvOperator, f1: &str, f2: &str) -> DataValidation {
    DataValidation {
        kind,
        operator: op,
        formula1: f1.into(),
        formula2: f2.into(),
        ..DataValidation::none(CellRange::new(CellRef::new(0, 0), CellRef::new(9, 0)))
    }
}

#[test]
fn whole_number_rules_reject_fractions_and_text() {
    let rule = dv(DvKind::Whole, DvOperator::Between, "1", "10");
    assert_eq!(rule.accepts("5", Some(5.0)), Some(true));
    assert_eq!(rule.accepts("5.5", Some(5.5)), Some(false));
    assert_eq!(rule.accepts("50", Some(50.0)), Some(false));
    assert_eq!(rule.accepts("abc", None), Some(false));
}

#[test]
fn text_length_measures_characters_not_bytes() {
    let rule = dv(DvKind::TextLength, DvOperator::LessThanOrEqual, "3", "");
    assert_eq!(rule.accepts("abc", None), Some(true));
    assert_eq!(rule.accepts("abcd", None), Some(false));
    assert_eq!(
        rule.accepts("héllo".get(..4).unwrap_or("hé"), None),
        Some(true)
    );
}

#[test]
fn blank_follows_allow_blank() {
    let mut rule = dv(DvKind::Decimal, DvOperator::GreaterThan, "0", "");
    assert_eq!(rule.accepts("   ", None), Some(true));
    rule.allow_blank = false;
    assert_eq!(rule.accepts("   ", None), Some(false));
}

#[test]
fn a_custom_rule_is_not_judged_here() {
    let rule = dv(DvKind::Custom, DvOperator::Between, "=A1>0", "");
    assert_eq!(rule.accepts("anything", None), None);
}

#[test]
fn an_unparseable_operand_rejects_nothing() {
    let rule = dv(DvKind::Decimal, DvOperator::GreaterThan, "$B$1", "");
    assert_eq!(rule.accepts("5", Some(5.0)), Some(true));
}

#[test]
fn between_tolerates_reversed_bounds() {
    let rule = dv(DvKind::Decimal, DvOperator::Between, "10", "1");
    assert_eq!(rule.accepts("5", Some(5.0)), Some(true));
}

#[test]
fn chart_ids_are_assigned_in_document_order() {
    let mut sheet = Sheet::new(SheetId(wb_id()), "S");
    for _ in 0..3 {
        sheet.charts.push(ChartView::new(
            CellRange::new(CellRef::new(0, 0), CellRef::new(4, 4)),
            ChartKind::Column,
        ));
    }
    sheet.assign_chart_ids();

    assert_eq!(
        sheet.charts.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![1, 2, 3],
        "the same file always numbers its charts the same way"
    );
}

#[test]
fn assigning_ids_leaves_existing_ones_alone() {
    let mut sheet = Sheet::new(SheetId(wb_id()), "S");
    let range = CellRange::new(CellRef::new(0, 0), CellRef::new(4, 4));
    let mut kept = ChartView::new(range, ChartKind::Column);
    kept.id = 7;
    sheet.charts.push(kept);
    sheet.charts.push(ChartView::new(range, ChartKind::Bar));

    sheet.assign_chart_ids();

    assert_eq!(
        sheet.charts[0].id, 7,
        "an assigned id is identity, not a slot"
    );
    assert_eq!(
        sheet.charts[1].id, 8,
        "the new one clears the high-water mark"
    );
}

#[test]
fn an_id_survives_an_insertion_before_it_but_an_index_does_not() {
    let mut sheet = Sheet::new(SheetId(wb_id()), "S");
    let range = CellRange::new(CellRef::new(0, 0), CellRef::new(4, 4));
    sheet.charts.push(ChartView::new(range, ChartKind::Column));
    sheet.assign_chart_ids();
    let target = sheet.charts[0].id;

    let mut inserted = ChartView::new(range, ChartKind::Pie);
    inserted.id = sheet.next_chart_id();
    sheet.charts.insert(0, inserted);

    assert_ne!(
        sheet.charts[0].id, target,
        "index 0 is now a different chart"
    );
    assert_eq!(
        sheet.charts.iter().position(|c| c.id == target),
        Some(1),
        "the id still finds the original"
    );
}

#[test]
fn a_snapshot_without_chart_ids_round_trips_byte_identically() {
    let json = r#"{"anchor":{"start":{"row":0,"col":0},"end":{"row":4,"col":4}},"kind":"column"}"#;
    let chart: ChartView = serde_json::from_str(json).expect("older snapshot still loads");

    assert_eq!(chart.id, 0, "unassigned, not defaulted to a real id");
    assert_eq!(
        serde_json::to_string(&chart).unwrap(),
        json,
        "and writing it back produces the same bytes"
    );
}

#[test]
fn a_snapshot_without_the_external_flag_round_trips_byte_identically() {
    let json = r#"{"source":"xl/workbook.xml","id":"rId9","relType":"…/externalLink","target":"externalLinks/externalLink1.xml"}"#;
    let rel: crate::sheets::model::RetainedRel =
        serde_json::from_str(json).expect("older snapshot still loads");

    assert!(
        !rel.external,
        "absent means a part path, which is the default"
    );
    assert_eq!(
        serde_json::to_string(&rel).unwrap(),
        json,
        "and writing it back produces the same bytes"
    );

    let external = crate::sheets::model::RetainedRel {
        external: true,
        target: "file:///other.xlsx".into(),
        ..rel
    };
    let bytes = serde_json::to_string(&external).unwrap();
    assert!(bytes.contains(r#""external":true"#), "{bytes}");
    assert_eq!(
        serde_json::from_str::<crate::sheets::model::RetainedRel>(&bytes).unwrap(),
        external
    );
}

#[test]
fn retained_parts_survive_a_model_snapshot() {
    let mut wb = Workbook::new(wb_id());
    wb.retained_parts.push(crate::sheets::model::RetainedPart {
        path: "xl/charts/chart1.xml".into(),
        bytes: b"<c:chartSpace/>".to_vec(),
        content_type: Some("application/vnd.chart+xml".into()),
    });

    let back = Workbook::from_snapshot(&wb.to_snapshot().unwrap()).unwrap();

    assert_eq!(back.retained_parts.len(), 1);
    assert_eq!(back.retained_parts[0].bytes, b"<c:chartSpace/>");
    assert_eq!(
        back.retained_parts[0].content_type.as_deref(),
        Some("application/vnd.chart+xml"),
        "the content-type override too, without which the package is invalid"
    );
}

#[test]
fn a_macro_project_is_found_by_relationship_and_removed_with_its_signature() {
    const VBA: &str = "http://schemas.microsoft.com/office/2006/relationships/vbaProject";
    const SIG: &str = "http://schemas.microsoft.com/office/2006/relationships/vbaProjectSignature";
    const IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

    let mut wb = Workbook::new(wb_id());
    for path in [
        "xl/vbaProject.bin",
        "xl/vbaProjectSignature.bin",
        "xl/media/image1.png",
    ] {
        wb.retained_parts.push(crate::sheets::model::RetainedPart {
            path: path.into(),
            bytes: path.as_bytes().to_vec(),
            content_type: None,
        });
    }
    let rel =
        |source: &str, id: &str, rel_type: &str, target: &str| crate::sheets::model::RetainedRel {
            source: source.into(),
            id: id.into(),
            rel_type: rel_type.into(),
            target: target.into(),
            external: false,
        };
    wb.retained_rels
        .push(rel("xl/workbook.xml", "rId7", VBA, "vbaProject.bin"));
    wb.retained_rels.push(rel(
        "xl/vbaProject.bin",
        "rId1",
        SIG,
        "vbaProjectSignature.bin",
    ));
    wb.retained_rels.push(rel(
        "xl/worksheets/sheet1.xml",
        "rId1",
        IMAGE,
        "../media/image1.png",
    ));

    assert_eq!(
        wb.macro_project().map(|p| p.path.as_str()),
        Some("xl/vbaProject.bin"),
        "the project is the part the vbaProject relationship reaches"
    );

    let taken = wb.remove_macro_project();
    assert_eq!(
        taken.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(),
        ["xl/vbaProject.bin", "xl/vbaProjectSignature.bin"],
        "the signature is reached only through the project and goes with it"
    );
    assert!(wb.macro_project().is_none());
    assert_eq!(
        wb.retained_parts
            .iter()
            .map(|p| p.path.as_str())
            .collect::<Vec<_>>(),
        ["xl/media/image1.png"]
    );
    assert_eq!(
        wb.retained_rels
            .iter()
            .map(|r| r.rel_type.as_str())
            .collect::<Vec<_>>(),
        [IMAGE],
        "and the relationships naming removed parts go too, or the package \
         names parts it does not carry"
    );

    let mut plain = Workbook::new(wb_id());
    plain.retained_rels.push(rel(
        "xl/worksheets/sheet1.xml",
        "rId1",
        IMAGE,
        "../media/image1.png",
    ));
    assert!(plain.remove_macro_project().is_empty());
    assert_eq!(plain.retained_rels.len(), 1);
}

#[test]
fn retained_bytes_cost_about_four_times_their_size_in_a_snapshot() {
    let mut wb = Workbook::new(wb_id());
    wb.retained_parts.push(crate::sheets::model::RetainedPart {
        path: "xl/media/image1.png".into(),
        bytes: vec![0xAB; 1024],
        content_type: Some("image/png".into()),
    });

    let baseline = Workbook::new(wb_id()).to_snapshot().unwrap().len();
    let overhead = wb.to_snapshot().unwrap().len() - baseline;

    assert!(
        (3 * 1024..=5 * 1024).contains(&overhead),
        "expected roughly 4x for 1 KiB of retained bytes, measured {overhead}"
    );
}

#[test]
fn the_grid_bound_agrees_with_the_formula_crate() {
    assert_eq!(
        crate::sheets::model::GRID_MAX_ROW,
        crate::sheets::formula::MAX_ROW
    );
    assert_eq!(
        crate::sheets::model::GRID_MAX_COL,
        crate::sheets::formula::MAX_COL
    );
    assert_eq!(u64::from(crate::sheets::model::GRID_MAX_ROW) + 1, 1 << 20);
    assert_eq!(u64::from(crate::sheets::model::GRID_MAX_COL) + 1, 1 << 14);
}

#[test]
fn an_address_past_the_grid_is_not_in_it() {
    assert!(CellRef::new(0, 0).in_grid());
    assert!(
        CellRef::new(
            crate::sheets::model::GRID_MAX_ROW,
            crate::sheets::model::GRID_MAX_COL
        )
        .in_grid()
    );
    assert!(!CellRef::new(crate::sheets::model::GRID_MAX_ROW + 1, 0).in_grid());
    assert!(!CellRef::new(0, crate::sheets::model::GRID_MAX_COL + 1).in_grid());
    // The shape it arrived in: `ZZZZ4294967295`.
    assert!(!CellRef::new(4_294_967_294, 475_253).in_grid());
    assert!(
        !CellRange::new(CellRef::new(0, 0), CellRef::new(4_294_967_294, 475_253)).in_grid(),
        "one corner outside is a rectangle outside"
    );
}

mod snapshot_limits {
    use crate::sheets::model::{Id, ModelError, Sheet, SheetId, SnapshotLimits, Workbook};

    fn a_workbook() -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1"));
        wb
    }

    #[test]
    fn an_oversized_snapshot_is_refused_before_parsing() {
        let bytes = a_workbook().to_snapshot().expect("serialises");
        let tight = SnapshotLimits {
            max_bytes: (bytes.len() - 1) as u64,
            ..SnapshotLimits::default()
        };

        match Workbook::from_snapshot_with(&bytes, tight) {
            Err(ModelError::SnapshotTooLarge { what, limit, asked }) => {
                assert_eq!(what, "bytes");
                assert_eq!(limit, (bytes.len() - 1) as u64);
                assert_eq!(asked, bytes.len() as u64);
            }
            other => panic!("expected a refusal, got {other:?}"),
        }

        let refused = Workbook::from_snapshot_with(&bytes, tight).unwrap_err();
        assert_eq!(refused.code(), "SHEETS-MDL-0005");
        assert_ne!(refused.code(), "SHEETS-MDL-0004");
    }

    #[test]
    fn an_ordinary_snapshot_is_unaffected() {
        let bytes = a_workbook().to_snapshot().expect("serialises");
        let loaded = Workbook::from_snapshot(&bytes).expect("a small snapshot loads");
        assert_eq!(loaded.sheets.len(), 1);
    }

    #[test]
    fn the_defaults_are_bounded_and_usable() {
        let d = SnapshotLimits::default();
        assert!(d.max_bytes > 0 && d.max_bytes < u64::MAX / 2);
        assert!(d.max_populated_cells >= 1_000_000, "below the T1 target");
        assert_eq!(d.max_populated_cells, 8_000_000);
    }
}

mod formula_arena {
    use crate::sheets::formula::parse;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    #[test]
    fn an_identical_formula_is_stored_once() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let first = wb.store_formula(parse("SUM($A$1:$A$10)").unwrap());
        let second = wb.store_formula(parse("SUM($A$1:$A$10)").unwrap());

        assert_eq!(first, second, "the same expression got two handles");
        assert_eq!(
            wb.formulas.len(),
            1,
            "the arena holds {} ASTs",
            wb.formulas.len()
        );
    }

    #[test]
    fn editing_one_cell_does_not_grow_the_arena_forever() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for i in 0..1_000 {
            let text = if i % 2 == 0 { "A1+1" } else { "A1+2" };
            wb.store_formula(parse(text).unwrap());
        }
        assert_eq!(
            wb.formulas.len(),
            2,
            "a thousand edits between two formulas left {} ASTs",
            wb.formulas.len()
        );
    }

    #[test]
    fn interning_survives_a_snapshot_round_trip() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        for (row, text) in [(0u32, "SUM($A$1:$A$10)"), (1, "A1+1")] {
            let handle = wb.store_formula_at(
                parse(text).unwrap(),
                crate::sheets::formula::stored::Origin::at(row, 3),
            );
            let mut cell = Cell::value(CellValue::Empty);
            cell.formula = Some(handle);
            sheet.cells.set(CellRef::new(row, 3), cell);
        }
        wb.sheets.push(sheet);
        assert_eq!(wb.formulas.len(), 2);

        let bytes = wb.to_snapshot().expect("serialises");
        let mut reloaded = Workbook::from_snapshot(&bytes).expect("loads");
        assert_eq!(reloaded.formulas.len(), 2, "the arena did not survive");

        reloaded.store_formula_at(
            parse("SUM($A$1:$A$10)").unwrap(),
            crate::sheets::formula::stored::Origin::at(0, 3),
        );
        reloaded.store_formula_at(
            parse("A1+1").unwrap(),
            crate::sheets::formula::stored::Origin::at(1, 3),
        );
        assert_eq!(
            reloaded.formulas.len(),
            2,
            "a round trip left {} ASTs — the index was not rebuilt, so storing \
             started appending again",
            reloaded.formulas.len()
        );
    }

    #[test]
    fn a_colliding_fingerprint_does_not_return_the_wrong_formula() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let sum = wb.store_formula(parse("SUM($A$1:$A$10)").unwrap());

        let incoming = parse("A1+1").unwrap();
        wb.plant_collision(incoming.fingerprint(), sum.0);

        let handle = wb.store_formula(incoming.clone());
        assert_ne!(handle, sum, "the planted candidate was returned unchecked");
        assert_eq!(
            wb.formula(handle),
            Some(&incoming),
            "the handle does not resolve to the formula that was stored"
        );
    }

    #[test]
    fn distinct_formulas_keep_distinct_handles() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let a = wb.store_formula(parse("A1+1").unwrap());
        let b = wb.store_formula(parse("A1+2").unwrap());
        let c = wb.store_formula(parse("A2+1").unwrap());

        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_ne!(a, c);
        assert_eq!(wb.formulas.len(), 3);
        assert_eq!(wb.formula(a), Some(&parse("A1+1").unwrap()));
        assert_eq!(wb.formula(c), Some(&parse("A2+1").unwrap()));
    }
}

mod protection_flags {
    use crate::sheets::model::SheetProtection;
    use std::collections::BTreeMap;

    fn with(attrs: &[(&str, &str)]) -> SheetProtection {
        SheetProtection {
            attrs: attrs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<BTreeMap<_, _>>(),
        }
    }

    #[test]
    fn a_silent_file_does_not_grant_the_permission() {
        let protection = with(&[("sheet", "1")]);
        assert!(protection.is_enabled());
        assert!(!protection.permits("formatColumns"));
        assert!(!protection.permits("formatRows"));
    }

    #[test]
    fn zero_is_permission_granted() {
        let protection = with(&[
            ("sheet", "1"),
            ("formatColumns", "0"),
            ("formatRows", "false"),
        ]);
        assert!(protection.permits("formatColumns"));
        assert!(protection.permits("formatRows"));
        assert!(!protection.permits("insertRows"));
    }

    #[test]
    fn one_is_permission_withheld() {
        let protection = with(&[
            ("sheet", "1"),
            ("formatColumns", "1"),
            ("formatRows", "true"),
        ]);
        assert!(!protection.permits("formatColumns"));
        assert!(!protection.permits("formatRows"));
    }
}

#[test]
fn a_snapshot_round_trip_changes_no_number() {
    let mut workbook = Workbook::new(Id::from_parts(1, 1));
    let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "S");

    let mut bits = 0x2545_F491_4F6C_DD1Du64;
    let mut written = Vec::new();
    for row in 0..2_000u32 {
        bits ^= bits << 13;
        bits ^= bits >> 7;
        bits ^= bits << 17;
        let mantissa = 1.0 + f64::from((bits >> 40) as u32) / f64::from(u32::MAX);
        let value = mantissa * 10f64.powi(i32::try_from(bits % 16).unwrap_or(0) - 6)
            / f64::from(u32::try_from(bits % 7 + 1).unwrap_or(1));
        if !value.is_finite() {
            continue;
        }
        sheet
            .cells
            .set(CellRef::new(row, 0), Cell::value(CellValue::Number(value)));
        written.push((row, value));
    }
    sheet.cells.set(
        CellRef::new(9_000, 0),
        Cell::value(CellValue::Number(12.805_579_049_246_651)),
    );
    written.push((9_000, 12.805_579_049_246_651));
    workbook.sheets.push(sheet);

    let bytes = workbook.to_snapshot().expect("write the snapshot");
    let back = Workbook::from_snapshot(&bytes).expect("read it back");

    let mut drifted = Vec::new();
    for (row, want) in &written {
        let got = match back.sheets[0]
            .cells
            .get(CellRef::new(*row, 0))
            .map(|c| &c.value)
        {
            Some(CellValue::Number(n)) => *n,
            other => panic!("row {row} came back as {other:?}"),
        };
        if got.to_bits() != want.to_bits() {
            drifted.push((*row, *want, got));
        }
    }

    assert!(
        drifted.is_empty(),
        "{} of {} numbers changed across a snapshot; first: row {} wrote {:?} ({:#x}) and read \
         {:?} ({:#x})",
        drifted.len(),
        written.len(),
        drifted[0].0,
        drifted[0].1,
        drifted[0].1.to_bits(),
        drifted[0].2,
        drifted[0].2.to_bits(),
    );
}

#[cfg(test)]
mod arena_reclaim {
    use crate::sheets::formula::parse;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    #[test]
    fn a_round_trip_drops_a_formula_no_cell_refers_to() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        let kept = wb.store_formula_at(
            parse("A1+1").unwrap(),
            crate::sheets::formula::stored::Origin::at(4, 0),
        );
        let mut cell = Cell::value(CellValue::Empty);
        cell.formula = Some(kept);
        sheet.cells.set(CellRef::new(4, 0), cell);
        wb.sheets.push(sheet);

        wb.store_formula(parse("SUM(B1:B9)").unwrap());
        assert_eq!(wb.formulas.len(), 2, "one held, one orphaned");

        let bytes = wb.to_snapshot().expect("serialises");
        let reloaded = Workbook::from_snapshot(&bytes).expect("loads");
        assert_eq!(
            reloaded.formulas.len(),
            1,
            "the orphan survived a round trip"
        );
        let handle = reloaded.sheets[0]
            .cells
            .get(CellRef::new(4, 0))
            .unwrap()
            .formula
            .unwrap();
        assert_eq!(
            crate::sheets::formula::print_at(
                reloaded.formula(handle).unwrap(),
                crate::sheets::formula::stored::Origin::at(4, 0)
            ),
            "A1+1"
        );
    }
}

#[cfg(test)]
mod snapshot_format_frozen {
    use crate::sheets::formula::parse;
    use crate::sheets::formula::stored::Origin;
    use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    #[test]
    fn a_filled_column_serialises_as_the_absolute_formulas_it_always_did() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
        for row in 0..3u32 {
            let handle = wb.store_formula_at(
                parse(&format!("A{}*2", row + 1)).unwrap(),
                Origin::at(row, 1),
            );
            let mut cell = Cell::value(CellValue::Empty);
            cell.formula = Some(handle);
            sheet.cells.set(CellRef::new(row, 1), cell);
        }
        wb.sheets.push(sheet);

        assert_eq!(wb.formulas.len(), 1, "the column shares a tree");

        let json = String::from_utf8(wb.to_snapshot().unwrap()).unwrap();
        for row in 0..3u32 {
            let expected = format!(r#"{{"reference":{{"col":0,"row":{row}}}}}"#);
            assert!(
                json.contains(&expected),
                "the snapshot no longer carries `A{}` as an absolute address: \
                 the format moved, and a node on another build cannot read it",
                row + 1
            );
        }
        assert!(
            !json.contains(r#""row":-"#),
            "an offset reached the snapshot: {json}"
        );

        let back = Workbook::from_snapshot(json.as_bytes()).unwrap();
        assert_eq!(back.formulas.len(), 1, "sharing was lost on the way back");
        for row in 0..3u32 {
            let handle = back.sheets[0]
                .cells
                .get(CellRef::new(row, 1))
                .unwrap()
                .formula
                .unwrap();
            assert_eq!(
                crate::sheets::formula::print_at(back.formula(handle).unwrap(), Origin::at(row, 1)),
                format!("A{}*2", row + 1)
            );
        }
    }
}

#[test]
fn inclusive_and_negated_cf_rules_decide_their_boundaries() {
    use crate::sheets::model::CfRule;

    assert!(CfRule::GreaterThanOrEqual(100.0).matches_number(100.0));
    assert!(CfRule::GreaterThanOrEqual(100.0).matches_number(100.5));
    assert!(!CfRule::GreaterThanOrEqual(100.0).matches_number(99.5));

    assert!(CfRule::LessThanOrEqual(3.0).matches_number(3.0));
    assert!(CfRule::LessThanOrEqual(3.0).matches_number(2.0));
    assert!(!CfRule::LessThanOrEqual(3.0).matches_number(3.5));

    assert!(CfRule::NotEqualTo(7.0).matches_number(7.5));
    assert!(!CfRule::NotEqualTo(7.0).matches_number(7.0));

    for n in [1.0, 1.999, 10.001, 11.0] {
        assert!(CfRule::NotBetween(2.0, 10.0).matches_number(n), "{n}");
        assert!(!CfRule::Between(2.0, 10.0).matches_number(n), "{n}");
    }
    for n in [2.0, 5.0, 10.0] {
        assert!(!CfRule::NotBetween(2.0, 10.0).matches_number(n), "{n}");
        assert!(CfRule::Between(2.0, 10.0).matches_number(n), "{n}");
    }
}

mod string_provenance {
    use crate::sheets::model::{Id, StringTable, Workbook};

    #[test]
    fn a_new_table_has_preserved_nothing() {
        let mut table = StringTable::new();
        table.intern("typed here");
        assert_eq!(
            table.preserved_len(),
            0,
            "a string this session interned was counted as the document's"
        );
    }

    #[test]
    fn preserve_all_marks_what_is_there_and_nothing_after_it() {
        let mut table = StringTable::new();
        table.intern("from the file");
        table.preserve_all();
        table.intern("typed here");
        assert_eq!(table.preserved_len(), 1);
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn the_watermark_survives_a_snapshot_round_trip() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.strings.intern("from the file");
        wb.strings.preserve_all();
        wb.strings.intern("typed here");

        let bytes = wb.to_snapshot().expect("serialises");
        let back = Workbook::from_snapshot(&bytes).expect("loads");
        assert_eq!(
            back.strings.preserved_len(),
            1,
            "the round trip re-labelled this session's string as the document's"
        );
    }

    #[test]
    fn an_older_snapshot_reads_as_entirely_preserved() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.strings.intern("a");
        wb.strings.intern("b");
        wb.strings.preserve_all();

        let json = String::from_utf8(wb.to_snapshot().expect("serialises")).unwrap();
        assert!(
            !json.contains("preserved"),
            "a wholly preserved table should not have written the field at all: {json}"
        );

        let back = Workbook::from_snapshot(json.as_bytes()).expect("loads");
        assert_eq!(back.strings.len(), 2);
        assert_eq!(
            back.strings.preserved_len(),
            2,
            "a snapshot with no watermark must not be read as having none"
        );
    }

    #[test]
    fn a_watermark_past_the_end_is_clamped() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.strings.intern("a");
        wb.strings.intern("b");
        wb.strings.preserve_all();
        wb.strings.intern("c");

        let json = String::from_utf8(wb.to_snapshot().expect("serialises")).unwrap();
        assert!(json.contains(r#""preserved":2"#), "{json}");
        let tampered = json.replace(r#""preserved":2"#, r#""preserved":99"#);

        let back = Workbook::from_snapshot(tampered.as_bytes()).expect("loads");
        assert_eq!(back.strings.preserved_len(), 3);
    }
}

#[test]
fn a_defined_name_field_an_older_reader_does_not_know_is_refused_not_dropped() {
    use crate::sheets::formula::parse;

    let mut wb = Workbook::new(wb_id());
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
    wb.defined_names.push(crate::sheets::model::DefinedName {
        name: "Rate".to_owned(),
        sheet: None,
        formula: parse("S!$A$1").unwrap(),
        comment: Some("VAT".to_owned()),
        attributes: Default::default(),
    });
    let json = String::from_utf8(wb.to_snapshot().unwrap()).unwrap();

    let back = Workbook::from_snapshot(json.as_bytes()).expect("loads");
    assert_eq!(back.defined_names, wb.defined_names);

    let newer = json.replace(r#""comment":"VAT""#, r#""comment":"VAT","fromTheFuture":1"#);
    assert_ne!(newer, json, "the substitution found nothing to do");
    let refused = Workbook::from_snapshot(newer.as_bytes())
        .expect_err("a defined-name field this reader does not know was dropped, not refused");
    assert!(refused.to_string().contains("fromTheFuture"), "{refused}");

    wb.defined_names[0].comment = None;
    let older = wb.to_snapshot().unwrap();
    assert!(!String::from_utf8_lossy(&older).contains("comment"));
    let reread = Workbook::from_snapshot(&older)
        .unwrap()
        .to_snapshot()
        .unwrap();
    assert_eq!(reread, older);
}

#[test]
fn macros_are_additive_in_the_snapshot() {
    let mut wb = Workbook::new(wb_id());
    wb.sheets
        .push(Sheet::new(SheetId(Id::from_parts(1, 2)), "S"));
    let before = String::from_utf8(wb.to_snapshot().unwrap()).unwrap();
    assert_eq!(
        before,
        r#"{"schemaVersion":1,"workbookId":"00000000000000010000000000000001","sheets":[{"id":"00000000000000010000000000000002","name":"S"}]}"#,
        "a workbook without macros must serialize to the bytes it always did"
    );

    wb.macros.macros.push(crate::sheets::model::Macro {
        guid: "g1".into(),
        name: "Fill".into(),
        source: "Api.GetActiveSheet().GetRange(\"A1\").SetValue(1);".into(),
        autostart: true,
    });
    let bytes = wb.to_snapshot().unwrap();
    let back = Workbook::from_snapshot(&bytes).unwrap();
    assert_eq!(back.macros, wb.macros, "macros survive a snapshot");

    wb.macros.macros.push(wb.macros.macros[0].clone());
    let twins = wb.to_snapshot().unwrap();
    assert!(
        Workbook::from_snapshot(&twins).is_err(),
        "a repeated guid is refused"
    );
}
