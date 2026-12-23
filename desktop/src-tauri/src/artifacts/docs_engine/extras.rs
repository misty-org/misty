use serde_json::{json, Value};

use super::{parse_hex_rgb, wasm_err, DocSession, PendingFormat};

pub(super) fn dispatch_extra_action(
    session: &mut DocSession,
    action: &str,
    payload: &Value,
) -> Result<Option<Vec<u32>>, String> {
    let mut dirty_pages: Vec<u32> = Vec::new();
    match action {
        "setUnderlineStyle" => {
            let style = payload["style"].as_str().unwrap_or("single");
            if !session.is_collapsed() {
                let res = wasm_err(session.doc.set_underline_style(
                    &session.anchor_node,
                    session.anchor_offset,
                    &session.focus_node,
                    session.focus_offset,
                    style,
                ))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "formatPainterPick" => {
            if session.painter.is_some() {
                session.painter = None;
            } else {
                let fmt = session
                    .doc
                    .caret_format(&session.focus_node, session.focus_offset);
                let rs = session
                    .doc
                    .caret_run_style(&session.focus_node, session.focus_offset);
                session.painter = Some(PendingFormat {
                    bold: Some(fmt.bold()),
                    italic: Some(fmt.italic()),
                    underline: Some(fmt.underline()),
                    strike: Some(fmt.strike()),
                    size_half_points: (rs.size_points() > 0.0)
                        .then(|| (rs.size_points() * 2.0).round() as u32),
                    color: (!rs.color().is_empty()).then(|| rs.color()),
                    highlight: (!rs.highlight().is_empty()).then(|| rs.highlight()),
                    vert_align: None,
                    font: (!rs.font().is_empty()).then(|| rs.font()),
                });
            }
        }
        "formatPainterApply" => {
            if let Some(p) = session.painter.take() {
                if !session.is_collapsed() {
                    let res = wasm_err(session.doc.format_selection(
                        &session.anchor_node,
                        session.anchor_offset,
                        &session.focus_node,
                        session.focus_offset,
                        p.bold,
                        p.italic,
                        p.underline,
                        p.strike,
                    ))?;
                    dirty_pages.extend(res.dirty_pages());
                    if let Some(font) = p.font {
                        if let Ok(r) = session.doc.set_font(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            font,
                        ) {
                            dirty_pages.extend(r.dirty_pages());
                        }
                    }
                    if let Some(hp) = p.size_half_points {
                        if let Ok(r) = session.doc.set_font_size(
                            &session.anchor_node,
                            session.anchor_offset,
                            &session.focus_node,
                            session.focus_offset,
                            hp as f32 / 2.0,
                        ) {
                            dirty_pages.extend(r.dirty_pages());
                        }
                    }
                    if let Some(hex) = p.color {
                        if let Ok((r, g, b)) = parse_hex_rgb(&hex) {
                            if let Ok(res2) = session.doc.set_text_color(
                                &session.anchor_node,
                                session.anchor_offset,
                                &session.focus_node,
                                session.focus_offset,
                                r,
                                g,
                                b,
                            ) {
                                dirty_pages.extend(res2.dirty_pages());
                            }
                        }
                    }
                    session.revision = session.revision.saturating_add(1);
                }
            }
        }
        "insertShape" => {
            let geometry = payload["geometry"].as_str().unwrap_or("rectangle");
            let res = wasm_err(session.doc.insert_shape(
                &session.focus_node,
                session.focus_offset,
                geometry,
            ))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertTextBox" => {
            let res = wasm_err(
                session
                    .doc
                    .insert_text_box(&session.focus_node, session.focus_offset),
            )?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "insertField" => {
            let kind = payload["kind"].as_str().unwrap_or("PAGE");
            let res = wasm_err(session.doc.insert_field(
                &session.focus_node,
                session.focus_offset,
                kind,
                None,
            ))?;
            dirty_pages = session.apply_edit_result(&res);
        }
        "setPageColor" => {
            let color = payload["hex"].as_str().unwrap_or("");
            let res = wasm_err(session.doc.set_page_color(color))?;
            dirty_pages = (0..session.doc.page_count()).collect();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "tableOp" => {
            let op = payload["op"].as_str().unwrap_or("");
            let res = match op {
                "insertRowAbove" => wasm_err(session.doc.insert_row(&session.focus_node, false))?,
                "insertRowBelow" => wasm_err(session.doc.insert_row(&session.focus_node, true))?,
                "insertColLeft" => wasm_err(session.doc.insert_column(&session.focus_node, false))?,
                "insertColRight" => wasm_err(session.doc.insert_column(&session.focus_node, true))?,
                "deleteRow" => wasm_err(session.doc.delete_row(&session.focus_node))?,
                "deleteCol" => wasm_err(session.doc.delete_column(&session.focus_node))?,
                "deleteTable" => wasm_err(session.doc.delete_table(&session.focus_node))?,
                "distributeRows" => {
                    wasm_err(session.doc.distribute_table_rows(&session.focus_node))?
                }
                "distributeCols" => {
                    wasm_err(session.doc.distribute_table_columns(&session.focus_node))?
                }
                "sortAsc" => wasm_err(session.doc.sort_table(&session.focus_node, "asc", -1))?,
                "sortDesc" => wasm_err(session.doc.sort_table(&session.focus_node, "desc", -1))?,
                "applyStyle" => {
                    let style = payload["style"].as_str().unwrap_or("");
                    wasm_err(session.doc.apply_table_style(&session.focus_node, style))?
                }
                other => return Err(format!("Unsupported table op: {other}")),
            };
            dirty_pages = session.apply_edit_result(&res);
        }
        "toggleFormattingMarks" => {
            let enabled = payload["enabled"].as_bool().unwrap_or(false);
            let patch = json!({
                "paragraph": enabled,
                "tab": enabled,
                "space": enabled,
                "lineBreak": enabled,
                "pageBreak": enabled,
            });
            let _ = wasm_err(session.doc.set_formatting_marks(&patch.to_string()))?;
            dirty_pages = (0..session.doc.page_count()).collect();
        }
        "updatePageSetup" => {
            let mut setup: Value =
                serde_json::from_str(&session.doc.page_setup()).unwrap_or_else(|_| json!({}));
            if let Some(orient) = payload["orientation"].as_str() {
                setup["orientation"] = json!(orient);
                if let (Some(w), Some(h)) = (
                    setup["page_size"]["width"].as_i64(),
                    setup["page_size"]["height"].as_i64(),
                ) {
                    let should_swap =
                        (orient == "landscape" && w < h) || (orient == "portrait" && w > h);
                    if should_swap {
                        setup["page_size"]["width"] = json!(h);
                        setup["page_size"]["height"] = json!(w);
                    }
                }
            }
            if let Some(margin) = payload["marginTwip"].as_i64() {
                setup["page_margins"]["top"] = json!(margin);
                setup["page_margins"]["bottom"] = json!(margin);
                setup["page_margins"]["left"] = json!(margin);
                setup["page_margins"]["right"] = json!(margin);
            }
            if let (Some(w), Some(h)) = (
                payload["widthTwip"].as_i64(),
                payload["heightTwip"].as_i64(),
            ) {
                setup["page_size"]["width"] = json!(w);
                setup["page_size"]["height"] = json!(h);
            }
            if let Some(cols) = payload["columns"].as_u64() {
                setup["columns"]["count"] = json!(cols);
            }
            let res = wasm_err(session.doc.set_page_setup(&setup.to_string()))?;
            dirty_pages = (0..session.doc.page_count()).collect();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "setTabStop" => {
            let pos = payload["positionTwips"].as_i64().unwrap_or(720) as i32;
            let align = payload["alignCode"].as_u64().unwrap_or(0) as u8;
            let res = wasm_err(session.doc.set_tab_stop(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                pos,
                align,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "removeTabStop" => {
            let pos = payload["positionTwips"].as_i64().unwrap_or(0) as i32;
            let res = wasm_err(session.doc.remove_tab_stop(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                pos,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "clearTabStops" => {
            let res = wasm_err(session.doc.clear_tab_stops(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
            ))?;
            dirty_pages = res.dirty_pages();
            session.revision = res.revision().max(session.revision.saturating_add(1));
        }
        "resizeObject" => {
            if let Some(root) = session.selected_object.clone() {
                const EMU_PER_TWIP: f64 = 635.0;
                let left = payload["leftTwip"].as_f64().unwrap_or(0.0) * EMU_PER_TWIP;
                let top = payload["topTwip"].as_f64().unwrap_or(0.0) * EMU_PER_TWIP;
                let width =
                    payload["widthTwip"].as_f64().unwrap_or(1440.0).max(360.0) * EMU_PER_TWIP;
                let height =
                    payload["heightTwip"].as_f64().unwrap_or(1440.0).max(360.0) * EMU_PER_TWIP;
                let res = wasm_err(session.doc.resize_object(&root, left, top, width, height))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "setObjectWrap" => {
            if let Some(root) = session.selected_object.clone() {
                let mode = payload["mode"].as_str().unwrap_or("inline");
                let res = wasm_err(session.doc.set_object_wrap(&root, mode))?;
                dirty_pages = res.dirty_pages();
                session.revision = res.revision().max(session.revision.saturating_add(1));
            }
        }
        "insertToc" => {
            let outline = session.doc.document_outline();
            let header = wasm_err(session.doc.insert_text(
                &session.focus_node,
                session.focus_offset,
                "Table of Contents".to_string(),
            ))?;
            dirty_pages.extend(session.apply_edit_result(&header));
            let _ = session.doc.set_paragraph_style(
                &session.focus_node,
                0,
                &session.focus_node,
                0,
                "Heading 1",
            );
            for row in outline {
                let mut parts = row.splitn(4, '\t');
                let level = parts
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1);
                let _node = parts.next();
                let _collapsed = parts.next();
                let text = parts.next().unwrap_or("").trim();
                if text.is_empty() || text == "Table of Contents" {
                    continue;
                }
                let sp = wasm_err(
                    session
                        .doc
                        .split_paragraph(&session.focus_node, session.focus_offset),
                )?;
                dirty_pages.extend(session.apply_edit_result(&sp));
                let _ = session.doc.set_paragraph_style(
                    &session.focus_node,
                    0,
                    &session.focus_node,
                    0,
                    "Normal",
                );
                let indent = "  ".repeat(level.saturating_sub(1));
                let ins = wasm_err(session.doc.insert_text(
                    &session.focus_node,
                    session.focus_offset,
                    format!("{indent}{text}"),
                ))?;
                dirty_pages.extend(session.apply_edit_result(&ins));
            }
        }
        "setParagraphSpacing" => {
            let before = payload["beforeTwips"].as_i64().unwrap_or(0) as i32;
            let after = payload["afterTwips"].as_i64().unwrap_or(160) as i32;
            let percent = payload["linePercent"].as_u64().unwrap_or(115) as u16;
            let r1 = wasm_err(session.doc.set_space_before(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                before,
            ))?;
            dirty_pages.extend(r1.dirty_pages());
            let r2 = wasm_err(session.doc.set_space_after(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                after,
            ))?;
            dirty_pages.extend(r2.dirty_pages());
            let r3 = wasm_err(session.doc.set_line_spacing(
                &session.anchor_node,
                session.anchor_offset,
                &session.focus_node,
                session.focus_offset,
                percent,
            ))?;
            dirty_pages.extend(r3.dirty_pages());
            session.revision = r3.revision().max(session.revision.saturating_add(1));
        }
        _ => return Ok(None),
    }
    Ok(Some(dirty_pages))
}
