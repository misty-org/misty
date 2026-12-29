use misty_office::sheets;
use serde_json::{json, Value};

use super::{covers_all, says, told_of_all_fields};
use crate::documents::agent_ops::{edit_sheets, Done};
use crate::documents::document_from_text;
use crate::documents::headless_office::reads;

const CSV: &str = "Name,Age,City\nAnn,30,Rome\nBob,25,Oslo\nCid,41,Rome\n";

fn file(csv: &str) -> Vec<u8> {
    document_from_text("a.xlsx", csv).unwrap().unwrap()
}

/// Does something with a file open in the engine.
fn with<T>(file: &[u8], work: impl FnOnce(&str) -> T) -> T {
    let opened = sheets::open(
        Some(file.to_vec()),
        Some("a.xlsx".into()),
        Some("Ann".into()),
    );
    let id = opened.unwrap()["sessionId"].as_str().unwrap().to_owned();
    let out = work(&id);
    sheets::close(id).unwrap();
    out
}

fn run(file: &[u8], ops: &[Value]) -> Result<(Done, Vec<u8>), String> {
    with(file, |id| {
        let done = edit_sheets(id, ops)?;
        Ok((done, sheets::export(id.to_owned(), "xlsx".into()).unwrap()))
    })
}

fn after(file: &[u8], ops: &[Value]) -> Vec<u8> {
    let (done, file) = run(file, ops).unwrap_or_else(|why| panic!("{why}"));
    assert!(done.changed);
    file
}

fn one(op: Value) -> Vec<u8> {
    after(&file(CSV), &[op])
}

fn fails(op: Value, parts: &[&str]) {
    says(run(&file(CSV), &[op]), parts);
}

fn read(file: &[u8], sheet: Option<Value>, range: Option<&str>) -> Value {
    with(file, |id| {
        reads::cells(id, sheet, range.map(str::to_owned)).unwrap()
    })
}

fn cells(file: &[u8]) -> Value {
    read(file, None, None)["cells"].clone()
}

/// The first sheet as the engine shows it, for what the reader leaves out.
fn seen(file: &[u8]) -> Value {
    with(file, |id| sheets::snapshot(id.to_owned()).unwrap())
}

#[test]
fn every_step_works() {
    let examples = [
        json!({ "op": "set_cells", "cells": { "D1": "Next", "D2": "=B2+1" } }),
        json!({ "op": "copy_range", "from": "A1:B2", "to": "H1" }),
        json!({ "op": "replace", "find": "Rome", "replace": "Bari" }),
        json!({ "op": "insert_rows", "at": 1, "count": 2 }),
        json!({ "op": "delete_rows", "at": "A2", "count": 2 }),
        json!({ "op": "insert_cols", "at": "B" }),
        json!({ "op": "delete_cols", "at": 1 }),
        json!({ "op": "sheet_add", "title": "Two" }),
        json!({ "op": "sheet_rename", "tab": "Two", "title": "Three" }),
        json!({ "op": "sheet_duplicate", "tab": "Three" }),
        json!({ "op": "sheet_move", "tab": "Three", "toIndex": 0 }),
        json!({ "op": "sheet_delete", "tab": "Three" }),
        json!({ "op": "format", "tab": "Sheet1", "range": "A1:C1", "style": { "bold": true } }),
        json!({ "op": "merge", "tab": "Sheet1", "range": "F1:G1" }),
        json!({ "op": "freeze", "tab": "Sheet1", "rows": 1 }),
        json!({ "op": "resize", "tab": "Sheet1", "col": "A", "size": 120 }),
        json!({ "op": "sort", "tab": "Sheet1", "range": "A1:D4", "col": "B" }),
        json!({ "op": "filter", "tab": "Sheet1", "range": "A1:D4", "col": 2, "values": ["Bari"] }),
        json!({ "op": "filter", "tab": "Sheet1", "clear": true }),
        json!({ "op": "remove_duplicates", "tab": "Sheet1", "range": "A1:D4" }),
        json!({ "op": "table_create", "tab": "Sheet1", "range": "A1:D4", "name": "People" }),
        json!({ "op": "table_delete", "tab": "Sheet1", "tableId": 1 }),
        json!({ "op": "chart_create", "tab": "Sheet1", "range": "A1:B4", "kind": "bar", "title": "Ages" }),
        json!({ "op": "chart_update", "tab": "Sheet1", "chartId": 1, "title": "Years" }),
        json!({ "op": "chart_delete", "tab": "Sheet1", "chartId": 1 }),
        json!({ "op": "conditional_format", "tab": "Sheet1", "range": "B2:B4", "rule": { "ruleType": "greaterThan", "value1": 30 } }),
        json!({ "op": "data_validation", "tab": "Sheet1", "range": "C2:C4", "validation": { "values": ["Bari", "Oslo"] } }),
        json!({ "op": "named_range", "name": "Ages", "formula": "Sheet1!$B$2:$B$4" }),
        json!({ "op": "comment_set", "tab": "Sheet1", "cell": "B2", "text": "Sure?" }),
        json!({ "op": "clear_range", "tab": "Sheet1", "range": "H1:I2" }),
        json!({ "op": "recalculate" }),
        json!({ "op": "undo" }),
        json!({ "op": "redo" }),
    ];
    after(&file(CSV), &examples);
    covers_all("sheets", &examples);
    told_of_all_fields("sheets", &examples);
}

