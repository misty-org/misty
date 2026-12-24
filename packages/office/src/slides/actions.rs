use misty_slides_wasm::{ChartGrid, Ends, Insert, NewChartKind, Order, TableEdit};
use serde_json::{json, Value};

use super::SlideSession;

pub(super) fn str_arg<'a>(action: &'a Value, key: &str) -> Result<&'a str, String> {
    action[key]
        .as_str()
        .ok_or_else(|| format!("Missing string argument `{key}`"))
}

pub(super) fn u32_arg(action: &Value, key: &str) -> Result<u32, String> {
    action[key]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| format!("Missing u32 argument `{key}`"))
}

pub(super) fn i64_arg(action: &Value, key: &str) -> Result<i64, String> {
    action[key]
        .as_i64()
        .or_else(|| action[key].as_f64().map(|f| f.round() as i64))
        .ok_or_else(|| format!("Missing i64 argument `{key}`"))
}

pub(super) fn f64_arg(action: &Value, key: &str) -> Result<f64, String> {
    action[key]
        .as_f64()
        .ok_or_else(|| format!("Missing f64 argument `{key}`"))
}

fn slide_arg(state: &SlideSession, action: &Value) -> usize {
    action["slide"]
        .as_u64()
        .map(|s| s as usize)
        .unwrap_or(state.active_slide)
}

fn box_arg(action: &Value, fallback: [i64; 4]) -> [i64; 4] {
    [
        action["x"].as_i64().unwrap_or(fallback[0]),
        action["y"].as_i64().unwrap_or(fallback[1]),
        action["cx"].as_i64().unwrap_or(fallback[2]),
        action["cy"].as_i64().unwrap_or(fallback[3]),
    ]
}

