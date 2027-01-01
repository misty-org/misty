//! What an agent reads of a document, a spreadsheet and a presentation: enough to edit it with, and never more than it
//! can take in at once. What was left out is said, with how to get it.

use misty_office::sheets::address::{format_range_a1, parse_range_with_sheet};
use misty_office::{sheets, slides};
use serde_json::{json, Map, Value};

use crate::documents::agent_ops::shapes_of;

/// The most of a document's text, in characters.
const MOST_TEXT: usize = 140_000;
/// The most of a list beside it, in characters.
const MOST_LIST: usize = 15_000;
/// The most cells of a sheet when no range is asked for.
const CELLS_AT_FIRST: usize = 500;
const MOST_CELLS: usize = 5_000;
/// The most of the cells or the slides, in characters.
const MOST: usize = 170_000;

/// Takes entries off the end of a list until it fits, and says how many are gone.
fn cut(list: &mut Vec<Value>, most: usize) -> usize {
    let mut size = 0;
    let fits = list.iter().take_while(|entry| {
        size += entry.to_string().len() + 1;
        size <= most
    });
    let keep = fits.count();
    let gone = list.len() - keep;
    list.truncate(keep);
    gone
}

fn parsed(list: &str) -> Vec<Value> {
    serde_json::from_str(list).unwrap_or_default()
}

/// Only these fields of each entry, without the empty ones.
fn only(list: Vec<Value>, keys: &[(&str, &str)]) -> Vec<Value> {
    list.iter()
        .map(|entry| {
            let kept = keys.iter().filter_map(|(key, name)| {
                let value = &entry[*key];
                let empty = value.is_null() || *value == json!("") || *value == json!(false);
                (!empty).then(|| ((*name).to_owned(), value.clone()))
            });
            Value::Object(kept.collect())
        })
        .collect()
}

/// A picture in the text is thousands of characters of base64, and none of them can be read.
fn without_pictures(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len().min(MOST_TEXT));
    let mut rest = markdown;
    while let Some(at) = rest.find("](data:") {
        let (before, data) = rest.split_at(at + 2);
        out.push_str(before);
        out.push_str("picture");
        rest = data.find(')').map_or("", |end| &data[end..]);
    }
    out.push_str(rest);
    out
}

pub(crate) fn document(bytes: &[u8], author: Option<&str>) -> Result<Value, String> {
    let said = |_| misty_office::docs::wasm::take_last_error();
    let mut doc = misty_office::docs::wasm::open(bytes).map_err(said)?;
    if let Some(name) = author.filter(|name| !name.trim().is_empty()) {
        doc.set_active_author(name, None, None).map_err(said)?;
    }
    let mut notes = Vec::new();

    let markdown = doc
        .export_as("text.markdown", "semantic")
        .map_err(said)?
        .bytes();
    let markdown = without_pictures(&String::from_utf8_lossy(&markdown));
    let mut text: String = markdown.chars().take(MOST_TEXT).collect();
    if text.len() < markdown.len() {
        // Not in the middle of a line, so that every line there can be quoted.
        text.truncate(text.rfind('\n').unwrap_or(text.len()));
        text.truncate(text.trim_end().len());
        notes.push(format!(
            "The text goes on after the first {} characters. docs_find finds passages in the rest.",
            text.chars().count()
        ));
    }

    let mut outline: Vec<Value> = doc
        .document_outline()
        .iter()
        .filter_map(|row| {
            let mut parts = row.splitn(4, '\t');
            let level = parts.next()?.parse::<u32>().ok()?;
            let node = parts.next()?;
            let text = parts.nth(1)?;
            Some(json!({ "level": level, "node": node, "text": text }))
        })
        .collect();
    let mut comments = only(
        parsed(&doc.list_comments()),
        &[
            ("id", "commentId"),
            ("author", "author"),
            ("date", "date"),
            ("text", "text"),
            ("resolved", "resolved"),
            ("paraId", "paraId"),
            ("parentParaId", "parentParaId"),
        ],
    );
    link_replies(&mut comments);
    let mut revisions = only(
        parsed(&doc.list_revisions()),
        &[
            ("id", "revisionId"),
            ("kind", "kind"),
            ("author", "author"),
            ("date", "date"),
            ("text", "text"),
        ],
    );
    // What isn't in the text itself: headers, footers, notes and text boxes.
    let all: Vec<(String, String)> =
        serde_json::from_str(&doc.searchable_text()).unwrap_or_default();
    let mut elsewhere: Vec<Value> = all
        .into_iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .filter_map(|(node, text)| {
            let kind = doc.story_kind(&node);
            (!matches!(kind.as_str(), "" | "body"))
                .then(|| json!({ "kind": kind, "node": node, "text": text }))
        })
        .collect();
    for (what, list) in [
        ("headings", &mut outline),
        ("comments", &mut comments),
        ("tracked changes", &mut revisions),
        (
            "lines of headers, footers, notes and text boxes",
            &mut elsewhere,
        ),
    ] {
        let gone = cut(list, MOST_LIST);
        if gone > 0 {
            notes.push(format!("{gone} more {what} aren't listed."));
        }
    }
    let stats = doc.document_stats();
    let mut out = json!({
        "text": text,
        "outline": outline,
        "comments": comments,
        "revisions": revisions,
        "trackChanges": doc.track_revisions(),
        "pageCount": doc.page_count(),
        "words": stats.words(),
        "characters": stats.characters(),
        "paragraphs": stats.paragraphs(),
    });
    if !elsewhere.is_empty() {
        out["elsewhere"] = json!(elsewhere);
    }
    if !notes.is_empty() {
        out["note"] = json!(notes.join(" "));
    }
    Ok(out)
}

