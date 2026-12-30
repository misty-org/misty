//! How a page or local preview is shown: its zoom, light or dark look, and the size of another device.
use crate::browser::*;
use misty_cef::live::{self, TabControl};
use misty_cef::tab::TabBounds;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Presentation {
    zoom: u16,
    appearance: Appearance,
    viewport: Option<[u16; 2]>,
    #[serde(default)]
    scale: Option<u16>,
}

type Shown = (Presentation, f64);

static SHOWN: LazyLock<Mutex<HashMap<String, Shown>>> = LazyLock::new(Mutex::default);

impl Presentation {
    /// Where the page goes in its pane, and how far it is scaled to fit there.
    pub(in crate::browser) fn fit(&self, pane: TabBounds) -> (TabBounds, f64) {
        let Some([width, height]) = self.viewport else {
            return (pane, 1.0);
        };
        let (width, height) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let max_fit = (pane.width / width).min(pane.height / height);
        let scale = match self.scale {
            Some(percent) => (f64::from(percent.clamp(25, 200)) / 100.0)
                .min(max_fit)
                .max(0.05),
            None => max_fit.min(1.0).max(0.05),
        };
        let (shown_width, shown_height) = (
            (width * scale).min(pane.width).max(1.0),
            (height * scale).min(pane.height).max(1.0),
        );
        let place = TabBounds {
            x: pane.x + (pane.width - shown_width) / 2.0,
            y: pane.y + (pane.height - shown_height) / 2.0,
            width: shown_width,
            height: shown_height,
        };
        (place, scale)
    }
}

fn send_emulation_on_main(id: &str, presentation: Presentation, scale: f64) {
    let scheme = match presentation.appearance {
        Appearance::System => "",
        Appearance::Light => "light",
        Appearance::Dark => "dark",
    };
    live::send_cdp_on_ui_thread(
        id,
        None,
        "Emulation.setEmulatedMedia",
        &json!({"features": [{"name": "prefers-color-scheme", "value": scheme}]}),
    );
    match presentation.viewport {
        Some([width, height]) => live::send_cdp_on_ui_thread(
            id,
            None,
            "Emulation.setDeviceMetricsOverride",
            &json!({
                "width": width, "height": height, "deviceScaleFactor": 0,
                "mobile": false, "scale": scale,
            }),
        ),
        None => live::send_cdp_on_ui_thread(
            id,
            None,
            "Emulation.clearDeviceMetricsOverride",
            &json!({}),
        ),
    };
}

/// Call on the main thread, once the page has been placed.
pub(in crate::browser) fn apply_on_main(id: &str, presentation: Presentation, scale: f64) {
    let shown = (presentation, scale);
    let Ok(mut all) = SHOWN.lock() else { return };
    if all.get(id) == Some(&shown) || !live::has_live_browser(id) {
        return;
    }
    let before = all.insert(id.to_owned(), shown);
    drop(all);
    let apply_zoom = match before {
        Some((old, _)) => old.zoom != presentation.zoom,
        None => !id.starts_with("page-") || presentation.zoom != 100,
    };
    if apply_zoom {
        live::control_on_ui_thread(id, TabControl::Zoom(f64::from(presentation.zoom) / 100.0));
    }
    send_emulation_on_main(id, presentation, scale);
}

/// Re-applies an active viewport or appearance override after a navigation completes.
pub(in crate::browser) fn reapply_on_main(id: &str) {
    let active = SHOWN.lock().ok().and_then(|all| all.get(id).copied());
    let Some((presentation, scale)) = active else {
        return;
    };
    if (presentation.viewport.is_none() && presentation.appearance == Appearance::System)
        || !live::has_live_browser(id)
    {
        return;
    }
    send_emulation_on_main(id, presentation, scale);
}

pub(in crate::browser) fn forget(id: &str) {
    if let Ok(mut shown) = SHOWN.lock() {
        shown.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_size_is_centered_and_only_ever_scaled_down() {
        let pane = TabBounds {
            x: 0.0,
            y: 38.0,
            width: 1280.0,
            height: 762.0,
        };
        let shown = |viewport| Presentation {
            zoom: 100,
            appearance: Appearance::System,
            viewport,
            scale: None,
        };
        let (place, scale) = shown(None).fit(pane);
        assert_eq!((place.width, place.height, scale), (1280.0, 762.0, 1.0));
        let (place, scale) = shown(Some([390, 844])).fit(pane);
        assert!((scale - 762.0 / 844.0).abs() < 1e-9);
        assert!((place.y - 38.0).abs() < 1e-9);
        assert!((place.x - (1280.0 - place.width) / 2.0).abs() < 1e-9);
        assert_eq!(shown(Some([400, 300])).fit(pane).1, 1.0);
    }

    #[test]
    fn explicit_scale_respects_percentage_and_stays_inside_pane() {
        let pane = TabBounds {
            x: 10.0,
            y: 20.0,
            width: 1000.0,
            height: 900.0,
        };
        let half = Presentation {
            zoom: 100,
            appearance: Appearance::System,
            viewport: Some([400, 800]),
            scale: Some(50),
        };
        let (place, scale) = half.fit(pane);
        assert!((scale - 0.5).abs() < 1e-9);
        assert!((place.width - 200.0).abs() < 1e-9);
        assert!((place.height - 400.0).abs() < 1e-9);
        let zoomed = Presentation {
            scale: Some(150),
            ..half
        };
        let (place, scale) = zoomed.fit(pane);
        assert!((scale - 900.0 / 800.0).abs() < 1e-9);
        assert!(place.width <= pane.width + 1e-6);
        assert!(place.height <= pane.height + 1e-6);
    }
}
