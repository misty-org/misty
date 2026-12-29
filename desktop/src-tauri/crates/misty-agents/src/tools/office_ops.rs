//! The words an agent edits a document, a spreadsheet or a presentation with. The `documents` crate carries them out
//! and names the same fields when a step is wrong, so what an agent is told and what works can't drift apart.

use serde_json::{json, Map, Value};

/// One kind of step, and what it takes, in the words an agent reads.
pub struct OfficeOp {
    pub name: &'static str,
    /// Older names that still work.
    pub aliases: &'static [&'static str],
    pub takes: &'static str,
}

const fn op(name: &'static str, takes: &'static str) -> OfficeOp {
    OfficeOp {
        name,
        aliases: &[],
        takes,
    }
}

const fn also(
    name: &'static str,
    aliases: &'static [&'static str],
    takes: &'static str,
) -> OfficeOp {
    OfficeOp {
        name,
        aliases,
        takes,
    }
}

const DOCS: &[OfficeOp] = &[
    op("insert", "text (Markdown), PLACE; inline:true types inside the line"),
    op("replace", "find, replace, all (true)"),
    op("suggest", "find, replace, all (false); a tracked change"),
    op("revision_decide", "accept, revisionId (none: all)"),
    also("comment_add", &["comment"], "text, find or PLACE"),
    op("comment_reply", "commentId, text"),
    op("comment_resolve", "commentId, resolved (true)"),
    op("comment_delete", "commentId"),
    op(
        "format",
        "find, PLACE for a paragraph, or all:true; clear, style, font, size, color, highlight, bold, italic, underline, strike, alignment, list, lineSpacing",
    ),
    op("table_insert", "cells, or rows (2) and cols (2); PLACE"),
    op(
        "table_edit",
        "action, find (text in a cell) or table (0), row, col; text for set_cell",
    ),
    op("insert_break", "kind page|section|column, PLACE"),
    op("insert_hyperlink", "url, find, or text and PLACE"),
    op("insert_toc", "PLACE"),
    op("insert_note", "text, kind footnote|endnote, PLACE"),
    op("insert_image", "base64, width, height, alt, PLACE"),
    op("insert_textbox", "text, PLACE"),
    op("page_setup", "orientation, margins, pageColor"),
    op("set_header_footer", "kind header|footer, text"),
    op("undo", "nothing"),
    op("redo", "nothing"),
];

const SHEETS: &[OfficeOp] = &[
    op(
        "set_cells",
        "cells {\"A1\": value}, or range and rows [[value]]",
    ),
    op("clear_range", "range"),
    op("copy_range", "from, to (its first cell)"),
    op("replace", "find, replace, all (true)"),
    op("insert_rows", "at, count (1)"),
    op("delete_rows", "at, count (1)"),
    op("insert_cols", "at, count (1)"),
    op("delete_cols", "at, count (1)"),
    also("sheet_add", &["add_sheet"], "title"),
    op("sheet_rename", "tab, title"),
    op("sheet_delete", "tab"),
    op("sheet_duplicate", "tab"),
    op("sheet_move", "tab, toIndex"),
    op("format", "range, style"),
    op("merge", "range, unmerge"),
    op("freeze", "rows, cols (how many stay)"),
    op("resize", "row or col, size (pixels) or autoFit"),
    op("sort", "range, col, ascending (true), hasHeader (true)"),
    op("filter", "range; col and values to show only those; clear"),
    op("remove_duplicates", "range"),
    op("table_create", "range, name"),
    op("table_delete", "tableId"),
    op("chart_create", "range, kind, title"),
    op("chart_update", "chartId, title, kind"),
    op("chart_delete", "chartId"),
    op("conditional_format", "range, rule, or clear"),
    op("data_validation", "range, validation, or clear"),
    op("named_range", "name, formula, or remove"),
    op("comment_set", "cell, action set|reply|resolve|delete, text"),
    op("recalculate", "nothing"),
    op("undo", "nothing"),
    op("redo", "nothing"),
];

