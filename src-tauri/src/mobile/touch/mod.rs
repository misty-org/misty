#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;

use super::push::Capability;
use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Runtime, Webview,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Haptic {
    Detent,
    Threshold,
    ThresholdOff,
    Lift,
    DragStart,
    ToggleOn,
    ToggleOff,
    Success,
    Warning,
    Error,
}

impl Haptic {
    #[cfg(test)]
    const ALL: [Haptic; 10] = [
        Haptic::Detent,
        Haptic::Threshold,
        Haptic::ThresholdOff,
        Haptic::Lift,
        Haptic::DragStart,
        Haptic::ToggleOn,
        Haptic::ToggleOff,
        Haptic::Success,
        Haptic::Warning,
        Haptic::Error,
    ];

    #[cfg(test)]
    fn name(self) -> &'static str {
        match self {
            Haptic::Detent => "detent",
            Haptic::Threshold => "threshold",
            Haptic::ThresholdOff => "threshold-off",
            Haptic::Lift => "lift",
            Haptic::DragStart => "drag-start",
            Haptic::ToggleOn => "toggle-on",
            Haptic::ToggleOff => "toggle-off",
            Haptic::Success => "success",
            Haptic::Warning => "warning",
            Haptic::Error => "error",
        }
    }

    fn parse(kind: &str) -> Option<Self> {
        Some(match kind {
            "detent" => Haptic::Detent,
            "threshold" => Haptic::Threshold,
            "threshold-off" => Haptic::ThresholdOff,
            "lift" => Haptic::Lift,
            "drag-start" => Haptic::DragStart,
            "toggle-on" => Haptic::ToggleOn,
            "toggle-off" => Haptic::ToggleOff,
            "success" => Haptic::Success,
            "warning" => Haptic::Warning,
            "error" => Haptic::Error,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardCurve {
    Ios,
    Android,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Contrast {
    Standard,
    More,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    Micro,
    Caption,
    Meta,
    Control,
    Body,
    Page,
    Title,
    Display,
}

#[allow(dead_code)]
impl TextRole {
    pub const ALL: [TextRole; 8] = [
        TextRole::Micro,
        TextRole::Caption,
        TextRole::Meta,
        TextRole::Control,
        TextRole::Body,
        TextRole::Page,
        TextRole::Title,
        TextRole::Display,
    ];

    pub const fn base(self) -> f64 {
        match self {
            TextRole::Micro => 12.0,
            TextRole::Caption => 13.0,
            TextRole::Meta => 14.0,
            TextRole::Control => 15.0,
            TextRole::Body => 16.0,
            TextRole::Page => 17.0,
            TextRole::Title => 20.0,
            TextRole::Display => 26.0,
        }
    }
}

#[allow(dead_code)]
const MAX_TEXT_GROWTH: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct TextSizes {
    micro: f64,
    caption: f64,
    meta: f64,
    control: f64,
    body: f64,
    page: f64,
    title: f64,
    display: f64,
}

#[allow(dead_code)]
impl TextSizes {
    pub const BASE: TextSizes = TextSizes {
        micro: TextRole::Micro.base(),
        caption: TextRole::Caption.base(),
        meta: TextRole::Meta.base(),
        control: TextRole::Control.base(),
        body: TextRole::Body.base(),
        page: TextRole::Page.base(),
        title: TextRole::Title.base(),
        display: TextRole::Display.base(),
    };

    pub fn from_fn(size: impl Fn(TextRole) -> f64) -> Self {
        let mut sizes = TextSizes::BASE;
        for role in TextRole::ALL {
            let base = role.base();
            let scaled = size(role);
            let value = if scaled.is_finite() && scaled > 0.0 {
                (scaled.min(base * MAX_TEXT_GROWTH) * 100.0).round() / 100.0
            } else {
                base
            };
            *sizes.slot(role) = value;
        }
        sizes
    }

    pub fn get(&self, role: TextRole) -> f64 {
        match role {
            TextRole::Micro => self.micro,
            TextRole::Caption => self.caption,
            TextRole::Meta => self.meta,
            TextRole::Control => self.control,
            TextRole::Body => self.body,
            TextRole::Page => self.page,
            TextRole::Title => self.title,
            TextRole::Display => self.display,
        }
    }

    fn slot(&mut self, role: TextRole) -> &mut f64 {
        match role {
            TextRole::Micro => &mut self.micro,
            TextRole::Caption => &mut self.caption,
            TextRole::Meta => &mut self.meta,
            TextRole::Control => &mut self.control,
            TextRole::Body => &mut self.body,
            TextRole::Page => &mut self.page,
            TextRole::Title => &mut self.title,
            TextRole::Display => &mut self.display,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    seq: u64,
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
    keyboard: f64,
    keyboard_ms: f64,
    keyboard_curve: KeyboardCurve,
    gesture_left: f64,
    gesture_right: f64,
    text_sizes: TextSizes,
    bold_text: bool,
    contrast: Contrast,
    cross_fade: bool,
    reduce_motion: bool,
    long_press_ms: f64,
    os_major: u32,
    push: Capability,
}

const DEFAULT_LONG_PRESS_MS: f64 = 400.0;

impl Frame {
    const fn initial() -> Self {
        Frame {
            seq: 0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
            keyboard: 0.0,
            keyboard_ms: 0.0,
            keyboard_curve: if cfg!(target_os = "android") {
                KeyboardCurve::Android
            } else {
                KeyboardCurve::Ios
            },
            gesture_left: 0.0,
            gesture_right: 0.0,
            text_sizes: TextSizes::BASE,
            bold_text: false,
            contrast: Contrast::Standard,
            cross_fade: false,
            reduce_motion: false,
            long_press_ms: DEFAULT_LONG_PRESS_MS,
            os_major: 0,
            push: Capability::NotAsked,
        }
    }
}

impl Default for Frame {
    fn default() -> Self {
        Frame::initial()
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackPhase {
    Start,
    Progress,
    Cancel,
    Commit,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackEdge {
    Left,
    Right,
}

const PLATFORM: &str = if cfg!(target_os = "android") {
    "android"
} else {
    "ios"
};

type Sink = Box<dyn Fn(String) + Send>;

static FRAME: Mutex<Frame> = Mutex::new(Frame::initial());
static SINK: OnceLock<Mutex<Option<Sink>>> = OnceLock::new();

fn sink() -> &'static Mutex<Option<Sink>> {
    SINK.get_or_init(Default::default)
}

fn change_frame(change: impl FnOnce(&mut Frame)) -> Option<Frame> {
    let Ok(mut frame) = FRAME.lock() else {
        return None;
    };
    let mut next = *frame;
    change(&mut next);
    next.seq = frame.seq;
    if next == *frame {
        return None;
    }
    next.seq = frame.seq + 1;
    *frame = next;
    Some(next)
}

#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
fn update_frame(change: impl FnOnce(&mut Frame)) {
    let Some(next) = change_frame(change) else {
        return;
    };
    let Ok(payload) = serde_json::to_string(&next) else {
        return;
    };
    run_in_page(format!(
        "window.__mistyApplyFrame&&window.__mistyApplyFrame({payload})"
    ));
}

fn run_in_page(script: String) {
    if let Ok(sink) = sink().lock() {
        if let Some(eval) = sink.as_ref() {
            eval(script);
        }
    }
}

#[cfg_attr(not(mobile), allow(dead_code))]
pub(crate) fn report_app_state(active: bool) {
    run_in_page(format!(
        "window.__mistyApplyAppState&&window.__mistyApplyAppState({active})"
    ));
}

#[allow(dead_code)]
pub(crate) fn report_back(phase: BackPhase, progress: f64, edge: BackEdge, x: f64, y: f64) {
    let progress = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let event = serde_json::json!({
        "phase": phase,
        "progress": progress,
        "edge": edge,
        "x": if x.is_finite() { x } else { 0.0 },
        "y": if y.is_finite() { y } else { 0.0 },
    });
    run_in_page(format!(
        "window.__mistyApplyBack&&window.__mistyApplyBack({event})"
    ));
}

#[allow(dead_code)]
pub(crate) fn report_scroll_top() {
    run_in_page("window.__mistyApplyScrollTop&&window.__mistyApplyScrollTop()".into());
}

#[allow(dead_code)]
pub(crate) fn report_escape() {
    run_in_page("window.__mistyApplyEscape&&window.__mistyApplyEscape()".into());
}

#[allow(dead_code)]
pub(crate) fn report_magic_tap() {
    run_in_page("window.__mistyApplyMagicTap&&window.__mistyApplyMagicTap()".into());
}

#[tauri::command]
fn haptic<R: Runtime>(app: AppHandle<R>, webview: Webview<R>, kind: String) -> Result<(), String> {
    let kind = Haptic::parse(&kind).ok_or("Unknown haptic")?;
    #[cfg(target_os = "ios")]
    {
        let _ = webview;
        app.run_on_main_thread(move || ios::haptic(kind))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "android")]
    {
        let _ = app;
        webview
            .with_webview(move |platform| {
                platform
                    .jni_handle()
                    .exec(move |env, _activity, view| android::haptic(env, view, kind))
            })
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = (app, webview, kind);
    Ok(())
}

#[tauri::command]
fn prepare_haptic<R: Runtime>(app: AppHandle<R>, kind: String) -> Result<(), String> {
    let kind = Haptic::parse(&kind).ok_or("Unknown haptic")?;
    #[cfg(target_os = "ios")]
    app.run_on_main_thread(move || ios::prepare_haptic(kind))
        .map_err(|error| error.to_string())?;
    #[cfg(target_os = "android")]
    {
        let _ = app;
        android::prepare_haptic(kind);
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = (app, kind);
    Ok(())
}

#[tauri::command]
fn set_theme<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    theme: String,
) -> Result<(), String> {
    let dark = match theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => return Err("Unknown theme".into()),
    };
    #[cfg(target_os = "ios")]
    {
        let _ = webview;
        app.run_on_main_thread(move || ios::set_theme(dark))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "android")]
    {
        let _ = app;
        webview
            .with_webview(move |platform| {
                platform
                    .jni_handle()
                    .exec(move |env, activity, view| android::set_theme(env, activity, view, dark))
            })
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = (app, webview, dark);
    Ok(())
}

#[tauri::command]
fn set_back_enabled<R: Runtime>(webview: Webview<R>, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "android")]
    webview
        .with_webview(move |platform| {
            platform
                .jni_handle()
                .exec(move |env, activity, _view| android::set_back_enabled(env, activity, enabled))
        })
        .map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = (webview, enabled);
    Ok(())
}

#[tauri::command]
fn scrollers<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "ios")]
    app.run_on_main_thread(ios::scrollers)
        .map_err(|error| error.to_string())?;
    #[cfg(not(target_os = "ios"))]
    let _ = app;
    Ok(())
}

#[tauri::command]
fn frame() -> Frame {
    FRAME.lock().map(|frame| *frame).unwrap_or_default()
}

const MAX_LINK_LENGTH: usize = 4096;

fn external_link(raw: &str) -> Result<url::Url, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > MAX_LINK_LENGTH {
        return Err("This link can't be opened".into());
    }
    let url = url::Url::parse(raw).map_err(|_| "This link can't be opened")?;
    match url.scheme() {
        "https" if url.username().is_empty() && url.password().is_none() => Ok(url),
        "mailto" => Ok(url),
        _ => Err("This link can't be opened".into()),
    }
}

#[tauri::command]
async fn open_url<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    url: String,
) -> Result<(), String> {
    let url = external_link(&url)?;
    #[cfg(target_os = "ios")]
    {
        let _ = webview;
        let (sent, opened) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || ios::open_url(url.as_str(), sent))
            .map_err(|error| error.to_string())?;
        match opened.await {
            Ok(true) => Ok(()),
            _ => Err("Could not open the link".into()),
        }
    }
    #[cfg(target_os = "android")]
    {
        let _ = app;
        let (sent, opened) = tokio::sync::oneshot::channel();
        webview
            .with_webview(move |platform| {
                platform.jni_handle().exec(move |env, activity, _view| {
                    let _ = sent.send(android::open_url(env, activity, url.as_str()));
                })
            })
            .map_err(|error| error.to_string())?;
        match opened.await {
            Ok(true) => Ok(()),
            _ => Err("Could not open the link".into()),
        }
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = (app, webview, url);
        Err("Opening links is not available on this platform".into())
    }
}

