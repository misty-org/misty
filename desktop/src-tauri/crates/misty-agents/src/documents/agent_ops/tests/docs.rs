use serde_json::{json, Value};

use super::{covers_all, says, told_of_all_fields, PNG};
use crate::documents::agent_ops::edit_docs;
use crate::documents::document_from_text;
use crate::documents::headless_office::reads;

pub(super) fn file(markdown: &str) -> Vec<u8> {
    document_from_text("a.docx", markdown).unwrap().unwrap()
}

fn read(file: &[u8]) -> Value {
    reads::document(file, None).unwrap()
}

fn text(file: &[u8]) -> String {
    read(file)["text"].as_str().unwrap().to_owned()
}

/// The steps in one call, and the saved file.
fn after(file: &[u8], ops: &[Value]) -> Vec<u8> {
    let (done, file) = edit_docs(file, Some("Ann"), ops).unwrap_or_else(|why| panic!("{why}"));
    assert!(done.changed);
    file.unwrap()
}

fn one(markdown: &str, op: Value) -> Vec<u8> {
    after(&file(markdown), &[op])
}

fn fails(markdown: &str, op: Value, parts: &[&str]) {
    says(edit_docs(&file(markdown), Some("Ann"), &[op]), parts);
}

/// The document as its XML, for what the reader doesn't show.
fn xml(file: &[u8], part: &str) -> String {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let mut out = String::new();
    zip.by_name(part).unwrap().read_to_string(&mut out).unwrap();
    out
}

fn body(file: &[u8]) -> String {
    xml(file, "word/document.xml")
}

const TEXT: &str = "# Plan\n\nThe first part.\n\nThe second part, by Bob.\n\n## End\n\nBye.";

#[test]
fn every_step_works() {
    let examples = [
        json!({ "op": "insert", "text": "- new", "after": "first part" }),
        json!({ "op": "replace", "find": "Bob", "replace": "Eve" }),
        json!({ "op": "suggest", "find": "first", "replace": "main" }),
        json!({ "op": "revision_decide", "accept": true }),
        json!({ "op": "comment_add", "text": "Why?", "find": "second" }),
        json!({ "op": "format", "find": "second", "bold": true }),
        json!({ "op": "table_insert", "cells": [["a", "b"], ["c", "d"]], "after": "Bye." }),
        json!({ "op": "table_edit", "action": "set_cell", "row": 1, "col": 1, "text": "D" }),
        json!({ "op": "insert_break", "kind": "page", "before": "End" }),
        json!({ "op": "insert_hyperlink", "find": "Bye", "url": "https://misty.example" }),
        json!({ "op": "insert_toc", "after": "Plan" }),
        json!({ "op": "insert_note", "text": "A note", "after": "second" }),
        json!({ "op": "insert_image", "base64": PNG, "width": 40, "alt": "Two dots" }),
        json!({ "op": "insert_textbox", "text": "Aside", "after": "Bye" }),
        json!({ "op": "page_setup", "orientation": "landscape", "margins": { "top": 0.5 }, "pageColor": "FFFFEE" }),
        json!({ "op": "set_header_footer", "kind": "footer", "text": "Draft" }),
        json!({ "op": "undo" }),
        json!({ "op": "redo" }),
    ];
    let edited = after(&file(TEXT), &examples);
    let id = read(&edited)["comments"][0]["commentId"].clone();
    let last = [
        json!({ "op": "comment_reply", "commentId": id, "text": "Because." }),
        json!({ "op": "comment_resolve", "commentId": id }),
        json!({ "op": "comment_delete", "commentId": id }),
    ];
    after(&edited, &last);
    let all = [&examples[..], &last[..]].concat();
    covers_all("docs", &all);
    told_of_all_fields("docs", &all);
}

