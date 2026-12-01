//! The agent's pointer over an app page: where it is going goes to the window that holds the page,
//! which draws the agent's face there, and the step waits while it travels, as a hand would.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{Emitter, Webview};

const POINT_EVENT: &str = "misty://app-page-point";
const TARGET_PX: f64 = 24.0;
const ARRIVE_MS: u64 = 60;

static POINTERS: OnceLock<Mutex<HashMap<String, (f64, f64)>>> = OnceLock::new();

fn travel_ms(distance: f64) -> u64 {
    if distance.is_nan() || distance < 1.0 {
        return 0;
    }
    (140.0 + 120.0 * (distance / TARGET_PX + 1.0).log2()).clamp(160.0, 720.0) as u64
}

pub(crate) fn forget(mount: &str) {
    if let Some(Ok(mut pointers)) = POINTERS.get().map(Mutex::lock) {
        pointers.remove(mount);
    }
}

pub(crate) async fn point(page: &Webview, mount: &str, agent: &str, prepared: &Value) {
    let (Some(x), Some(y)) = (
        prepared["point"]["x"].as_f64(),
        prepared["point"]["y"].as_f64(),
    ) else {
        return;
    };
    let owner = page.window().label().to_owned();
    let _ = page.emit_to(
        owner,
        POINT_EVENT,
        json!({"mount": mount, "agent": agent, "x": x, "y": y}),
    );
    let width = prepared["viewport"]["width"].as_f64().unwrap_or(0.0);
    let height = prepared["viewport"]["height"].as_f64().unwrap_or(0.0);
    let before = POINTERS
        .get_or_init(Mutex::default)
        .lock()
        .ok()
        .and_then(|mut pointers| pointers.insert(mount.to_owned(), (x, y)));
    let Some((from_x, from_y)) = before else {
        return;
    };
    let travel = travel_ms(((x - from_x) * width).hypot((y - from_y) * height));
    if travel > 0 {
        tokio::time::sleep(Duration::from_millis(travel + ARRIVE_MS)).await;
    }
}