/// The file links a reply to its comment by a paragraph, and an agent only knows comment IDs.
fn link_replies(comments: &mut [Value]) {
    let ids: Vec<(Value, Value)> = comments
        .iter()
        .map(|comment| (comment["paraId"].clone(), comment["commentId"].clone()))
        .collect();
    for comment in comments {
        let Some(fields) = comment.as_object_mut() else {
            continue;
        };
        fields.remove("paraId");
        if let Some(parent) = fields.remove("parentParaId") {
            if let Some((_, id)) = ids.iter().find(|(para, _)| *para == parent) {
                fields.insert("replyTo".to_owned(), id.clone());
            }
        }
    }
}

/// A cell: just its value, or with its formula, or with how it looks when that says more, as for a date.
fn cell(cell: &Value) -> Value {
    let shown = cell["display"].as_str().unwrap_or_default();
    let value = match cell["rawType"].as_str() {
        Some("number") => whole(&cell["numValue"]),
        Some("bool") => json!(shown.eq_ignore_ascii_case("true")),
        _ => json!(shown),
    };
    let same = match value.as_f64() {
        Some(number) => shown.parse::<f64>().is_ok_and(|shown| shown == number),
        None => true,
    };
    let input = cell["input"].as_str().unwrap_or_default();
    let formula = cell["isFormula"] == json!(true) && !input.is_empty();
    if same && !formula {
        return value;
    }
    let mut out = json!({ "value": value });
    if formula {
        out["formula"] = json!(input);
    }
    if !same {
        out["shown"] = json!(shown);
    }
    out
}

/// 5 and not 5.0.
fn whole(number: &Value) -> Value {
    match number.as_f64() {
        Some(value) if value.fract() == 0.0 && value.abs() < 1e15 => json!(value as i64),
        _ => number.clone(),
    }
}

fn range_of(value: &Value) -> String {
    let part = |key: &str| value[key].as_u64().unwrap_or(0) as u32;
    format_range_a1(part("r1"), part("c1"), part("r2"), part("c2"))
}

