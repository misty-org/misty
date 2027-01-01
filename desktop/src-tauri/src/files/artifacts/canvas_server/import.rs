// SPDX-License-Identifier: Apache-2.0

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use misty_office::notes::model::doc_icons::IconOp;
use misty_office::notes::model::icon_clean;
use misty_office::notes::model::import::{json_to_any, json_to_in};
use misty_office::notes::model::patch::{apply_patch, PatchError, PatchOp};
use misty_office::notes::model::roots;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map as JsonMap, Value};
use yrs::{Any, Array, ArrayRef, Doc, Map, MapPrelim, MapRef, Out, ReadTxn, Transact, WriteTxn};

use super::doc;

const MAX_IMPORT_BYTES: usize = 5 * 1024 * 1024;
const MAX_IMPORT_COLUMNS: usize = 200;
const MAX_IMPORT_ROWS: usize = 10_000;
const SELECT_MAX_OPTIONS: usize = 20;
const IMPORT_FORMATS: [&str; 7] = ["md", "html", "csv", "drawio", "excalidraw", "xlsx", "ods"];
const CSV_TYPES: &[&str] = &["text", "number", "date", "checkbox", "select"];
const FIELD_TYPES: [&str; 11] = [
    "title", "text", "status", "select", "tags", "person", "date", "number", "checkbox", "url",
    "progress",
];
const IMPORT_GAP: f64 = 80.0;
const IMPORT_ORIGIN: f64 = 40.0;
const CROCKFORD: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

#[derive(Debug, Serialize)]
pub(crate) struct Failure {
    status: u16,
    code: String,
    message: String,
}

fn fail(status: u16, code: &str, message: impl Into<String>) -> Failure {
    Failure {
        status,
        code: code.to_string(),
        message: message.into(),
    }
}

fn bad_input(message: impl Into<String>) -> Failure {
    fail(400, "BAD_INPUT", message)
}

fn not_found(message: impl Into<String>) -> Failure {
    fail(404, "NOT_FOUND", message)
}

fn invalid(message: impl Into<String>) -> Failure {
    fail(400, "IMPORT_INVALID", message)
}

fn too_large(message: impl Into<String>) -> Failure {
    fail(413, "IMPORT_TOO_LARGE", message)
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| fail(500, "INTERNAL", err.to_string()))?
}

fn ulid() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0)
        & ((1u128 << 48) - 1);
    let random = u128::from_be_bytes(*uuid::Uuid::new_v4().as_bytes()) & ((1u128 << 80) - 1);
    let mut n = (ms << 80) | random;
    let mut out = [0u8; 26];
    for slot in out.iter_mut().rev() {
        *slot = CROCKFORD[(n & 31) as usize];
        n >>= 5;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", ulid())
}

fn changed(
    state: &[u8],
    work: impl FnOnce(&Doc) -> Result<Value, Failure>,
) -> Result<Value, Failure> {
    let canvas = doc::from_state(state).map_err(|message| fail(400, "BAD_STATE", message))?;
    let before = canvas.transact().state_vector();
    let result = work(&canvas)?;
    Ok(json!({ "update": doc::changes_since(&canvas, &before), "result": result }))
}

fn apply_bytes(canvas: &Doc, update: &[u8]) -> Result<(), Failure> {
    if update.is_empty() {
        return Ok(());
    }
    misty_office::notes::model::canvas_file::apply_update_bytes(canvas, update)
        .map_err(|err| fail(500, "INTERNAL", err.to_string()))
}

fn sub_map<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> Option<MapRef> {
    match map.get(txn, key) {
        Some(Out::YMap(found)) => Some(found),
        _ => None,
    }
}

fn sub_array<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> Option<ArrayRef> {
    match map.get(txn, key) {
        Some(Out::YArray(found)) => Some(found),
        _ => None,
    }
}