#[test]
fn values_land_as_what_they_are() {
    let made = one(json!({ "op": "set_cells", "cells": {
        "e1": 7, "E2": 2.5, "E3": true, "E4": "=SUM(E1:E2)", "E5": "plain", "E6": "'007", "E7": "2026-01-05", "A2": null,
    } }));
    let cells = cells(&made);
    assert_eq!(cells["E1"], 7);
    assert_eq!(cells["E2"], 2.5);
    assert_eq!(cells["E3"], true);
    assert_eq!(
        cells["E4"],
        json!({ "value": 9.5, "formula": "=SUM(E1:E2)" })
    );
    assert_eq!(cells["E5"], "plain");
    assert_eq!(cells["E6"], "007");
    assert_eq!(cells["E7"]["shown"], "2026-01-05");
    assert!(cells["E7"]["value"].is_i64());
    assert!(cells.get("A2").is_none());
}

#[test]
fn rows_go_into_a_range() {
    let rows = json!([["x", 1], ["y", "=F1*2"]]);
    for range in ["E1", "E1:F2"] {
        let made = cells(&one(
            json!({ "op": "set_cells", "range": range, "rows": rows }),
        ));
        assert_eq!(
            (&made["E1"], &made["F1"], &made["E2"]),
            (&json!("x"), &json!(1), &json!("y"))
        );
        assert_eq!(made["F2"]["value"], 2);
    }
    fails(
        json!({ "op": "set_cells", "range": "E1:F3", "rows": rows }),
        &["3 rows by 2 columns", "2 by 2"],
    );
    fails(
        json!({ "op": "set_cells", "range": "E1", "rows": [1, 2] }),
        &["list of rows"],
    );
}

#[test]
fn a_wrong_address_or_formula_is_an_error() {
    for address in ["3B", "B0", "", "A1:B2", "ZZZZ1", "A9999999"] {
        fails(
            json!({ "op": "set_cells", "cells": { "A1": 1, address: 5 } }),
            &["ops[0] `set_cells`"],
        );
    }
    fails(
        json!({ "op": "set_cells", "cells": { "A1": "=SUM(" } }),
        &["=SUM(", "formula"],
    );
    fails(
        json!({ "op": "set_cells", "cells": { "A1": [1] } }),
        &["`cells.A1`", "list"],
    );
    fails(json!({ "op": "set_cells", "cells": {} }), &["no cells"]);
    fails(
        json!({ "op": "clear_range", "range": "A:C" }),
        &["`range` is a range like A1:C9"],
    );
    fails(
        json!({ "op": "set_cells", "tab": "Nope", "cells": { "A1": 1 } }),
        &["no sheet `Nope`", "Sheet1"],
    );
    fails(
        json!({ "op": "set_cells", "tab": 4, "cells": { "A1": 1 } }),
        &["no sheet 4"],
    );
}