fn nodes_arg(action: &Value) -> Vec<u32> {
    action["nodes"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn parse_hex_u32(hex: &str) -> Result<u32, String> {
    let clean = hex.trim().trim_start_matches('#');
    u32::from_str_radix(clean, 16).map_err(|_| format!("Invalid hex color: {hex}"))
}

pub(super) fn apply_action(
    state: &mut SlideSession,
    action: &Value,
) -> Result<(Value, bool), String> {
    let kind = str_arg(action, "type")?;
    let slide = slide_arg(state, action);

    match kind {
        /* ── Rich Read & Atomic Batch ──────────────────────────────────── */
        "read" => {
            let filter = action["slide"].as_u64().map(|s| s as usize);
            let data = super::read::read_slides(state, filter)?;
            Ok((data, false))
        }
        "batch" => {
            let ops = action
                .get("ops")
                .or_else(|| action.get("actions"))
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing `ops` array for slides `batch`.".to_string())?;
            super::read::apply_batch_atomic(state, ops)
        }

        /* ── Navigation & Slides ───────────────────────────────────────── */
        "set_active_slide" => {
            let idx = u32_arg(action, "slide")? as usize;
            let count = state.viewer.slide_count();
            if count > 0 {
                state.active_slide = idx.min(count - 1);
            }
            Ok((json!({ "activeSlide": state.active_slide }), false))
        }
        "new_slide" => {
            let at = action["at"]
                .as_u64()
                .map(|v| v as usize)
                .unwrap_or_else(|| (state.active_slide + 1).min(state.viewer.slide_count()));
            let layout = action["layout"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or_else(|| {
                    let layouts = state.viewer.layouts();
                    layouts
                        .get(1)
                        .or_else(|| layouts.first())
                        .map(|(ord, _)| *ord)
                        .unwrap_or(0)
                });
            let idx = state
                .viewer
                .new_slide(at, layout)
                .map_err(|e| e.to_string())?;
            state.active_slide = idx;
            Ok((json!({ "slide": idx }), true))
        }
        "duplicate_slide" => {
            let idx = state
                .viewer
                .duplicate_slide(slide)
                .map_err(|e| e.to_string())?;
            state.active_slide = idx;
            Ok((json!({ "slide": idx }), true))
        }
        "delete_slide" => {
            if state.viewer.slide_count() <= 1 {
                return Err("Cannot delete the only slide in the presentation".to_string());
            }
            state
                .viewer
                .delete_slide(slide)
                .map_err(|e| e.to_string())?;
            let count = state.viewer.slide_count();
            if state.active_slide >= count {
                state.active_slide = count.saturating_sub(1);
            }
            Ok((json!({ "activeSlide": state.active_slide }), true))
        }
        "move_slide" => {
            let from = u32_arg(action, "from")? as usize;
            let to = u32_arg(action, "to")? as usize;
            state
                .viewer
                .move_slide(from, to)
                .map_err(|e| e.to_string())?;
            state.active_slide = to.min(state.viewer.slide_count().saturating_sub(1));
            Ok((json!({ "activeSlide": state.active_slide }), true))
        }
        "set_slide_hidden" => {
            let hidden = action["hidden"].as_bool().unwrap_or(true);
            state
                .viewer
                .set_hidden(slide, hidden)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "hidden": hidden }), true))
        }
        "change_layout" => {
            let layout = u32_arg(action, "layout")?;
            let changed = state
                .viewer
                .change_layout(slide, layout)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "reset_slide" => {
            let changed = state.viewer.reset_slide(slide).map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "copy_slides" => {
            let indices: Vec<usize> = action["slides"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_u64().map(|n| n as usize))
                        .collect()
                })
                .filter(|v: &Vec<usize>| !v.is_empty())
                .unwrap_or_else(|| vec![slide]);
            let clip = state
                .viewer
                .copy_slides(&indices)
                .map_err(|e| e.to_string())?;
            let count = clip.len();
            state.slide_clip = Some(clip);
            Ok((json!({ "copied": count }), false))
        }
        "paste_slides" => {
            let Some(clip) = state.slide_clip.clone() else {
                return Ok((json!({ "pasted": 0 }), false));
            };
            let at = action["at"]
                .as_u64()
                .map(|v| v as usize)
                .unwrap_or(state.active_slide + 1);
            let added = state
                .viewer
                .paste_slides(at, &clip)
                .map_err(|e| e.to_string())?;
            if added > 0 {
                state.active_slide = at.min(state.viewer.slide_count().saturating_sub(1));
            }
            Ok((json!({ "pasted": added }), added > 0))
        }

        /* ── Sections ──────────────────────────────────────────────────── */
        "add_section" => {
            let name = str_arg(action, "name")?;
            let id = format!("{{{}}}", uuid::Uuid::new_v4().to_string().to_uppercase());
            let default_id = format!("{{{}}}", uuid::Uuid::new_v4().to_string().to_uppercase());
            let changed = state
                .viewer
                .add_section(slide, name, &id, &default_id)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "rename_section" => {
            let at = u32_arg(action, "index")? as usize;
            let name = str_arg(action, "name")?;
            let changed = state
                .viewer
                .rename_section(at, name)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "remove_section" => {
            let at = u32_arg(action, "index")? as usize;
            let changed = state.viewer.remove_section(at).map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        /* ── Shapes, Pictures, WordArt ─────────────────────────────────── */
        "insert_shape" => {
            let shape_kind = match str_arg(action, "kind")? {
                "textbox" => Insert::TextBox,
                "rectangle" => Insert::Rectangle,
                "oval" => Insert::Oval,
                "line" => Insert::Line,
                "arrow" => Insert::Arrow,
                other => {
                    return Err(format!(
                        "Unknown shape kind `{other}`. Supported kinds: {} (coordinates are in EMU, {} EMU/inch).",
                        super::SUPPORTED_SHAPE_KINDS.join(", "),
                        super::EMU_PER_INCH
                    ));
                }
            };
            let b = box_arg(action, [1_828_800, 1_371_600, 3_657_600, 1_828_800]);
            let node = state
                .viewer
                .insert_shape(slide, shape_kind, b)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "insert_preset" => {
            let name = str_arg(action, "preset")?;
            let b = box_arg(action, [2_286_000, 1_371_600, 2_743_200, 1_828_800]);
            let flip_h = action["flipH"].as_bool().unwrap_or(false);
            let flip_v = action["flipV"].as_bool().unwrap_or(false);
            let label = action["label"].as_str().unwrap_or(name);
            let ends = match action["ends"].as_str().unwrap_or("plain") {
                "tail" => Ends::Tail,
                "both" => Ends::Both,
                _ => Ends::Plain,
            };
            let node = state
                .viewer
                .insert_preset(slide, name, ends, label, b, (flip_h, flip_v))
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "shape_handles" => {
            let node = u32_arg(action, "node")?;
            let coords = state
                .viewer
                .handles(slide, node)
                .map_err(|e| e.to_string())?;
            let points: Vec<Value> = coords
                .chunks_exact(2)
                .enumerate()
                .map(|(i, c)| json!({ "index": i, "x": c[0], "y": c[1] }))
                .collect();
            Ok((json!({ "handles": points }), false))
        }
        "drag_shape_handle" => {
            let node = u32_arg(action, "node")?;
            let handle = u32_arg(action, "handle")? as usize;
            let x = f64_arg(action, "x")?;
            let y = f64_arg(action, "y")?;
            let changed = state
                .viewer
                .drag_handle(slide, node, handle, (x, y), true)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "group_children" => {
            let group = u32_arg(action, "group")?;
            let children = state
                .viewer
                .group_shapes(slide, group)
                .map_err(|e| e.to_string())?;
            let list: Vec<Value> = children
                .into_iter()
                .map(|b| {
                    json!({
                        "node": b.node,
                        "x": b.x,
                        "y": b.y,
                        "cx": b.cx,
                        "cy": b.cy,
                        "rotation": b.rotation,
                        "flags": b.flags,
                    })
                })
                .collect();
            Ok((json!({ "shapes": list }), false))
        }
        "picture_crop" => {
            let node = u32_arg(action, "node")?;
            let [left, top, right, bottom] = state
                .viewer
                .picture_crop(slide, node)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "left": left, "top": top, "right": right, "bottom": bottom }),
                false,
            ))
        }
        "insert_wordart" => {
            let style = action["style"].as_u64().unwrap_or(0) as usize;
            let b = box_arg(action, [1_371_600, 1_828_800, 6_400_800, 1_371_600]);
            let node = state
                .viewer
                .insert_shape(slide, Insert::WordArt(style), b)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "insert_picture" => {
            use base64::{engine::general_purpose::STANDARD, Engine as _};
            let b64 = str_arg(action, "dataBase64")?;
            let bytes = STANDARD
                .decode(b64)
                .map_err(|e| format!("Invalid picture base64: {e}"))?;
            let b = box_arg(action, [1_828_800, 1_143_000, 4_572_000, 3_048_000]);
            let node = state
                .viewer
                .insert_picture(slide, bytes, b)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "set_transform" => {
            let node = u32_arg(action, "node")?;
            let x = i64_arg(action, "x")?;
            let y = i64_arg(action, "y")?;
            let cx = i64_arg(action, "cx")?;
            let cy = i64_arg(action, "cy")?;
            let rot = action["rotation"].as_i64().unwrap_or(0) as i32;
            state
                .viewer
                .set_transform(slide, node, (x, y, cx, cy), rot)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "node": node }), true))
        }
        "set_transforms" => {
            let boxes_val = action["boxes"]
                .as_array()
                .ok_or_else(|| "Missing `boxes` array".to_string())?;
            let mut boxes = Vec::with_capacity(boxes_val.len());
            for item in boxes_val {
                let node = i64_arg(item, "node")?;
                let x = i64_arg(item, "x")?;
                let y = i64_arg(item, "y")?;
                let cx = i64_arg(item, "cx")?;
                let cy = i64_arg(item, "cy")?;
                let rot = item["rotation"].as_i64().unwrap_or(0);
                boxes.push([node, x, y, cx, cy, rot]);
            }
            state
                .viewer
                .set_transforms(slide, &boxes)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "count": boxes.len() }), true))
        }
        "delete_shapes" => {
            let nodes = nodes_arg(action);
            if nodes.len() == 1 {
                state
                    .viewer
                    .delete(slide, nodes[0])
                    .map_err(|e| e.to_string())?;
            } else if !nodes.is_empty() {
                state
                    .viewer
                    .delete_shapes(slide, &nodes)
                    .map_err(|e| e.to_string())?;
            }
            Ok((json!({ "deleted": nodes.len() }), !nodes.is_empty()))
        }
        "duplicate_shapes" => {
            let nodes = nodes_arg(action);
            let added = state
                .viewer
                .duplicate_shapes(slide, &nodes)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "nodes": added }), !added.is_empty()))
        }
        "copy_shapes" => {
            let nodes = nodes_arg(action);
            let clip = state
                .viewer
                .copy_shapes(slide, &nodes)
                .map_err(|e| e.to_string())?;
            let count = clip.len();
            state.shape_clip = Some(clip);
            Ok((json!({ "copied": count }), false))
        }
        "paste_shapes" => {
            let Some(clip) = state.shape_clip.clone() else {
                return Ok((json!({ "nodes": [] }), false));
            };
            let added = state
                .viewer
                .paste_shapes(slide, &clip)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "nodes": added }), !added.is_empty()))
        }
        "group_shapes" => {
            let nodes = nodes_arg(action);
            let group_node = state
                .viewer
                .group(slide, &nodes)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "node": group_node }), true))
        }
        "ungroup_shape" => {
            let node = u32_arg(action, "node")?;
            let children = state
                .viewer
                .ungroup(slide, node)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "nodes": children }), !children.is_empty()))
        }
        "arrange_order" => {
            let node = u32_arg(action, "node")?;
            let code = u32_arg(action, "order")?;
            let order =
                Order::from_code(code).ok_or_else(|| "Invalid arrange order".to_string())?;
            let changed = state
                .viewer
                .reorder(slide, node, order)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "arrange_flip" => {
            let node = u32_arg(action, "node")?;
            let horizontal = action["horizontal"].as_bool().unwrap_or(true);
            let changed = state
                .viewer
                .flip(slide, node, horizontal)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_shape_fill" => {
            let node = u32_arg(action, "node")?;
            let spec = str_arg(action, "spec")?;
            let changed = state
                .viewer
                .set_fill(slide, node, spec)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_shape_outline" => {
            let node = u32_arg(action, "node")?;
            let what = u32_arg(action, "what")?;
            let value = str_arg(action, "value")?;
            let changed = state
                .viewer
                .set_outline(slide, node, what, value)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_shape_style" => {
            let node = u32_arg(action, "node")?;
            let row = u32_arg(action, "row")?;
            let col = u32_arg(action, "col")?;
            let changed = state
                .viewer
                .set_theme_style(slide, node, row, col)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_shape_link" => {
            let node = u32_arg(action, "node")?;
            let url = str_arg(action, "url")?.trim();
            let target = (!url.is_empty()).then_some(url);
            let changed = state
                .viewer
                .set_shape_link(slide, node, target)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "shape_link" => {
            let node = u32_arg(action, "node")?;
            let url = state.viewer.shape_link(slide, node);
            Ok((json!({ "url": url }), false))
        }
        "shape_alt_text" => {
            let node = u32_arg(action, "node")?;
            let text = state
                .viewer
                .alt_text(slide, node)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "text": text }), false))
        }
        "set_shape_alt_text" => {
            let node = u32_arg(action, "node")?;
            let text = str_arg(action, "text")?;
            let changed = state
                .viewer
                .set_alt_text(slide, node, text)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_shape_shown" => {
            let node = u32_arg(action, "node")?;
            let name = action["name"].as_str();
            let hidden = action["hidden"].as_bool();
            let changed = state
                .viewer
                .set_shape_shown(slide, node, name, hidden)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "move_shape_z" => {
            let node = u32_arg(action, "node")?;
            let to = u32_arg(action, "to")? as usize;
            let changed = state
                .viewer
                .move_shape_z(slide, node, to)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_picture_crop" => {
            let node = u32_arg(action, "node")?;
            let left = action["left"].as_i64().unwrap_or(0) as i32;
            let top = action["top"].as_i64().unwrap_or(0) as i32;
            let right = action["right"].as_i64().unwrap_or(0) as i32;
            let bottom = action["bottom"].as_i64().unwrap_or(0) as i32;
            let x = i64_arg(action, "x")?;
            let y = i64_arg(action, "y")?;
            let cx = i64_arg(action, "cx")?;
            let cy = i64_arg(action, "cy")?;
            state
                .viewer
                .set_picture_crop(slide, node, [left, top, right, bottom], (x, y, cx, cy))
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": true }), true))
        }
        "reset_picture" => {
            let node = u32_arg(action, "node")?;
            let and_size = action["andSize"].as_bool().unwrap_or(false);
            let changed = state
                .viewer
                .reset_picture(slide, node, and_size)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_picture_style" => {
            let node = u32_arg(action, "node")?;
            let style = str_arg(action, "style")?;
            let changed = state
                .viewer
                .set_picture_style(slide, node, style)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        /* ── Tables & Charts ───────────────────────────────────────────── */
        "insert_table" => {
            let rows = action["rows"].as_u64().unwrap_or(3) as usize;
            let cols = action["cols"].as_u64().unwrap_or(3) as usize;
            let b = box_arg(action, [1_371_600, 1_828_800, 6_400_800, 2_286_000]);
            let node = state
                .viewer
                .insert_table(slide, rows, cols, b)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "table_info" => {
            let node = u32_arg(action, "node")?;
            let shape = state
                .viewer
                .table_shape(slide, node)
                .map_err(|e| e.to_string())?;
            let rows = shape.first().copied().unwrap_or(0) as usize;
            let cols = shape.get(1).copied().unwrap_or(0) as usize;
            let mut cells = Vec::with_capacity(rows);
            for r in 0..rows {
                let mut row_cells = Vec::with_capacity(cols);
                for c in 0..cols {
                    let text = state
                        .viewer
                        .table_cell_text(slide, node, r, c)
                        .unwrap_or_default();
                    row_cells.push(text);
                }
                cells.push(row_cells);
            }
            let style = state.viewer.table_style(slide, node).unwrap_or_default();
            Ok((
                json!({ "rows": rows, "cols": cols, "cells": cells, "style": style }),
                false,
            ))
        }
        "set_table_cell_text" => {
            let node = u32_arg(action, "node")?;
            let row = u32_arg(action, "row")? as usize;
            let col = u32_arg(action, "col")? as usize;
            let text = str_arg(action, "text")?;
            let changed = state
                .viewer
                .set_table_cell_text(slide, node, row, col, text)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "edit_table" => {
            let node = u32_arg(action, "node")?;
            let what = TableEdit::from_u32(u32_arg(action, "what")?)
                .ok_or_else(|| "Invalid table edit".to_string())?;
            let at = u32_arg(action, "at")? as usize;
            let changed = state
                .viewer
                .edit_table(slide, node, what, at)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_table_style" => {
            let node = u32_arg(action, "node")?;
            let style = str_arg(action, "style")?;
            let changed = state
                .viewer
                .set_table_style(slide, node, style)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "insert_chart" => {
            let chart_kind = match str_arg(action, "kind")? {
                "column" => NewChartKind::Column,
                "bar" => NewChartKind::Bar,
                "line" => NewChartKind::Line,
                "pie" => NewChartKind::Pie,
                other => return Err(format!("Unknown chart kind: {other}")),
            };
            let b = box_arg(action, [1_371_600, 1_371_600, 6_400_800, 3_657_600]);
            let node = state
                .viewer
                .insert_chart(slide, chart_kind, b)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({ "node": node, "ids": [node], "changed": true, "count": 1 }),
                true,
            ))
        }
        "chart_data" => {
            let node = u32_arg(action, "node")?;
            let grid = state
                .viewer
                .chart_grid(slide, node)
                .map_err(|e| e.to_string())?;
            Ok((
                json!({
                    "categories": grid.categories,
                    "series": grid.series.iter().map(|(name, values)| json!({ "name": name, "values": values })).collect::<Vec<_>>(),
                }),
                false,
            ))
        }
        "set_chart_data" => {
            let node = u32_arg(action, "node")?;
            let current = state
                .viewer
                .chart_grid(slide, node)
                .map_err(|e| e.to_string())?;
            let categories: Vec<String> = action["categories"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|v| v.as_str().unwrap_or_default().to_string())
                        .collect()
                })
                .unwrap_or_else(|| current.categories.clone());
            let mut series: Vec<(String, Vec<Option<f64>>)> = Vec::new();
            if let Some(arr) = action["series"].as_array() {
                for item in arr {
                    let name = item["name"].as_str().unwrap_or_default().to_string();
                    let values: Vec<Option<f64>> = item["values"]
                        .as_array()
                        .map(|vals| vals.iter().map(|v| v.as_f64()).collect())
                        .unwrap_or_default();
                    series.push((name, values));
                }
            }
            let grid = ChartGrid {
                kind: current.kind,
                categories,
                series,
            };
            let changed = state
                .viewer
                .set_chart_grid(slide, node, grid)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        other => super::text_actions::apply_text_action(state, action, other, slide),
    }
}
