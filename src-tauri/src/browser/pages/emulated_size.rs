use std::{collections::HashMap, sync::Mutex};

use crate::browser::*;

#[derive(Clone, Copy)]
struct Home {
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
}

#[derive(Default)]
struct Sizes {
    display: HashMap<String, (f64, super::presentation::Appearance)>,
    asked: HashMap<String, (f64, f64)>,
    homes: HashMap<String, Home>,
}

fn sizes() -> &'static Mutex<Sizes> {
    static SIZES: std::sync::OnceLock<Mutex<Sizes>> = std::sync::OnceLock::new();
    SIZES.get_or_init(Default::default)
}

pub(in crate::browser) fn placed(
    webview: &Webview,
    position: LogicalPosition<f64>,
    size: LogicalSize<f64>,
) -> (LogicalPosition<f64>, LogicalSize<f64>, Option<f64>) {
    let Ok(mut sizes) = sizes().lock() else {
        return (position, size, None);
    };
    let label = webview.label().to_owned();
    sizes.homes.insert(label.clone(), Home { position, size });
    let Some(&asked) = sizes.asked.get(&label) else {
        return (position, size, None);
    };
    let fit = misty_page_runtime::fit([position.x, position.y, size.width, size.height], asked);
    let (width, height, zoom) = misty_page_runtime::snap(&fit, asked);
    (
        LogicalPosition::new(fit.x.round(), fit.y.round()),
        LogicalSize::new(width, height),
        Some(zoom),
    )
}

pub(crate) fn forget(label: &str) {
    if let Ok(mut sizes) = sizes().lock() {
        sizes.asked.remove(label);
        sizes.homes.remove(label);
        sizes.display.remove(label);
    }
}
