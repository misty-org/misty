//! Embedded CEF Chrome-runtime tab lifecycle, bounds synchronization,
//! navigation, zoom, find, and DevTools.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;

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

#[derive(Default)]
pub struct TabRegistry {
    tabs: Mutex<HashMap<String, TabSnapshot>>,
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
        tabs.insert(spec.id, snapshot.clone());
        Ok(snapshot)
    }

    pub fn get(&self, tab_id: &str) -> Option<TabSnapshot> {
        self.tabs
            .lock()
            .ok()
            .and_then(|tabs| tabs.get(tab_id).cloned())
    }

    pub fn list(&self) -> Vec<TabSnapshot> {
        self.tabs
            .lock()
            .map(|tabs| tabs.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_visible(&self, tab_id: &str, visible: bool) -> Result<TabSnapshot, String> {
        self.mutate(tab_id, |snap| snap.visible = visible)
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

    pub fn close(&self, tab_id: &str) -> Option<TabSnapshot> {
        self.tabs
            .lock()
            .ok()
            .and_then(|mut tabs| tabs.remove(tab_id))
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
        let snapshot = tabs
            .get_mut(tab_id)
            .ok_or_else(|| format!("Browser tab `{tab_id}` does not exist."))?;
        f(snapshot);
        Ok(snapshot.clone())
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
