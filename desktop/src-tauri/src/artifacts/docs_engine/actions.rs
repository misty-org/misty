use base64::Engine as _;
use serde_json::{json, Value};

use super::{parse_hex_rgb, transform_case, wasm_err, DocSession, PendingFormat};

pub(super) fn dispatch_action(
    session: &mut DocSession,
    action: &str,
    payload: &Value,
) -> Result<(Vec<u32>, Value), String> {
    let mut dirty_pages: Vec<u32> = Vec::new();
    let mut extra = json!({});

    match action {
        "hitTest" => {
            let page = payload["page"].as_u64().unwrap_or(1) as u32;
            let x = payload["xTwip"].as_i64().unwrap_or(0) as i32;
            let y = payload["yTwip"].as_i64().unwrap_or(0) as i32;
            let extend = payload["extend"].as_bool().unwrap_or(false);
            let select_word = payload["word"].as_bool().unwrap_or(false);
            let select_para = payload["paragraph"].as_bool().unwrap_or(false);
            if !extend && !select_word && !select_para {
                if let Some(obj) = session.doc.object_at(page, x, y) {
                    session.selected_object = Some(obj.root());
                } else {
                    session.selected_object = None;
                }
            } else {
                session.selected_object = None;
            }
            if let Some(hit) = session.doc.hit_test(page, x, y) {
                let node = hit.node();
                let offset = hit.offset();
                if select_para {
                    let len = session.doc.paragraph_length(&node);
                    session.anchor_node = node.clone();
                    session.anchor_offset = 0;
                    session.focus_node = node;
                    session.focus_offset = len;
                } else if select_word {
                    let bounds = session.doc.word_at(&node, offset);
                    if bounds.len() >= 2 {
                        session.anchor_node = node.clone();
                        session.anchor_offset = bounds[0];
                        session.focus_node = node;
                        session.focus_offset = bounds[1];
                    } else {
                        session.set_caret(node, offset);
                    }
                } else if extend {
                    session.focus_node = node;
                    session.focus_offset = offset;
                } else {
                    session.set_caret(node, offset);
                }
                session.pending = PendingFormat::default();
                session.goal_x = None;
                session.typing_session = session.typing_session.wrapping_add(1);
            }
        }
        "selectAll" => {
            let first = session.doc.first_position();
            let last = session.doc.last_position();
            session.anchor_node = first.node();
            session.anchor_offset = first.offset();
            session.focus_node = last.node();
            session.focus_offset = last.offset();
            session.pending = PendingFormat::default();
        }
        "jumpToNode" => {
            if let Some(node) = payload["node"].as_str() {
                let offset = payload["offset"].as_u64().unwrap_or(0) as u32;
                session.set_caret(node.to_string(), offset);
            }
        }
        "copyText" => {
            let text = if session.is_collapsed() {
                String::new()
            } else {
                session.doc.copy_text(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                )
            };
            extra = json!({ "text": text });
        }
        "insertText" => {
            let text = payload["text"].as_str().unwrap_or("").to_string();
            if !text.is_empty() {
                let res = if !session.is_collapsed() {
                    wasm_err(session.doc.replace_selection(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        text,
                    ))?
                } else if !session.pending.is_empty() {
                    let p = session.pending.clone();
                    wasm_err(session.doc.type_styled_text(
                        &session.focus_node,
                        session.focus_offset,
                        text,
                        p.bold,
                        p.italic,
                        p.underline,
                        p.strike,
                        p.size_half_points,
                        p.color,
                        p.highlight,
                        p.vert_align,
                        p.font,
                        session.typing_session,
                    ))?
                } else {
                    wasm_err(session.doc.type_styled_text(
                        &session.focus_node,
                        session.focus_offset,
                        text,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        session.typing_session,
                    ))?
                };
                dirty_pages = session.apply_edit_result(&res);
            }
        }
        "pasteText" => {
            let raw = payload["text"].as_str().unwrap_or("");
            if !raw.is_empty() {
                if !session.is_collapsed() {
                    let del = wasm_err(session.doc.delete_selection(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                    ))?;
                    dirty_pages.extend(session.apply_edit_result(&del));
                }
                let normalized = raw.replace("\r\n", "\n");
                let lines: Vec<&str> = normalized.split('\n').collect();
                for (idx, line) in lines.iter().enumerate() {
                    if idx > 0 {
                        let sp = wasm_err(
                            session
                                .doc
                                .split_paragraph(&session.focus_node, session.focus_offset),
                        )?;
                        dirty_pages.extend(session.apply_edit_result(&sp));
                    }
                    if !line.is_empty() {
                        let ins = wasm_err(session.doc.insert_text(
                            &session.focus_node,
                            session.focus_offset,
                            (*line).to_string(),
                        ))?;
                        dirty_pages.extend(session.apply_edit_result(&ins));
                    }
                }
                session.typing_session = session.typing_session.wrapping_add(1);
            }
        }
        "key" => {
            let kind = payload["kind"].as_str().unwrap_or("");
            let shift = payload["shift"].as_bool().unwrap_or(false);
            let mod_key = payload["modKey"].as_bool().unwrap_or(false);
            match kind {
                "enter" => {
                    if !session.is_collapsed() {
                        let del = wasm_err(session.doc.delete_selection(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                        ))?;
                        dirty_pages.extend(session.apply_edit_result(&del));
                    }
                    let res = if shift {
                        wasm_err(
                            session
                                .doc
                                .insert_line_break(&session.focus_node, session.focus_offset),
                        )?
                    } else {
                        wasm_err(
                            session
                                .doc
                                .split_paragraph(&session.focus_node, session.focus_offset),
                        )?
                    };
                    dirty_pages.extend(session.apply_edit_result(&res));
                    session.typing_session = session.typing_session.wrapping_add(1);
                }
                "backspace" => {
                    let res = if !session.is_collapsed() {
                        wasm_err(session.doc.delete_selection(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                        ))?
                    } else if mod_key {
                        wasm_err(
                            session
                                .doc
                                .delete_word_backward(&session.focus_node, session.focus_offset),
                        )?
                    } else {
                        wasm_err(
                            session
                                .doc
                                .delete_backward(&session.focus_node, session.focus_offset),
                        )?
                    };
                    dirty_pages = session.apply_edit_result(&res);
                    session.typing_session = session.typing_session.wrapping_add(1);
                }
                "delete" => {
                    let res = if !session.is_collapsed() {
                        wasm_err(session.doc.delete_selection(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                        ))?
                    } else if mod_key {
                        wasm_err(
                            session
                                .doc
                                .delete_word_forward(&session.focus_node, session.focus_offset),
                        )?
                    } else {
                        wasm_err(
                            session
                                .doc
                                .delete_forward(&session.focus_node, session.focus_offset),
                        )?
                    };
                    dirty_pages = session.apply_edit_result(&res);
                    session.typing_session = session.typing_session.wrapping_add(1);
                }
                "tab" => {
                    let res = if shift {
                        wasm_err(session.doc.adjust_indent(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            -720,
                        ))?
                    } else if !session.is_collapsed() {
                        wasm_err(session.doc.adjust_indent(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            720,
                        ))?
                    } else {
                        wasm_err(session.doc.insert_text(
                            &session.focus_node,
                            session.focus_offset,
                            "\t".to_string(),
                        ))?
                    };
                    dirty_pages = session.apply_edit_result(&res);
                }
                "left" | "right" | "up" | "down" | "wordLeft" | "wordRight" | "home" | "end" => {
                    let vertical = kind == "up" || kind == "down";
                    if vertical && session.goal_x.is_none() {
                        let rect = session
                            .doc
                            .caret_rect(&session.focus_node, session.focus_offset);
                        if rect.len() >= 2 {
                            session.goal_x = Some(rect[1]);
                        }
                    } else if !vertical {
                        session.goal_x = None;
                    }
                    let dir = match (kind, mod_key) {
                        ("left", true) => "wordLeft",
                        ("right", true) => "wordRight",
                        ("home", true) => "docHome",
                        ("end", true) => "docEnd",
                        _ => kind,
                    };
                    if dir == "docHome" || dir == "docEnd" {
                        let pos = if dir == "docHome" {
                            session.doc.first_position()
                        } else {
                            session.doc.last_position()
                        };
                        if shift {
                            session.focus_node = pos.node();
                            session.focus_offset = pos.offset();
                        } else {
                            session.set_caret(pos.node(), pos.offset());
                        }
                    } else if !shift
                        && !session.is_collapsed()
                        && (kind == "left" || kind == "right")
                    {
                        let edge = wasm_err(session.doc.selection_edge(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            kind == "right",
                        ))?;
                        session.set_caret(edge.node(), edge.offset());
                    } else {
                        let moved = wasm_err(session.doc.move_caret(
                            &session.focus_node,
                            session.focus_offset,
                            dir,
                            if vertical { session.goal_x } else { None },
                        ))?;
                        if shift {
                            session.focus_node = moved.node();
                            session.focus_offset = moved.offset();
                        } else {
                            let gx = session.goal_x;
                            session.set_caret(moved.node(), moved.offset());
                            if vertical {
                                session.goal_x = gx;
                            }
                        }
                    }
                    session.typing_session = session.typing_session.wrapping_add(1);
                }
                _ => {}
            }
        }
        "toggleFormat" => {
            let prop = payload["prop"].as_str().unwrap_or("");
            let current = if session.is_collapsed() {
                session
                    .doc
                    .caret_format(&session.focus_node, session.focus_offset)
            } else {
                session.doc.selection_format(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                )
            };
            if session.is_collapsed() {
                match prop {
                    "bold" => {
                        let next = !session.pending.bold.unwrap_or_else(|| current.bold());
                        session.pending.bold = Some(next);
                    }
                    "italic" => {
                        let next = !session.pending.italic.unwrap_or_else(|| current.italic());
                        session.pending.italic = Some(next);
                    }
                    "underline" => {
                        let next = !session
                            .pending
                            .underline
                            .unwrap_or_else(|| current.underline());
                        session.pending.underline = Some(next);
                    }
                    "strike" => {
                        let next = !session.pending.strike.unwrap_or_else(|| current.strike());
                        session.pending.strike = Some(next);
                    }
                    _ => {}
                }
            } else {
                let (b, i, u, s) = match prop {
                    "bold" => (Some(!current.bold()), None, None, None),
                    "italic" => (None, Some(!current.italic()), None, None),
                    "underline" => (None, None, Some(!current.underline()), None),
                    "strike" => (None, None, None, Some(!current.strike())),
                    _ => (None, None, None, None),
                };
                if b.is_some() || i.is_some() || u.is_some() || s.is_some() {
                    let res = wasm_err(session.doc.format_selection(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        b,
                        i,
                        u,
                        s,
                    ))?;
                    dirty_pages = res.dirty_pages();
                    session.revision = res.revision().max(session.revision.saturating_add(1));
                }
            }
        }
        "setFont" => {
            let family = payload["family"].as_str().unwrap_or("").trim().to_string();
            if !family.is_empty() {
                if session.is_collapsed() {
                    session.pending.font = Some(family);
                } else {
                    let res = wasm_err(session.doc.set_font(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        family,
                    ))?;
                    dirty_pages = res.dirty_pages();
                    session.revision = res.revision().max(session.revision.saturating_add(1));
                }
            }
        }
        "setFontSize" => {
            let points = payload["points"].as_f64().unwrap_or(11.0).clamp(6.0, 144.0) as f32;
            if session.is_collapsed() {
                session.pending.size_half_points = Some((points * 2.0).round() as u32);
            } else {
                let res = wasm_err(session.doc.set_font_size(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                    points,
                ))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "setTextColor" => {
            let hex = payload["hex"].as_str().unwrap_or("#000000");
            if session.is_collapsed() {
                session.pending.color = Some(hex.to_string());
            } else {
                let (r, g, b) = parse_hex_rgb(hex)?;
                let res = wasm_err(session.doc.set_text_color(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                    r,
                    g,
                    b,
                ))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "setHighlight" => {
            let name = payload["name"].as_str().unwrap_or("none");
            if session.is_collapsed() {
                session.pending.highlight = Some(name.to_string());
            } else {
                let res = wasm_err(session.doc.set_highlight(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                    name,
                ))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "setVertAlign" => {
            let which = payload["which"].as_str().unwrap_or("baseline");
            if session.is_collapsed() {
                session.pending.vert_align = Some(which.to_string());
            } else {
                let res = wasm_err(session.doc.set_vert_align(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                    which,
                ))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "clearFormatting" => {
            session.pending = PendingFormat::default();
            if !session.is_collapsed() && session.anchor_node == session.focus_node {
                let (s, e) = if session.anchor_offset <= session.focus_offset {
                    (session.anchor_offset, session.focus_offset)
                } else {
                    (session.focus_offset, session.anchor_offset)
                };
                let res = wasm_err(session.doc.clear_formatting(&session.focus_node, s, e))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "changeCase" => {
            let mode = payload["mode"].as_str().unwrap_or("upper");
            if !session.is_collapsed() {
                let selected = session.doc.copy_text(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                );
                if !selected.is_empty() {
                    let transformed = transform_case(&selected, mode);
                    let res = wasm_err(session.doc.replace_selection(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        transformed,
                    ))?;
                    dirty_pages = session.apply_edit_result(&res);
                }
            }
        }
        "setStyle" => {
            let name = payload["name"].as_str().unwrap_or("Normal");
            let res = wasm_err(session.doc.set_paragraph_style(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                name,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setAlignment" => {
            let align = payload["align"].as_str().unwrap_or("start");
            let res = wasm_err(session.doc.set_alignment(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                align,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setLineSpacing" => {
            let percent = payload["percent"].as_u64().unwrap_or(115) as u16;
            let res = wasm_err(session.doc.set_line_spacing(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                percent,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setSpaceBefore" => {
            let twips = payload["twips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.set_space_before(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                twips,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setSpaceAfter" => {
            let twips = payload["twips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.set_space_after(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                twips,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "toggleList" => {
            let kind = payload["kind"].as_str().unwrap_or("bullet");
            let res = wasm_err(session.doc.toggle_list(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                kind,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "adjustIndent" => {
            let delta = payload["deltaTwips"].as_i64().unwrap_or(720) as i32;
            let res = wasm_err(session.doc.adjust_indent(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                delta,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setLeftIndent" => {
            let twips = payload["twips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.set_left_indent(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                twips,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setRightIndent" => {
            let twips = payload["twips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.set_right_indent(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                twips,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setFirstLineIndent" => {
            let twips = payload["twips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.set_first_line_indent(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                twips,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setHyperlink" => {
            let url = payload["url"].as_str().unwrap_or("").trim().to_string();
            let tooltip = payload["tooltip"].as_str().map(str::to_owned);
            if !url.is_empty() && session.anchor_node == session.focus_node {
                let (s, e) = if session.anchor_offset <= session.focus_offset {
                    (session.anchor_offset, session.focus_offset)
                } else {
                    (session.focus_offset, session.anchor_offset)
                };
                if e > s {
                    let res = wasm_err(session.doc.set_hyperlink(
                        &session.focus_node,
                        s,
                        e,
                        url,
                        tooltip,
                    ))?;
                    dirty_pages = res.dirty_pages();
                    session.revision = res.revision().max(session.revision.saturating_add(1));
                }
            }
        }
        "insertImage" => {
            let b64 = payload["bytesBase64"].as_str().unwrap_or("");
            let mime = payload["mime"].as_str().unwrap_or("image/png").to_string();
            let width_emu = payload["widthEmu"].as_f64().unwrap_or(3_657_600.0); // 4 inches
            let height_emu = payload["heightEmu"].as_f64().unwrap_or(2_743_200.0); // 3 inches
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| format!("Invalid image data: {e}"))?;
            let res = wasm_err(session.doc.insert_image(
                &session.focus_node,
                session.focus_offset,
                bytes,
                width_emu,
                height_emu,
                mime,
            ))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertTable" => {
            let rows = payload["rows"].as_u64().unwrap_or(3).clamp(1, 20) as u32;
            let cols = payload["cols"].as_u64().unwrap_or(3).clamp(1, 12) as u32;
            let res = wasm_err(session.doc.insert_table(&session.focus_node, rows, cols))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertBreak" => {
            let kind = payload["kind"].as_str().unwrap_or("page");
            let res = wasm_err(session.doc.insert_break(
                &session.focus_node,
                session.focus_offset,
                kind,
            ))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertSectionBreak" => {
            let start = payload["start"].as_str().unwrap_or("nextPage");
            let res = wasm_err(session.doc.insert_section_break(
                &session.focus_node,
                session.focus_offset,
                start,
            ))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertFootnote" => {
            let res = wasm_err(
                session
                    .doc
                    .insert_footnote(&session.focus_node, session.focus_offset),
            )?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertEndnote" => {
            let res = wasm_err(
                session
                    .doc
                    .insert_endnote(&session.focus_node, session.focus_offset),
            )?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "setParagraphShading" => {
            let clear = payload["clear"].as_bool().unwrap_or(false);
            let (r, g, b) = if clear {
                (255, 255, 255)
            } else {
                parse_hex_rgb(payload["hex"].as_str().unwrap_or("#f3f4f6"))?
            };
            let res = wasm_err(session.doc.set_paragraph_shading(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                r,
                g,
                b,
                clear,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "editRunningContent" => {
            let region = payload["region"].as_str().unwrap_or("header");
            let rect = session
                .doc
                .caret_rect(&session.focus_node, session.focus_offset);
            let page = if rect.len() >= 1 {
                rect[0].max(1) as u32
            } else {
                1
            };
            let res = wasm_err(session.doc.create_running_content(region, page))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "setTrackChanges" => {
            let enabled = payload["enabled"].as_bool().unwrap_or(false);
            let res = wasm_err(session.doc.set_track_revisions(
                enabled,
                &session.focus_node,
                session.focus_offset,
            ))?;
            dirty_pages = res.dirty_pages();
        }
        "addComment" => {
            let text = payload["text"].as_str().unwrap_or("").trim();
            if !text.is_empty() {
                let author = payload["author"].as_str().map(str::to_owned);
                let (s_node, s_off, e_node, e_off) = if session.is_collapsed() {
                    let len = session.doc.paragraph_length(&session.focus_node);
                    (
                        session.focus_node.clone(),
                        0,
                        session.focus_node.clone(),
                        len,
                    )
                } else {
                    let start = wasm_err(session.doc.selection_edge(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        false,
                    ))?;
                    let end = wasm_err(session.doc.selection_edge(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        true,
                    ))?;
                    (start.node(), start.offset(), end.node(), end.offset())
                };
                let res = wasm_err(
                    session
                        .doc
                        .add_comment(&s_node, s_off, &e_node, e_off, text, author, None, None),
                )?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "resolveComment" => {
            let id = payload["id"].as_str().unwrap_or("");
            let done = payload["resolved"].as_bool().unwrap_or(true);
            let res = wasm_err(session.doc.set_comment_resolved(id, done))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "deleteComment" => {
            let id = payload["id"].as_str().unwrap_or("");
            let res = wasm_err(session.doc.delete_comment(id))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "decideRevision" => {
            let id = payload["id"].as_str().unwrap_or("");
            let accept = payload["accept"].as_bool().unwrap_or(true);
            let res = wasm_err(session.doc.decide_revision(id, accept))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "decideAllRevisions" => {
            let accept = payload["accept"].as_bool().unwrap_or(true);
            let res = wasm_err(session.doc.decide_all_revisions(accept))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setProperties" => {
            let raw = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
            let res = wasm_err(session.doc.set_document_properties(&raw))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "find" => {
            let query = payload["query"].as_str().unwrap_or("");
            let forward = payload["forward"].as_bool().unwrap_or(true);
            let match_case = payload["matchCase"].as_bool().unwrap_or(false);
            let m = session.doc.find_text(
                query,
                &session.focus_node,
                session.focus_offset,
                forward,
                match_case,
            );
            if m.found() {
                session.anchor_node = m.start_node();
                session.anchor_offset = m.start_offset();
                session.focus_node = m.end_node();
                session.focus_offset = m.end_offset();
            }
            extra = json!({ "found": m.found() });
        }
        "replace" => {
            let query = payload["query"].as_str().unwrap_or("");
            let replacement = payload["replacement"].as_str().unwrap_or("");
            let match_case = payload["matchCase"].as_bool().unwrap_or(false);
            let replace_all = payload["all"].as_bool().unwrap_or(false);
            let mut count = 0u32;
            if !query.is_empty() {
                if replace_all {
                    let first = session.doc.first_position();
                    let mut cur_node = first.node();
                    let mut cur_off = first.offset();
                    for _ in 0..500 {
                        let m = session
                            .doc
                            .find_text(query, &cur_node, cur_off, true, match_case);
                        if !m.found() {
                            break;
                        }
                        let res = wasm_err(session.doc.replace_selection(
                            &m.start_node(),
                            m.start_offset(),
                            &m.end_node(),
                            m.end_offset(),
                            replacement.to_string(),
                        ))?;
                        dirty_pages.extend(session.apply_edit_result(&res));
                        cur_node = res.node();
                        cur_off = res.offset();
                        count += 1;
                    }
                } else {
                    let selected = if session.is_collapsed() {
                        String::new()
                    } else {
                        session.doc.copy_text(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                        )
                    };
                    let matches_current = if match_case {
                        selected == query
                    } else {
                        selected.eq_ignore_ascii_case(query)
                    };
                    if matches_current && !selected.is_empty() {
                        let res = wasm_err(session.doc.replace_selection(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            replacement.to_string(),
                        ))?;
                        dirty_pages = session.apply_edit_result(&res);
                        count = 1;
                    }
                    let next = session.doc.find_text(
                        query,
                        &session.focus_node,
                        session.focus_offset,
                        true,
                        match_case,
                    );
                    if next.found() {
                        session.anchor_node = next.start_node();
                        session.anchor_offset = next.start_offset();
                        session.focus_node = next.end_node();
                        session.focus_offset = next.end_offset();
                    }
                }
            }
            extra = json!({ "replaced": count });
        }
        other => {
            if let Some(extra_dirty) =
                super::extras::dispatch_extra_action(session, other, payload)?
            {
                dirty_pages = extra_dirty;
            } else {
                return Err(format!("Unsupported docs action: {other}"));
            }
        }
    }

    Ok((dirty_pages, extra))
}
