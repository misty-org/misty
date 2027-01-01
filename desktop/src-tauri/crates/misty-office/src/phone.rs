//! The phone's way in. It sends one JSON request and gets one JSON answer: `{"ok": …}` or
//! `{"error": "…"}`. Files and pictures go by path, so their bytes never cross into JavaScript.

use std::ffi::{CStr, CString, c_char};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use base64::Engine as _;
use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageEncoder};
use serde_json::{Value, json};

use crate::{docs, sheets, slides};

/// A photo with its pixels the way it is meant to be seen. A phone's camera leaves them as the
/// sensor had them and writes down how to turn them, which documents don't read.
fn upright(bytes: Vec<u8>) -> Vec<u8> {
    turned(&bytes).unwrap_or(bytes)
}

/// The photo turned, or nothing when it is upright already or isn't one a camera makes.
fn turned(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = JpegDecoder::new(Cursor::new(bytes)).ok()?;
    let turn = decoder.orientation().ok()?;
    if turn == Orientation::NoTransforms {
        return None;
    }
    let colors = decoder.icc_profile().ok().flatten();
    let mut photo = DynamicImage::from_decoder(decoder).ok()?;
    photo.apply_orientation(turn);
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 90);
    if let Some(colors) = colors {
        encoder.set_icc_profile(colors).ok()?;
    }
    photo.write_with_encoder(encoder).ok()?;
    Some(out)
}

/// Answers one request. The answer must be given back to [`misty_office_free`].
///
/// # Safety
///
/// `ask` must point to text that ends in a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misty_office_call(ask: *const c_char) -> *mut c_char {
    let answer = if ask.is_null() {
        json!({ "error": "Nothing was asked." })
    } else {
        // SAFETY: the caller promises text that ends in a zero byte.
        call(&unsafe { CStr::from_ptr(ask) }.to_string_lossy())
    };
    // JSON escapes a zero byte, so its text never holds one.
    CString::new(answer.to_string())
        .unwrap_or_default()
        .into_raw()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn misty_office_free(answer: *mut c_char) {
    if !answer.is_null() {
        // SAFETY: it came from `misty_office_call`, and is given back once.
        drop(unsafe { CString::from_raw(answer) });
    }
}

pub fn call(ask: &str) -> Value {
    let Ok(ask) = serde_json::from_str::<Value>(ask) else {
        return json!({ "error": "The request wasn't readable." });
    };
    match catch_unwind(AssertUnwindSafe(|| run(&ask))) {
        Ok(Ok(answer)) => json!({ "ok": answer }),
        Ok(Err(message)) => json!({ "error": message }),
        Err(_) => {
            let session = text(&ask, "session");
            match text(&ask, "kind") {
                "docs" => docs::phone::drop_broken(session),
                "sheets" => sheets::phone::drop_broken(session),
                _ => slides::phone::drop_broken(session),
            }
            json!({ "error": "This file couldn't be read." })
        }
    }
}

fn text<'a>(ask: &'a Value, name: &str) -> &'a str {
    ask[name].as_str().unwrap_or("")
}

fn whole(ask: &Value, name: &str) -> i64 {
    ask[name].as_f64().unwrap_or(0.0).round() as i64
}

fn index(ask: &Value, name: &str) -> u32 {
    u32::try_from(whole(ask, name)).unwrap_or(0)
}