#[test]
fn insert_puts_markdown_where_the_words_say() {
    let new = "### New\n\nSome **bold** and [a link](https://a.example).\n\n- one\n- two\n\n1. first\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
    let made = text(&one(
        TEXT,
        json!({ "op": "insert", "text": new, "after": "first part" }),
    ));
    assert!(made.contains("The first part.\n\n### New\n\nSome **bold** and [a link](https://a.example).\n\n- one\n- two\n"), "{made}");
    assert!(made.contains("| 1 | 2 |"), "{made}");
    let made = text(&one(
        TEXT,
        json!({ "op": "insert", "text": "New", "before": "the SECOND part" }),
    ));
    assert!(made.contains("first part.\n\nNew\n\nThe second"), "{made}");
    let made = text(&one(TEXT, json!({ "op": "insert", "text": "New" })));
    assert!(made.ends_with("Bye.\n\nNew\n"), "{made}");
    let made = text(&one(
        TEXT,
        json!({ "op": "insert", "text": " really", "after": "second", "inline": true }),
    ));
    assert!(made.contains("The second really part"), "{made}");
}

#[test]
fn insert_takes_a_node_id_from_the_reader() {
    let file = file(TEXT);
    let end = read(&file)["outline"][1].clone();
    assert_eq!(end["text"], "End");
    let made = text(&after(
        &file,
        &[json!({ "op": "insert", "text": "Before it", "at": end["node"] })],
    ));
    assert!(made.contains("Bob.\n\nBefore it\n\n## End"), "{made}");
    let made = text(&after(
        &file,
        &[json!({ "op": "insert", "text": "Behind it", "after": end["node"] })],
    ));
    assert!(made.contains("## End\n\nBehind it\n\nBye."), "{made}");
}

#[test]
fn insert_fills_an_empty_document_without_leaving_a_line() {
    let made = one("", json!({ "op": "insert", "text": "# Title\n\nText" }));
    assert_eq!(read(&made)["paragraphs"], 2);
    assert_eq!(text(&made), "# Title\n\nText\n");
    // A second one in the same call goes behind the first.
    let made = after(
        &file(""),
        &[
            json!({ "op": "insert", "text": "One" }),
            json!({ "op": "insert", "text": "Two" }),
        ],
    );
    assert_eq!(text(&made), "One\n\nTwo\n");
}

#[test]
fn insert_works_in_a_cell_and_a_header() {
    let made = one(
        "| Alpha | Beta |\n| --- | --- |\n| Gamma | Delta |",
        json!({ "op": "insert", "text": "- more\n- and more", "after": "Gamma" }),
    );
    assert!(body(&made).contains("and more"));
    let paragraphs = read(&made)["paragraphs"].as_u64().unwrap();
    assert!(paragraphs >= 6, "{paragraphs}");
    let made = after(
        &file("Hi"),
        &[
            json!({ "op": "set_header_footer", "text": "Top line" }),
            json!({ "op": "insert", "text": "Under it", "after": "Top line" }),
        ],
    );
    let lines: Vec<Value> = read(&made)["elsewhere"].as_array().unwrap().clone();
    let texts: Vec<&str> = lines
        .iter()
        .map(|line| line["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Top line", "Under it"]);
}

#[test]
fn a_place_has_to_be_there_once() {
    fails(
        TEXT,
        json!({ "op": "insert", "text": "x", "after": "nowhere" }),
        &["`after` isn't in the document", "nowhere"],
    );
    fails(
        TEXT,
        json!({ "op": "insert", "text": "x", "after": "part" }),
        &["in the document 2 times"],
    );
    fails(
        TEXT,
        json!({ "op": "insert", "text": "x", "at": "abc" }),
        &["no paragraph `abc`"],
    );
    fails(
        TEXT,
        json!({ "op": "insert", "text": "x", "after": "first", "before": "second" }),
        &["Only one of"],
    );
    fails(
        TEXT,
        json!({ "op": "insert", "text": "a\nb", "after": "first", "inline": true }),
        &["one line"],
    );
}