#[test]
fn ranges_are_cleared_copied_and_searched() {
    let made = cells(&one(json!({ "op": "clear_range", "range": "B2:C3" })));
    assert!(made.get("B2").is_none() && made.get("C3").is_none() && made["C4"] == "Rome");
    fails(
        json!({ "op": "clear_range", "range": "A1:Z99999" }),
        &["2599974 cells"],
    );

    let made = after(
        &file(CSV),
        &[
            json!({ "op": "set_cells", "cells": { "D2": "=B2*2" } }),
            json!({ "op": "sheet_add", "title": "Copy" }),
            json!({ "op": "copy_range", "from": "Sheet1!A1:D2", "to": "Copy!B2" }),
            json!({ "op": "copy_range", "from": "Sheet1!D2", "to": "D3" }),
        ],
    );
    let copy = read(&made, Some(json!("copy")), None)["cells"].clone();
    assert_eq!((&copy["B2"], &copy["C3"]), (&json!("Name"), &json!(30)));
    assert_eq!(copy["E3"], json!({ "value": 60, "formula": "=C3*2" }));
    assert_eq!(
        cells(&made)["D3"],
        json!({ "value": 50, "formula": "=B3*2" })
    );

    let made = cells(&one(
        json!({ "op": "replace", "find": "rome", "replace": "Bari" }),
    ));
    assert_eq!((&made["C2"], &made["C4"]), (&json!("Bari"), &json!("Bari")));
    let made = cells(&one(
        json!({ "op": "replace", "find": "Rome", "replace": "Bari", "all": false }),
    ));
    assert_eq!((&made["C2"], &made["C4"]), (&json!("Bari"), &json!("Rome")));
    fails(
        json!({ "op": "replace", "find": "Paris", "replace": "x" }),
        &["`Paris` isn't on that sheet"],
    );
}

#[test]
fn rows_and_columns_go_in_and_out() {
    let made = cells(&one(json!({ "op": "insert_rows", "at": 1, "count": 2 })));
    assert_eq!((&made["A1"], &made["A4"]), (&json!("Name"), &json!("Ann")));
    let made = cells(&one(json!({ "op": "delete_rows", "at": "A2" })));
    assert_eq!(made["A2"], "Bob");
    let made = cells(&one(json!({ "op": "insert_cols", "at": "B" })));
    assert_eq!((&made["A1"], &made["C1"]), (&json!("Name"), &json!("Age")));
    let made = cells(&one(json!({ "op": "delete_cols", "at": 0, "count": 2 })));
    assert_eq!(made["A1"], "City");
    fails(
        json!({ "op": "insert_rows", "at": "seven" }),
        &["`at` has to be a row"],
    );
    fails(json!({ "op": "insert_rows" }), &["`at` is missing"]);
}

