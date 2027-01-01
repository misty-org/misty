use crate::slides::wasm::{ShapeBox, THEMES, WORDART_STYLES, font_families_json, preset_names};
use serde_json::{Value, json};

use super::SlideSession;

fn shape_box_json(b: &ShapeBox, name: String) -> Value {
    json!({
        "node": b.node,
        "name": name,
        "x": b.x,
        "y": b.y,
        "cx": b.cx,
        "cy": b.cy,
        "rotation": b.rotation,
        "flags": b.flags,
        "flipH": (b.flags & ShapeBox::FLIP_H) != 0,
        "flipV": (b.flags & ShapeBox::FLIP_V) != 0,
        "noMove": (b.flags & ShapeBox::NO_MOVE) != 0,
        "noResize": (b.flags & ShapeBox::NO_RESIZE) != 0,
        "noRotate": (b.flags & ShapeBox::NO_ROTATE) != 0,
        "keepAspect": (b.flags & ShapeBox::KEEP_ASPECT) != 0,
        "isGroup": (b.flags & ShapeBox::GROUP) != 0,
        "isPlaceholder": (b.flags & ShapeBox::PLACEHOLDER) != 0,
        "isTable": (b.flags & ShapeBox::TABLE) != 0,
        "isChart": (b.flags & ShapeBox::CHART) != 0,
        "isPicture": (b.flags & ShapeBox::PICTURE) != 0,
    })
}