fn tool_patch_error(err: PatchError) -> Failure {
    match err {
        PatchError::NotFound(_, id) => {
            not_found(format!("BLOCK_NOT_FOUND: no block with blockId {id:?}"))
        }
        other => bad_input(other.to_string()),
    }
}

fn insert_block(canvas: &Doc, input: &Value, node: Value) -> Result<String, Failure> {
    let op = match input["afterBlockId"].as_str() {
        Some(id) => PatchOp::InsertAfter {
            block_id: id.to_string(),
            markdown: None,
            blocks: Some(vec![node]),
        },
        None => PatchOp::Append {
            markdown: None,
            blocks: Some(vec![node]),
        },
    };
    let out = apply_patch(canvas, &[op], &mut || new_id("b")).map_err(tool_patch_error)?;
    apply_bytes(canvas, &out.update)?;
    Ok(out.block_ids.into_iter().next().unwrap_or_default())
}

fn field_json(field: &Value) -> Result<Value, Failure> {
    let name = field["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| bad_input("field name is required"))?;
    let kind = field["type"].as_str().unwrap_or("text");
    if !FIELD_TYPES.contains(&kind) {
        return Err(bad_input(format!("unknown field type {kind:?}")));
    }
    let options: Vec<Value> = field["options"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|option| match option {
                    Value::String(text) => json!({"v": text, "c": "gray"}),
                    other => other.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let mut out = json!({"id": new_id("f"), "name": name, "type": kind, "options": options});
    if let Some(description) = field["description"]
        .as_str()
        .filter(|d| !d.trim().is_empty())
    {
        out["description"] = json!(description);
    }
    Ok(out)
}

fn field_id(db: &Value, key: &str) -> Option<String> {
    let fields = db["fields"].as_array()?;
    fields
        .iter()
        .find(|field| field["id"] == key)
        .or_else(|| {
            fields.iter().find(|field| {
                field["name"]
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(key))
            })
        })
        .and_then(|field| field["id"].as_str().map(str::to_string))
}

fn upsert_rows(canvas: &Doc, db_id: &str, rows: &[Value]) -> Result<Vec<Value>, Failure> {
    let json = misty_office::notes::model::doc_to_json(canvas);
    let db = json["databases"]
        .get(db_id)
        .filter(|value| value.is_object())
        .ok_or_else(|| not_found(format!("no database {db_id:?}")))?
        .clone();
    let mut plan = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let values = row["values"]
            .as_object()
            .ok_or_else(|| bad_input(format!("rows[{n}].values must be an object")))?;
        let mut cells = Vec::new();
        for (key, value) in values {
            let id = field_id(&db, key)
                .ok_or_else(|| bad_input(format!("rows[{n}]: no field {key:?}")))?;
            cells.push((id, value.clone()));
        }
        plan.push((row["rowId"].as_str().map(str::to_string), cells));
    }
    let mut txn = canvas.transact_mut();
    let dbs = txn.get_or_insert_map(roots::DATABASES);
    let db =
        sub_map(&txn, &dbs, db_id).ok_or_else(|| not_found(format!("no database {db_id:?}")))?;
    let rows_map = match sub_map(&txn, &db, "rows") {
        Some(map) => map,
        None => db.insert(&mut txn, "rows", MapPrelim::default()),
    };
    let order = match sub_array(&txn, &db, "order") {
        Some(list) => list,
        None => db.insert(&mut txn, "order", yrs::ArrayPrelim::default()),
    };
    let mut ids = Vec::new();
    for (row_id, cells) in plan {
        let existing = row_id
            .as_deref()
            .and_then(|id| sub_map(&txn, &rows_map, id));
        let row = match existing {
            Some(found) => {
                ids.push(json!(row_id.clone().unwrap_or_default()));
                found
            }
            None => {
                let id = row_id.unwrap_or_else(|| new_id("r"));
                ids.push(json!(id));
                order.push_back(&mut txn, Any::from(id.as_str()));
                rows_map.insert(&mut txn, id.as_str(), MapPrelim::default())
            }
        };
        for (field, value) in cells {
            row.insert(&mut txn, field.as_str(), json_to_any(&value));
        }
    }
    Ok(ids)
}

fn create_db(canvas: &Doc, input: &Value) -> Result<Value, Failure> {
    let name = input["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .ok_or_else(|| bad_input("name is required"))?;
    let mut fields: Vec<Value> = input["fields"]
        .as_array()
        .map(|list| list.iter().map(field_json).collect::<Result<_, _>>())
        .transpose()?
        .unwrap_or_default();
    if !fields.iter().any(|field| field["type"] == "title") {
        fields.insert(0, field_json(&json!({"name": "Name", "type": "title"}))?);
    }
    let rows = input["rows"].as_array().cloned().unwrap_or_default();
    if rows.len() > MAX_IMPORT_ROWS {
        return Err(bad_input(format!(
            "at most {MAX_IMPORT_ROWS} rows per call"
        )));
    }
    let db_id = new_id("db");
    let block = insert_block(
        canvas,
        input,
        json!({"type": "database", "attrs": {"dbId": db_id}}),
    )?;
    {
        let mut txn = canvas.transact_mut();
        let dbs = txn.get_or_insert_map(roots::DATABASES);
        let skeleton = json!({"name": name, "icon": "database", "fields": fields,
            "order": [], "notes": {}, "view": "table", "views": {}});
        dbs.insert(&mut txn, db_id.as_str(), json_to_in("", &skeleton));
        if let Some(Out::YMap(db)) = dbs.get(&txn, &db_id) {
            db.insert(&mut txn, "rows", MapPrelim::default());
        }
    }
    let field_ids: Vec<Value> = fields.iter().map(|field| field["id"].clone()).collect();
    let row_ids = if rows.is_empty() {
        Vec::new()
    } else {
        upsert_rows(canvas, &db_id, &rows)?
    };
    Ok(json!({"dbId": db_id, "blockId": block, "fieldIds": field_ids, "rowIds": row_ids}))
}

fn import_sheet(canvas: &Doc, input: &Value) -> Result<Value, Failure> {
    let block = &input["block"];
    if !block["sheets"].is_object() || !block["order"].is_array() {
        return Err(bad_input("block must be a spreadsheet"));
    }
    let key = new_id("sh");
    let block_id = insert_block(
        canvas,
        input,
        json!({"type": misty_office::notes::model::export::SHEET_NODE, "attrs": {"sheetId": key}}),
    )?;
    {
        let mut txn = canvas.transact_mut();
        let sheets = txn.get_or_insert_map(roots::SHEETS);
        sheets.insert(&mut txn, key.as_str(), json_to_in("", block));
    }
    Ok(json!({"sheetId": key, "blockId": block_id}))
}

fn shift_pts(value: &mut Value, dx: f64, dy: f64) {
    if let Some(points) = value.as_array_mut() {
        for point in points.iter_mut() {
            if let Some(pair) = point.as_array_mut().filter(|pair| pair.len() == 2) {
                pair[0] = json!(pair[0].as_f64().unwrap_or(0.0) + dx);
                pair[1] = json!(pair[1].as_f64().unwrap_or(0.0) + dy);
            }
        }
    }
}

fn extent<'a>(list: impl Iterator<Item = &'a Value>) -> Option<(f64, f64, f64)> {
    let (mut x0, mut y0, mut x1) = (f64::MAX, f64::MAX, f64::MIN);
    for shape in list.filter(|shape| shape["type"] != "arrow") {
        let (x, y) = (
            shape["x"].as_f64().unwrap_or(0.0),
            shape["y"].as_f64().unwrap_or(0.0),
        );
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + shape["w"].as_f64().unwrap_or(0.0));
    }
    (x0 < f64::MAX).then_some((x0, y0, x1))
}