#[test]
fn sheets_are_added_named_moved_and_deleted() {
    let names = |file: &[u8]| -> Vec<String> {
        let sheets = read(file, None, None)["sheets"].clone();
        let sheets = sheets.as_array().unwrap().iter();
        sheets
            .map(|sheet| sheet["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let (done, made) = run(
        &file(CSV),
        &[
            json!({ "op": "add_sheet", "title": "Data" }),
            // The new one is the one that steps without a tab go to.
            json!({ "op": "set_cells", "cells": { "A1": "here" } }),
            json!({ "op": "sheet_duplicate", "tab": "Data" }),
            json!({ "op": "sheet_move", "tab": "Data", "toIndex": 0 }),
            json!({ "op": "sheet_rename", "tab": 1, "title": "People" }),
        ],
    )
    .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        done.made,
        [json!({ "tab": "Data" }), json!({ "tab": "Data (2)" })]
    );
    assert_eq!(names(&made), ["Data", "People", "Data (2)"]);
    assert_eq!(
        read(&made, Some(json!("Data (2)")), None)["cells"]["A1"],
        "here"
    );
    let (done, _) = run(
        &file(CSV),
        &[
            json!({ "op": "sheet_add", "title": "One" }),
            json!({ "op": "sheet_add", "title": "Two" }),
            json!({ "op": "sheet_rename", "tab": "One", "title": "First" }),
            json!({ "op": "sheet_delete", "tab": "Two" }),
        ],
    )
    .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(done.made, [json!({ "tab": "First" })]);
    let ops = [
        json!({ "op": "sheet_delete", "tab": "Data" }),
        json!({ "op": "set_cells", "tab": "People", "cells": { "A1": "Who" } }),
    ];
    let made = after(&made, &ops);
    assert_eq!(names(&made), ["People", "Data (2)"]);
    assert_eq!(cells(&made)["A1"], "Who");

    fails(json!({ "op": "sheet_delete" }), &["`tab` is missing"]);
    fails(
        json!({ "op": "sheet_delete", "tab": 0 }),
        &["at least one sheet"],
    );
    fails(
        json!({ "op": "sheet_add", "title": "sheet1" }),
        &["already a sheet"],
    );
    fails(
        json!({ "op": "sheet_add", "title": "a/b" }),
        &["1 to 31 characters"],
    );
    fails(
        json!({ "op": "sheet_move", "tab": 0, "toIndex": 3 }),
        &["`toIndex` is 0 to 0"],
    );
}

#[test]
fn the_active_sheet_stays_when_one_before_it_goes() {
    let made = after(
        &file(CSV),
        &[
            json!({ "op": "sheet_add", "title": "B" }),
            json!({ "op": "sheet_add", "title": "C" }),
            json!({ "op": "sheet_delete", "tab": "B" }),
            json!({ "op": "set_cells", "cells": { "A1": "in C" } }),
        ],
    );
    assert_eq!(read(&made, Some(json!("C")), None)["cells"]["A1"], "in C");
    assert_eq!(cells(&made)["A1"], "Name");
}

#[test]
fn looks_are_set_and_wrong_ones_refused() {
    let style = json!({ "bold": true, "fontColor": "#ff0000", "fillColor": "00FF00", "fontSize": 14, "align": "center", "numberFormat": "0.00", "border": "all" });
    let made = seen(&one(
        json!({ "op": "format", "range": "B2", "style": style }),
    ));
    let set = &made["cells"]["1:1"];
    assert_eq!(set["display"], "30.00");
    assert_eq!(set["style"]["bold"], true);
    assert_eq!(set["style"]["fontColor"], "#FF0000");
    assert_eq!(set["style"]["fillColor"], "#00FF00");
    assert_eq!(set["style"]["align"], "center");
    assert_eq!(set["style"]["borders"]["top"]["style"], "thin");
    fails(
        json!({ "op": "format", "range": "B2", "style": { "colour": "FF0000" } }),
        &["`style` has no `colour`", "fontColor"],
    );
    fails(
        json!({ "op": "format", "range": "B2", "style": { "fillColor": "green" } }),
        &["`style.fillColor`", "`green`"],
    );
    fails(
        json!({ "op": "format", "range": "B2", "style": { "bold": "yes" } }),
        &["`style.bold` has to be true or false"],
    );
    fails(
        json!({ "op": "format", "range": "B2", "style": { "align": "middle" } }),
        &["`style.align` can't be `middle`"],
    );
    fails(
        json!({ "op": "format", "range": "B2" }),
        &["`style` is missing"],
    );

    let ops = [
        json!({ "op": "merge", "range": "A1:C1" }),
        json!({ "op": "freeze", "rows": 1, "cols": 2 }),
        json!({ "op": "resize", "col": "B", "size": 200 }),
        json!({ "op": "resize", "row": 1, "size": 60 }),
        json!({ "op": "resize", "col": 0, "autoFit": true }),
    ];
    let made = after(&file(CSV), &ops);
    let shown = read(&made, None, None);
    assert_eq!(shown["merged"], json!(["A1:C1"]));
    assert_eq!(shown["frozen"], json!({ "rows": 1, "cols": 2 }));
    let shown = seen(&made);
    assert!(
        !shown["colWidths"]["1"].is_null() && !shown["rowHeights"]["1"].is_null(),
        "{}",
        shown["colWidths"]
    );
    let apart = after(
        &made,
        &[json!({ "op": "merge", "range": "A1:C1", "unmerge": true })],
    );
    assert!(read(&apart, None, None).get("merged").is_none());
    fails(json!({ "op": "resize", "size": 10 }), &["`row` or `col`"]);
    fails(
        json!({ "op": "merge", "range": "A1" }),
        &["more than one cell"],
    );
}

#[test]
fn rows_are_sorted_filtered_and_made_single() {
    let made = cells(&one(
        json!({ "op": "sort", "range": "A1:C4", "col": "B", "ascending": false }),
    ));
    assert_eq!(
        (&made["A1"], &made["A2"], &made["A4"]),
        (&json!("Name"), &json!("Cid"), &json!("Bob"))
    );
    fails(
        json!({ "op": "sort", "range": "A1:B4", "col": "C" }),
        &["`col` has to be a column of `range`"],
    );

    let made = one(json!({ "op": "filter", "range": "A1:C4", "col": "C", "values": ["Rome"] }));
    assert_eq!(seen(&made)["filterHiddenRows"], json!([2]));
    assert_eq!(read(&made, None, None)["filter"], "A1:C4");
    // A second column on the same range keeps the first one's choice.
    let both = after(
        &made,
        &[json!({ "op": "filter", "range": "A1:C4", "col": "A", "values": ["Ann", "Bob"] })],
    );
    assert_eq!(seen(&both)["filterHiddenRows"], json!([2, 3]));
    let clear = after(&both, &[json!({ "op": "filter", "clear": true })]);
    assert_eq!(seen(&clear)["filterHiddenRows"], json!([]));
    assert!(read(&clear, None, None).get("filter").is_none());
    fails(json!({ "op": "filter", "clear": true }), &["no filter"]);
    fails(
        json!({ "op": "filter", "col": "A", "values": ["Ann"] }),
        &["`range` is missing"],
    );

    let twice = file("a,1\nb,2\na,1\nc,3\n");
    let (done, made) = run(
        &twice,
        &[json!({ "op": "remove_duplicates", "range": "A1:B4" })],
    )
    .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(done.made, [json!({ "removed": 1 })]);
    let made = cells(&made);
    assert_eq!((&made["A3"], made.get("A4")), (&json!("c"), None));
}

#[test]
fn tables_and_charts_are_made_changed_and_deleted() {
    let ops = [
        json!({ "op": "table_create", "range": "A1:C4", "name": "People" }),
        json!({ "op": "chart_create", "range": "A1:B4", "kind": "pie", "title": "Ages" }),
    ];
    let (done, made) = run(&file(CSV), &ops).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(done.made, [json!({ "tableId": 1 })]);
    let shown = read(&made, None, None);
    assert_eq!(shown["tables"][0]["name"], "People");
    assert_eq!(shown["tables"][0]["range"], "A1:C4");
    assert_eq!(
        (&shown["charts"][0]["kind"], &shown["charts"][0]["title"]),
        (&json!("pie"), &json!("Ages"))
    );
    let (table, chart) = (
        &shown["tables"][0]["tableId"],
        &shown["charts"][0]["chartId"],
    );
    let made = after(
        &made,
        &[json!({ "op": "chart_update", "chartId": chart, "title": "Years", "kind": "line" })],
    );
    let shown = read(&made, None, None);
    assert_eq!(
        (&shown["charts"][0]["kind"], &shown["charts"][0]["title"]),
        (&json!("line"), &json!("Years"))
    );
    assert_eq!(shown["charts"].as_array().unwrap().len(), 1);
    let chart = &shown["charts"][0]["chartId"];
    says(
        run(&made, &[json!({ "op": "chart_delete", "chartId": 77 })]),
        &["no chart 77", "There are:"],
    );
    says(
        run(&made, &[json!({ "op": "table_create", "range": "B2:D9" })]),
        &["already a table"],
    );
    let gone = after(
        &made,
        &[
            json!({ "op": "chart_delete", "chartId": chart }),
            json!({ "op": "table_delete", "tableId": table }),
        ],
    );
    let shown = read(&gone, None, None);
    assert!(shown.get("charts").is_none() && shown.get("tables").is_none());
    fails(
        json!({ "op": "chart_create", "range": "A1:B4", "kind": "donut" }),
        &["`kind` can't be `donut`", "doughnut"],
    );
    fails(
        json!({ "op": "table_delete", "tableId": 3 }),
        &["no table on that sheet"],
    );
    fails(
        json!({ "op": "table_create", "range": "A1:C4", "name": "My people" }),
        &["no spaces"],
    );
}

#[test]
fn rules_names_and_comments() {
    let ops = [
        json!({ "op": "conditional_format", "range": "B2:B4", "rule": { "ruleType": "between", "value1": 26, "value2": 35, "fill": "FFEE00" } }),
        json!({ "op": "data_validation", "range": "B2:B4", "validation": { "kind": "whole", "operator": "greaterThan", "formula1": 0, "errorText": "No" } }),
        json!({ "op": "data_validation", "range": "C2:C4", "validation": { "values": ["Rome", "Oslo"] } }),
        json!({ "op": "named_range", "name": "Ages", "formula": "=Sheet1!$B$2:$B$4" }),
        json!({ "op": "set_cells", "cells": { "D1": "=SUM(Ages)" } }),
        json!({ "op": "comment_set", "cell": "B2", "text": "Sure?" }),
        json!({ "op": "comment_set", "cell": "B2", "action": "reply", "text": "Yes" }),
        json!({ "op": "comment_set", "cell": "B2", "action": "resolve" }),
    ];
    let made = after(&file(CSV), &ops);
    let engine = seen(&made);
    assert_eq!(engine["conditionalFormats"][0]["ruleType"], "between");
    let kinds: Vec<&str> = engine["validations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["whole", "list"]);
    let shown = read(&made, None, None);
    assert_eq!(shown["cells"]["D1"]["value"], 96);
    assert_eq!(shown["names"][0]["name"], "Ages");
    let comment = &shown["comments"][0];
    assert_eq!(
        (&comment["cell"], &comment["text"]),
        (&json!("B2"), &json!("Sure?"))
    );
    assert_eq!(
        (&comment["resolved"], &comment["replies"][0]["text"]),
        (&json!(true), &json!("Yes"))
    );

    let ops = [
        json!({ "op": "conditional_format", "range": "B1:B9", "clear": true }),
        json!({ "op": "data_validation", "range": "A1:D9", "clear": true }),
        json!({ "op": "comment_set", "cell": "B2", "action": "delete" }),
        json!({ "op": "set_cells", "cells": { "D1": null } }),
        json!({ "op": "named_range", "name": "ages", "remove": true }),
    ];
    let bare = after(&made, &ops);
    let engine = seen(&bare);
    for key in [
        "conditionalFormats",
        "validations",
        "comments",
        "definedNames",
    ] {
        assert_eq!(engine[key], json!([]), "{key}");
    }
    // What a rule on the numbers forbids doesn't get in.
    says(
        run(
            &made,
            &[json!({ "op": "set_cells", "cells": { "B2": -4 } })],
        ),
        &["ops[0] `set_cells`"],
    );

    fails(
        json!({ "op": "conditional_format", "range": "B2", "rule": { "ruleType": "bigger" } }),
        &["`rule.ruleType` can't be `bigger`"],
    );
    fails(
        json!({ "op": "conditional_format", "range": "B2", "rule": { "ruleType": "between", "value1": 1 } }),
        &["`rule.value2` is missing"],
    );
    fails(
        json!({ "op": "data_validation", "range": "B2", "validation": { "kind": "whole", "formula1": 1 } }),
        &["`validation.formula2` is missing"],
    );
    fails(
        json!({ "op": "comment_set", "cell": "A1", "action": "delete" }),
        &["no comment on that cell"],
    );
    fails(
        json!({ "op": "comment_set", "cell": "A1:B2", "text": "x" }),
        &["one cell"],
    );
    fails(
        json!({ "op": "named_range", "name": "Nobody", "remove": true }),
        &["no name `Nobody`"],
    );
}

#[test]
fn undo_takes_back_a_step_of_the_same_call() {
    let set = |value: i64| json!({ "op": "set_cells", "cells": { "A1": value } });
    let made = after(&file(CSV), &[set(1), set(2), json!({ "op": "undo" })]);
    assert_eq!(cells(&made)["A1"], 1);
    let made = after(
        &file(CSV),
        &[set(1), json!({ "op": "undo" }), json!({ "op": "redo" })],
    );
    assert_eq!(cells(&made)["A1"], 1);
    fails(json!({ "op": "undo" }), &["nothing to undo"]);
}

#[test]
fn the_engines_own_form_still_works() {
    let ops = [
        json!({ "action": "setCell", "payload": { "cell": "B2", "input": "99" } }),
        json!({ "op": "set_cells", "cells": { "B3": 5 } }),
    ];
    let made = cells(&after(&file(CSV), &ops));
    assert_eq!((&made["B2"], &made["B3"]), (&json!(99), &json!(5)));
    fails(json!({ "action": "fly", "payload": {} }), &["ops[0] `fly`"]);
}

#[test]
fn a_big_sheet_is_read_in_parts() {
    let rows: Vec<String> = (0..300).map(|row| format!("{row},b,c")).collect();
    let big = file(&rows.join("\n"));
    let first = read(&big, None, None);
    assert_eq!(first["range"], "A1:C166");
    assert_eq!(first["cells"].as_object().unwrap().len(), 498);
    assert!(first["note"].as_str().unwrap().contains("A167:C300"));
    let rest = read(&big, None, Some("A167:C300"));
    assert_eq!(rest["cells"].as_object().unwrap().len(), 402);
    assert!(rest.get("note").is_none());
    assert_eq!(
        read(&big, None, Some("Sheet1!A2"))["cells"],
        json!({ "A2": 1 })
    );
    // Even one row can be too much.
    let wide = file(&vec!["x"; 700].join(","));
    let first = read(&wide, None, None);
    assert_eq!(first["cells"].as_object().unwrap().len(), 500);
    assert!(
        first["note"].as_str().unwrap().contains("SG1:ZX1"),
        "{}",
        first["note"]
    );
    let empty = read(&file(""), None, None);
    assert_eq!((&empty["cells"], &empty["range"]), (&json!({}), &json!("")));
}

#[test]
fn long_cells_are_cut_too() {
    let row = vec!["word ".repeat(400); 2].join(",");
    let long = file(&vec![row; 200].join("\n"));
    let read = read(&long, None, Some("A1:B200"));
    assert!(read.to_string().len() < 200_000);
    assert!(read["note"].is_string());
}