pub(super) fn build_snapshot(state: &SlideSession) -> Result<Value, String> {
    let viewer = &state.viewer;
    let slide_count = viewer.slide_count();
    let active = if slide_count == 0 {
        0
    } else {
        state.active_slide.min(slide_count - 1)
    };
    let (width_emu, height_emu) = viewer.slide_size();
    let (can_undo, can_redo) = viewer.can_undo_redo();

    let layouts: Vec<Value> = viewer
        .layouts()
        .into_iter()
        .map(|(ordinal, name)| json!({ "ordinal": ordinal, "name": name }))
        .collect();

    let comment_counts = viewer.comment_counts();
    let mut slides_meta = Vec::with_capacity(slide_count);
    for idx in 0..slide_count {
        let hidden = viewer.is_hidden(idx).unwrap_or(false);
        let layout = viewer.layout_of(idx);
        let notes = viewer.notes_text(idx).unwrap_or_default();
        let part = viewer.slide_part(idx).unwrap_or(0);
        let outline = viewer.outline(idx).ok().map(|o| {
            let read_text = |node: Option<u32>| -> String {
                let Some(n) = node else { return String::new() };
                let obj = crate::slides::model::shape::ObjectId {
                    part: o.part,
                    node: n,
                };
                let len = viewer.text_length(obj).unwrap_or(0);
                if len == 0 {
                    String::new()
                } else {
                    viewer.text_slice(obj, 0, len).unwrap_or_default()
                }
            };
            json!({
                "part": o.part,
                "titleNode": o.title,
                "titleText": read_text(o.title),
                "bodyNode": o.body,
                "bodyText": read_text(o.body),
            })
        });
        let comments = comment_counts.get(idx).copied().unwrap_or(0);
        slides_meta.push(json!({
            "index": idx,
            "part": part,
            "hidden": hidden,
            "layout": layout,
            "notes": notes,
            "commentCount": comments,
            "outline": outline,
        }));
    }

    let sections: Vec<Value> = viewer
        .sections()
        .into_iter()
        .enumerate()
        .map(|(i, (mark, start_slide))| {
            json!({
                "index": i,
                "name": mark.name,
                "startSlide": start_slide,
            })
        })
        .collect();

    let active_part = if slide_count > 0 {
        viewer.slide_part(active).unwrap_or(0)
    } else {
        0
    };

    let shapes: Vec<Value> = if slide_count > 0 {
        viewer
            .shapes(active)
            .unwrap_or_default()
            .into_iter()
            .map(|b| {
                let name = viewer
                    .shape_name(active, b.node)
                    .unwrap_or_else(|_| format!("Shape {}", b.node));
                shape_box_json(&b, name)
            })
            .collect()
    } else {
        Vec::new()
    };

    let selection_list: Value = if slide_count > 0 {
        viewer
            .selection_list(active)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };

    let comments: Value = if slide_count > 0 {
        viewer
            .comments_json(active)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!([]))
    } else {
        json!([])
    };

    let transition = if slide_count > 0 {
        let dir = viewer
            .show_slide(active)
            .ok()
            .and_then(|s| s.transition.map(|t| t.direction))
            .unwrap_or_default();
        viewer.transition_choice(active).ok().map(|t| {
            json!({
                "kind": t.kind.map(|k| k.code()).unwrap_or(0),
                "option": t.option.map(|o| o.code()),
                "durationMs": t.duration_ms,
                "onClick": t.on_click,
                "afterMs": t.after_ms,
                "direction": dir,
            })
        })
    } else {
        None
    };

    let animations: Vec<Value> = if slide_count > 0 {
        viewer
            .animations(active)
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, a)| {
                let name = a
                    .node
                    .and_then(|n| viewer.shape_name(active, n).ok())
                    .unwrap_or_else(|| "Shape".to_string());
                let e = &a.entry;
                let class_name = match e.class {
                    Some(crate::slides::model::timing::TimeNodePresetClass::Entrance) => "entrance",
                    Some(crate::slides::model::timing::TimeNodePresetClass::Emphasis) => "emphasis",
                    Some(crate::slides::model::timing::TimeNodePresetClass::Exit) => "exit",
                    _ => "other",
                };
                json!({
                    "index": i,
                    "node": a.node,
                    "shapeName": name,
                    "kind": e.kind.map(|k| k.code()),
                    "class": class_name,
                    "option": e.option.map(|o| o.code()),
                    "start": e.start.code(),
                    "durationMs": e.duration_ms,
                    "delayMs": e.delay_ms,
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let palette: Vec<String> = if slide_count > 0 {
        viewer.palette(active).unwrap_or_default()
    } else {
        Vec::new()
    };

    let themes: Vec<Value> = THEMES
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let variants: Vec<Vec<String>> = t
                .variants
                .iter()
                .map(|v| v.iter().map(|c| format!("#{c:06X}")).collect())
                .collect();
            json!({
                "index": i,
                "name": t.name,
                "major": t.major,
                "minor": t.minor,
                "variants": variants,
            })
        })
        .collect();

    let wordart_styles: Vec<Value> = WORDART_STYLES
        .iter()
        .enumerate()
        .map(|(i, (name, fill, outline, warp))| {
            json!({
                "index": i,
                "name": name,
                "fill": fill,
                "outline": outline,
                "warp": warp,
            })
        })
        .collect();

    let doc_info: Value = viewer
        .document_info()
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));

    let custom_properties: Vec<Value> = viewer
        .custom_properties()
        .into_iter()
        .map(|(name, kind, value)| json!({ "name": name, "kind": kind, "value": value }))
        .collect();

    let font_families: Vec<String> = serde_json::from_str::<Vec<Value>>(&font_families_json())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| match entry {
            Value::String(name) => Some(name),
            Value::Object(fields) => fields.get("n").and_then(Value::as_str).map(str::to_owned),
            _ => None,
        })
        .collect();

    let all_presets = preset_names();

    Ok(json!({
        "revision": state.revision,
        "slideCount": slide_count,
        "activeSlide": active,
        "activePart": active_part,
        "slideSize": {
            "cx": width_emu,
            "cy": height_emu,
        },
        "canUndo": can_undo,
        "canRedo": can_redo,
        "hasShapeClipboard": state.shape_clip.is_some(),
        "hasSlideClipboard": state.slide_clip.is_some(),
        "layouts": layouts,
        "slides": slides_meta,
        "sections": sections,
        "shapes": shapes,
        "selectionList": selection_list,
        "comments": comments,
        "transition": transition,
        "animations": animations,
        "palette": palette,
        "themes": themes,
        "wordartStyles": wordart_styles,
        "documentInfo": doc_info,
        "customProperties": custom_properties,
        "fontFamilies": font_families,
        "presetNames": all_presets,
    }))
}
