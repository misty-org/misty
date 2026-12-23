//! Embedded CEF Chrome-runtime tab lifecycle, bounds synchronization,
//! navigation, zoom, find, DevTools, and in-process CDP messaging.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabCreateSpec {
    pub id: String,
    pub url: String,
    pub profile_id: String,
    pub bounds: TabBounds,
    pub scope_id: String,
    pub headless: bool,
    pub is_agent_tab: bool,
    /// Runs in every document the tab opens, before the page's own scripts.
    #[serde(default)]
    pub start_script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabSnapshot {
    pub id: String,
    pub target_id: String,
    pub url: String,
    pub title: String,
    pub profile_id: String,
    pub scope_id: String,
    pub bounds: TabBounds,
    pub visible: bool,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom_level: f64,
    pub muted: bool,
    pub devtools_open: bool,
    pub is_agent_tab: bool,
    pub human_in_control: bool,
}

/// Callback interface for routing in-process CDP JSON messages to a tab's CEF host
/// (or a mock transport in tests).
pub type CdpDispatchFn = Arc<dyn Fn(&str) -> Result<serde_json::Value, String> + Send + Sync>;

struct TabRecord {
    snapshot: TabSnapshot,
    cdp_dispatch: Option<CdpDispatchFn>,
}

#[derive(Default)]
pub struct TabRegistry {
    tabs: Mutex<HashMap<String, TabRecord>>,
}

impl TabRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, spec: TabCreateSpec) -> Result<TabSnapshot, String> {
        let mut tabs = self
            .tabs
            .lock()
            .map_err(|_| "Tab registry lock poisoned".to_owned())?;
        let target_id = format!("cef-target-{}", uuid::Uuid::new_v4().simple());
        let snapshot = TabSnapshot {
            id: spec.id.clone(),
            target_id,
            url: spec.url,
            title: String::new(),
            profile_id: spec.profile_id,
            scope_id: spec.scope_id,
            bounds: spec.bounds,
            visible: !spec.headless,
            loading: true,
            can_go_back: false,
            can_go_forward: false,
            zoom_level: 0.0,
            muted: false,
            devtools_open: false,
            is_agent_tab: spec.is_agent_tab,
            human_in_control: false,
        };
        tabs.insert(
            spec.id,
            TabRecord {
                snapshot: snapshot.clone(),
                cdp_dispatch: None,
            },
        );
        Ok(snapshot)
    }

    pub fn attach_cdp_dispatch(&self, tab_id: &str, dispatch: CdpDispatchFn) -> Result<(), String> {
        let mut tabs = self
            .tabs
            .lock()
            .map_err(|_| "Tab registry lock poisoned".to_owned())?;
        let record = tabs
            .get_mut(tab_id)
            .ok_or_else(|| format!("Browser tab `{tab_id}` does not exist."))?;
        record.cdp_dispatch = Some(dispatch);
        Ok(())
    }

    pub fn get(&self, tab_id: &str) -> Option<TabSnapshot> {
        self.tabs
            .lock()
            .ok()
            .and_then(|tabs| tabs.get(tab_id).map(|r| r.snapshot.clone()))
    }

    pub fn get_by_target_id(&self, target_id: &str) -> Option<TabSnapshot> {
        self.tabs.lock().ok().and_then(|tabs| {
            tabs.values()
                .find(|r| r.snapshot.target_id == target_id)
                .map(|r| r.snapshot.clone())
        })
    }

    pub fn list(&self) -> Vec<TabSnapshot> {
        self.tabs
            .lock()
            .map(|tabs| tabs.values().map(|r| r.snapshot.clone()).collect())
            .unwrap_or_default()
    }

    pub fn update_bounds(&self, tab_id: &str, bounds: TabBounds) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| {
            snap.bounds = bounds;
            snap.visible = true;
        })
    }

    pub fn set_visible(&self, tab_id: &str, visible: bool) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| snap.visible = visible)
    }

    pub fn set_url(&self, tab_id: &str, url: String) -> Result<TabSnapshot, String> {
        self.set_address(tab_id, url, None)
    }

    pub(crate) fn set_address(
        &self,
        tab_id: &str,
        url: String,
        history: Option<(bool, bool)>,
    ) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| {
            snap.url = url;
            if let Some((back, forward)) = history {
                snap.can_go_back = back;
                snap.can_go_forward = forward;
            }
        })
    }

    pub fn set_page_state(
        &self,
        tab_id: &str,
        url: String,
        title: String,
        loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    ) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| {
            snap.url = url;
            snap.title = title;
            snap.loading = loading;
            snap.can_go_back = can_go_back;
            snap.can_go_forward = can_go_forward;
        })
    }

    pub fn set_zoom(&self, tab_id: &str, zoom_level: f64) -> Result<TabSnapshot, String> {
        let clamped = zoom_level.clamp(-5.0, 5.0);
        self.mutate(tab_id, |snap| snap.zoom_level = clamped)
    }

    pub fn set_muted(&self, tab_id: &str, muted: bool) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| snap.muted = muted)
    }

    pub fn set_devtools_open(&self, tab_id: &str, open: bool) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| snap.devtools_open = open)
    }

    pub fn set_human_in_control(
        &self,
        tab_id: &str,
        in_control: bool,
    ) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| snap.human_in_control = in_control)
    }

    /// Dispatch a raw CDP JSON payload to the tab's CEF `CefBrowserHost::send_dev_tools_message`
    /// transport.
    pub fn dispatch_cdp(&self, tab_id: &str, raw_json: &str) -> Result<serde_json::Value, String> {
        let dispatch = {
            let tabs = self
                .tabs
                .lock()
                .map_err(|_| "Tab registry lock poisoned".to_owned())?;
            let record = tabs
                .get(tab_id)
                .ok_or_else(|| format!("Browser tab `{tab_id}` does not exist."))?;
            record.cdp_dispatch.clone()
        };

        if let Some(dispatch) = dispatch {
            return dispatch(raw_json);
        }

        Err(format!(
            "CEF CDP transport is not yet attached for tab `{tab_id}`."
        ))
    }

    pub fn close(&self, tab_id: &str) -> Option<TabSnapshot> {
        self.tabs
            .lock()
            .ok()
            .and_then(|mut tabs| tabs.remove(tab_id).map(|r| r.snapshot))
    }

    pub fn close_all(&self) {
        if let Ok(mut tabs) = self.tabs.lock() {
            tabs.clear();
        }
    }

    fn mutate<F: FnOnce(&mut TabSnapshot)>(
        &self,
        tab_id: &str,
        f: F,
    ) -> Result<TabSnapshot, String> {
        let mut tabs = self
            .tabs
            .lock()
            .map_err(|_| "Tab registry lock poisoned".to_owned())?;
        let record = tabs
            .get_mut(tab_id)
            .ok_or_else(|| format!("Browser tab `{tab_id}` does not exist."))?;
        f(&mut record.snapshot);
        Ok(record.snapshot.clone())
    }
}

