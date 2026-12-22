//! Commands for what surrounds a turn: hotkeys, speech, cards, routines, the browser bridge and drawing.

use super::*;

#[tauri::command]
pub fn buddy_hotkeys_get(webview: Webview) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::config())
}

#[tauri::command]
pub fn buddy_hotkeys_set(
    webview: Webview,
    config: super::super::hotkeys::HotkeyConfig,
) -> Result<super::super::hotkeys::HotkeyConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::hotkeys::set_config(config))
}

#[tauri::command]
pub fn buddy_tts_get(webview: Webview) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    Ok(serde_json::json!({
        "config": super::super::tts::config(),
        "keys": super::super::tts::byo_key_status(),
    }))
}

#[tauri::command]
pub fn buddy_tts_set(
    webview: Webview,
    config: super::super::tts::TtsConfig,
) -> Result<super::super::tts::TtsConfig, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::tts::set_config(config))
}

#[tauri::command]
pub fn buddy_tts_set_key(
    webview: Webview,
    provider: String,
    key: String,
) -> Result<serde_json::Value, String> {
    check_allowed_window(&webview)?;
    super::super::tts::set_byo_key(&provider, &key)?;
    Ok(super::super::tts::byo_key_status())
}

#[tauri::command]
pub fn buddy_notch_geometry(
    webview: Webview,
) -> Result<super::super::win_platform::NotchGeometry, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::win_platform::notch_geometry())
}

#[tauri::command]
pub fn buddy_card_snapshot(
    webview: Webview,
) -> Result<super::super::rich_card::RichCardSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::rich_card::snapshot())
}

#[tauri::command]
pub fn buddy_card_dismiss(webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    super::super::rich_card::dismiss();
    Ok(())
}

#[tauri::command]
pub async fn buddy_card_ask_part(
    app: AppHandle,
    webview: Webview,
    part_label: String,
    description: Option<String>,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = match description.filter(|d| !d.trim().is_empty()) {
        Some(d) => {
            format!("Explain the \"{part_label}\" part we just clicked ({d}) in 2 short sentences.")
        }
        None => format!("Explain the \"{part_label}\" part I just clicked in 2 short sentences."),
    };
    show_bar(false)?;
    buddy_bar_run(app, webview, prompt).await
}