pub(crate) fn cells(
    session: &str,
    sheet: Option<Value>,
    range: Option<String>,
) -> Result<Value, String> {
    let range = range.filter(|range| !range.trim().is_empty());
    let area = range.as_deref().map(parse_range_with_sheet).transpose()?;
    let named = area.as_ref().and_then(|(name, ..)| name.clone());
    let sheet = sheet
        .filter(|sheet| !sheet.is_null())
        .or(named.map(Value::String));
    // Only the active sheet is shown with what is on it.
    let mut seen = sheets::action(
        session.to_owned(),
        "setActiveSheet".to_owned(),
        json!({ "sheet": sheet.unwrap_or(json!(0)) }),
    )?;
    let seen = seen["snapshot"].take();
    let active = seen["activeSheet"].as_u64().unwrap_or(0) as usize;

    let mut found: Vec<(u32, u32, Value)> = seen["cells"]
        .as_object()
        .into_iter()
        .flat_map(Map::values)
        .filter(|cell| cell["display"] != "" || cell["input"] != "")
        .filter_map(|entry| {
            let at = |key: &str| entry[key].as_u64().and_then(|at| u32::try_from(at).ok());
            Some((at("row")?, at("col")?, cell(entry)))
        })
        .filter(|(row, col, _)| {
            area.as_ref().is_none_or(|(_, r1, c1, r2, c2)| {
                (r1..=r2).contains(&row) && (c1..=c2).contains(&col)
            })
        })
        .collect();
    found.sort_by_key(|(row, col, _)| (*row, *col));

    let used = (
        found.iter().map(|(row, ..)| *row).max().unwrap_or(0),
        found.iter().map(|(_, col, _)| *col).max().unwrap_or(0),
    );
    let (_, r1, c1, r2, c2) = area.clone().unwrap_or((None, 0, 0, used.0, used.1));
    let most = if range.is_some() {
        MOST_CELLS
    } else {
        CELLS_AT_FIRST
    };
    let mut kept = Map::new();
    let mut size = 0;
    let mut next = None;
    for (index, (row, col, value)) in found.iter().enumerate() {
        size += value.to_string().len() + 12;
        if index >= most || size > MOST {
            next = Some((*row, *col));
            break;
        }
        kept.insert(format_range_a1(*row, *col, *row, *col), value.clone());
    }
    let shown_to = match next {
        // A row that is cut in two is asked for again as a whole, unless there is nothing before it.
        Some((row, _)) if row > r1 => {
            let first_gone = row;
            kept.retain(|address, _| {
                parse_range_with_sheet(address).is_ok_and(|(_, row, ..)| row < first_gone)
            });
            Some((first_gone - 1, c2, format_range_a1(first_gone, c1, r2, c2)))
        }
        Some((row, col)) => Some((row, col - 1, format_range_a1(row, col, r2, c2))),
        None => None,
    };
    let sheets: Vec<Value> = seen["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|sheet| {
            let mut out = json!({
                "name": sheet["name"], "rows": sheet["rowCount"], "cols": sheet["colCount"],
            });
            if sheet["hidden"] == json!(true) {
                out["hidden"] = json!(true);
            }
            out
        })
        .collect();
    let mut out = json!({
        "sheets": sheets,
        "sheet": seen["sheets"][active]["name"],
        "range": match &shown_to {
            Some((row, col, _)) => format_range_a1(r1, c1, *row, *col),
            None if found.is_empty() && range.is_none() => String::new(),
            None => format_range_a1(r1, c1, r2, c2),
        },
        "cells": kept,
    });
    on_the_sheet(&seen, &mut out);
    if let Some((_, _, rest)) = shown_to {
        out["note"] = json!(format!(
            "That isn't all. Ask with range {rest} for the rest."
        ));
    }
    Ok(out)
}

/// What else is on a sheet and can be changed: its tables, charts, comments and so on, where there are any.
fn on_the_sheet(seen: &Value, out: &mut Value) {
    let list = |key: &str| seen[key].as_array().cloned().unwrap_or_default();
    let lists = [
        (
            "tables",
            list("tables")
                .iter()
                .map(|table| {
                    json!({ "tableId": table["id"], "name": table["name"], "range": range_of(table) })
                })
                .collect::<Vec<_>>(),
        ),
        (
            "charts",
            list("charts")
                .iter()
                .map(|chart| {
                    json!({ "chartId": chart["id"], "kind": chart["kind"], "title": chart["title"], "range": range_of(chart) })
                })
                .collect(),
        ),
        (
            "comments",
            list("comments")
                .iter()
                .map(|comment| {
                    let at = |key: &str| comment[key].as_u64().unwrap_or(0) as u32;
                    let (row, col) = (at("row"), at("col"));
                    let replies = only(
                        comment["replies"].as_array().cloned().unwrap_or_default(),
                        &[("author", "author"), ("text", "text")],
                    );
                    let mut out = json!({
                        "cell": format_range_a1(row, col, row, col),
                        "author": comment["author"], "text": comment["text"],
                    });
                    if comment["resolved"] == json!(true) {
                        out["resolved"] = json!(true);
                    }
                    if !replies.is_empty() {
                        out["replies"] = json!(replies);
                    }
                    out
                })
                .collect(),
        ),
        ("merged", list("merges").iter().map(|merge| json!(range_of(merge))).collect()),
        (
            "names",
            only(list("definedNames"), &[("name", "name"), ("formula", "formula")]),
        ),
    ];
    for (key, mut list) in lists {
        cut(&mut list, MOST_LIST / 3);
        if !list.is_empty() {
            out[key] = json!(list);
        }
    }
    if !seen["autoFilter"].is_null() {
        out["filter"] = json!(range_of(&seen["autoFilter"]));
    }
    let (rows, cols) = (&seen["view"]["frozenRows"], &seen["view"]["frozenCols"]);
    if *rows != json!(0) || *cols != json!(0) {
        out["frozen"] = json!({ "rows": rows, "cols": cols });
    }
}

