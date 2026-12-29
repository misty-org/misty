use misty_office::slides;
use serde_json::{json, Value};

use super::{covers_all, says, told_of_all_fields, PNG};
use crate::documents::agent_ops::{edit_slides, Done};
use crate::documents::document_from_text;
use crate::documents::headless_office::reads;

const TEXT: &str = "# Plan\nFor 2027\n\n## Goals\n- One\n- Two\n\n## End\n- Bye\n";

fn file() -> Vec<u8> {
    document_from_text("a.pptx", TEXT).unwrap().unwrap()
}

fn with<T>(file: &[u8], work: impl FnOnce(&str) -> T) -> T {
    let opened = slides::open(Some(file.to_vec()), Some("Ann".into()), None).unwrap();
    let id = opened["sessionId"].as_str().unwrap().to_owned();
    let out = work(&id);
    slides::close(id).unwrap();
    out
}

fn run(file: &[u8], ops: &[Value]) -> Result<(Done, Vec<u8>), String> {
    with(file, |id| {
        let (done, file) = edit_slides(id, ops)?;
        Ok((done, file.expect("nothing changed")))
    })
}

/// The deck after these steps, saved and read again.
fn after(ops: &[Value]) -> (Vec<Value>, Vec<Value>, Vec<u8>) {
    let (done, file) = run(&file(), ops).unwrap_or_else(|why| panic!("{why}"));
    assert!(done.changed);
    (deck(&file), done.made, file)
}

fn deck(file: &[u8]) -> Vec<Value> {
    let read = with(file, |id| reads::deck(id, None).unwrap());
    read["slides"].as_array().unwrap().clone()
}

fn fails(op: Value, parts: &[&str]) {
    says(run(&file(), &[op]), parts);
}

/// The shape a step made.
fn shape<'a>(slides: &'a [Value], made: &Value) -> &'a Value {
    let slide = &slides[made["slide"].as_u64().unwrap() as usize];
    let shapes = slide["shapes"].as_array().unwrap();
    shapes
        .iter()
        .find(|shape| shape["shapeId"] == made["shapeId"])
        .unwrap()
}

fn titles(slides: &[Value]) -> Vec<&str> {
    let title = |slide: &'_ Value| {
        slide["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .position(|s| s["is"] == "title")
    };
    slides
        .iter()
        .map(|slide| title(slide).map_or("", |at| slide["shapes"][at]["text"].as_str().unwrap()))
        .collect()
}

fn xml(file: &[u8], part: &str) -> String {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut out = String::new();
    zip.by_name(part).unwrap().read_to_string(&mut out).unwrap();
    out
}

/// Every slide's XML, one behind the other.
fn all_xml(file: &[u8]) -> String {
    let names: Vec<String> = zip::ZipArchive::new(std::io::Cursor::new(file))
        .unwrap()
        .file_names()
        .filter(|name| name.starts_with("ppt/slides/slide"))
        .map(str::to_owned)
        .collect();
    names.iter().map(|name| xml(file, name)).collect()
}

