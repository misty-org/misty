//! Floating draggable interactive rich card window (`misty-buddy-card`):
//! - Lazy-created on demand when Buddy displays a **Mermaid/Excalidraw diagram**, **rendered image**,
//!   or **interactive 3D Scene Spec** (`three`).
//! - Destroyed on dismiss so background RAM stays minimal (no idle WebGL context).
//! - Excluded from OS screen capture (`sharingType = .none` / `WDA_EXCLUDEFROMCAPTURE`).
//! - Strictly schema-validated — **zero arbitrary JS execution** inside `scene3d` or `diagram`.

use std::sync::{LazyLock, Mutex, OnceLock};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::browser::site_data::app_store::OwnStore;

pub(crate) const LABEL: &str = "misty-buddy-card";
pub const CARD_EVENT: &str = "misty://buddy-card";

const DEFAULT_WIDTH: f64 = 520.0;
const DEFAULT_HEIGHT: f64 = 440.0;
const MAX_SCENE_OBJECTS: usize = 64;
const MAX_DIAGRAM_CHARS: usize = 16_000;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RichCardPayload {
    /// Mermaid flowchart/sequence/state/class diagram (optionally rendered in Excalidraw sketch style).
    Diagram {
        title: String,
        mermaid: String,
        #[serde(default)]
        sketch: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
    /// Rendered raster image (PNG/WebP/JPEG/GIF data URL) with zoom & copy controls.
    Image {
        title: String,
        #[serde(rename = "dataUrl")]
        data_url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
    /// Validated interactive 3D Scene Spec JSON rendered in Three.js (`OrbitControls` + raycast picking).
    Scene3d {
        title: String,
        spec: Scene3dSpec,
        #[serde(skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scene3dSpec {
    #[serde(default = "default_camera")]
    pub camera: [f64; 3],
    #[serde(default)]
    pub background: Option<String>,
    pub objects: Vec<Scene3dObject>,
    #[serde(default)]
    pub auto_rotate: bool,
    #[serde(default)]
    pub explode_enabled: bool,
}

fn default_camera() -> [f64; 3] {
    [4.0, 3.0, 5.0]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scene3dObject {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub shape: Scene3dShape,
    #[serde(default = "default_pos")]
    pub position: [f64; 3],
    #[serde(default = "default_pos")]
    pub rotation: [f64; 3],
    #[serde(default = "default_scale")]
    pub scale: [f64; 3],
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub metalness: Option<f64>,
    #[serde(default)]
    pub roughness: Option<f64>,
    #[serde(default)]
    pub wireframe: bool,
    /// Optional unit offset vector used by the Explode slider.
    #[serde(default)]
    pub explode_offset: Option<[f64; 3]>,
    /// Optional spin animation speed (radians/sec around Y).
    #[serde(default)]
    pub spin_y: Option<f64>,
}

fn default_pos() -> [f64; 3] {
    [0.0, 0.0, 0.0]
}
fn default_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}
fn default_color() -> String {
    "#5b9bf8".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Scene3dShape {
    Box {
        size: [f64; 3],
    },
    Sphere {
        radius: f64,
    },
    Cylinder {
        radius_top: f64,
        radius_bottom: f64,
        height: f64,
    },
    Cone {
        radius: f64,
        height: f64,
    },
    Torus {
        radius: f64,
        tube: f64,
    },
    Plane {
        width: f64,
        height: f64,
    },
    Tube {
        points: Vec<[f64; 3]>,
        radius: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RichCardSnapshot {
    pub visible: bool,
    pub payload: Option<RichCardPayload>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static CURRENT: LazyLock<Mutex<Option<RichCardPayload>>> = LazyLock::new(|| Mutex::new(None));

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

pub(crate) fn snapshot() -> RichCardSnapshot {
    let payload = CURRENT.lock().unwrap_or_else(|p| p.into_inner()).clone();
    RichCardSnapshot {
        visible: payload.is_some(),
        payload,
    }
}

pub(crate) fn validate_scene_spec(spec: &Scene3dSpec) -> Result<(), String> {
    if spec.objects.is_empty() {
        return Err("Scene spec must include at least one object.".into());
    }
    if spec.objects.len() > MAX_SCENE_OBJECTS {
        return Err(format!(
            "Scene spec allows at most {MAX_SCENE_OBJECTS} objects."
        ));
    }
    for obj in &spec.objects {
        if obj.id.trim().is_empty() || obj.id.len() > 64 {
            return Err("Each 3D object requires a valid id (1..64 chars).".into());
        }
        if obj.label.trim().is_empty() || obj.label.len() > 120 {
            return Err("Each 3D object requires a valid label.".into());
        }
        if !obj.color.starts_with('#')
            || !(obj.color.len() == 4 || obj.color.len() == 7)
            || !obj.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(format!(
                "Invalid hex color \"{}\" on object \"{}\".",
                obj.color, obj.id
            ));
        }
        let all_finite = |arr: &[f64]| arr.iter().all(|v| v.is_finite() && v.abs() <= 200.0);
        if !all_finite(&obj.position) || !all_finite(&obj.rotation) || !all_finite(&obj.scale) {
            return Err(format!(
                "Non-finite or out-of-range transform on object \"{}\".",
                obj.id
            ));
        }
        if let Scene3dShape::Tube { points, radius } = &obj.shape {
            if points.len() < 2 || points.len() > 64 || !radius.is_finite() || *radius <= 0.0 {
                return Err(format!("Invalid tube geometry on object \"{}\".", obj.id));
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_image_data_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    const ALLOWED_PREFIXES: &[&str] = &[
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/webp;base64,",
        "data:image/gif;base64,",
    ];
    if ALLOWED_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        if trimmed.len() > (MAX_IMAGE_BYTES * 4 / 3) + 128 {
            return Err("Image exceeds maximum allowed size (8 MB).".into());
        }
        return Ok(trimmed.to_string());
    }
    Err("Only PNG, JPEG, WebP, or GIF image data URLs are allowed.".into())
}

pub(crate) fn load_local_image_as_data_url(path: &str) -> Result<String, String> {
    let p = std::path::Path::new(path.trim());
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or("Unsupported image extension.")?;
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return Err("Only PNG, JPEG, WebP, and GIF images are supported.".into()),
    };
    let meta = std::fs::metadata(p).map_err(|e| format!("Couldn't read image: {e}"))?;
    if meta.len() > MAX_IMAGE_BYTES as u64 {
        return Err("Image exceeds 8 MB limit.".into());
    }
    let bytes = std::fs::read(p).map_err(|e| format!("Couldn't read image: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

pub(crate) fn show(payload: RichCardPayload) -> Result<String, String> {
    match &payload {
        RichCardPayload::Diagram { mermaid, .. } => {
            if mermaid.trim().is_empty() || mermaid.chars().count() > MAX_DIAGRAM_CHARS {
                return Err(format!(
                    "Mermaid diagram must be 1..={MAX_DIAGRAM_CHARS} chars."
                ));
            }
        }
        RichCardPayload::Image { data_url, .. } => {
            validate_image_data_url(data_url)?;
        }
        RichCardPayload::Scene3d { spec, .. } => {
            validate_scene_spec(spec)?;
        }
    }

    let summary = match &payload {
        RichCardPayload::Diagram { title, .. } => format!("Opened diagram card \"{title}\"."),
        RichCardPayload::Image { title, .. } => format!("Opened image card \"{title}\"."),
        RichCardPayload::Scene3d { title, spec, .. } => {
            format!(
                "Opened 3D scene \"{title}\" ({} objects).",
                spec.objects.len()
            )
        }
    };

    *CURRENT.lock().unwrap_or_else(|p| p.into_inner()) = Some(payload.clone());

    if let Some(app) = APP.get() {
        ensure_card_window(app)?;
        let _ = app.emit_to(
            LABEL,
            CARD_EVENT,
            RichCardSnapshot {
                visible: true,
                payload: Some(payload),
            },
        );
    }

    Ok(summary)
}

/// Dismiss and destroy the floating rich card window so idle WebGL/DOM RAM drops to zero.
pub(crate) fn dismiss() {
    *CURRENT.lock().unwrap_or_else(|p| p.into_inner()) = None;
    if let Some(app) = APP.get() {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(LABEL) {
                let _ = window.close();
            }
        });
    }
}

fn ensure_card_window(app: &AppHandle) -> Result<(), String> {
    let geom = super::win_platform::notch_geometry();
    let x = geom.display_x + geom.display_width - DEFAULT_WIDTH - 28.0;
    let y = geom.display_y + 72.0;

    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let res = if let Some(window) = handle.get_webview_window(LABEL) {
            super::win_platform::configure_island_window(&window, true, false);
            let _ = window.show();
            Ok(())
        } else {
            tauri::WebviewWindowBuilder::new(
                &handle,
                LABEL,
                tauri::WebviewUrl::App("index.html".into()),
            )
            .initialization_script("window.__MISTY_VIEW__ = \"rich-card\";")
            .own_store()
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(true)
            .shadow(false)
            .focused(false)
            .position(x.max(24.0), y.max(24.0))
            .inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
            .visible(true)
            .build()
            .map(|window| {
                super::win_platform::configure_island_window(&window, true, false);
            })
            .map_err(|e| format!("Couldn't open Buddy card: {e}"))
        };
        let _ = tx.send(res);
    })
    .map_err(|e| e.to_string())?;
    rx.recv()
        .map_err(|_| "Buddy card window never answered.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_safe_3d_scene_spec() {
        let good = Scene3dSpec {
            camera: [4.0, 3.0, 5.0],
            background: None,
            auto_rotate: true,
            explode_enabled: true,
            objects: vec![Scene3dObject {
                id: "piston".into(),
                label: "Piston Head".into(),
                description: Some("Compresses the fuel-air mixture.".into()),
                shape: Scene3dShape::Cylinder {
                    radius_top: 0.8,
                    radius_bottom: 0.8,
                    height: 0.6,
                },
                position: [0.0, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
                color: "#60a5fa".into(),
                opacity: None,
                metalness: Some(0.6),
                roughness: Some(0.3),
                wireframe: false,
                explode_offset: Some([0.0, 1.5, 0.0]),
                spin_y: None,
            }],
        };
        assert!(validate_scene_spec(&good).is_ok());

        let mut bad = good.clone();
        bad.objects[0].color = "javascript:alert(1)".into();
        assert!(validate_scene_spec(&bad).is_err());
    }

    #[test]
    fn rejects_unsafe_image_urls() {
        assert!(validate_image_data_url("data:image/png;base64,iVBORw0KGgo=").is_ok());
        assert!(validate_image_data_url("data:image/svg+xml;base64,PHN2Zz4=").is_err());
        assert!(validate_image_data_url("https://evil.example/tracker.png").is_err());
    }
}