#[test]
fn replace_changes_every_match_or_the_first() {
    let made = text(&one(
        TEXT,
        json!({ "op": "replace", "find": "part", "replace": "bit" }),
    ));
    assert!(
        made.contains("first bit") && made.contains("second bit"),
        "{made}"
    );
    let made = text(&one(
        TEXT,
        json!({ "op": "replace", "find": "part", "replace": "bit", "all": false }),
    ));
    assert!(
        made.contains("first bit") && made.contains("second part"),
        "{made}"
    );
    let made = text(&one(
        TEXT,
        json!({ "op": "replace", "find": ", by Bob", "replace": "" }),
    ));
    assert!(made.contains("The second part."), "{made}");
    let made = text(&one(
        TEXT,
        json!({ "op": "replace", "find": "Bye.", "replace": "Bye.\nSee you." }),
    ));
    assert!(made.contains("Bye.\n\nSee you."), "{made}");
    // As the reader shows it, with its marks.
    let made = text(&one(
        "It is **very** good",
        json!({ "op": "replace", "find": "is **very** good", "replace": "was **so** bad" }),
    ));
    assert!(
        made.contains("was")
            && made.contains("so")
            && made.contains("bad")
            && !made.contains("good"),
        "{made}"
    );
    fails(
        TEXT,
        json!({ "op": "replace", "find": "zebra", "replace": "x" }),
        &["ops[0] `replace`", "zebra"],
    );
    fails(
        TEXT,
        json!({ "op": "replace", "find": "Bye" }),
        &["`replace` is missing"],
    );
}

#[test]
fn a_suggestion_can_be_accepted_or_not() {
    let suggested = one(
        TEXT,
        json!({ "op": "suggest", "find": "Bob", "replace": "Eve" }),
    );
    let revisions = read(&suggested)["revisions"].clone();
    let kinds: Vec<&str> = revisions
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"insertion") && kinds.contains(&"deletion"),
        "{revisions}"
    );
    assert_eq!(revisions[0]["author"], "Ann");
    let yes = after(
        &suggested,
        &[json!({ "op": "revision_decide", "accept": true })],
    );
    assert!(text(&yes).contains("by Eve."));
    assert_eq!(read(&yes)["revisions"], json!([]));
    let no = after(
        &suggested,
        &[json!({ "op": "revision_decide", "accept": false })],
    );
    assert!(text(&no).contains("by Bob."));
    let first = &revisions[0]["revisionId"];
    let some = after(
        &suggested,
        &[json!({ "op": "revision_decide", "accept": true, "revisionId": first })],
    );
    assert!(read(&some)["revisions"].as_array().unwrap().len() < kinds.len());
    let gone = one(
        TEXT,
        json!({ "op": "suggest", "find": ", by Bob", "replace": "" }),
    );
    assert_eq!(read(&gone)["revisions"][0]["kind"], "deletion");
    fails(
        TEXT,
        json!({ "op": "revision_decide", "accept": true }),
        &["no tracked changes"],
    );
    fails(
        TEXT,
        json!({ "op": "suggest", "find": "part", "replace": "x" }),
        &["2 times"],
    );
}

#[test]
fn comments_are_added_answered_resolved_and_deleted() {
    let made = one(
        TEXT,
        json!({ "op": "comment", "body": "Which one?", "find": "second part" }),
    );
    let comment = read(&made)["comments"][0].clone();
    assert_eq!(
        (&comment["text"], &comment["author"]),
        (&json!("Which one?"), &json!("Ann"))
    );
    assert!(comment["date"].is_string());
    let id = &comment["commentId"];
    let answered = after(
        &made,
        &[
            json!({ "op": "comment_reply", "commentId": id, "text": "This one" }),
            json!({ "op": "comment_resolve", "commentId": id }),
        ],
    );
    let comments = read(&answered)["comments"].clone();
    assert_eq!(comments[0]["resolved"], true);
    assert_eq!(comments[1]["text"], "This one");
    assert_eq!(comments[1]["replyTo"], comments[0]["commentId"]);
    let open = after(
        &answered,
        &[
            json!({ "op": "comment_resolve", "commentId": comments[0]["commentId"], "resolved": false }),
        ],
    );
    assert!(read(&open)["comments"][0].get("resolved").is_none());
    let gone = after(
        &answered,
        &[json!({ "op": "comment_delete", "commentId": comments[0]["commentId"] })],
    );
    assert_eq!(read(&gone)["comments"], json!([]));
    // Without a place it is on the last paragraph.
    let made = one(TEXT, json!({ "op": "comment_add", "text": "Fine" }));
    assert_eq!(read(&made)["comments"].as_array().unwrap().len(), 1);
    fails(
        TEXT,
        json!({ "op": "comment_delete", "commentId": "7" }),
        &["no `commentId` `7`"],
    );
}