#[test]
fn every_step_works() {
    let examples = [
        json!({ "op": "slide_add", "layout": "Title and Content", "title": "New", "body": "a\n  b", "notes": "Say it", "at": 1 }),
        json!({ "op": "slide_duplicate", "slide": 1 }),
        json!({ "op": "slide_move", "slide": 2, "to": 0 }),
        json!({ "op": "slide_delete", "slide": 0 }),
        json!({ "op": "slide_layout", "slide": 1, "layout": "Title Only" }),
        json!({ "op": "slide_background", "slide": 1, "color": "DDEEFF" }),
        json!({ "op": "apply_theme", "theme": "Harbour" }),
        json!({ "op": "shape_add", "slide": 1, "kind": "oval", "text": "Hi", "x": 100000, "y": 100000, "width": 900000, "height": 900000 }),
        json!({ "op": "text_set", "text": "Hello" }),
        json!({ "op": "text_format", "font": "Georgia", "size": 20, "color": "112233", "bold": true, "italic": true }),
        json!({ "op": "shape_update", "x": 200000, "rotation": 30, "fill": "FFFFFF", "outline": "000000", "link": "https://a.example", "altText": "A ball" }),
        json!({ "op": "shape_arrange", "action": "flip_h" }),
        json!({ "op": "shape_delete" }),
        json!({ "op": "text_replace", "find": "Bye", "replace": "Ciao" }),
        json!({ "op": "insert_picture", "slide": 1, "base64": PNG }),
        json!({ "op": "chart_insert", "slide": 1, "kind": "line", "title": "Sales", "categories": ["Q1", "Q2"], "series": [{ "name": "A", "values": [1, 2] }] }),
        json!({ "op": "table_insert", "slide": 1, "cells": [["a", "b"]], "rows": 2, "cols": 3 }),
        json!({ "op": "table_edit", "row": 1, "col": 2, "text": "last" }),
        json!({ "op": "set_notes", "slide": 1, "notes": "Slow" }),
        json!({ "op": "set_transition", "slide": 1, "kind": "fade", "durationMs": 400, "allSlides": true }),
        json!({ "op": "comment_manage", "slide": 1, "action": "add", "text": "Good" }),
        json!({ "op": "undo" }),
        json!({ "op": "redo" }),
    ];
    after(&examples);
    covers_all("slides", &examples);
    told_of_all_fields("slides", &examples);
}

#[test]
fn a_slide_is_added_with_its_text() {
    let (slides, made, file) = after(&[json!({
        "op": "slide_add", "title": "Größe", "body": "- Eins ü\n  - Tief\n    - Tiefer\nZwei", "notes": "Langsam",
    })]);
    assert_eq!(made, [json!({ "slide": 3 })]);
    assert_eq!(titles(&slides), ["Plan", "Goals", "End", "Größe"]);
    let new = &slides[3];
    assert_eq!(new["shapes"][1]["text"], "Eins ü\nTief\nTiefer\nZwei");
    assert_eq!(new["notes"], "Langsam");
    let xml = all_xml(&file);
    let level = |level: u32, text: &str| format!("<a:pPr lvl=\"{level}\"/><a:r><a:t>{text}</a:t>");
    assert!(
        xml.contains(&level(1, "Tief")) && xml.contains(&level(2, "Tiefer")),
        "{xml}"
    );

    let (slides, ..) = after(&[json!({ "op": "add_slide", "layout": 4, "at": 0 })]);
    assert_eq!((&slides[0]["layout"], slides.len()), (&json!("Blank"), 4));
    fails(
        json!({ "op": "slide_add", "layout": "Fancy" }),
        &["no `layout` \"Fancy\"", "Title Only"],
    );
    fails(
        json!({ "op": "slide_add", "layout": "Title Only", "body": "x" }),
        &["no place for `body`"],
    );
    fails(json!({ "op": "slide_add", "at": 9 }), &["`at` is 0 to 3"]);
}

#[test]
fn slides_are_copied_moved_and_deleted() {
    let (slides, made, _) = after(&[
        json!({ "op": "slide_duplicate", "slide": 1 }),
        json!({ "op": "slide_move", "to": 0 }),
        // Still the copy, wherever it went.
        json!({ "op": "text_set", "shapeId": "title", "text": "Copy" }),
        json!({ "op": "delete_slide", "slide": 3 }),
    ]);
    assert_eq!(made, [json!({ "slide": 0 })]);
    assert_eq!(titles(&slides), ["Copy", "Plan", "Goals"]);
    fails(
        json!({ "op": "slide_delete", "slide": 7 }),
        &["no slide 7", "There are 3"],
    );
    fails(
        json!({ "op": "slide_move", "slide": 0 }),
        &["`to` is missing"],
    );
}