fn import_board(canvas: &Doc, input: &Value) -> Result<Value, Failure> {
    let shapes = input["shapes"]
        .as_array()
        .filter(|list| !list.is_empty())
        .ok_or_else(|| bad_input("nothing to import"))?;
    if shapes.len() > misty_office::notes::model::diagram_import::MAX_SHAPES {
        return Err(bad_input("too many shapes"));
    }
    let json = misty_office::notes::model::doc_to_json(canvas);
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut groups: HashMap<String, String> = HashMap::new();
    for shape in shapes {
        ids.insert(
            shape["id"].as_str().unwrap_or_default().to_string(),
            new_id("s"),
        );
    }
    let (sx, sy, _) = extent(shapes.iter()).unwrap_or((0.0, 0.0, 0.0));
    let (board_id, block, (tx, ty)) = match input["boardId"].as_str() {
        Some(id) => {
            let Some(board) = json["boards"].get(id).filter(|board| board.is_object()) else {
                return Err(not_found(format!("no board {id:?}")));
            };
            let at = board["shapes"]
                .as_object()
                .and_then(|map| extent(map.values()))
                .map_or((IMPORT_ORIGIN, IMPORT_ORIGIN), |(_, y0, x1)| {
                    (x1 + IMPORT_GAP, y0)
                });
            (id.to_string(), None, at)
        }
        None => {
            let id = new_id("bd");
            let block = insert_block(
                canvas,
                input,
                json!({"type": "board", "attrs": {"boardId": id}}),
            )?;
            let mut txn = canvas.transact_mut();
            let boards = txn.get_or_insert_map(roots::BOARDS);
            boards.insert(
                &mut txn,
                id.as_str(),
                json_to_in("", &json!({"shapes": {}, "order": []})),
            );
            (id, Some(block), (IMPORT_ORIGIN, IMPORT_ORIGIN))
        }
    };
    let (dx, dy) = (tx - sx, ty - sy);
    let mut placed: Vec<(String, Value)> = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let mut value = shape.clone();
        let id = ids[shape["id"].as_str().unwrap_or_default()].clone();
        if let Some(object) = value.as_object_mut() {
            object.remove("id");
        }
        for key in ["x", "y"] {
            if let Some(n) = value[key].as_f64() {
                value[key] = json!(n + if key == "x" { dx } else { dy });
            }
        }
        shift_pts(&mut value["pts"], dx, dy);
        shift_pts(&mut value["via"], dx, dy);
        for end in ["start", "end"] {
            let bound = value[end]["shapeId"]
                .as_str()
                .and_then(|shape| ids.get(shape))
                .cloned();
            match bound {
                Some(next) => value[end]["shapeId"] = json!(next),
                None => {
                    if let Some(object) = value.as_object_mut() {
                        object.remove(end);
                    }
                }
            }
        }
        if let Some(group) = value["group"].as_str().map(str::to_string) {
            let next = groups.entry(group).or_insert_with(|| new_id("g")).clone();
            value["group"] = json!(next);
        }
        if let Some(parent) = value["props"]["parent"]
            .as_str()
            .and_then(|parent| ids.get(parent))
            .cloned()
        {
            value["props"]["parent"] = json!(parent);
        }
        placed.push((id, value));
    }
    {
        let mut txn = canvas.transact_mut();
        let boards = txn.get_or_insert_map(roots::BOARDS);
        let board = sub_map(&txn, &boards, &board_id)
            .ok_or_else(|| not_found(format!("no board {board_id:?}")))?;
        let shapes_map = match sub_map(&txn, &board, "shapes") {
            Some(map) => map,
            None => board.insert(&mut txn, "shapes", MapPrelim::default()),
        };
        let order = match sub_array(&txn, &board, "order") {
            Some(list) => list,
            None => board.insert(&mut txn, "order", yrs::ArrayPrelim::default()),
        };
        for (id, value) in &placed {
            let entry = shapes_map.insert(&mut txn, id.as_str(), MapPrelim::default());
            for (key, field) in value.as_object().into_iter().flatten() {
                if key == "props" && field.is_object() {
                    let props = entry.insert(&mut txn, "props", MapPrelim::default());
                    for (prop, prop_value) in field.as_object().into_iter().flatten() {
                        props.insert(&mut txn, prop.as_str(), json_to_any(prop_value));
                    }
                } else {
                    entry.insert(&mut txn, key.as_str(), json_to_any(field));
                }
            }
            order.push_back(&mut txn, Any::from(id.as_str()));
        }
    }
    let created: Vec<&String> = placed.iter().map(|(id, _)| id).collect();
    Ok(json!({"boardId": board_id, "blockId": block, "shapeIds": created}))
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|row| !(row.len() == 1 && row[0].trim().is_empty()));
    rows
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&text[5..7].parse::<u32>().unwrap_or(0))
        && (1..=31).contains(&text[8..10].parse::<u32>().unwrap_or(0))
}