#[tauri::command]
pub fn buddy_card_show_demo(webview: Webview, kind: String) -> Result<String, String> {
    check_allowed_window(&webview)?;
    use super::super::rich_card::{
        self, RichCardPayload, Scene3dObject, Scene3dShape, Scene3dSpec,
    };
    match kind.as_str() {
        "diagram" => rich_card::show(RichCardPayload::Diagram {
            title: "Buddy Rendering Pipeline".into(),
            mermaid: "flowchart LR\n  Voice[Ctrl+Option Voice] --> Whisper[Local Whisper]\n  Whisper --> Buddy[Buddy Engine]\n  Buddy --> Overlay[2D SVG + KaTeX]\n  Buddy --> Card[Mermaid / Image / 3D]".into(),
            sketch: true,
            caption: Some("Toggle sketch mode or drag anywhere on screen.".into()),
        }),
        "scene3d" => rich_card::show(RichCardPayload::Scene3d {
            title: "4-Stroke Piston Assembly".into(),
            caption: Some("Drag to orbit · slide Explode · click any part to ask Buddy.".into()),
            spec: Scene3dSpec {
                camera: [4.2, 3.0, 5.2],
                background: None,
                auto_rotate: true,
                explode_enabled: true,
                objects: vec![
                    Scene3dObject {
                        id: "cylinder".into(),
                        label: "Cylinder Block".into(),
                        description: Some("Encloses the combustion chamber.".into()),
                        shape: Scene3dShape::Cylinder { radius_top: 1.05, radius_bottom: 1.05, height: 1.9 },
                        position: [0.0, 0.2, 0.0],
                        rotation: [0.0, 0.0, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#64748b".into(),
                        opacity: Some(0.45),
                        metalness: Some(0.5),
                        roughness: Some(0.35),
                        wireframe: false,
                        explode_offset: Some([0.0, 0.0, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "piston".into(),
                        label: "Piston Head".into(),
                        description: Some("Moves up and down to compress air-fuel mixture.".into()),
                        shape: Scene3dShape::Cylinder { radius_top: 0.92, radius_bottom: 0.92, height: 0.6 },
                        position: [0.0, 0.55, 0.0],
                        rotation: [0.0, 0.0, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#60a5fa".into(),
                        opacity: None,
                        metalness: Some(0.75),
                        roughness: Some(0.25),
                        wireframe: false,
                        explode_offset: Some([0.0, 1.15, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "rod".into(),
                        label: "Connecting Rod".into(),
                        description: Some("Links the piston to the crankshaft.".into()),
                        shape: Scene3dShape::Box { size: [0.22, 1.35, 0.22] },
                        position: [0.0, -0.35, 0.0],
                        rotation: [0.0, 0.0, 0.14],
                        scale: [1.0, 1.0, 1.0],
                        color: "#f59e0b".into(),
                        opacity: None,
                        metalness: Some(0.6),
                        roughness: Some(0.3),
                        wireframe: false,
                        explode_offset: Some([0.8, -0.25, 0.0]),
                        spin_y: None,
                    },
                    Scene3dObject {
                        id: "crank".into(),
                        label: "Crankshaft".into(),
                        description: Some("Converts linear motion into rotational torque.".into()),
                        shape: Scene3dShape::Torus { radius: 0.62, tube: 0.15 },
                        position: [0.0, -1.1, 0.0],
                        rotation: [0.0, 1.57, 0.0],
                        scale: [1.0, 1.0, 1.0],
                        color: "#34d399".into(),
                        opacity: None,
                        metalness: Some(0.8),
                        roughness: Some(0.22),
                        wireframe: false,
                        explode_offset: Some([0.0, -1.1, 0.0]),
                        spin_y: Some(0.8),
                    },
                ],
            },
        }),
        "image" => {
            // Generate a crisp tiny 240×120 PNG gradient card directly in RAM for zero-dependency verification.
            let mut img = image::RgbaImage::new(320, 180);
            for (x, y, px) in img.enumerate_pixels_mut() {
                let r = (24 + (x * 90) / 320) as u8;
                let g = (38 + (y * 120) / 180) as u8;
                let b = (92 + (x * 130) / 320) as u8;
                *px = image::Rgba([r, g, b, 255]);
            }
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            let b64 = base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                buf.into_inner(),
            );
            rich_card::show(RichCardPayload::Image {
                title: "Rendered Sample Image".into(),
                data_url: format!("data:image/png;base64,{b64}"),
                caption: Some("Rendered locally into a draggable card (PNG/WebP/JPEG/GIF).".into()),
            })
        }
        other => Err(format!("Unknown demo card kind: {other}")),
    }
}

#[tauri::command]
pub fn buddy_test_math(webview: Webview) -> Result<String, String> {
    check_allowed_window(&webview)?;
    let (_, fw, fh) = display_geometry(None)?;
    let cx = f64::from(fw) * 0.5;
    let cy = f64::from(fh) * 0.36;

    // 1. Crisp sanitized SVG 3-4-5 right triangle with right-angle marker and non-overlapping labels.
    let triangle_svg = r##"<svg viewBox="0 0 360 270" xmlns="http://www.w3.org/2000/svg">
  <rect x="64" y="100" width="96" height="96" fill="rgba(59,130,246,0.14)" stroke="#60a5fa" stroke-width="1.5" stroke-dasharray="4 3"/>
  <rect x="160" y="196" width="128" height="44" fill="rgba(52,211,153,0.12)" stroke="#34d399" stroke-width="1.5" stroke-dasharray="4 3"/>
  <polygon points="160,100 160,196 288,196" fill="rgba(96,165,250,0.20)" stroke="none"/>
  <line x1="160" y1="100" x2="160" y2="196" stroke="#60a5fa" stroke-width="4" stroke-linecap="round"/>
  <line x1="160" y1="196" x2="288" y2="196" stroke="#34d399" stroke-width="4" stroke-linecap="round"/>
  <line x1="160" y1="100" x2="288" y2="196" stroke="#f59e0b" stroke-width="4.5" stroke-linecap="round"/>
  <polyline points="160,180 176,180 176,196" fill="none" stroke="#f8fafc" stroke-width="2.5"/>
  <text x="112" y="142" fill="#93c5fd" font-family="system-ui, sans-serif" font-size="16" font-weight="700" text-anchor="middle">a = 3</text>
  <text x="112" y="164" fill="#60a5fa" font-family="system-ui, sans-serif" font-size="13" text-anchor="middle">a² = 9</text>
  <text x="224" y="223" fill="#6ee7b7" font-family="system-ui, sans-serif" font-size="15" font-weight="700" text-anchor="middle">b = 4  (b² = 16)</text>
  <text x="234" y="138" fill="#fcd34d" font-family="system-ui, sans-serif" font-size="17" font-weight="700">c = 5</text>
  <text x="234" y="156" fill="#fbbf24" font-family="system-ui, sans-serif" font-size="12">(c² = 25)</text>
  <text x="180" y="34" fill="#f8fafc" font-family="system-ui, sans-serif" font-size="16" font-weight="600" text-anchor="middle">3-4-5 Right Triangle (90°)</text>
  <text x="180" y="54" fill="#94a3b8" font-family="system-ui, sans-serif" font-size="12" text-anchor="middle">Sum of legs squared equals hypotenuse squared</text>
</svg>"##;

    let _ = annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Svg,
        x: cx - 320.0,
        y: cy - 110.0,
        width: Some(360.0),
        height: Some(270.0),
        svg: Some(triangle_svg.into()),
        text: Some("Right Triangle (sanitized SVG)".into()),
        color: Some("blue".into()),
        clear_previous: true,
        keep: true,
        anchor: false,
        ..Default::default()
    })?;

    // 2. Real KaTeX Pythagorean Theorem proof card.
    let _ = annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Math,
        x: cx + 90.0,
        y: cy - 60.0,
        latex: Some(
            r"\begin{aligned} a^2 + b^2 &= c^2 \\ 3^2 + 4^2 &= 5^2 \\ 9 + 16 &= 25 \;\checkmark \end{aligned}"
                .into(),
        ),
        text: Some("Pythagorean Theorem (KaTeX)".into()),
        color: Some("amber".into()),
        clear_previous: false,
        keep: true,
        anchor: false,
        ..Default::default()
    })?;

    // 3. Curved sketchy arrow connecting the hypotenuse c to the theorem equation.
    annotations::add_from_frame(annotations::DrawInput {
        kind: annotations::AnnotationKind::Arrow,
        x: cx + 90.0,
        y: cy + 12.0,
        to_x: Some(cx - 88.0),
        to_y: Some(cy + 40.0),
        text: Some("hypotenuse c".into()),
        color: Some("amber".into()),
        sketchy: true,
        clear_previous: false,
        keep: true,
        anchor: false,
        ..Default::default()
    })
}

#[tauri::command]
pub fn buddy_proactive_snapshot(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::snapshot())
}