const INIT_SCRIPT: &str = r#"(function () {
  window.__mistyShell = "mobile";
  window.__mistyPlatform = "__MISTY_PLATFORM__";
  if (window.__mistyTouch) return;
  window.__mistyTouch = true;
  var invoke = function (command, args) {
    var internals = window.__TAURI_INTERNALS__;
    return internals ? internals.invoke(command, args) : Promise.reject(new Error("Not ready"));
  };
  var emit = function (name, detail) {
    window.dispatchEvent(new CustomEvent(name, { detail: detail }));
  };
  var lengths = {
    top: "--inset-top",
    right: "--inset-right",
    bottom: "--inset-bottom",
    left: "--inset-left",
    keyboard: "--keyboard-h",
    gestureLeft: "--gesture-left",
    gestureRight: "--gesture-right",
  };
  var roles = ["micro", "caption", "meta", "control", "body", "page", "title", "display"];
  var ownsReduceMotion = false;
  var paint = function (frame) {
    var root = document.documentElement;
    if (!root || !frame) return;
    root.dataset.platform = window.__mistyPlatform;
    for (var key in lengths) root.style.setProperty(lengths[key], (frame[key] || 0) + "px");
    var sizes = frame.textSizes || {};
    for (var index = 0; index < roles.length; index += 1) {
      var size = sizes[roles[index]];
      if (typeof size === "number" && size > 0) root.style.setProperty("--text-" + roles[index], size + "px");
    }
    if (frame.boldText) root.dataset.boldText = "true";
    else delete root.dataset.boldText;
    if (frame.contrast === "more") root.dataset.contrast = "more";
    else delete root.dataset.contrast;
    if (frame.reduceMotion || frame.crossFade) {
      root.dataset.reduceMotion = "true";
      ownsReduceMotion = true;
    } else if (ownsReduceMotion) {
      delete root.dataset.reduceMotion;
      ownsReduceMotion = false;
    }
  };
  window.__mistyApplyFrame = function (frame) {
    if (!frame) return;
    var current = window.__mistyFrame;
    if (current && current.seq > frame.seq) return;
    window.__mistyFrame = frame;
    paint(frame);
    emit("misty:frame", frame);
  };
  if (!document.documentElement) {
    new MutationObserver(function (_records, observer) {
      if (!document.documentElement) return;
      observer.disconnect();
      paint(window.__mistyFrame);
    }).observe(document, { childList: true });
  }
  window.__mistyApplyFrame(__MISTY_FRAME__);
  window.__mistyHaptics = function (kind) {
    return invoke("plugin:touch|haptic", { kind: kind }).catch(function () {});
  };
  window.__mistyPrepareHaptics = function (kind) {
    return invoke("plugin:touch|prepare_haptic", { kind: kind }).catch(function () {});
  };
  window.__mistyAppActive = document.visibilityState !== "hidden";
  window.__mistyApplyAppState = function (active) {
    if (window.__mistyAppActive === active) return;
    window.__mistyAppActive = active;
    emit("misty:app-state", { active: active });
  };
  window.__mistyApplyBack = function (event) {
    emit("misty:back", event);
  };
  var backEnabled = false;
  window.__mistySetBackEnabled = function (enabled) {
    enabled = !!enabled;
    if (enabled === backEnabled) return;
    backEnabled = enabled;
    invoke("plugin:touch|set_back_enabled", { enabled: enabled }).catch(function () {
      backEnabled = undefined;
    });
  };
  window.__mistyApplyScrollTop = function () {
    emit("misty:scroll-top");
  };
  window.__mistyApplyEscape = function () {
    emit("misty:escape");
  };
  window.__mistyApplyMagicTap = function () {
    emit("misty:magic-tap");
  };
  var walking = false;
  window.addEventListener("misty:scrollers", function () {
    if (walking) return;
    walking = true;
    requestAnimationFrame(function () {
      walking = false;
      invoke("plugin:touch|scrollers").catch(function () {});
    });
  });
  var theme;
  var syncTheme = function () {
    var next = document.documentElement.dataset.theme === "light" ? "light" : "dark";
    if (next === theme) return;
    theme = next;
    invoke("plugin:touch|set_theme", { theme: next }).catch(function () {});
  };
  var start = function () {
    invoke("plugin:touch|frame").then(window.__mistyApplyFrame).catch(function () {});
    syncTheme();
    new MutationObserver(syncTheme).observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme"],
    });
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true });
  else start();
})();
"#;