const SLIDES: &[OfficeOp] = &[
    also(
        "slide_add",
        &["add_slide"],
        "layout, title, body, notes, at (none: last)",
    ),
    op("slide_duplicate", "slide"),
    op("slide_move", "slide, to"),
    also("slide_delete", &["delete_slide"], "slide"),
    op("slide_layout", "slide, layout"),
    op("slide_background", "slide, color"),
    op("apply_theme", "theme"),
    also(
        "shape_add",
        &["add_shape"],
        "slide, kind, text, x, y, width, height",
    ),
    op(
        "shape_update",
        "slide, shapeId, x, y, width, height, rotation, fill, outline, link, altText",
    ),
    op("shape_delete", "slide, shapeIds"),
    op(
        "shape_arrange",
        "slide, shapeIds, action group|ungroup|front|back|flip_h|flip_v",
    ),
    also("text_set", &["set_text"], "slide, shapeId, text"),
    op(
        "text_format",
        "slide, shapeId, font, size, color, bold, italic",
    ),
    op("text_replace", "find, replace"),
    op("insert_picture", "slide, base64, x, y, width, height"),
    op(
        "table_insert",
        "slide, cells, or rows (2) and cols (2); x, y, width, height",
    ),
    op("table_edit", "slide, shapeId, row, col, text"),
    op(
        "chart_insert",
        "slide, kind, title, categories, series, x, y, width, height",
    ),
    op("set_notes", "slide, notes"),
    op("set_transition", "slide, kind, durationMs, allSlides"),
    op(
        "comment_manage",
        "slide, action add|reply|resolve|delete, text, commentId",
    ),
    op("undo", "nothing"),
    op("redo", "nothing"),
];