fn run(ask: &Value) -> Result<Value, String> {
    let kind = text(ask, "kind");
    if !matches!(kind, "docs" | "sheets" | "slides") {
        return Err("Misty has no engine for this file.".into());
    }
    let session = text(ask, "session");
    let id = || session.to_string();
    match text(ask, "do") {
        "open" => open(kind, ask),
        "info" => info(kind, session),
        "close" => match kind {
            "docs" => docs::close(id()),
            "sheets" => sheets::close(id()),
            _ => slides::close(id()),
        }
        .map(|()| Value::Null),
        "act" => {
            let action = text(ask, "action");
            let mut payload = match &ask["payload"] {
                Value::Null => json!({}),
                given => given.clone(),
            };
            if let Some(path) = payload["picture"].as_str() {
                let bytes = std::fs::read(path).map_err(|_| "This picture isn't on this phone.")?;
                let bytes = base64::engine::general_purpose::STANDARD.encode(upright(bytes));
                payload[if kind == "docs" {
                    "bytesBase64"
                } else {
                    "dataBase64"
                }] = json!(bytes);
            }
            match kind {
                "docs" => docs::phone::act(session, action, &payload),
                "sheets" => sheets::phone::act(session, action, &payload),
                _ => slides::phone::act(session, action, &payload),
            }
        }
        "undo" | "redo" if kind == "sheets" => {
            sheets::phone::history(session, text(ask, "do") == "undo")
        }
        "undo" => {
            match kind {
                "docs" => docs::undo(id()),
                _ => slides::undo(id()),
            }?;
            info(kind, session)
        }
        "redo" => {
            match kind {
                "docs" => docs::redo(id()),
                _ => slides::redo(id()),
            }?;
            info(kind, session)
        }
        "layOut" if kind == "docs" => docs::phone::lay_out(
            session,
            whole(ask, "width") as i32,
            whole(ask, "height") as i32,
            whole(ask, "gutter") as i32,
        ),
        "writing" if kind == "docs" => docs::phone::writing(session),
        "styles" if kind == "docs" => docs::phone::styles(session),
        "slide" if kind == "slides" => slides::phone::slide(session, index(ask, "index") as usize),
        "words" if kind == "slides" => slides::phone::words(
            session,
            index(ask, "index") as usize,
            index(ask, "node"),
            index(ask, "start") as usize,
            index(ask, "end") as usize,
        ),
        "linkAt" if kind == "docs" => docs::phone::link_at(
            session,
            index(ask, "page"),
            whole(ask, "x") as i32,
            whole(ask, "y") as i32,
        ),
        "grid" if kind == "sheets" => sheets::phone::grid(session, index(ask, "sheet") as usize),
        "cell" if kind == "sheets" => sheets::phone::cell(
            session,
            index(ask, "sheet") as usize,
            index(ask, "row"),
            index(ask, "col"),
        ),
        "draw" => write(ask, &draw(kind, session, ask)?),
        "save" => {
            let format = text(ask, "format").to_string();
            let bytes = match kind {
                "docs" => docs::export(id(), format),
                "sheets" => sheets::export(id(), format),
                _ => slides::export(id(), format, None, None),
            }?;
            write(ask, &bytes)
        }
        other => Err(format!("{kind} can't do “{other}”.")),
    }
}

/// Opens the file at `path`, or a new one without a path.
fn open(kind: &str, ask: &Value) -> Result<Value, String> {
    let bytes = match text(ask, "path") {
        "" => None,
        path => Some(std::fs::read(path).map_err(|_| "This file isn't on this phone.")?),
    };
    let author = ask["author"].as_str().map(str::to_string);
    let opened = match kind {
        "docs" => docs::open(bytes, author),
        "sheets" => sheets::open(bytes, ask["name"].as_str().map(str::to_string), author),
        _ => slides::open(bytes, author, None),
    }?;
    let session = opened["sessionId"].as_str().unwrap_or("");
    if kind == "sheets" {
        sheets::phone::fit(session)?;
    }
    Ok(json!({ "session": session, "info": info(kind, session)? }))
}

fn info(kind: &str, session: &str) -> Result<Value, String> {
    match kind {
        "docs" => docs::phone::info(session),
        "sheets" => sheets::phone::info(session),
        _ => slides::phone::info(session),
    }
}

fn draw(kind: &str, session: &str, ask: &Value) -> Result<Vec<u8>, String> {
    let (at, width) = (index(ask, "index"), index(ask, "width"));
    match kind {
        "docs" => match text(ask, "table") {
            "" => docs::phone::draw(session, at, width),
            table => docs::phone::draw_table(session, at, table, width),
        },
        "sheets" => sheets::phone::draw(
            session,
            at as usize,
            [
                whole(ask, "x"),
                whole(ask, "y"),
                whole(ask, "width"),
                whole(ask, "height"),
            ],
            ask["scale"].as_f64().unwrap_or(1.0),
        ),
        _ => slides::export(session.into(), "png".into(), Some(at), Some(width)),
    }
}

