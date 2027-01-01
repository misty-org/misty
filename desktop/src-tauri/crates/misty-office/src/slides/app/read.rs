//! Rich read view for Misty Slides returning shape text, table cells, chart
//! data, EMU coordinate metadata (`914400` EMU per inch), and supported shape
//! types, plus atomic multi-step batch editing with rollback on partial failure.

use crate::slides::model::shape::ObjectId;
use crate::slides::wasm::{ShapeBox, Viewer};
use serde_json::{Value, json};

use super::{EMU_PER_INCH, SUPPORTED_SHAPE_KINDS, SlideSession, actions};

/// Reads one slide (if `slide_filter` is `Some`) or all slides in the deck,
/// including shape text, table cells, and chart categories/series data.
pub(super) fn read_slides(
    state: &SlideSession,
    slide_filter: Option<usize>,
) -> Result<Value, String> {
    let viewer = &state.viewer;
    let slide_count = viewer.slide_count();
    let indices: Vec<usize> = match slide_filter {
        Some(idx) => {
            if idx >= slide_count {
                return Err(format!(
                    "Slide index {idx} out of range (presentation has {slide_count} slide(s))."
                ));
            }
            vec![idx]
        }
        None => (0..slide_count).collect(),
    };

    let (width_emu, height_emu) = viewer.slide_size();
    let mut slides_out = Vec::with_capacity(indices.len());

    for idx in indices {
        let part = viewer.slide_part(idx).map_err(|e| e.to_string())?;
        let hidden = viewer.is_hidden(idx).unwrap_or(false);
        let layout = viewer.layout_of(idx);
        let notes = viewer.notes_text(idx).unwrap_or_default();
        let raw_shapes = viewer.shapes(idx).unwrap_or_default();
        let mut shapes_out = Vec::with_capacity(raw_shapes.len());

        for b in raw_shapes {
            let has = |flag: u32| (b.flags & flag) != 0;
            let name = viewer
                .shape_name(idx, b.node)
                .unwrap_or_else(|_| format!("Shape {}", b.node));
            let kind = if has(ShapeBox::TABLE) {
                "table"
            } else if has(ShapeBox::CHART) {
                "chart"
            } else if has(ShapeBox::PICTURE) {
                "picture"
            } else if has(ShapeBox::GROUP) {
                "group"
            } else {
                "shape"
            };

            let obj = ObjectId { part, node: b.node };
            let text = viewer.text_length(obj).ok().map(|len| {
                if len == 0 {
                    String::new()
                } else {
                    viewer.text_slice(obj, 0, len).unwrap_or_default()
                }
            });

            let table = if has(ShapeBox::TABLE) {
                let shape = viewer.table_shape(idx, b.node).unwrap_or_default();
                let rows = shape.first().copied().unwrap_or(0).max(0) as usize;
                let cols = shape.get(1).copied().unwrap_or(0).max(0) as usize;
                let mut cells = Vec::with_capacity(rows);
                for r in 0..rows {
                    let mut row_cells = Vec::with_capacity(cols);
                    for c in 0..cols {
                        let cell_text = viewer
                            .table_cell_text(idx, b.node, r, c)
                            .unwrap_or_default();
                        row_cells.push(cell_text);
                    }
                    cells.push(row_cells);
                }
                let style = viewer.table_style(idx, b.node).unwrap_or_default();
                Some(json!({
                    "rows": rows,
                    "cols": cols,
                    "cells": cells,
                    "style": style,
                }))
            } else {
                None
            };

            let chart = if has(ShapeBox::CHART) {
                viewer.chart_grid(idx, b.node).ok().map(|grid| {
                    let series: Vec<Value> = grid
                        .series
                        .iter()
                        .map(|(sname, values)| json!({ "name": sname, "values": values }))
                        .collect();
                    json!({
                        "kind": format!("{:?}", grid.kind).to_lowercase(),
                        "categories": grid.categories,
                        "series": series,
                    })
                })
            } else {
                None
            };

            shapes_out.push(json!({
                "node": b.node,
                "part": part,
                "name": name,
                "kind": kind,
                "x": b.x,
                "y": b.y,
                "cx": b.cx,
                "cy": b.cy,
                "rotation": b.rotation,
                "isPlaceholder": has(ShapeBox::PLACEHOLDER),
                "text": text,
                "table": table,
                "chart": chart,
            }));
        }

        slides_out.push(json!({
            "index": idx,
            "part": part,
            "hidden": hidden,
            "layout": layout,
            "notes": notes,
            "shapes": shapes_out,
        }));
    }

    Ok(json!({
        "slideCount": slide_count,
        "slideSize": {
            "cx": width_emu,
            "cy": height_emu,
            "unit": "EMU",
            "emuPerInch": EMU_PER_INCH,
        },
        "supportedShapeKinds": SUPPORTED_SHAPE_KINDS,
        "slides": slides_out,
    }))
}

/// Applies a multi-step batch of Slides actions atomically.
///
/// If ANY step fails, the entire presentation is rolled back to its exact
/// pre-batch state so partial mutations are never left behind or saved.
pub(super) fn apply_batch_atomic(
    state: &mut SlideSession,
    ops: &[Value],
) -> Result<(Value, bool), String> {
    if ops.is_empty() {
        return Ok((
            json!({ "changed": false, "count": 0, "ids": [], "results": [] }),
            false,
        ));
    }

    let backup_pptx = state
        .viewer
        .save()
        .map_err(|e| format!("Could not snapshot presentation before batch edit: {e}"))?;
    let prev_active = state.active_slide;
    let prev_revision = state.revision;
    let prev_shape_clip = state.shape_clip.clone();
    let prev_slide_clip = state.slide_clip.clone();

    let mut results = Vec::with_capacity(ops.len());
    let mut created_ids: Vec<u32> = Vec::new();
    let mut changed_count = 0usize;
    let mut any_mutated = false;

    for (idx, op) in ops.iter().enumerate() {
        match actions::apply_action(state, op) {
            Ok((res, mutated)) => {
                if mutated {
                    any_mutated = true;
                    let step_count = res
                        .get("count")
                        .or_else(|| res.get("deleted"))
                        .or_else(|| res.get("pasted"))
                        .and_then(Value::as_u64)
                        .unwrap_or(1) as usize;
                    changed_count += step_count;
                }
                collect_created_ids(&res, &mut created_ids);
                results.push(res);
            }
            Err(err) => {
                // Roll back ALL mutations applied by earlier steps in this batch.
                state.viewer = Viewer::open(backup_pptx).map_err(|re| {
                    format!("Batch failed at step {idx} ({err}); rollback failed: {re}")
                })?;
                state.active_slide = prev_active;
                state.revision = prev_revision;
                state.shape_clip = prev_shape_clip;
                state.slide_clip = prev_slide_clip;
                return Err(format!(
                    "Slides batch edit failed at step {idx} (all changes rolled back): {err}"
                ));
            }
        }
    }

    Ok((
        json!({
            "changed": any_mutated,
            "count": changed_count,
            "ids": created_ids,
            "results": results,
        }),
        any_mutated,
    ))
}

pub(super) fn collect_created_ids(res: &Value, out: &mut Vec<u32>) {
    if let Some(arr) = res.get("ids").and_then(Value::as_array) {
        for v in arr {
            if let Some(id) = v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                out.push(id);
            }
        }
        return;
    }
    if let Some(node) = res
        .get("node")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
    {
        out.push(node);
    }
    if let Some(arr) = res.get("nodes").and_then(Value::as_array) {
        for v in arr {
            if let Some(id) = v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                out.push(id);
            }
        }
    }
}