#[test]
fn format_sets_what_it_says() {
    let made = one(
        TEXT,
        json!({ "op": "format", "find": "second", "font": "Georgia", "size": 18, "color": "#1F4E79", "highlight": "yellow", "bold": true, "italic": true, "underline": true, "strike": true }),
    );
    let xml = body(&made);
    for part in [
        "Georgia",
        "w:val=\"36\"",
        "1F4E79",
        "yellow",
        "<w:b/>",
        "<w:i/>",
        "<w:u",
        "<w:strike/>",
    ] {
        assert!(xml.contains(part), "{part}: {xml}");
    }
    let plain = body(&after(
        &made,
        &[json!({ "op": "format", "find": "second", "clear": true })],
    ));
    assert!(!plain.contains("Georgia"));

    let made = one(
        TEXT,
        json!({ "op": "format", "find": "Bye", "style": "Heading 2", "alignment": "center", "lineSpacing": 1.5 }),
    );
    assert_eq!(read(&made)["outline"][2]["text"], "Bye.");
    let xml = body(&made);
    assert!(
        xml.contains("w:jc w:val=\"center\"") && xml.contains("w:line=\"360\""),
        "{xml}"
    );

    let all = body(&one(
        TEXT,
        json!({ "op": "format", "all": true, "font": "Georgia" }),
    ));
    assert!(all.matches("Georgia").count() >= 5);
    let id = read(&file(TEXT))["outline"][0]["node"].clone();
    let made = text(&one(
        TEXT,
        json!({ "op": "format", "at": id, "style": "normal" }),
    ));
    assert!(made.starts_with("Plan\n"), "{made}");
    let made = text(&one(
        TEXT,
        json!({ "op": "format", "find": "part", "all": true, "italic": true }),
    ));
    assert!(
        made.contains("first *part*") && made.contains("second *part*"),
        "{made}"
    );

    fails(
        TEXT,
        json!({ "op": "format", "bold": true }),
        &["Say what to format"],
    );
    fails(
        TEXT,
        json!({ "op": "format", "find": "Bye" }),
        &["nothing to change"],
    );
    fails(
        TEXT,
        json!({ "op": "format", "find": "Bye", "style": "Fancy" }),
        &["no style `Fancy`", "heading 1"],
    );
    fails(
        TEXT,
        json!({ "op": "format", "find": "Bye", "color": "red" }),
        &["a color like", "`red`"],
    );
    fails(
        TEXT,
        json!({ "op": "format", "find": "Bye", "highlight": "beige" }),
        &["`highlight` can't be `beige`"],
    );
}

#[test]
fn a_list_is_turned_on_changed_and_off() {
    let made = one(
        "One\n\nTwo\n\nThree",
        json!({ "op": "format", "all": true, "list": "bullet" }),
    );
    assert_eq!(text(&made), "- One\n- Two\n- Three\n");
    let same = after(
        &made,
        &[json!({ "op": "format", "all": true, "list": "bullet", "bold": false })],
    );
    assert_eq!(text(&same), "- One\n- Two\n- Three\n");
    let numbered = after(
        &made,
        &[json!({ "op": "format", "all": true, "list": "numbered" })],
    );
    assert!(
        text(&numbered).starts_with("1. One\n"),
        "{}",
        text(&numbered)
    );
    let off = after(
        &numbered,
        &[json!({ "op": "format", "all": true, "list": "none" })],
    );
    assert_eq!(text(&off), "One\n\nTwo\n\nThree\n");
}