#[test]
fn a_slides_layout_look_and_notes_are_set() {
    let (slides, _, file) = after(&[
        json!({ "op": "slide_layout", "slide": 2, "layout": 3 }),
        json!({ "op": "slide_background", "slide": 2, "color": "#AABBCC" }),
        json!({ "op": "apply_theme", "theme": 2 }),
        json!({ "op": "set_notes", "slide": 2, "notes": "One\nTwo" }),
        json!({ "op": "set_transition", "slide": 0, "kind": "push", "durationMs": 300, "allSlides": true }),
    ]);
    assert_eq!(
        (&slides[2]["layout"], &slides[2]["notes"]),
        (&json!("Title Only"), &json!("One\nTwo"))
    );
    let xml = all_xml(&file);
    assert!(xml.contains("AABBCC") && xml.contains("<p:push"));
    assert_eq!(xml.matches("<p:transition").count() % 3, 0, "{xml}");
    fails(
        json!({ "op": "apply_theme", "theme": "Nope" }),
        &["no `theme` \"Nope\"", "Harbour"],
    );
    fails(
        json!({ "op": "slide_background", "color": "blue" }),
        &["a color like"],
    );
    fails(
        json!({ "op": "set_transition", "kind": "explode" }),
        &["`kind` can't be `explode`"],
    );
}

#[test]
fn a_shape_is_made_filled_and_changed_without_its_id() {
    let (slides, made, file) = after(&[
        json!({ "op": "slide_add", "layout": "Blank" }),
        json!({ "op": "add_shape", "kind": "RoundRect", "text": "First\nSecond", "x": 914400, "y": 914400, "width": 2743200, "height": 914400 }),
        json!({ "op": "text_format", "size": 24, "font": "Georgia", "color": "FF0000", "bold": true, "italic": true }),
        json!({ "op": "shape_update", "x": 1828800, "rotation": 90, "fill": "00FF00", "outline": "none", "link": "https://a.example", "altText": "Box" }),
        json!({ "op": "shape_arrange", "action": "flip_v" }),
    ]);
    let made = &made[1];
    assert_eq!(made["slide"], 3);
    let shape = shape(&slides, made);
    assert_eq!(shape["text"], "First\nSecond");
    assert_eq!(
        (&shape["x"], &shape["y"]),
        (&json!(1_828_800), &json!(914_400))
    );
    assert_eq!(
        (&shape["width"], &shape["height"], &shape["rotation"]),
        (&json!(2_743_200), &json!(914_400), &json!(90))
    );
    let xml = all_xml(&file);
    for part in [
        "sz=\"2400\"",
        "b=\"1\"",
        "i=\"1\"",
        "Georgia",
        "FF0000",
        "00FF00",
        "descr=\"Box\"",
        "flipV=\"1\"",
        "hlinkClick",
        "prst=\"roundRect\"",
    ] {
        assert!(xml.contains(part), "{part}: {xml}");
    }
    let (slides, made, _) = after(&[
        json!({ "op": "shape_add", "slide": 1, "text": "Bold" }),
        json!({ "op": "text_format", "bold": true }),
        json!({ "op": "text_format", "bold": false }),
        json!({ "op": "shape_add", "kind": "arrow", "x": 0, "y": 0, "width": 914400, "height": 0 }),
    ]);
    assert_eq!(shape_text(&slides, &made[0]), "Bold");
    assert_eq!(made[1]["slide"], 0);

    fails(
        json!({ "op": "shape_add", "kind": "blob" }),
        &["no `kind` `blob`", "textbox", "star5"],
    );
    fails(
        json!({ "op": "shape_add", "x": 1, "y": 1, "width": 4, "height": 2 }),
        &["EMU"],
    );
    fails(
        json!({ "op": "shape_update", "shapeId": 99, "x": 5 }),
        &["no shape 99 on slide 0", "2 ("],
    );
    fails(
        json!({ "op": "shape_update", "shapeId": 2 }),
        &["nothing to change"],
    );
    fails(
        json!({ "op": "shape_update", "x": 2 }),
        &["`shapeId` is missing"],
    );
    fails(
        json!({ "op": "shape_update", "shapeId": 2, "link": "javascript:x" }),
        &["ops[0] `shape_update`"],
    );
}