/// A field, its JSON type (or two, with a bar between), and a line on it where the name doesn't say enough.
type Field = (&'static str, &'static str, &'static str);

const DOCS_FIELDS: &[Field] = &[
    ("text", "string", ""),
    ("at", "string", "PLACE: before this paragraph, by node ID"),
    ("after", "string", "PLACE: after this passage or node ID"),
    ("before", "string", "PLACE: before this passage or node ID"),
    ("inline", "boolean", ""),
    ("find", "string", "exact words inside one paragraph"),
    ("replace", "string", ""),
    ("all", "boolean", "every match"),
    ("accept", "boolean", ""),
    ("revisionId", "string", ""),
    ("commentId", "string", ""),
    ("resolved", "boolean", ""),
    ("clear", "boolean", "drop direct formatting first"),
    ("style", "string", "like Heading 1, Title or Normal"),
    ("font", "string", ""),
    ("size", "number", "points"),
    ("color", "string", "RRGGBB"),
    ("highlight", "string", "a color's name, or none"),
    ("bold", "boolean", ""),
    ("italic", "boolean", ""),
    ("underline", "boolean", ""),
    ("strike", "boolean", ""),
    ("alignment", "string", "left|center|right|justify"),
    ("list", "string", "bullet|numbered|checklist|none"),
    ("lineSpacing", "number", "1.5 is one and a half"),
    ("rows", "integer", ""),
    ("cols", "integer", ""),
    ("cells", "array", "rows of texts"),
    (
        "action",
        "string",
        "set_cell|insert_row_above|insert_row_below|insert_col_left|insert_col_right|delete_row|delete_col|distribute_rows|distribute_cols|delete_table",
    ),
    ("table", "integer", "0 is the first table"),
    ("row", "integer", "0 is the first"),
    ("col", "integer", "0 is the first"),
    ("kind", "string", ""),
    ("url", "string", ""),
    ("base64", "string", "a PNG, JPEG, GIF, BMP, TIFF or WebP"),
    ("width", "number", "pixels"),
    ("height", "number", "pixels"),
    ("alt", "string", ""),
    ("orientation", "string", "portrait|landscape"),
    ("margins", "object", "top, bottom, left, right in inches"),
    ("pageColor", "string", "RRGGBB"),
];

const SHEETS_FIELDS: &[Field] = &[
    ("tab", "string|integer", "the sheet, by name or index from 0; none: the active one"),
    ("cells", "object", "a number, true, \"=SUM(A1:A3)\", text or null; text is read as if typed, '007 stays text"),
    ("range", "string", "like A1:C9"),
    ("rows", "array|integer", ""),
    ("cols", "integer", ""),
    ("from", "string", ""),
    ("to", "string", ""),
    ("find", "string", ""),
    ("replace", "string", ""),
    ("all", "boolean", ""),
    ("at", "integer|string", "from 0, or an address (A5) or a column (C)"),
    ("count", "integer", ""),
    ("title", "string", ""),
    ("toIndex", "integer", ""),
    (
        "style",
        "object",
        "bold, italic, underline, strike, wrap, fontName, fontSize, fontColor, fillColor (RRGGBB), align, valign, numberFormat, border (none|all|outer|inner|top|bottom|left|right), borderStyle, borderColor, rotation, indent, locked, clearStyle",
    ),
    ("unmerge", "boolean", ""),
    ("row", "integer", "from 0"),
    ("col", "integer|string", "from 0, or its letter"),
    ("size", "number", ""),
    ("autoFit", "boolean", ""),
    ("ascending", "boolean", ""),
    ("hasHeader", "boolean", ""),
    ("values", "array", ""),
    ("clear", "boolean", ""),
    ("name", "string", ""),
    ("tableId", "integer", ""),
    ("chartId", "integer", ""),
    ("kind", "string", "column|bar|line|area|pie|doughnut|scatter"),
    (
        "rule",
        "object",
        "ruleType (greaterThan, lessThan, equalTo, between, textContains, top10, aboveAverage, duplicateValues, dataBar, colorScale, expression), value1, value2, text, rank, fill, fontColor, bold",
    ),
    (
        "validation",
        "object",
        "kind (list, whole, decimal, date, textLength, custom), values, operator, formula1, formula2, allowBlank, errorText",
    ),
    ("formula", "string", "like Sheet1!$A$1:$A$9"),
    ("remove", "boolean", ""),
    ("cell", "string", ""),
    ("action", "string", ""),
    ("text", "string", ""),
];

const SLIDES_FIELDS: &[Field] = &[
    ("slide", "integer", "from 0; none: the last one made in this call, or 0"),
    ("layout", "string|integer", "a layout's name or ordinal"),
    ("title", "string", ""),
    ("body", "string", "a line for each bullet, indented for a lower level"),
    ("notes", "string", ""),
    ("at", "integer", ""),
    ("to", "integer", ""),
    ("color", "string", "RRGGBB"),
    ("theme", "string|integer", "a theme's name or index"),
    (
        "kind",
        "string",
        "shape: textbox|rectangle|oval|line|arrow or a preset (roundRect, star5); chart: column|bar|line|pie; transition: none|cut|fade|push|wipe|split|cover|uncover|zoom|reveal",
    ),
    ("text", "string", ""),
    ("x", "number", "EMU, 914400 to an inch; so are y, width, height"),
    ("y", "number", ""),
    ("width", "number", ""),
    ("height", "number", ""),
    ("rotation", "number", "degrees"),
    ("shapeId", "integer|string", "from slides_read, or title or body; none: the last shape made in this call"),
    ("shapeIds", "array", ""),
    ("fill", "string", "RRGGBB or none"),
    ("outline", "string", "RRGGBB or none"),
    ("link", "string", ""),
    ("altText", "string", ""),
    ("action", "string", ""),
    ("font", "string", ""),
    ("size", "number", "points"),
    ("bold", "boolean", ""),
    ("italic", "boolean", ""),
    ("find", "string", ""),
    ("replace", "string", ""),
    ("base64", "string", ""),
    ("rows", "integer", ""),
    ("cols", "integer", ""),
    ("cells", "array", "rows of texts"),
    ("row", "integer", "from 0"),
    ("col", "integer", "from 0"),
    ("categories", "array", ""),
    ("series", "array", "[{name, values}]"),
    ("durationMs", "integer", ""),
    ("allSlides", "boolean", ""),
    ("commentId", "string", ""),
];

const DOCS_RULES: &str = "Steps, done in order; if one fails nothing is saved. PLACE is at, after, before, or none of them for the end of the document. Take node, comment and revision IDs from docs_read; they are new after each edit.";
const SHEETS_RULES: &str = "Steps, done in order; if one fails nothing is saved. Those on cells also take tab. Take table and chart IDs from sheets_read; they can be new after an edit.";
const SLIDES_RULES: &str = "Steps, done in order; if one fails nothing is saved. Take shape and comment IDs, layouts and themes from slides_read; shape IDs can be new after an edit. Group only shapes made in an earlier call.";

/// The steps a kind of file takes: "docs", "sheets" or "slides".
pub fn office_ops(domain: &str) -> Option<&'static [OfficeOp]> {
    match domain {
        "docs" => Some(DOCS),
        "sheets" => Some(SHEETS),
        "slides" => Some(SLIDES),
        _ => None,
    }
}