fn as_bool(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "true" | "yes" => Some(true),
        "false" | "no" => Some(false),
        _ => None,
    }
}

fn as_number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn detect(values: &[&str]) -> &'static str {
    let filled: Vec<&str> = values
        .iter()
        .copied()
        .filter(|value| !value.is_empty())
        .collect();
    if filled.is_empty() {
        return "text";
    }
    if filled.iter().all(|value| as_number(value).is_some()) {
        return "number";
    }
    if filled.iter().all(|value| is_date(value)) {
        return "date";
    }
    if filled.iter().all(|value| as_bool(value).is_some()) {
        return "checkbox";
    }
    let distinct: HashSet<&str> = filled.iter().copied().collect();
    if distinct.len() <= SELECT_MAX_OPTIONS && distinct.len() * 2 <= filled.len() {
        return "select";
    }
    "text"
}

fn csv_to_database(text: &str, chosen: Option<&[String]>) -> Result<Value, Failure> {
    let records = parse_csv(text);
    let Some((header, data)) = records.split_first() else {
        return Err(invalid("the CSV is empty"));
    };
    if header.len() > MAX_IMPORT_COLUMNS {
        return Err(too_large(format!("at most {MAX_IMPORT_COLUMNS} columns")));
    }
    if data.len() > MAX_IMPORT_ROWS {
        return Err(too_large(format!("at most {MAX_IMPORT_ROWS} rows")));
    }
    let mut seen = HashSet::new();
    let names: Vec<String> = header
        .iter()
        .enumerate()
        .map(|(i, heading)| {
            let base = match heading.trim() {
                "" => format!("Column {}", i + 1),
                trimmed => trimmed.chars().take(100).collect(),
            };
            let mut name = base.clone();
            let mut n = 2;
            while !seen.insert(name.to_lowercase()) {
                name = format!("{base} {n}");
                n += 1;
            }
            name
        })
        .collect();
    fn cell(row: &[String], column: usize) -> &str {
        row.get(column).map_or("", |value| value.trim())
    }
    if let Some(chosen) = chosen {
        if chosen.len() != names.len() {
            return Err(invalid(format!(
                "types has {} entries for {} columns",
                chosen.len(),
                names.len()
            )));
        }
        if chosen[0] != "title"
            || chosen[1..]
                .iter()
                .any(|kind| !CSV_TYPES.contains(&kind.as_str()))
        {
            return Err(invalid(format!(
                "types: the first column is title, the others one of {CSV_TYPES:?}"
            )));
        }
    }
    let mut fields = Vec::new();
    let mut types = Vec::new();
    for (column, name) in names.iter().enumerate() {
        let values: Vec<&str> = data.iter().map(|row| cell(row, column)).collect();
        let kind = match chosen {
            Some(chosen) => CSV_TYPES
                .iter()
                .copied()
                .find(|kind| *kind == chosen[column])
                .unwrap_or("title"),
            None if column == 0 => "title",
            None => detect(&values),
        };
        let mut field = json!({"name": name, "type": kind});
        if kind == "select" {
            let mut options: Vec<&str> = Vec::new();
            for value in values.iter().filter(|value| !value.is_empty()) {
                if !options.contains(value) {
                    options.push(value);
                }
            }
            field["options"] = json!(options);
        }
        fields.push(field);
        types.push(kind);
    }
    let rows: Vec<Value> = data
        .iter()
        .map(|row| {
            let mut values = JsonMap::new();
            for (column, name) in names.iter().enumerate() {
                let value = cell(row, column);
                if value.is_empty() {
                    continue;
                }
                let value = match types[column] {
                    "number" => as_number(value).map_or(json!(value), |n| json!(n)),
                    "checkbox" => json!(as_bool(value).unwrap_or(false)),
                    _ => json!(value),
                };
                values.insert(name.clone(), value);
            }
            json!({"values": values})
        })
        .collect();
    Ok(json!({"fields": fields, "rows": rows}))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportOptions {
    format: String,
    #[serde(default)]
    block_id: Option<String>,
    #[serde(default)]
    board_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    types: Option<String>,
    #[serde(default)]
    page: Option<usize>,
    #[serde(default)]
    dry_run: bool,
}

fn import_diagram(
    state: &[u8],
    options: &ImportOptions,
    format: misty_office::notes::model::diagram_import::Format,
    body: &[u8],
) -> Result<Value, Failure> {
    let converted =
        misty_office::notes::model::diagram_import::convert(format, body, options.page.unwrap_or(0))
            .map_err(|err| {
                if err.code == "too_large" {
                    too_large(err.message)
                } else {
                    invalid(err.message)
                }
            })?;
    if options.dry_run {
        return Ok(json!({
            "update": [],
            "result": {"format": options.format, "dryRun": true, "report": converted.report},
        }));
    }
    if converted.shapes.is_empty() {
        return Err(invalid("There is nothing on this page to import."));
    }
    let mut input = json!({"shapes": converted.shapes});
    if let Some(board) = &options.board_id {
        input["boardId"] = json!(board);
    } else if let Some(id) = &options.block_id {
        input["afterBlockId"] = json!(id);
    }
    changed(state, |canvas| {
        let made = import_board(canvas, &input)?;
        let blocks: Vec<Value> = made["blockId"]
            .as_str()
            .map(|block| json!(block))
            .into_iter()
            .collect();
        Ok(json!({
            "format": options.format,
            "boardId": made["boardId"],
            "blockIds": blocks,
            "shapeIds": made["shapeIds"],
            "shapes": converted.report["counts"]["shapes"],
            "connectors": converted.report["counts"]["connectors"],
            "report": converted.report,
        }))
    })
}

fn import(state: &[u8], body: &[u8], options: &ImportOptions) -> Result<Value, Failure> {
    if !IMPORT_FORMATS.contains(&options.format.as_str())
        && misty_office::notes::model::diagram_import::Format::parse(&options.format).is_none()
    {
        return Err(invalid(format!(
            "format must be one of {}",
            IMPORT_FORMATS.join(", ")
        )));
    }
    if body.len() > MAX_IMPORT_BYTES {
        return Err(too_large(format!(
            "imports are at most {MAX_IMPORT_BYTES} bytes"
        )));
    }
    if let Some(format) = misty_office::notes::model::diagram_import::Format::parse(&options.format) {
        return import_diagram(state, options, format, body);
    }
    if matches!(options.format.as_str(), "xlsx" | "ods") {
        let block =
            misty_office::notes::model::export::sheet_from_file(body, &options.format).map_err(invalid)?;
        let sheets = block["order"].as_array().map_or(0, Vec::len);
        let mut input = json!({ "block": block });
        if let Some(id) = &options.block_id {
            input["afterBlockId"] = json!(id);
        }
        return changed(state, |canvas| {
            let made = import_sheet(canvas, &input)?;
            Ok(
                json!({"format": options.format, "sheets": sheets, "sheetId": made["sheetId"], "blockIds": [made["blockId"]]}),
            )
        });
    }
    let text = std::str::from_utf8(body).map_err(|_| invalid("the file must be UTF-8 text"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match options.format.as_str() {
        "md" | "html" => {
            let parsed = if options.format == "md" {
                misty_office::notes::model::import::markdown_to_json(text)
            } else {
                misty_office::notes::model::html::html_to_json(text)
            };
            let blocks = parsed["content"].as_array().cloned().unwrap_or_default();
            if blocks.is_empty() {
                return Err(invalid("nothing to import"));
            }
            let n = blocks.len();
            let op = match &options.block_id {
                Some(id) => PatchOp::InsertAfter {
                    block_id: id.clone(),
                    markdown: None,
                    blocks: Some(blocks),
                },
                None => PatchOp::Append {
                    markdown: None,
                    blocks: Some(blocks),
                },
            };
            changed(state, |canvas| {
                let out =
                    apply_patch(canvas, &[op], &mut || new_id("b")).map_err(|err| match err {
                        err @ PatchError::NotFound(..) => {
                            fail(404, "BLOCK_NOT_FOUND", err.to_string())
                        }
                        err => fail(400, "PATCH_INVALID", err.to_string()),
                    })?;
                apply_bytes(canvas, &out.update)?;
                Ok(json!({"format": options.format, "blocks": n, "blockIds": out.block_ids}))
            })
        }
        _ => {
            let chosen: Option<Vec<String>> = match options.types.as_deref() {
                None | Some("") => None,
                Some(types) => Some(
                    serde_json::from_str(types)
                        .map_err(|_| invalid("types must be a JSON array of strings"))?,
                ),
            };
            let mut input = csv_to_database(text, chosen.as_deref())?;
            input["name"] = json!(options.name.as_deref().unwrap_or("Imported table"));
            if let Some(id) = &options.block_id {
                input["afterBlockId"] = json!(id);
            }
            let rows = input["rows"].as_array().map_or(0, Vec::len);
            changed(state, |canvas| {
                let made = create_db(canvas, &input)?;
                Ok(
                    json!({"format": "csv", "rows": rows, "dbId": made["dbId"], "blockIds": [made["blockId"]]}),
                )
            })
        }
    }
}

#[tauri::command]
pub(crate) async fn canvas_server_import(
    state: Vec<u8>,
    bytes: Vec<u8>,
    options: ImportOptions,
) -> Result<Value, Failure> {
    blocking(move || import(&state, &bytes, &options)).await
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IconOptions {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    keywords: Option<String>,
    #[serde(default)]
    replace: Option<String>,
    #[serde(default)]
    dry_run: bool,
    by: String,
    by_name: String,
}

fn icon_refusal(err: String) -> Failure {
    fail(422, "limit", err)
}

fn keywords(text: Option<&str>) -> Vec<String> {
    text.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect()
}

fn icon_upload(state: &[u8], body: &[u8], options: &IconOptions) -> Result<Value, Failure> {
    if body.len() > 2 * icon_clean::MAX_INPUT {
        return Err(fail(
            413,
            "too_large",
            "This file is over 256 KB. Icons must be 256 KB or smaller.",
        ));
    }
    let cleaned = icon_clean::clean(body).map_err(|refusal| {
        let status = if refusal.code == "too_large" {
            413
        } else {
            422
        };
        fail(status, refusal.code, refusal.message)
    })?;
    let data = base64::engine::general_purpose::STANDARD.encode(&cleaned.data);
    let format = match cleaned.format {
        icon_clean::Format::Svg => "svg",
        icon_clean::Format::Png => "png",
    };
    let mut out = json!({
        "format": format, "width": cleaned.width, "height": cleaned.height, "bytes": cleaned.data.len(),
        "removed": cleaned.removed,
        "dataUrl": format!("data:{};base64,{data}", cleaned.format.mime()),
    });
    if options.dry_run {
        return Ok(json!({ "update": [], "result": out }));
    }
    let (id, op) = match options.replace.as_deref() {
        Some(id) => (
            id.to_string(),
            IconOp::Replace {
                id: id.to_string(),
                format: format.into(),
                data,
                width: cleaned.width,
                height: cleaned.height,
            },
        ),
        None => {
            let name =
                misty_office::notes::model::doc_icons::tidy_name(options.name.as_deref().unwrap_or(""));
            if name.is_empty() {
                return Err(fail(400, "name_required", "Give the icon a name."));
            }
            let id = format!("i{}", ulid());
            (
                id.clone(),
                IconOp::Add {
                    id,
                    name,
                    keywords: keywords(options.keywords.as_deref()),
                    format: format.into(),
                    data,
                    width: cleaned.width,
                    height: cleaned.height,
                    by: options.by.clone(),
                    by_name: options.by_name.clone(),
                    at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                },
            )
        }
    };
    out["id"] = json!(id);
    changed(state, |canvas| {
        let update = misty_office::notes::model::doc_icons::apply(canvas, &op).map_err(icon_refusal)?;
        apply_bytes(canvas, &update)?;
        Ok(out)
    })
}

#[tauri::command]
pub(crate) async fn canvas_server_icon_upload(
    state: Vec<u8>,
    bytes: Vec<u8>,
    options: IconOptions,
) -> Result<Value, Failure> {
    blocking(move || icon_upload(&state, &bytes, &options)).await
}

fn icon_change(state: &[u8], id: &str, body: &Value) -> Result<Value, Failure> {
    let op = if body["remove"] == true {
        IconOp::Remove { id: id.to_string() }
    } else {
        let name = misty_office::notes::model::doc_icons::tidy_name(body["name"].as_str().unwrap_or(""));
        if name.is_empty() {
            return Err(fail(400, "name_required", "Give the icon a name."));
        }
        let keywords: Vec<String> = body["keywords"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|word| word.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        IconOp::Rename {
            id: id.to_string(),
            name,
            keywords,
        }
    };
    changed(state, |canvas| {
        let update = misty_office::notes::model::doc_icons::apply(canvas, &op).map_err(icon_refusal)?;
        apply_bytes(canvas, &update)?;
        Ok(json!({"id": id}))
    })
}

#[tauri::command]
pub(crate) async fn canvas_server_icon_change(
    state: Vec<u8>,
    id: String,
    body: Value,
) -> Result<Value, Failure> {
    blocking(move || icon_change(&state, &id, &body)).await
}

fn board_export(
    state: &[u8],
    board_id: &str,
    format: &str,
    ids: Option<Vec<String>>,
) -> Result<Value, Failure> {
    let kind = misty_office::notes::model::diagram_export::Format::parse(format).ok_or_else(|| {
        fail(
            404,
            "FORMAT_UNSUPPORTED",
            "supported: <boardId>.svg, <boardId>.png, <boardId>.drawio, <boardId>.mmd",
        )
    })?;
    let canvas = doc::from_state(state).map_err(|message| fail(400, "BAD_STATE", message))?;
    let json = misty_office::notes::model::doc_to_json(&canvas);
    if !json["boards"][board_id].is_object() {
        return Err(fail(404, "BOARD_NOT_FOUND", "no such board in this canvas"));
    }
    let only: Option<HashSet<String>> =
        ids.map(|list| list.into_iter().filter(|id| !id.is_empty()).collect());
    let out = misty_office::notes::model::diagram_export::export(kind, &json, board_id, only.as_ref())
        .ok_or_else(|| fail(500, "INTERNAL", "board vanished"))?;
    let name = json["boards"][board_id]["name"]
        .as_str()
        .unwrap_or("board")
        .to_string();
    Ok(json!({"text": out.text, "report": out.report, "name": name}))
}

#[tauri::command]
pub(crate) async fn canvas_server_board_export(
    state: Vec<u8>,
    board_id: String,
    format: String,
    ids: Option<Vec<String>>,
) -> Result<Value, Failure> {
    blocking(move || board_export(&state, &board_id, &format, ids)).await
}