/// Writes to a name of its own first, so a file is never seen half written.
fn write(ask: &Value, bytes: &[u8]) -> Result<Value, String> {
    let to = text(ask, "to");
    let part = format!("{to}.{}.part", uuid::Uuid::new_v4().simple());
    std::fs::write(&part, bytes)
        .and_then(|()| std::fs::rename(&part, to))
        .map_err(|_| "There isn't room to save this on the phone.")?;
    Ok(json!({ "size": bytes.len() }))
}

/// A page's pixels as a PNG, packed quickly rather than small. A page has no see-through parts.
pub(crate) fn png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let solid: Vec<u8> = rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&solid))
        .map_err(|error| error.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(ask: Value) -> Value {
        let mut answer = call(&ask.to_string());
        assert!(answer.get("error").is_none(), "{ask}: {answer}");
        answer["ok"].take()
    }

    fn place(name: &str) -> String {
        let folder = std::env::temp_dir().join(format!("misty-office-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(name).to_string_lossy().into_owned()
    }

    fn is_png(path: &str) -> bool {
        std::fs::read(path).unwrap().starts_with(b"\x89PNG")
    }

    #[test]
    fn a_doc_is_written_undone_saved_and_read_again() {
        let doc = ok(json!({ "do": "open", "kind": "docs" }));
        let id = &doc["session"];
        let typed = json!({ "text": "Winter launch plan" });
        ok(
            json!({ "do": "act", "kind": "docs", "session": id, "action": "insertText", "payload": typed }),
        );
        assert_eq!(
            ok(json!({ "do": "undo", "kind": "docs", "session": id }))["words"],
            0
        );
        assert_eq!(
            ok(json!({ "do": "redo", "kind": "docs", "session": id }))["words"],
            3
        );
        let file = place("plan.docx");
        ok(json!({ "do": "save", "kind": "docs", "session": id, "format": "docx", "to": file }));
        ok(json!({ "do": "close", "kind": "docs", "session": id }));

        let again = ok(json!({ "do": "open", "kind": "docs", "path": file }));
        assert_eq!(again["info"]["words"], 3);
        let id = &again["session"];
        let read = ok(
            json!({ "do": "layOut", "kind": "docs", "session": id, "width": 5000, "height": 12000, "gutter": 250 }),
        );
        assert_eq!(read["reading"], true);
        let picture = place("page.png");
        ok(
            json!({ "do": "draw", "kind": "docs", "session": id, "index": 0, "width": 800, "to": picture }),
        );
        assert!(is_png(&picture));
        // Editing works in the reading layout too, and saving from it keeps the document's pages.
        ok(
            json!({ "do": "act", "kind": "docs", "session": id, "action": "insertText", "payload": { "text": "The " } }),
        );
        ok(json!({ "do": "save", "kind": "docs", "session": id, "format": "docx", "to": file }));
        let last = ok(json!({ "do": "open", "kind": "docs", "path": file }));
        assert_eq!(last["info"]["words"], 4);
        assert_eq!(last["info"]["pages"][0], doc["info"]["pages"][0]);
    }

    #[test]
    fn a_photo_is_turned_the_way_it_was_taken() {
        // White on the left and black on the right, as the sensor had it.
        let photo =
            image::RgbImage::from_fn(32, 16, |x, _| image::Rgb([if x < 16 { 255 } else { 0 }; 3]));
        let taken = |turn: u8| {
            let mut out = Vec::new();
            let mut encoder = JpegEncoder::new(&mut out);
            // One entry, number 0x0112, that says how to turn it.
            let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
            exif.extend([turn, 0, 0, 0, 0, 0, 0]);
            encoder.set_exif_metadata(exif).unwrap();
            photo.write_with_encoder(encoder).unwrap();
            out
        };
        let seen = |bytes: Vec<u8>| image::load_from_memory(&upright(bytes)).unwrap().to_luma8();
        let straight = taken(1);
        assert_eq!(upright(straight.clone()), straight);
        let around = seen(taken(3));
        assert!(around[(2, 8)][0] < 50 && around[(29, 8)][0] > 200);
        // Held upright: what was on the left goes to the top.
        let portrait = seen(taken(6));
        assert_eq!(portrait.dimensions(), (16, 32));
        assert!(portrait[(8, 2)][0] > 200 && portrait[(8, 29)][0] < 50);
        assert_eq!(upright(b"not a photo".to_vec()), b"not a photo");
    }

    #[test]
    fn a_link_is_added_changed_from_its_middle_and_taken_away() {
        let doc = ok(json!({ "do": "open", "kind": "docs" }));
        let act = |action: &str, payload: Value| {
            ok(
                json!({ "do": "act", "kind": "docs", "session": doc["session"], "action": action, "payload": payload }),
            )["writing"]
                .take()
        };
        act(
            "type",
            json!({ "start": 0, "end": 0, "text": "See the launch plan today" }),
        );
        act("select", json!({ "start": 8, "end": 19 }));
        act("setLink", json!({ "url": "https://one.example" }));
        let inside = act("select", json!({ "start": 12, "end": 12 }));
        assert_eq!(inside["link"], "https://one.example");
        act("setLink", json!({ "url": "https://two.example" }));
        let start = act("select", json!({ "start": 9, "end": 9 }));
        assert_eq!(start["link"], "https://two.example");
        let end = act("select", json!({ "start": 18, "end": 18 }));
        assert_eq!(end["link"], "https://two.example");
        // From a caret, writing goes on behind the link instead of over it.
        let changed = act("setLink", json!({ "url": "https://three.example" }));
        assert_eq!(
            (&changed["start"], &changed["end"]),
            (&json!(19), &json!(19))
        );
        act("setLink", json!({ "url": "" }));
        let plain = act("select", json!({ "start": 12, "end": 12 }));
        assert_eq!(plain["link"], Value::Null);
        assert_eq!(plain["text"], "See the launch plan today");
    }

    #[test]
    fn a_sheet_recalculates_saves_and_is_drawn() {
        let book = ok(json!({ "do": "open", "kind": "sheets" }));
        let id = &book["session"];
        let edits = json!({ "edits": [
            { "row": 0, "col": 0, "input": "12" },
            { "row": 1, "col": 0, "input": "=A1*2" },
        ] });
        ok(
            json!({ "do": "act", "kind": "sheets", "session": id, "action": "setCells", "payload": edits }),
        );
        let file = place("stock.xlsx");
        ok(json!({ "do": "save", "kind": "sheets", "session": id, "format": "xlsx", "to": file }));
        let again =
            ok(json!({ "do": "open", "kind": "sheets", "path": file, "name": "stock.xlsx" }));
        let id = &again["session"];
        let cell = ok(
            json!({ "do": "cell", "kind": "sheets", "session": id, "sheet": 0, "row": 1, "col": 0 }),
        );
        assert_eq!(
            (&cell["display"], &cell["input"]),
            (&json!("24"), &json!("=A1*2"))
        );
        assert!(cell["style"].is_null());
        ok(
            json!({ "do": "act", "kind": "sheets", "session": id, "action": "applyStyle", "payload": { "r1": 1, "c1": 0, "patch": { "bold": true } } }),
        );
        let bold = ok(
            json!({ "do": "cell", "kind": "sheets", "session": id, "sheet": 0, "row": 1, "col": 0 }),
        );
        assert_eq!(bold["style"]["bold"], true);
        let grid = ok(json!({ "do": "grid", "kind": "sheets", "session": id, "sheet": 0 }));
        assert_eq!(grid["usedRows"], 2);
        let picture = place("tile.png");
        ok(
            json!({ "do": "draw", "kind": "sheets", "session": id, "index": 0, "x": 0, "y": 0, "width": 256, "height": 256, "scale": 2, "to": picture }),
        );
        assert!(is_png(&picture));
    }

    #[test]
    fn a_sheet_moves_cells_and_keeps_formats() {
        let book = ok(json!({ "do": "open", "kind": "sheets" }));
        let id = &book["session"];
        let ask = |action: &str, payload: Value| {
            call(
                &json!({ "do": "act", "kind": "sheets", "session": id, "action": action, "payload": payload })
                    .to_string(),
            )
        };
        let act = |action: &str, payload: Value| {
            let answer = ask(action, payload);
            assert!(answer.get("error").is_none(), "{action}: {answer}");
        };
        let refused = |action: &str, payload: Value| {
            assert!(ask(action, payload).get("error").is_some(), "{action}");
        };
        let cell = |row: u32, col: u32| {
            ok(
                json!({ "do": "cell", "kind": "sheets", "session": id, "sheet": 0, "row": row, "col": col }),
            )
        };
        let write = |row: u32, col: u32, input: &str| {
            act("setCell", json!({ "row": row, "col": col, "input": input }))
        };
        write(3, 0, "four");
        write(4, 0, "five");
        // A cut whose cells moved since is pasted as a copy, so it clears nothing else.
        act("copyRange", json!({ "r1": 4, "c1": 0, "cut": true }));
        act("insertRows", json!({ "at": 1 }));
        act("pasteSpecial", json!({ "startRow": 1, "startCol": 0 }));
        for (row, input) in [(1, "five"), (4, "four"), (5, "five")] {
            assert_eq!(cell(row, 0)["input"], input);
        }
        act("copyRange", json!({ "r1": 1, "c1": 0, "cut": true }));
        act("pasteSpecial", json!({ "startRow": 1, "startCol": 1 }));
        assert_eq!(
            (&cell(1, 0)["input"], &cell(1, 1)["input"]),
            (&json!(""), &json!("five"))
        );

        // More decimals keep the currency, and a color in a format doesn't make it a date.
        write(0, 3, "1234");
        let code = "\"£\"#,##0;[Red]-\"£\"#,##0";
        act(
            "applyStyle",
            json!({ "r1": 0, "c1": 3, "patch": { "numberFormat": code } }),
        );
        act(
            "applyStyle",
            json!({ "r1": 0, "c1": 3, "patch": { "decimalsDelta": 1 } }),
        );
        let money = cell(0, 3);
        assert_eq!(
            (&money["display"], &money["input"]),
            (&json!("£1,234.0"), &json!("1234"))
        );

        // Filters say no for a column they don't reach.
        act(
            "toggleAutoFilter",
            json!({ "r1": 0, "c1": 1, "r2": 5, "c2": 2 }),
        );
        refused("getFilterColumnValues", json!({ "col": 0 }));
        refused("setFilterColumn", json!({ "col": 0, "values": ["five"] }));
        act("getFilterColumnValues", json!({ "col": 1 }));
    }

    #[test]
    fn a_csv_opens_with_columns_its_text_fits_in() {
        let file = place("requests.csv");
        let rows = "Day,Product\n1,\"A blanket, in a color with a long name\"\n";
        std::fs::write(&file, rows).unwrap();
        let book =
            ok(json!({ "do": "open", "kind": "sheets", "path": file, "name": "requests.csv" }));
        let id = &book["session"];
        let grid = ok(json!({ "do": "grid", "kind": "sheets", "session": id, "sheet": 0 }));
        let at = |line: usize| grid["cols"][line].as_f64().unwrap();
        assert_eq!(at(1), 64.0);
        assert!(at(2) - at(1) > 250.0);
        // A column that is added takes no width from the ones that move over for it.
        let wide = |line: usize| {
            let grid = ok(json!({ "do": "grid", "kind": "sheets", "session": id, "sheet": 0 }));
            grid["cols"][line + 1].as_f64().unwrap() - grid["cols"][line].as_f64().unwrap() > 250.0
        };
        ok(
            json!({ "do": "act", "kind": "sheets", "session": id, "action": "insertCols", "payload": { "at": 0 } }),
        );
        assert!(!wide(1) && wide(2));
        ok(json!({ "do": "undo", "kind": "sheets", "session": id }));
        assert!(wide(1) && !wide(2));
        ok(json!({ "do": "save", "kind": "sheets", "session": id, "format": "csv", "to": file }));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap().replace('\r', ""),
            rows
        );
    }

    #[test]
    fn a_deck_gains_a_slide_and_saves() {
        let deck = ok(json!({ "do": "open", "kind": "slides" }));
        let id = &deck["session"];
        let more = ok(
            json!({ "do": "act", "kind": "slides", "session": id, "action": "new_slide", "payload": { "at": 1 } }),
        );
        assert_eq!(more["info"]["slides"].as_array().unwrap().len(), 2);
        let file = place("deck.pptx");
        ok(json!({ "do": "save", "kind": "slides", "session": id, "format": "pptx", "to": file }));
        let again = ok(json!({ "do": "open", "kind": "slides", "path": file }));
        assert_eq!(again["info"]["slides"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_doc_is_written_from_the_keyboard() {
        let doc = ok(json!({ "do": "open", "kind": "docs" }));
        let act = |action: &str, payload: Value| {
            ok(
                json!({ "do": "act", "kind": "docs", "session": doc["session"], "action": action, "payload": payload }),
            )["writing"]
                .take()
        };
        let typed = |start: usize, end: usize, text: &str| {
            act("type", json!({ "start": start, "end": end, "text": text }))
        };
        // An emoji is two units to the keyboard and four bytes to the engine.
        typed(0, 0, "Snow 🏔️ in teh hills");
        let fixed = typed(12, 15, "the");
        assert_eq!(fixed["text"], "Snow 🏔️ in the hills");
        assert_eq!((&fixed["start"], &fixed["end"]), (&json!(15), &json!(15)));
        assert!(fixed["caret"]["height"].as_i64().unwrap() > 0);

        let word = act("select", json!({ "start": 0, "end": 4 }));
        assert_eq!(word["selected"].as_array().unwrap().len(), 1);
        assert_eq!(
            act("toggleFormat", json!({ "prop": "bold" }))["format"]["bold"],
            true
        );

        // Enter starts a paragraph, twice ends a list, and a backspace at the start goes back up.
        act("select", json!({ "start": 21, "end": 21 }));
        assert_eq!(typed(21, 21, "\n")["text"], "");
        act("toggleList", json!({ "kind": "bullet" }));
        typed(0, 0, "Boots");
        assert_eq!(typed(5, 5, "\n")["format"]["list"], "bullet");
        assert_eq!(typed(0, 0, "\n")["format"]["list"], "");
        let back = act("type", json!({ "back": true }));
        assert_eq!((&back["text"], &back["end"]), (&json!("Boots"), &json!(5)));

        // Both ends of a selection can be held, and typing replaces what is in more than one paragraph.
        act("selectAll", json!({}));
        let backward = act("holdEnd", json!({ "end": false }));
        let forward = act("holdEnd", json!({ "end": true }));
        assert!(forward["start"].is_null());
        for part in ["node", "text", "start", "end"] {
            assert_eq!(backward[part], forward[part], "{part}");
        }
        act("clearFormatting", json!({}));
        act("holdEnd", json!({ "end": false }));
        assert_eq!(
            act("holdEnd", json!({ "end": true }))["format"]["bold"],
            false
        );
        let all = typed(0, 0, "New");
        assert_eq!((&all["text"], &all["end"]), (&json!("New"), &json!(3)));
        // Nothing is before the first letter, so a backspace there leaves the text as it is.
        act("select", json!({ "start": 0, "end": 0 }));
        assert_eq!(act("type", json!({ "back": true }))["text"], "New");
    }

    #[test]
    fn a_doc_takes_lists_tables_pictures_and_styles() {
        let doc = ok(json!({ "do": "open", "kind": "docs" }));
        let act = |action: &str, payload: Value| {
            ok(
                json!({ "do": "act", "kind": "docs", "session": doc["session"], "action": action, "payload": payload }),
            )
        };
        let styles = ok(json!({ "do": "styles", "kind": "docs", "session": doc["session"] }));
        for style in ["heading 1", "Title"] {
            assert!(
                styles.as_array().unwrap().contains(&json!(style)),
                "{styles}"
            );
            let set = act("setStyle", json!({ "name": style }));
            assert_eq!(set["writing"]["format"]["style"], style);
        }
        act("type", json!({ "start": 0, "end": 0, "text": "Pack" }));
        act("toggleList", json!({ "kind": "checklist" }));
        let mark = act("toggleCheck", json!({ "page": 1, "xTwip": 0, "yTwip": 0 }));
        assert_eq!(mark["extra"]["ticked"], false);
        act("type", json!({ "start": 4, "end": 4, "text": "\n" }));
        act("type", json!({ "start": 0, "end": 0, "text": "\n" }));
        act("insertTable", json!({ "rows": 2, "cols": 2 }));
        let picture = place("dot.png");
        std::fs::write(&picture, png(8, 8, &[90; 256]).unwrap()).unwrap();
        act(
            "insertImage",
            json!({ "picture": picture, "mime": "image/png", "widthEmu": 914400, "heightEmu": 914400 }),
        );
        let size = |answer: &Value| answer["writing"]["object"]["width"].as_i64().unwrap();
        let page = ok(
            json!({ "do": "layOut", "kind": "docs", "session": doc["session"], "width": 5000, "height": 9000, "gutter": 250 }),
        );
        assert_eq!(page["reading"], true);
        let found = (0..60).find_map(|step| {
            let hit = act(
                "hitTest",
                json!({ "page": 1, "xTwip": 400, "yTwip": step * 100 }),
            );
            hit["writing"]["object"].is_object().then_some(hit)
        });
        let small = size(&found.expect("the picture is on the page"));
        let large = size(&act("scaleObject", json!({ "by": 1.5 })));
        assert!((large - small * 3 / 2).abs() <= 2, "{small} {large}");
        let file = place("pack.docx");
        ok(
            json!({ "do": "save", "kind": "docs", "session": doc["session"], "format": "docx", "to": file }),
        );
        assert!(std::fs::metadata(&file).unwrap().len() > 2000);
    }

    #[test]
    fn a_slide_is_described_and_written_on() {
        let deck = ok(json!({ "do": "open", "kind": "slides" }));
        let act = |action: &str, payload: Value| {
            ok(
                json!({ "do": "act", "kind": "slides", "session": deck["session"], "action": action, "payload": payload }),
            )["extra"]
                .take()
        };
        let slide = || {
            ok(json!({ "do": "slide", "kind": "slides", "session": deck["session"], "index": 0 }))
        };
        let made = act(
            "insert_shape",
            json!({ "kind": "textbox", "x": 914400, "y": 914400, "cx": 5486400, "cy": 914400 }),
        );
        let shape = slide()["shapes"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(
            (&shape["node"], &shape["length"]),
            (&made["node"], &json!(0))
        );
        let at = |more: Value| {
            let mut all =
                json!({ "part": shape["part"], "node": shape["node"], "start": 0, "end": 0 });
            all.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            all
        };
        act("text_insert", at(json!({ "text": "Warm\nand dry" })));
        act("text_toggle", at(json!({ "end": 4, "toggle": 0 })));
        act(
            "text_set_paragraphs",
            at(json!({ "what": 1, "value": "on" })),
        );
        let words = |start: usize, end: usize| {
            ok(
                json!({ "do": "words", "kind": "slides", "session": deck["session"], "index": 0, "node": shape["node"], "start": start, "end": end }),
            )
        };
        let first = words(0, 4);
        assert_eq!(first["text"], "Warm\nand dry");
        assert_eq!(
            (&first["format"]["bold"], &first["format"]["list"]),
            (&json!(true), &json!("bullet"))
        );
        assert_eq!(first["selected"].as_array().unwrap().len() % 4, 0);
        assert_eq!(words(12, 12)["format"]["bold"], false);
        assert_eq!(words(12, 12)["caret"].as_array().unwrap().len(), 4);

        let table = act("insert_table", json!({ "rows": 2, "cols": 3 }));
        act(
            "set_table_cell_text",
            json!({ "node": table["node"], "row": 1, "col": 2, "text": "12" }),
        );
        let shown = slide()["shapes"].as_array().unwrap().last().unwrap()["table"].clone();
        assert_eq!(shown["cells"][1][2], "12");
        assert_eq!(
            (shown["cols"].as_array().unwrap().len(), &shown["rows"][2]),
            (4, &json!(1.0))
        );
        // Its place reaches its last row, even when the file's frame is shorter.
        let table = || {
            slide()["shapes"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()
                .clone()
        };
        let before = table();
        act(
            "set_transform",
            json!({ "node": before["node"], "x": before["x"], "y": before["y"], "cx": before["width"], "cy": 9525, "rotation": 0 }),
        );
        assert!(table()["height"].as_i64().unwrap() > 9525);
    }

    #[test]
    fn a_bad_file_is_refused_and_the_next_one_opens() {
        let file = place("notes.docx");
        std::fs::write(&file, b"PK\x03\x04 and then nothing").unwrap();
        assert!(
            call(&json!({ "do": "open", "kind": "docs", "path": file }).to_string())["error"]
                .is_string()
        );
        ok(json!({ "do": "open", "kind": "docs" }));
    }
}