fn schema_of((_, kind, about): &Field) -> Value {
    let mut out = Map::new();
    let kinds: Vec<&str> = kind.split('|').collect();
    match kinds.as_slice() {
        [one] => out.insert("type".into(), json!(one)),
        several => out.insert("type".into(), json!(several)),
    };
    // Some models refuse a list that doesn't say what is in it.
    if kinds.contains(&"array") {
        out.insert("items".into(), json!({}));
    }
    if !about.is_empty() {
        out.insert("description".into(), json!(about));
    }
    Value::Object(out)
}

/// Steps as the schema names them. An older name counts as its new one. A step in an editor's own words, with no `op`,
/// is left out, because the `documents` crate checks those.
pub(crate) fn steps_to_check(domain: &str, steps: &Value) -> Option<Value> {
    let ops = office_ops(domain)?;
    let steps = steps.as_array().filter(|steps| !steps.is_empty())?;
    let own_words = |step: &&Value| {
        step.get("op").is_none() && (step["action"].is_string() || step["type"].is_string())
    };
    let named: Vec<Value> = steps
        .iter()
        .filter(|step| !own_words(step))
        .map(|step| {
            let mut step = step.clone();
            let name = step["op"].as_str().unwrap_or_default();
            if let Some(op) = ops.iter().find(|op| op.aliases.contains(&name)) {
                step["op"] = json!(op.name);
            }
            step
        })
        .collect();
    // With nothing left to check, any list that isn't empty will do.
    (!named.is_empty())
        .then(|| json!(named))
        .or_else(|| Some(json!([{ "op": ops[0].name }])))
}

/// What `ops` of `docs_edit`, `sheets_edit` and `slides_edit` is made of, as a JSON Schema.
pub fn ops_schema(domain: &str) -> Option<Value> {
    let ops = office_ops(domain)?;
    let (fields, rules) = match domain {
        "docs" => (DOCS_FIELDS, DOCS_RULES),
        "sheets" => (SHEETS_FIELDS, SHEETS_RULES),
        _ => (SLIDES_FIELDS, SLIDES_RULES),
    };
    let mut properties = Map::new();
    let names: Vec<&str> = ops.iter().map(|op| op.name).collect();
    properties.insert("op".into(), json!({ "type": "string", "enum": names }));
    for field in fields {
        properties.insert(field.0.into(), schema_of(field));
    }
    let mut about = rules.to_owned();
    for op in ops.iter().filter(|op| op.takes != "nothing") {
        about.push_str(&format!("\n{}: {}", op.name, op.takes));
    }
    Some(json!({
        "type": "array",
        "minItems": 1,
        "description": about,
        "items": { "type": "object", "properties": properties, "required": ["op"] },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOMAINS: [&str; 3] = ["docs", "sheets", "slides"];

    #[test]
    fn the_schema_names_every_step_and_stays_small() {
        for domain in DOMAINS {
            let schema = ops_schema(domain).unwrap();
            assert_eq!(schema["type"], "array");
            assert_eq!(schema["minItems"], 1);
            assert_eq!(schema["items"]["required"], json!(["op"]));
            let named = schema["items"]["properties"]["op"]["enum"]
                .as_array()
                .unwrap();
            assert_eq!(named.len(), office_ops(domain).unwrap().len());
            let size = schema.to_string().len();
            println!("{domain}: {size} bytes");
            assert!(size < 4_096, "{domain}: {size} bytes");
        }
        assert!(ops_schema("mail").is_none());
    }

    #[test]
    fn a_step_only_names_fields_the_schema_describes() {
        for domain in DOMAINS {
            let schema = ops_schema(domain).unwrap();
            let fields = schema["items"]["properties"].as_object().unwrap();
            for op in office_ops(domain).unwrap() {
                // The field comes first in each part, before what it may be.
                for part in op.takes.split([',', ';']) {
                    let part = part.trim();
                    let part = part.strip_prefix("or ").unwrap_or(part);
                    let word = part.split([' ', ':', '(']).next().unwrap_or("");
                    let plain = ["", "nothing", "PLACE", "a", "none"].contains(&word);
                    assert!(
                        plain || fields.contains_key(word),
                        "{domain} {}: `{word}` isn't described",
                        op.name
                    );
                }
            }
        }
    }
}
