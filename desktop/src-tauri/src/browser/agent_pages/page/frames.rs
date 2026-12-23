//! The frames of other sites inside an agent's page. Chromium runs them in processes of their
//! own, so each is reached through its own session.

use super::AgentPage;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

#[path = "frames_tree.rs"]
mod tree;
use tree::cross_origin_frames;

const MAX_FRAMES: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::browser) struct Frame {
    pub id: u64,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub session: Option<String>,
    pub frame: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    target: Target,
    document: String,
    url: String,
}

#[derive(Clone, Debug)]
struct Entry {
    id: u64,
    found: Found,
}

#[derive(Default)]
struct Tab {
    document: String,
    frames: Vec<Entry>,
}

fn tabs() -> &'static Mutex<HashMap<String, Tab>> {
    static TABS: OnceLock<Mutex<HashMap<String, Tab>>> = OnceLock::new();
    TABS.get_or_init(Mutex::default)
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Tab {
    fn reconcile(&mut self, document: &str, found: Vec<Found>) -> Vec<Frame> {
        if self.document != document {
            self.document = document.to_owned();
            self.frames.clear();
        }
        self.frames.retain(|entry| found.contains(&entry.found));
        for found in found {
            if !self.frames.iter().any(|entry| entry.found == found) {
                self.frames.push(Entry {
                    id: next_id(),
                    found,
                });
            }
        }
        if self.frames.len() > MAX_FRAMES {
            self.frames.drain(..self.frames.len() - MAX_FRAMES);
        }
        self.frames
            .iter()
            .map(|entry| Frame {
                id: entry.id,
                url: entry.found.url.clone(),
            })
            .collect()
    }
}

impl AgentPage {
    pub(in crate::browser) async fn frames(&self) -> Vec<Frame> {
        let Ok(top) = self.cdp("Page.getFrameTree", json!({})).await else {
            return Vec::new();
        };
        let sessions = self
            .on_main(misty_cef::live::frame_sessions_on_ui_thread)
            .await
            .unwrap_or_default();
        let trees = futures_util::future::join_all(sessions.into_iter().map(|session| async {
            let tree = self
                .cdp_in(Some(&session), "Page.getFrameTree", json!({}))
                .await
                .ok()?;
            Some((session, tree))
        }))
        .await
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        let Some((document, found)) = cross_origin_frames(&top, &trees) else {
            return Vec::new();
        };
        tabs()
            .lock()
            .map(|mut tabs| {
                tabs.entry(self.id().to_owned())
                    .or_default()
                    .reconcile(&document, found)
            })
            .unwrap_or_default()
    }
}

pub(super) fn target(tab: &str, id: u64) -> Option<Target> {
    tabs()
        .lock()
        .ok()?
        .get(tab)?
        .frames
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.found.target.clone())
}

pub(super) fn forget(tab: &str, id: u64) {
    if let Ok(mut tabs) = tabs().lock() {
        if let Some(tab) = tabs.get_mut(tab) {
            tab.frames.retain(|entry| entry.id != id);
        }
    }
}

pub(in crate::browser) fn forget_tab(tab: &str) {
    if let Ok(mut tabs) = tabs().lock() {
        tabs.remove(tab);
    }
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