fn initial_frame() -> Frame {
    let filled = change_frame(|frame| {
        #[cfg(target_os = "ios")]
        ios::initial_frame(frame);
        #[cfg(target_os = "android")]
        android::initial_frame(frame);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let _ = frame;
    });
    filled.unwrap_or_else(|| FRAME.lock().map(|frame| *frame).unwrap_or_default())
}

fn script_for(frame: &Frame) -> String {
    let payload = serde_json::to_string(frame).unwrap_or_else(|_| "null".into());
    INIT_SCRIPT
        .replace("__MISTY_PLATFORM__", PLATFORM)
        .replace("__MISTY_FRAME__", &payload)
}

pub(crate) fn initial_script() -> String {
    script_for(&initial_frame())
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("touch")
        .invoke_handler(tauri::generate_handler![
            haptic,
            prepare_haptic,
            set_theme,
            set_back_enabled,
            scrollers,
            frame,
            open_url
        ])
        .on_webview_ready(|webview| {
            let target = webview.clone();
            if let Ok(mut sink) = sink().lock() {
                *sink = Some(Box::new(move |script| {
                    let _ = target.eval(script);
                }));
            }
            #[cfg(target_os = "ios")]
            let _ = webview.with_webview(|platform| unsafe { ios::attach(platform.inner()) });
            #[cfg(target_os = "android")]
            let _ = webview.with_webview(|platform| platform.jni_handle().exec(android::attach));
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_haptic_kind_parses_back_from_its_name() {
        for kind in Haptic::ALL {
            assert_eq!(Haptic::parse(kind.name()), Some(kind));
        }
        for old in ["light", "medium", "heavy", "selection"] {
            assert_eq!(Haptic::parse(old), None);
        }
    }

    #[test]
    fn the_frame_carries_the_page_contract_in_camel_case() {
        let value = serde_json::to_value(Frame::initial()).unwrap();
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "boldText",
                "bottom",
                "contrast",
                "crossFade",
                "gestureLeft",
                "gestureRight",
                "keyboard",
                "keyboardCurve",
                "keyboardMs",
                "left",
                "longPressMs",
                "osMajor",
                "push",
                "reduceMotion",
                "right",
                "seq",
                "textSizes",
                "top",
            ]
        );
        assert_eq!(value["textSizes"]["body"], 16.0);
        assert_eq!(value["textSizes"]["display"], 26.0);
        assert_eq!(value["contrast"], "standard");
        assert_eq!(value["push"], "not-asked");
        assert_eq!(value["keyboardCurve"], "ios");
        assert_eq!(value["longPressMs"], 400.0);
    }

    #[test]
    fn text_sizes_never_grow_past_twice_their_base() {
        let sizes = TextSizes::from_fn(|role| role.base() * 3.1);
        for role in TextRole::ALL {
            assert_eq!(sizes.get(role), role.base() * 2.0);
        }
        let smaller = TextSizes::from_fn(|role| role.base() * 0.82);
        assert_eq!(smaller.get(TextRole::Body), 13.12);
        let broken = TextSizes::from_fn(|_| f64::NAN);
        assert_eq!(broken, TextSizes::BASE);
    }

    #[test]
    fn the_init_script_names_the_platform_and_paints_the_first_frame() {
        let script = script_for(&Frame::initial());
        assert!(script.contains("window.__mistyPlatform = \"ios\";"));
        assert!(script.contains("window.__mistyApplyFrame({\"seq\":0,"));
        assert!(!script.contains("__MISTY_"));
        for name in [
            "__mistyApplyBack",
            "__mistySetBackEnabled",
            "__mistyApplyScrollTop",
            "__mistyApplyEscape",
            "__mistyApplyMagicTap",
            "plugin:touch|set_back_enabled",
            "plugin:touch|scrollers",
        ] {
            assert!(script.contains(name), "{name}");
        }
    }

    #[test]
    fn back_events_reach_the_page_with_progress_in_range() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
        let record = seen.clone();
        *sink().lock().unwrap() = Some(Box::new(move |script| {
            record.lock().unwrap().push(script);
        }));
        report_back(BackPhase::Progress, 3.0, BackEdge::Right, f64::NAN, 2.0);
        report_escape();
        *sink().lock().unwrap() = None;
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0],
            "window.__mistyApplyBack&&window.__mistyApplyBack({\"edge\":\"right\",\"phase\":\"progress\",\"progress\":1.0,\"x\":0.0,\"y\":2.0})"
        );
        assert_eq!(
            seen[1],
            "window.__mistyApplyEscape&&window.__mistyApplyEscape()"
        );
    }
}