pub(crate) fn deck(session: &str, slide: Option<u32>) -> Result<Value, String> {
    let seen = slides::snapshot(session.to_owned(), None)?;
    let count = seen["slideCount"].as_u64().unwrap_or(0) as usize;
    let first = slide.unwrap_or(0) as usize;
    if first >= count && slide.is_some() {
        return Err(format!(
            "There is no slide {first}. There are {count}, counted from 0."
        ));
    }
    let last = if slide.is_some() { first + 1 } else { count };
    let mut out = Vec::new();
    let mut size = 0;
    let mut note = None;
    for index in first..last {
        let mut one = one_slide(session, index, &seen["slides"][index])?;
        let layouts = seen["layouts"].as_array().into_iter().flatten();
        let layout = layouts
            .into_iter()
            .find(|layout| layout["ordinal"] == one["layout"]);
        one["layout"] = layout.map_or(Value::Null, |layout| layout["name"].clone());
        size += one.to_string().len();
        if size > MOST && !out.is_empty() {
            note = Some(format!(
                "Slides {index} to {} didn't fit. Ask for one with `slide`.",
                last - 1
            ));
            break;
        }
        out.push(one);
    }
    let names = |list: &Value| -> Vec<Value> {
        let list = list.as_array().into_iter().flatten();
        list.map(|entry| entry["name"].clone()).collect()
    };
    let mut result = json!({
        "slideCount": count,
        "slideSize": { "width": seen["slideSize"]["cx"], "height": seen["slideSize"]["cy"], "unit": "EMU, 914400 to an inch" },
        "layouts": names(&seen["layouts"]),
        "themes": names(&seen["themes"]),
        "slides": out,
    });
    if let Some(note) = note {
        result["note"] = json!(note);
    }
    Ok(result)
}

fn one_slide(session: &str, index: usize, about: &Value) -> Result<Value, String> {
    let shapes: Vec<Value> = shapes_of(session, index)?
        .iter()
        .map(|shape| one_shape(shape, &about["outline"]))
        .collect();
    let mut out = json!({ "slide": index, "layout": about["layout"], "shapes": shapes });
    if about["hidden"] == json!(true) {
        out["hidden"] = json!(true);
    }
    if about["notes"]
        .as_str()
        .is_some_and(|notes| !notes.is_empty())
    {
        out["notes"] = about["notes"].clone();
    }
    if about["commentCount"].as_u64().unwrap_or(0) > 0 {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        let seen = slides::snapshot(session.to_owned(), Some(index))?;
        let comments = seen["comments"].as_array().cloned().unwrap_or_default();
        out["comments"] = comments.iter().map(one_comment).collect();
    }
    Ok(out)
}

fn one_comment(comment: &Value) -> Value {
    let replies: Vec<Value> = comment["replies"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reply| json!({ "author": reply["author"]["name"], "text": reply["text"] }))
        .collect();
    let mut out = json!({
        "commentId": comment["id"], "author": comment["author"]["name"], "text": comment["text"],
    });
    if comment["resolved"] == json!(true) {
        out["resolved"] = json!(true);
    }
    if !replies.is_empty() {
        out["replies"] = json!(replies);
    }
    out
}

fn one_shape(shape: &Value, outline: &Value) -> Value {
    let mut out = json!({
        "shapeId": shape["node"], "kind": shape["kind"],
        "x": shape["x"], "y": shape["y"], "width": shape["cx"], "height": shape["cy"],
    });
    for (key, node) in [("title", "titleNode"), ("body", "bodyNode")] {
        if !shape["node"].is_null() && shape["node"] == outline[node] {
            out["is"] = json!(key);
        }
    }
    for key in ["name", "group", "chart"] {
        if !shape[key].is_null() {
            out[key] = shape[key].clone();
        }
    }
    if shape["text"].as_str().is_some_and(|text| !text.is_empty()) || out.get("is").is_some() {
        out["text"] = shape["text"].clone();
    }
    if !shape["table"].is_null() {
        out["cells"] = shape["table"]["cells"].clone();
    }
    if let Some(turned) = shape["rotation"].as_i64().filter(|turned| *turned != 0) {
        out["rotation"] = whole(&json!(turned as f64 / 60_000.0));
    }
    out
}
