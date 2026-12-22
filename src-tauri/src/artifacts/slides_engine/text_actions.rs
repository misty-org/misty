use misty_slides_model::shape::ObjectId;
use misty_slides_transaction::Operation;
use misty_slides_wasm::{Move, RichParagraph, RichPiece, RunSetting, Toggle};
use serde_json::{Value, json};

use super::SlideSession;
use super::actions::{f64_arg, parse_hex_u32, str_arg, u32_arg};

pub(super) fn apply_text_action(
    state: &mut SlideSession,
    action: &Value,
    kind: &str,
    slide: usize,
) -> Result<(Value, bool), String> {
    match kind {
        /* ── Text Editing & Formatting ─────────────────────────────────── */
        "text_hit" => {
            let x = f64_arg(action, "x")?;
            let y = f64_arg(action, "y")?;
            let hit = state
                .viewer
                .hit_text(slide, x, y)
                .map_err(|e| e.to_string())?;
            let val = hit.map(|(obj, offset)| {
                json!({
                    "part": obj.part,
                    "node": obj.node,
                    "offset": offset,
                })
            });
            Ok((json!({ "hit": val }), false))
        }
        "text_offset_near" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let x = f64_arg(action, "x")?;
            let y = f64_arg(action, "y")?;
            let offset = state
                .viewer
                .offset_near(slide, ObjectId { part, node }, x, y)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "offset": offset }), false))
        }
        "text_caret" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let offset = u32_arg(action, "offset")? as usize;
            let obj = ObjectId { part, node };
            let rect = state
                .viewer
                .caret_rect(slide, obj, offset)
                .map_err(|e| e.to_string())?;
            let length = state.viewer.text_length(obj).unwrap_or(0);
            let flags = state.viewer.format_state(obj, offset).unwrap_or(0);
            let run = state.viewer.run_state(obj, offset).unwrap_or_default();
            Ok((
                json!({
                    "caret": rect,
                    "length": length,
                    "flags": flags,
                    "run": run,
                }),
                false,
            ))
        }
        "text_selection" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let rects = state
                .viewer
                .selection_rects(slide, ObjectId { part, node }, start, end)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "rects": rects }), false))
        }
        "text_navigate" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let offset = u32_arg(action, "offset")? as usize;
            let mv = Move::from_code(u32_arg(action, "move")?)
                .ok_or_else(|| "Invalid move code".to_string())?;
            let next = state
                .viewer
                .navigate(slide, ObjectId { part, node }, offset, mv)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "offset": next }), false))
        }
        "text_insert" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let text = str_arg(action, "text")?.to_string();
            let typing = action["typing"].as_bool().unwrap_or(true);
            let obj = ObjectId { part, node };
            let op = if start == end {
                Operation::InsertText {
                    object: obj,
                    at: start,
                    text,
                }
            } else {
                Operation::Batch(vec![
                    Operation::DeleteRange {
                        object: obj,
                        start: start.min(end),
                        end: start.max(end),
                    },
                    Operation::InsertText {
                        object: obj,
                        at: start.min(end),
                        text,
                    },
                ])
            };
            let changed = state.viewer.edit(op, typing).map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_delete" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let op = Operation::DeleteRange {
                object: ObjectId { part, node },
                start: start.min(end),
                end: start.max(end),
            };
            let changed = state.viewer.edit(op, false).map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_replace_all" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let text = str_arg(action, "text")?;
            let changed = state
                .viewer
                .replace_text(ObjectId { part, node }, text)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_slice" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let obj = ObjectId { part, node };
            let len = state.viewer.text_length(obj).unwrap_or(0);
            let start = action["start"].as_u64().unwrap_or(0) as usize;
            let end = action["end"].as_u64().map(|v| v as usize).unwrap_or(len);
            let text = state
                .viewer
                .text_slice(obj, start, end)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "text": text, "length": len }), false))
        }
        "text_toggle" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let toggle = Toggle::from_code(u32_arg(action, "toggle")?)
                .ok_or_else(|| "Invalid toggle code".to_string())?;
            let changed = state
                .viewer
                .toggle(ObjectId { part, node }, start, end, toggle)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_set_font" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let size_str = action["sizeHundredths"]
                .as_i64()
                .map(|v| format!("{}", v as f64 / 100.0));
            let mut fields: Vec<(&str, &str)> = Vec::new();
            if let Some(fam) = action["family"].as_str() {
                fields.push(("font", fam));
            }
            if let Some(ref sz) = size_str {
                fields.push(("size", sz.as_str()));
            }
            let changed = state
                .viewer
                .set_font(ObjectId { part, node }, (start, end), &fields)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_grow" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let up = action["up"].as_bool().unwrap_or(true);
            let changed = state
                .viewer
                .grow_text(ObjectId { part, node }, (start, end), up)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_change_case" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let mode_str = match u32_arg(action, "mode")? {
                0 => "sentence",
                1 => "lower",
                2 => "upper",
                3 => "title",
                4 => "toggle",
                _ => return Err("Invalid change case mode".to_string()),
            };
            let changed = state
                .viewer
                .change_case(ObjectId { part, node }, (start, end), mode_str)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_set_run" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let setting = RunSetting::from_code(u32_arg(action, "setting")?)
                .ok_or_else(|| "Invalid run setting".to_string())?;
            let value = str_arg(action, "value")?;
            let changed = state
                .viewer
                .set_run(ObjectId { part, node }, (start, end), setting, value)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_set_paragraphs" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let what = u32_arg(action, "what")?;
            let value = str_arg(action, "value")?;
            let changed = state
                .viewer
                .set_paragraphs(ObjectId { part, node }, (start, end), what, value)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "text_paste_rich" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let pieces: Vec<RichPiece> = action["pieces"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|p| RichPiece {
                            text: p["text"].as_str().unwrap_or_default().to_string(),
                            bold: p["bold"].as_bool(),
                            italic: p["italic"].as_bool(),
                            underline: p["underline"].as_bool(),
                            size: p["size"].as_i64().map(|v| v as i32),
                            color: p["color"]
                                .as_str()
                                .and_then(|s| parse_hex_u32(s).ok()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let paragraphs: Vec<RichParagraph> = action["paragraphs"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|p| RichParagraph {
                            list: p["list"].as_u64().unwrap_or(0) as u8,
                            level: p["level"].as_u64().unwrap_or(0) as u8,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let caret = state
                .viewer
                .paste_rich(ObjectId { part, node }, (start, end), &pieces, &paragraphs)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "caret": caret }), true))
        }
        "text_break_typing" => {
            state.viewer.break_typing();
            Ok((json!({ "ok": true }), false))
        }

        /* ── Notes ─────────────────────────────────────────────────────── */
        "set_notes" => {
            let text = str_arg(action, "text")?;
            let Some(obj) = state
                .viewer
                .notes_body(slide, true)
                .map_err(|e| e.to_string())?
            else {
                return Err("Could not create notes body for slide".to_string());
            };
            let changed = state
                .viewer
                .replace_text(obj, text)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        other => super::design_actions::apply_design_action(state, action, other, slide),
    }
}
