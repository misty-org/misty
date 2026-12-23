//! What the phone needs of a deck beyond the shared actions: a light description of it.

use misty_slides_model::shape::ObjectId;
use misty_slides_wasm::ShapeBox;
use serde_json::{json, Value};

use super::{actions, sessions, with_session, SlideSession};

/// Lets go of a deck whose last call broke, so the others stay usable.
pub(crate) fn drop_broken(id: &str) {
    sessions().clear_poison();
    if let Ok(mut guard) = sessions().lock() {
        guard.remove(id);
    }
}

pub(crate) fn info(id: &str) -> Result<Value, String> {
    with_session(id, |state| Ok(info_of(state)))
}

fn info_of(state: &SlideSession) -> Value {
    let viewer = &state.viewer;
    let (width, height) = viewer.slide_size();
    let (can_undo, can_redo) = viewer.can_undo_redo();
    let slides: Vec<Value> = (0..viewer.slide_count())
        .map(|index| {
            json!({
                "notes": viewer.notes_text(index).unwrap_or_default(),
                "hidden": viewer.is_hidden(index).unwrap_or(false),
            })
        })
        .collect();
    json!({
        "width": width,
        "height": height,
        "slides": slides,
        "canUndo": can_undo,
        "canRedo": can_redo,
        "revision": state.revision,
    })
}

pub(crate) fn act(id: &str, action: &str, payload: &Value) -> Result<Value, String> {
    with_session(id, |state| {
        let mut asked = payload.clone();
        asked["type"] = json!(action);
        let (extra, mutated) = actions::apply_action(state, &asked)?;
        if mutated {
            state.revision = state.revision.wrapping_add(1);
        }
        state.active_slide = state
            .active_slide
            .min(state.viewer.slide_count().saturating_sub(1));
        Ok(json!({ "info": info_of(state), "extra": extra }))
    })
}

/// What is on one slide: each shape's place in EMU, front last, and what it holds.
pub(crate) fn slide(id: &str, index: usize) -> Result<Value, String> {
    with_session(id, |state| {
        let viewer = &state.viewer;
        let part = viewer.slide_part(index).map_err(|e| e.to_string())?;
        let shapes: Vec<Value> = viewer
            .shapes(index)
            .map_err(|e| e.to_string())?
            .iter()
            .map(|shape| {
                let has = |flag: u32| shape.flags & flag != 0;
                let node = shape.node;
                let length = viewer.text_length(ObjectId { part, node }).ok();
                let table = has(ShapeBox::TABLE).then(|| table_of(state, index, node));
                // A table is as tall as its rows, whatever its frame says.
                let height = match &table {
                    Some((_, rows)) if *rows > 0 => *rows,
                    _ => shape.cy,
                };
                let kind = match () {
                    () if has(ShapeBox::TABLE) => "table",
                    () if has(ShapeBox::CHART) => "chart",
                    () if has(ShapeBox::PICTURE) => "picture",
                    () if has(ShapeBox::GROUP) => "group",
                    () => "shape",
                };
                json!({
                    "node": node,
                    "part": part,
                    "kind": kind,
                    "x": shape.x, "y": shape.y, "width": shape.cx, "height": height,
                    "rotation": f64::from(shape.rotation) / 60_000.0,
                    // How much is written in it. Absent for what can't be written in.
                    "length": length,
                    "placeholder": has(ShapeBox::PLACEHOLDER),
                    "keepAspect": has(ShapeBox::KEEP_ASPECT) || has(ShapeBox::PICTURE),
                    "canMove": !has(ShapeBox::NO_MOVE),
                    "canResize": !has(ShapeBox::NO_RESIZE),
                    "table": table.map(|(table, _)| table),
                })
            })
            .collect();
        let layouts: Vec<Value> = viewer
            .layouts()
            .into_iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect();
        Ok(json!({ "shapes": shapes, "layout": viewer.layout_of(index), "layouts": layouts }))
    })
}

/// A table's lines, as parts of its width and height, and the words in each cell. Then its height.
fn table_of(state: &SlideSession, index: usize, node: u32) -> (Value, i64) {
    let shape = state.viewer.table_shape(index, node).unwrap_or_default();
    let size = |at: usize| shape.get(at).copied().unwrap_or(0).max(0) as usize;
    let (rows, cols) = (size(0), size(1));
    // The heights as drawn come last, and only once the table has been laid out.
    let drawn = 2 + cols + rows;
    let tall = if shape.len() >= drawn + rows {
        drawn
    } else {
        2 + cols
    };
    let parts = |from: usize, count: usize| -> Vec<f64> {
        let lines: Vec<f64> = (from..from + count).map(|at| size(at) as f64).collect();
        let whole: f64 = lines.iter().sum();
        let mut before = 0.0;
        let ends = lines.iter().map(|line| {
            before += line;
            if whole > 0.0 {
                before / whole
            } else {
                0.0
            }
        });
        std::iter::once(0.0).chain(ends).collect()
    };
    let cells: Vec<Vec<String>> = (0..rows)
        .map(|row| {
            (0..cols)
                .map(|col| state.viewer.table_cell_text(index, node, row, col))
                .map(Result::unwrap_or_default)
                .collect()
        })
        .collect();
    let height = (tall..tall + rows).map(|at| size(at) as i64).sum();
    (
        json!({ "cols": parts(2, cols), "rows": parts(tall, rows), "cells": cells }),
        height,
    )
}

/// The words in a shape, the caret or what is selected in them, and how they look. Places are in
/// characters, with one for the end of a paragraph.
pub(crate) fn words(
    id: &str,
    index: usize,
    node: u32,
    start: usize,
    end: usize,
) -> Result<Value, String> {
    with_session(id, |state| {
        let viewer = &state.viewer;
        let part = viewer.slide_part(index).map_err(|e| e.to_string())?;
        let object = ObjectId { part, node };
        let length = viewer.text_length(object).map_err(|e| e.to_string())?;
        let text = viewer
            .text_slice(object, 0, length)
            .map_err(|e| e.to_string())?;
        let (start, end) = (start.min(end).min(length), start.max(end).min(length));
        let selected = if start == end {
            Vec::new()
        } else {
            viewer
                .selection_rects(index, object, start, end)
                .unwrap_or_default()
        };
        // An end that is after a character looks the way that character does.
        let look = if start == end { end } else { start + 1 };
        let run = viewer.run_state(object, look).unwrap_or_default();
        let said = |at: usize| run.get(at).map_or("", String::as_str);
        Ok(json!({
            "text": text,
            "start": start,
            "end": end,
            "caret": viewer.caret_rect(index, object, end).ok(),
            "selected": selected,
            "format": {
                "bold": said(7) == "1",
                "italic": said(8) == "1",
                "underline": !matches!(said(9), "" | "none"),
                "strike": !matches!(said(10), "" | "none"),
                "size": said(1).parse::<f64>().unwrap_or(18.0),
                "align": said(2),
                "list": match said(4).get(..2) {
                    Some("n:") => "numbered",
                    Some(_) => "bullet",
                    None => "",
                },
            },
        }))
    })
}