#[test]
fn a_table_is_made_and_changed() {
    let made = one(
        TEXT,
        json!({ "op": "table_insert", "cells": [["Name", "Age"], ["Ann", 30]], "before": "Bye." }),
    );
    let shown = text(&made);
    assert!(
        shown.contains("| Name | Age |") && shown.contains("| Ann | 30 |"),
        "{shown}"
    );
    assert!(
        shown.find("## End") < shown.find("| Name") && shown.find("| Ann") < shown.find("Bye."),
        "{shown}"
    );
    let step = |action: &str, more: Value| {
        let mut op = json!({ "op": "table_edit", "action": action });
        op.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        op
    };
    let edited = after(
        &made,
        &[
            step("set_cell", json!({ "row": 1, "col": 1, "text": "31" })),
            step("insert_row_below", json!({ "row": 1 })),
            step("set_cell", json!({ "row": 2, "col": 0, "text": "Zed" })),
            step("insert_row_above", json!({ "find": "Zed" })),
            step("insert_col_left", json!({ "col": 0 })),
            step("insert_col_right", json!({ "find": "Age" })),
            step("set_cell", json!({ "row": 0, "col": 3, "text": "City" })),
            step("distribute_cols", json!({})),
        ],
    );
    let shown = text(&edited);
    assert!(shown.contains("|  | Name | Age | City |"), "{shown}");
    assert!(
        shown.contains("31") && !shown.contains("30") && shown.contains("Zed"),
        "{shown}"
    );
    let fewer = after(
        &edited,
        &[
            step("delete_col", json!({ "col": 0 })),
            step("delete_row", json!({ "find": "Zed" })),
        ],
    );
    let shown = text(&fewer);
    assert!(
        shown.contains("| Name | Age | City |") && !shown.contains("Zed"),
        "{shown}"
    );
    let gone = after(&fewer, &[step("delete_table", json!({}))]);
    assert!(!text(&gone).contains('|'));

    let file = after(
        &made,
        &[json!({ "op": "table_insert", "rows": 1, "cols": 3 })],
    );
    says(
        edit_docs(&file, None, &[step("delete_table", json!({}))]),
        &["There are 2 tables", "`table`"],
    );
    let made = after(
        &file,
        &[step(
            "set_cell",
            json!({ "table": 1, "row": 0, "col": 2, "text": "here" }),
        )],
    );
    assert!(text(&made).contains("here"));
    says(
        edit_docs(
            &file,
            None,
            &[step(
                "set_cell",
                json!({ "table": 0, "row": 9, "col": 0, "text": "x" }),
            )],
        ),
        &["no cell in row 9", "2 rows and 2 columns"],
    );
    // The engine only shares out heights that someone set, and nothing here sets one.
    says(
        edit_docs(
            &made,
            None,
            &[step("distribute_rows", json!({ "table": 0 }))],
        ),
        &["no set height"],
    );
    fails(
        TEXT,
        step("delete_row", json!({ "row": 0 })),
        &["no table 0"],
    );
    fails(
        TEXT,
        step("explode", json!({})),
        &["`action` can't be `explode`"],
    );
    fails(
        TEXT,
        step("delete_row", json!({ "find": "Bye" })),
        &["isn't in a table"],
    );
}

#[test]
fn a_table_can_start_a_document() {
    let made = one(
        "Only line",
        json!({ "op": "table_insert", "cells": [["a"]], "before": "Only" }),
    );
    let shown = text(&made);
    assert!(
        shown.find("| a |").unwrap() < shown.find("Only line").unwrap(),
        "{shown}"
    );
}

#[test]
fn breaks_links_contents_and_notes() {
    let made = body(&after(
        &file(TEXT),
        &[
            json!({ "op": "insert_break", "before": "End" }),
            json!({ "op": "insert_break", "kind": "column", "after": "first part." }),
            json!({ "op": "insert_break", "kind": "section", "after": "Bye." }),
        ],
    ));
    assert!(
        made.contains("w:br w:type=\"page\"") && made.contains("w:br w:type=\"column\""),
        "{made}"
    );
    assert_eq!(made.matches("<w:sectPr").count(), 2);
    fails(
        TEXT,
        json!({ "op": "insert_break", "kind": "line" }),
        &["page, section, column"],
    );

    let made = text(&one(
        TEXT,
        json!({ "op": "insert_hyperlink", "url": "https://a.example", "find": "second part" }),
    ));
    assert!(made.contains("[second part](https://a.example)"), "{made}");
    let made = text(&one(
        TEXT,
        json!({ "op": "insert_hyperlink", "url": "https://a.example", "text": "the site", "after": "first part" }),
    ));
    assert!(
        made.contains("The first part [the site](https://a.example)."),
        "{made}"
    );
    let made = text(&one(
        TEXT,
        json!({ "op": "insert_hyperlink", "url": "https://a.example" }),
    ));
    assert!(
        made.contains("Bye.\n\n[https://a.example](https://a.example)"),
        "{made}"
    );

    let made = one(TEXT, json!({ "op": "insert_toc", "after": "Plan" }));
    assert!(body(&made).contains("TOC "), "{}", body(&made));

    let made = one(
        TEXT,
        json!({ "op": "insert_note", "text": "See page 2.", "after": "first part" }),
    );
    assert_eq!(
        read(&made)["elsewhere"][0],
        json!({ "kind": "footnote", "node": read(&made)["elsewhere"][0]["node"], "text": "See page 2." })
    );
    let made = one(
        TEXT,
        json!({ "op": "insert_note", "kind": "endnote", "text": "Last.", "after": "first part" }),
    );
    assert_eq!(read(&made)["elsewhere"][0]["kind"], "endnote");
}