#[tauri::command]
pub fn buddy_proactive_update(
    webview: Webview,
    morning_scan_enabled: Option<bool>,
    morning_hour: Option<u8>,
    sources: Option<super::super::proactive::ProactiveSources>,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::update_settings(
        morning_scan_enabled,
        morning_hour,
        sources,
    ))
}

#[tauri::command]
pub fn buddy_proactive_scan(
    webview: Webview,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::run_local_scan())
}

#[tauri::command]
pub async fn buddy_proactive_confirm(
    app: AppHandle,
    webview: Webview,
    id: String,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let prompt = super::super::proactive::confirm_card(&id)?;
    show_bar(false)?;
    buddy_bar_run(app, webview, prompt).await
}

#[tauri::command]
pub fn buddy_proactive_dismiss(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::dismiss_card(&id))
}

#[tauri::command]
pub fn buddy_account_upsert(
    webview: Webview,
    slot: super::super::proactive::ConnectorAccountSlot,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_account_slot(slot)
}

#[tauri::command]
pub fn buddy_account_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_account_slot(&id))
}

#[tauri::command]
pub fn buddy_routine_upsert(
    webview: Webview,
    routine: super::super::proactive::BuddyRoutine,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    super::super::proactive::upsert_routine(routine)
}

#[tauri::command]
pub fn buddy_routine_remove(
    webview: Webview,
    id: String,
) -> Result<super::super::proactive::ProactiveSnapshot, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::proactive::remove_routine(&id))
}

#[tauri::command]
pub fn buddy_bridge_status(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    check_allowed_window(&webview)?;
    Ok(super::super::browser_bridge::status())
}

#[tauri::command]
pub fn buddy_bridge_start(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    check_allowed_window(&webview)?;
    super::super::browser_bridge::start()
}

#[tauri::command]
pub fn buddy_bridge_token(webview: Webview) -> Result<String, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only main Misty windows can view the pairing token.".into());
    }
    Ok(super::super::browser_bridge::pairing_token())
}

#[tauri::command]
pub fn buddy_bridge_rotate(
    webview: Webview,
) -> Result<super::super::browser_bridge::BrowserBridgeStatus, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only main Misty windows can rotate the pairing token.".into());
    }
    Ok(super::super::browser_bridge::rotate_token())
}

#[tauri::command]
pub fn buddy_draw_mode(webview: Webview, active: bool) -> Result<bool, String> {
    check_allowed_window(&webview)?;
    annotations::set_draw_mode(active)
}

#[tauri::command]
pub async fn buddy_submit_drawing(
    app: AppHandle,
    webview: Webview,
    strokes: Vec<annotations::UserStroke>,
    prompt: Option<String>,
) -> Result<BuddySnapshot, String> {
    check_allowed_window(&webview)?;
    let region_ctx = annotations::commit_user_strokes(strokes)?;
    show_bar(true)?;
    let user_text = prompt.unwrap_or_default().trim().to_string();
    let combined = match (region_ctx, user_text.is_empty()) {
        (Some(ctx), true) => {
            format!("{ctx} What is inside this circled area and how can you help with it?")
        }
        (Some(ctx), false) => format!("{ctx} User request: {user_text}"),
        (None, false) => user_text,
        (None, true) => return Ok(snapshot_with_app(Some(&app))),
    };
    buddy_bar_run(app, webview, combined).await
}
