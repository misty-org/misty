use crate::slides::model::shape::ObjectId;
use crate::slides::transaction::{
    EffectKind, EffectOption, EffectStart, TransitionKind, TransitionOption,
};
use crate::slides::wasm::{
    BackgroundChoice, CustomKind, Fit, HeaderFooter, Writer, preset_outline,
};
use serde_json::{Value, json};

use super::SlideSession;
use super::actions::{i64_arg, parse_hex_u32, str_arg, u32_arg};

pub(super) fn apply_design_action(
    state: &mut SlideSession,
    action: &Value,
    kind: &str,
    slide: usize,
) -> Result<(Value, bool), String> {
    match kind {
        /* ── Design ────────────────────────────────────────────────────── */
        "apply_theme" => {
            let theme = u32_arg(action, "theme")? as usize;
            let variant = action["variant"].as_u64().unwrap_or(0) as usize;
            let colors_only = action["colorsOnly"].as_bool().unwrap_or(false);
            let changed = state
                .viewer
                .apply_theme(theme, variant, colors_only)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_slide_size" => {
            let cx = i64_arg(action, "cx")?;
            let cy = i64_arg(action, "cy")?;
            let fit = Fit::from_code(action["fit"].as_u64().unwrap_or(0) as u32)
                .unwrap_or(Fit::EnsureFit);
            let changed = state
                .viewer
                .set_slide_size(cx, cy, fit)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_background" => {
            let all = action["all"].as_bool().unwrap_or(false);
            let target = if all { None } else { Some(slide) };
            let choice = match str_arg(action, "mode")? {
                "solid" => BackgroundChoice::Solid(parse_hex_u32(str_arg(action, "color")?)?),
                "gradient" => BackgroundChoice::Gradient(
                    parse_hex_u32(str_arg(action, "from")?)?,
                    parse_hex_u32(str_arg(action, "to")?)?,
                    action["angle"].as_u64().unwrap_or(90) as u32,
                ),
                "reset" => BackgroundChoice::Reset,
                other => return Err(format!("Unknown background mode: {other}")),
            };
            let changed = state
                .viewer
                .set_background(target, choice)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        /* ── Transitions & Animations ──────────────────────────────────── */
        "set_transition" => {
            let k = TransitionKind::from_code(u32_arg(action, "kind")?)
                .ok_or_else(|| "Invalid transition kind".to_string())?;
            let opt = action["option"]
                .as_u64()
                .and_then(|v| TransitionOption::from_code(v as u32));
            let ms = action["durationMs"].as_u64().unwrap_or(700) as u32;
            let changed = state
                .viewer
                .set_transition(slide, k, opt, ms)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_transition_advance" => {
            let on_click = action["onClick"].as_bool().unwrap_or(true);
            let after_ms = action["afterMs"].as_u64().map(|v| v as u32);
            let changed = state
                .viewer
                .set_transition_advance(slide, on_click, after_ms)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "transition_to_all" => {
            let changed = state
                .viewer
                .transition_to_all(slide)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "add_animation" => {
            let node = u32_arg(action, "node")?;
            let k = EffectKind::from_code(u32_arg(action, "kind")?)
                .ok_or_else(|| "Invalid animation kind".to_string())?;
            let start = EffectStart::from_code(action["start"].as_u64().unwrap_or(0) as u32)
                .unwrap_or(EffectStart::OnClick);
            let changed = state
                .viewer
                .add_animation(slide, node, k, start)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "replace_animation" => {
            let node = u32_arg(action, "node")?;
            let k = action["kind"]
                .as_i64()
                .filter(|&v| v >= 0)
                .and_then(|v| EffectKind::from_code(v as u32));
            let changed = state
                .viewer
                .replace_animation(slide, node, k)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "remove_animation" => {
            let at = u32_arg(action, "index")? as usize;
            let changed = state
                .viewer
                .remove_animation(slide, at)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "move_animation" => {
            let from = u32_arg(action, "from")? as usize;
            let to = u32_arg(action, "to")? as usize;
            let changed = state
                .viewer
                .move_animation(slide, from, to)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_animation_start" => {
            let at = u32_arg(action, "index")? as usize;
            let start = EffectStart::from_code(u32_arg(action, "start")?)
                .ok_or_else(|| "Invalid animation start".to_string())?;
            let changed = state
                .viewer
                .set_animation_start(slide, at, start)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "paint_animation" => {
            let from = u32_arg(action, "from")?;
            let to = u32_arg(action, "to")?;
            let changed = state
                .viewer
                .paint_animation(slide, from, to)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_animation" => {
            let at = u32_arg(action, "index")? as usize;
            let option = action["option"]
                .as_u64()
                .and_then(|v| EffectOption::from_code(v as u32));
            let duration_ms = action["durationMs"].as_u64().unwrap_or(500) as u32;
            let delay_ms = action["delayMs"].as_u64().unwrap_or(0) as u32;
            let changed = state
                .viewer
                .set_animation(slide, at, option, duration_ms, delay_ms)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }

        /* ── Find & Replace ────────────────────────────────────────────── */
        "find_text" => {
            let query = str_arg(action, "query")?;
            let match_case = action["matchCase"].as_bool().unwrap_or(false);
            let hits = state
                .viewer
                .find_text(query, match_case)
                .map_err(|e| e.to_string())?;
            let list: Vec<Value> = hits
                .into_iter()
                .map(|h| {
                    json!({
                        "slide": h.index,
                        "part": h.object.part,
                        "node": h.object.node,
                        "start": h.start,
                        "end": h.end,
                    })
                })
                .collect();
            Ok((json!({ "matches": list }), false))
        }
        "replace_text_one" => {
            let part = u32_arg(action, "part")?;
            let node = u32_arg(action, "node")?;
            let start = u32_arg(action, "start")? as usize;
            let end = u32_arg(action, "end")? as usize;
            let with = str_arg(action, "with")?;
            let changed = state
                .viewer
                .replace_one(ObjectId { part, node }, start, end, with)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "replace_text_all" => {
            let query = str_arg(action, "query")?;
            let with = str_arg(action, "with")?;
            let match_case = action["matchCase"].as_bool().unwrap_or(false);
            let count = state
                .viewer
                .replace_text_all(query, with, match_case)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "count": count }), count > 0))
        }

        /* ── Comments, Header & Footer, Properties ─────────────────────── */
        "add_comment" => {
            let text = str_arg(action, "text")?;
            let node = action["node"].as_u64().and_then(|v| u32::try_from(v).ok());
            let x = action["x"].as_i64().unwrap_or(0);
            let y = action["y"].as_i64().unwrap_or(0);
            let author_name = action["author"]
                .as_str()
                .or(state.author.as_deref())
                .unwrap_or("Author");
            let author_id = format!("{{{}}}", uuid::Uuid::new_v4());
            let comment_id = format!("{{{}}}", uuid::Uuid::new_v4());
            let now = chrono::Utc::now().to_rfc3339();
            let writer = Writer {
                id: &author_id,
                name: author_name,
            };
            let changed = state
                .viewer
                .add_comment(slide, node, (x, y), text, &writer, &comment_id, &now)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "reply_comment" => {
            let thread = str_arg(action, "thread")?;
            let text = str_arg(action, "text")?;
            let author_name = action["author"]
                .as_str()
                .or(state.author.as_deref())
                .unwrap_or("Author");
            let author_id = format!("{{{}}}", uuid::Uuid::new_v4());
            let reply_id = format!("{{{}}}", uuid::Uuid::new_v4());
            let now = chrono::Utc::now().to_rfc3339();
            let writer = Writer {
                id: &author_id,
                name: author_name,
            };
            let changed = state
                .viewer
                .reply_comment(slide, thread, text, &writer, &reply_id, &now)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "resolve_comment" => {
            let thread = str_arg(action, "thread")?;
            let resolved = action["resolved"].as_bool().unwrap_or(true);
            let changed = state
                .viewer
                .resolve_comment(slide, thread, resolved)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "delete_comment" => {
            let thread = str_arg(action, "thread")?;
            let reply = action["reply"].as_str().filter(|s| !s.is_empty());
            let changed = state
                .viewer
                .delete_comment(slide, thread, reply)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "header_footer" => {
            let all = action["all"].as_bool().unwrap_or(true);
            let hf = HeaderFooter {
                date: action["date"]
                    .as_bool()
                    .unwrap_or(false)
                    .then(|| action["dateText"].as_str().unwrap_or_default().to_string()),
                slide_number: action["slideNumber"].as_bool().unwrap_or(false),
                footer: action["footer"].as_bool().unwrap_or(false).then(|| {
                    action["footerText"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string()
                }),
                not_on_title: action["notOnTitle"].as_bool().unwrap_or(true),
            };
            let changed = state
                .viewer
                .header_footer(slide, all, &hf)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_property" => {
            let key = str_arg(action, "key")?;
            let value = str_arg(action, "value")?;
            let changed = state
                .viewer
                .set_property(key, value)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "set_custom_property" => {
            let name = str_arg(action, "name")?;
            let value = str_arg(action, "value")?;
            let ck = CustomKind::from_code(action["kind"].as_u64().unwrap_or(0) as u32)
                .unwrap_or(CustomKind::Text);
            let changed = state
                .viewer
                .set_custom_property(name, ck, value)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "remove_custom_property" => {
            let name = str_arg(action, "name")?;
            let changed = state
                .viewer
                .remove_custom_property(name)
                .map_err(|e| e.to_string())?;
            Ok((json!({ "changed": changed }), changed))
        }
        "slide_report" => {
            let lines = state.viewer.report(slide).map_err(|e| e.to_string())?;
            Ok((json!({ "lines": lines }), false))
        }
        "apply_template" => {
            let theme = action["theme"].as_u64().map(|v| v as usize);
            let next = match theme {
                Some(idx) => {
                    crate::slides::wasm::Viewer::template(idx).map_err(|e| e.to_string())?
                }
                None => crate::slides::wasm::Viewer::blank().map_err(|e| e.to_string())?,
            };
            state.viewer = next;
            state.active_slide = 0;
            Ok((json!({ "ok": true }), true))
        }
        "preset_icon" => {
            let name = str_arg(action, "preset")?;
            let w = action["width"].as_f64().unwrap_or(32.0);
            let h = action["height"].as_f64().unwrap_or(32.0);
            let path = preset_outline(name, w, h).unwrap_or_default();
            Ok((json!({ "path": path }), false))
        }

        other => Err(format!("Unknown Slides action: {other}")),
    }
}