fn shape_text(slides: &[Value], made: &Value) -> String {
    shape(slides, made)["text"].as_str().unwrap().to_owned()
}

#[test]
fn bold_goes_on_and_off_whatever_it_was() {
    let bold = |on: bool| json!({ "op": "text_format", "shapeId": "body", "slide": 1, "bold": on });
    let (_, _, file) = after(&[bold(true), bold(true)]);
    assert_eq!(all_xml(&file).matches("b=\"1\"").count(), 2);
    let (_, _, file) = after(&[bold(true), bold(false), bold(false)]);
    assert_eq!(all_xml(&file).matches("b=\"1\"").count(), 0);
}

#[test]
fn shapes_are_grouped_and_ungrouped() {
    let two = [
        json!({ "op": "shape_add", "slide": 1, "text": "A" }),
        json!({ "op": "shape_add", "slide": 1, "text": "B" }),
    ];
    let (_, made, file) = after(&two);
    let ids = json!([made[0]["shapeId"], made[1]["shapeId"]]);
    let group = json!({ "op": "shape_arrange", "slide": 1, "shapeIds": ids, "action": "group" });
    says(
        run(
            &self::file(),
            &[&two[..], std::slice::from_ref(&group)].concat(),
        ),
        &["ops[2] `shape_arrange`", "group them in the next"],
    );

    // Something new beside it doesn't get in the way.
    let more = [json!({ "op": "shape_add", "slide": 1, "text": "D" }), group];
    let (done, grouped) = run(&file, &more).unwrap_or_else(|why| panic!("{why}"));
    let slides = deck(&grouped);
    let shapes = slides[1]["shapes"].as_array().unwrap();
    assert_eq!(shape(&slides, &done.made[0])["text"], "D");
    let group = shape(&slides, &done.made[1]);
    assert_eq!(group["kind"], "group");
    let inside: Vec<&Value> = shapes
        .iter()
        .filter(|shape| shape["group"] == group["shapeId"])
        .collect();
    // What is written in a group can still be read, and changed.
    assert_eq!(
        inside
            .iter()
            .map(|shape| shape["text"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["A", "B"]
    );
    let change =
        json!({ "op": "text_set", "slide": 1, "shapeId": inside[1]["shapeId"], "text": "C" });
    let (_, changed) = run(&grouped, &[change]).unwrap_or_else(|why| panic!("{why}"));
    assert!(deck(&changed)[1].to_string().contains("\"text\":\"C\""));

    let apart = json!({ "op": "shape_arrange", "slide": 1, "shapeId": group["shapeId"], "action": "ungroup" });
    let (done, apart) = run(&grouped, &[apart]).unwrap_or_else(|why| panic!("{why}"));
    let slides = deck(&apart);
    let shapes = slides[1]["shapes"].as_array().unwrap();
    assert!(shapes.iter().all(|shape| shape["kind"] != "group"));
    let ids = done.made[0]["shapeIds"].as_array().unwrap();
    let texts: Vec<&Value> = shapes
        .iter()
        .filter(|shape| ids.contains(&shape["shapeId"]))
        .map(|shape| &shape["text"])
        .collect();
    assert_eq!(texts, ["A", "B"]);
    fails(
        json!({ "op": "shape_arrange", "shapeIds": [2], "action": "group" }),
        &["two `shapeIds`"],
    );
}

#[test]
fn shapes_are_ordered_and_deleted() {
    let two = [
        json!({ "op": "shape_add", "slide": 1, "text": "A" }),
        json!({ "op": "shape_add", "slide": 1, "text": "B" }),
    ];
    let then = |op: Value| after(&[&two[..], &[op]].concat());
    // Whatever is where, the IDs in the answer are the ones in the file.
    let (slides, made, _) = then(json!({ "op": "shape_arrange", "action": "back" }));
    assert_eq!(slides[1]["shapes"][0]["text"], "B");
    assert_eq!(
        (shape_text(&slides, &made[0]), shape_text(&slides, &made[1])),
        ("A".into(), "B".into())
    );
    let title =
        json!({ "op": "shape_arrange", "slide": 1, "shapeIds": ["title"], "action": "front" });
    let (slides, made, _) = then(title);
    assert_eq!(slides[1]["shapes"][3]["text"], "Goals");
    assert_eq!(shape_text(&slides, &made[1]), "B");
    let (slides, made, _) =
        then(json!({ "op": "shape_delete", "slide": 1, "shapeIds": ["title", 4] }));
    assert_eq!(slides[1]["shapes"].as_array().unwrap().len(), 2);
    assert_eq!(made.len(), 1);
    assert_eq!(shape_text(&slides, &made[0]), "B");
    fails(
        json!({ "op": "shape_delete", "shapeIds": [2, 50] }),
        &["no shape 50"],
    );
}

#[test]
fn text_is_set_and_replaced() {
    let (slides, _, file) = after(&[
        json!({ "op": "set_text", "slide": 1, "shapeId": "title", "text": "Aims" }),
        json!({ "op": "text_set", "slide": 1, "shapeId": "body", "text": "  deep\n  too" }),
        json!({ "op": "text_set", "slide": 1, "shapeId": "body", "text": "flat\n  down" }),
        json!({ "op": "text_replace", "find": "plan", "replace": "Idea" }),
    ]);
    assert_eq!(titles(&slides), ["Idea", "Aims", "End"]);
    assert_eq!(slides[1]["shapes"][1]["text"], "flat\ndown");
    assert_eq!(all_xml(&file).matches("lvl=\"1\"").count(), 1);
    fails(
        json!({ "op": "text_replace", "find": "zebra", "replace": "" }),
        &["`zebra` isn't in the presentation"],
    );
}

#[test]
fn pictures_tables_and_charts() {
    let (slides, made, _) = after(&[
        json!({ "op": "insert_picture", "slide": 1, "base64": PNG, "width": 1828800 }),
        json!({ "op": "table_insert", "slide": 1, "cells": [["Name", "Age"], ["Ann", 30]] }),
        json!({ "op": "table_edit", "row": 1, "col": 1, "text": "31" }),
        json!({ "op": "chart_insert", "slide": 2, "kind": "pie", "title": "Sales", "categories": ["Q1", "Q2"], "series": [{ "name": "A", "values": [3, 4.5] }] }),
    ]);
    let picture = shape(&slides, &made[0]);
    assert_eq!(
        (&picture["kind"], &picture["width"], &picture["height"]),
        (&json!("picture"), &json!(1_828_800), &json!(914_400))
    );
    assert_eq!(
        shape(&slides, &made[1])["cells"],
        json!([["Name", "Age"], ["Ann", "31"]])
    );
    let (title, chart) = (shape(&slides, &made[2]), shape(&slides, &made[3]));
    assert_eq!(title["text"], "Sales");
    assert_eq!(chart["chart"]["categories"], json!(["Q1", "Q2"]));
    assert_eq!(
        chart["chart"]["series"],
        json!([{ "name": "A", "values": [3.0, 4.5] }])
    );
    assert_eq!(
        chart["y"].as_i64(),
        title["y"]
            .as_i64()
            .zip(title["height"].as_i64())
            .map(|(y, h)| y + h)
    );

    let table = json!({ "op": "table_insert", "rows": 2, "cols": 2 });
    says(
        run(
            &file(),
            &[
                table,
                json!({ "op": "table_edit", "row": 2, "col": 0, "text": "x" }),
            ],
        ),
        &["ops[1]", "2 rows and 2 columns", "None of the steps"],
    );
    fails(
        json!({ "op": "table_edit", "shapeId": "title", "row": 0, "col": 0, "text": "x" }),
        &["isn't a table"],
    );
    fails(
        json!({ "op": "chart_insert", "categories": ["a"], "series": [{ "name": "A", "values": [1, 2] }] }),
        &["`series[0]`", "each of the 1"],
    );
    fails(
        json!({ "op": "chart_insert", "kind": "radar" }),
        &["column, bar, line, pie"],
    );
    fails(
        json!({ "op": "insert_picture", "base64": "aGk=" }),
        &["PNG"],
    );
}

#[test]
fn comments_are_found_without_their_slide() {
    let (slides, made, file) =
        after(&[json!({ "op": "comment_manage", "slide": 2, "text": "Sure?" })]);
    let comment = &slides[2]["comments"][0];
    assert_eq!(
        (&comment["text"], &comment["author"]),
        (&json!("Sure?"), &json!("Ann"))
    );
    assert_eq!(comment["commentId"], made[0]["commentId"]);
    let id = &comment["commentId"];
    let (_, answered) = run(
        &file,
        &[
            json!({ "op": "comment_manage", "action": "reply", "commentId": id, "text": "Yes" }),
            json!({ "op": "comment_manage", "action": "resolve", "commentId": id }),
        ],
    )
    .unwrap_or_else(|why| panic!("{why}"));
    let comment = deck(&answered)[2]["comments"][0].clone();
    assert_eq!(
        (&comment["resolved"], &comment["replies"][0]["text"]),
        (&json!(true), &json!("Yes"))
    );
    let (_, gone) = run(
        &answered,
        &[json!({ "op": "comment_manage", "action": "delete", "commentId": id })],
    )
    .unwrap_or_else(|why| panic!("{why}"));
    assert!(deck(&gone)[2].get("comments").is_none());
    fails(
        json!({ "op": "comment_manage", "action": "resolve", "commentId": "x" }),
        &["no comment `x`"],
    );
}

#[test]
fn undo_takes_back_a_step_of_the_same_call() {
    let (slides, ..) = after(&[
        json!({ "op": "text_set", "slide": 0, "shapeId": "title", "text": "One" }),
        json!({ "op": "slide_background", "slide": 0, "color": "123456" }),
        json!({ "op": "undo" }),
    ]);
    assert_eq!(titles(&slides)[0], "One");
    fails(json!({ "op": "undo" }), &["nothing to undo"]);
}

#[test]
fn the_engines_own_form_still_works() {
    let (slides, made, _) = after(&[
        json!({ "type": "new_slide", "at": 3, "layout": 2 }),
        json!({ "type": "set_notes", "slide": 3, "text": "Raw" }),
        // The words go on from what the engine's own actions made.
        json!({ "op": "text_set", "shapeId": "title", "text": "Mixed" }),
        json!({ "type": "slide_add", "title": "By type" }),
    ]);
    assert_eq!(
        titles(&slides),
        ["Plan", "Goals", "End", "Mixed", "By type"]
    );
    assert_eq!(slides[3]["notes"], "Raw");
    assert_eq!(made.len(), 1);
    fails(json!({ "type": "fly" }), &["ops[0] `fly`", "slide_add"]);
}

#[test]
fn one_slide_can_be_read() {
    let file = file();
    let one = with(&file, |id| reads::deck(id, Some(1)).unwrap());
    assert_eq!(
        (&one["slideCount"], &one["slides"][0]["slide"]),
        (&json!(3), &json!(1))
    );
    assert_eq!(one["slides"].as_array().unwrap().len(), 1);
    assert!(with(&file, |id| reads::deck(id, Some(8)))
        .unwrap_err()
        .contains("no slide 8"));
}

#[test]
fn a_long_presentation_is_cut_at_a_slide_and_says_so() {
    let slide = format!("## Title\n{}\n", "word ".repeat(1_000));
    let long = document_from_text("a.pptx", &slide.repeat(50))
        .unwrap()
        .unwrap();
    let read = with(&long, |id| reads::deck(id, None).unwrap());
    assert!(read.to_string().len() < 200_000);
    assert_eq!(read["slideCount"], 51);
    assert!(read["slides"].as_array().unwrap().len() < 51);
    assert!(read["note"].is_string());
}