#[test]
fn pictures_boxes_pages_and_headers() {
    let made = one(
        TEXT,
        json!({ "op": "insert_image", "base64": format!("data:image/png;base64,{PNG}"), "width": 40, "alt": "Two dots", "after": "Bye" }),
    );
    let xml = body(&made);
    assert!(
        xml.contains("cx=\"381000\" cy=\"190500\"") && xml.contains("Two dots"),
        "{xml}"
    );
    assert!(!text(&made).contains("base64"));
    fails(
        TEXT,
        json!({ "op": "insert_image", "base64": "aGVsbG8=" }),
        &["PNG"],
    );
    fails(
        TEXT,
        json!({ "op": "insert_image", "base64": "%%%" }),
        &["isn't base64"],
    );

    let made = one(TEXT, json!({ "op": "insert_textbox", "text": "Aside" }));
    assert!(body(&made).contains("Aside"));

    let made = after(
        &file(TEXT),
        &[
            json!({ "op": "page_setup", "orientation": "landscape", "margins": { "left": 0.5, "right": 0.5 }, "pageColor": "#FFEEDD" }),
            json!({ "op": "set_header_footer", "text": "Top" }),
            json!({ "op": "set_header_footer", "text": "New top" }),
            json!({ "op": "set_header_footer", "kind": "footer", "text": "Bottom" }),
        ],
    );
    let xml = body(&made);
    assert!(
        xml.contains("w:orient=\"landscape\"")
            && xml.contains("w:left=\"720\"")
            && xml.contains("FFEEDD"),
        "{xml}"
    );
    let elsewhere = read(&made)["elsewhere"].clone();
    let lines: Vec<&str> = elsewhere
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["text"].as_str().unwrap())
        .collect();
    assert_eq!(lines, ["New top", "Bottom"]);
    fails(
        TEXT,
        json!({ "op": "page_setup", "margins": { "middle": 1 } }),
        &["no `middle`"],
    );
    fails(TEXT, json!({ "op": "page_setup" }), &["nothing to change"]);
}

#[test]
fn undo_takes_back_a_step_of_the_same_call() {
    let file = file(TEXT);
    let ops = [
        json!({ "op": "replace", "find": "Bye", "replace": "Hi" }),
        json!({ "op": "replace", "find": "Plan", "replace": "Idea" }),
        json!({ "op": "undo" }),
    ];
    let made = text(&after(&file, &ops));
    assert!(made.contains("# Plan") && made.contains("Hi."), "{made}");
    says(
        edit_docs(&file, None, &[json!({ "op": "undo" })]),
        &["nothing to undo"],
    );
}

#[test]
fn the_engines_own_form_works_in_a_call_of_its_own() {
    let raw = json!({ "action": "insertText", "payload": { "text": "x" } });
    assert!(crate::documents::agent_ops::all_raw(
        "docs",
        std::slice::from_ref(&raw)
    ));
    let mixed = [json!({ "op": "insert", "text": "x" }), raw];
    assert!(!crate::documents::agent_ops::all_raw("docs", &mixed));
    says(
        edit_docs(&file(TEXT), None, &mixed),
        &["ops[1]", "a call of its own"],
    );
}

#[test]
fn a_long_document_is_cut_at_a_line_and_says_so() {
    let line = "This is one line of a very long document.\n\n";
    let long = read(&file(&line.repeat(5_000)));
    let text = long["text"].as_str().unwrap();
    assert!(text.len() <= 140_000 && text.ends_with("document."));
    assert!(long["note"].as_str().unwrap().contains("docs_find"));
    assert!(long.to_string().len() < 200_000);
}