/// Build a CEF `WindowInfo` configured for Chrome Runtime (`RuntimeStyle::CHROME`).
///
/// Desktop tabs embed as native child views; headless remote Bot tabs use
/// windowless rendering.
#[cfg(target_os = "macos")]
pub fn build_cef_window_info(
    parent_handle: cef::sys::cef_window_handle_t,
    bounds: TabBounds,
    headless: bool,
) -> cef::WindowInfo {
    let base = cef::WindowInfo {
        runtime_style: cef::RuntimeStyle::CHROME,
        ..Default::default()
    };
    if headless {
        let mut info = base.set_as_windowless(parent_handle);
        info.runtime_style = cef::RuntimeStyle::CHROME;
        info
    } else {
        let rect = cef::Rect {
            x: bounds.x.round() as i32,
            y: bounds.y.round() as i32,
            width: bounds.width.max(1.0).round() as i32,
            height: bounds.height.max(1.0).round() as i32,
        };
        base.set_as_child(parent_handle, &rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_address_in_the_document_does_not_restart_loading() {
        let tabs = TabRegistry::new();
        let url = "https://example.com/";
        tabs.register(TabCreateSpec {
            id: "page".into(),
            url: url.into(),
            profile_id: "test".into(),
            scope_id: "test".into(),
            bounds: TabBounds::default(),
            headless: false,
            is_agent_tab: false,
            start_script: String::new(),
        })
        .unwrap();
        tabs.set_page_state("page", url.into(), String::new(), false, false, false)
            .unwrap();
        let changed = tabs
            .set_address("page", format!("{url}#next"), Some((true, false)))
            .unwrap();
        assert!(!changed.loading);
        assert!(changed.can_go_back);
    }
}
