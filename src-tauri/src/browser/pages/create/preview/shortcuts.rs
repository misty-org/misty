// Chords adapted from Orca's definitions-core-2/3 and browser-pane/host-guest/input.
// MIT, Copyright (c) 2026 Lovecast Inc.
//
// Preview pages run no shortcut script. Only a native key event for the focused
// child may send a fixed action to its owner. No page input, key text, path,
// URL or app command ever enters this channel.
use objc2::rc::{Retained, Weak as WeakView};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType, NSView};
use objc2_foundation::MainThreadMarker;
use serde::Serialize;
use std::cell::RefCell;
use std::sync::{Arc, Weak};
use tauri::{AppHandle, Emitter, EventTarget, Webview};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    Address,
    History,
    Find,
    Back,
    Forward,
    Reload,
    HardReload,
    NextTab,
    PreviousTab,
}

#[derive(Clone, Serialize)]
struct PreviewAction<'a> {
    id: &'a str,
    action: Action,
}

pub(super) struct Route {
    app: AppHandle,
    owner: String,
    id: String,
    valid: Box<dyn Fn() -> bool + Send + Sync>,
}

impl Route {
    pub(super) fn new(
        app: AppHandle,
        owner: &str,
        id: &str,
        valid: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            app,
            owner: owner.to_owned(),
            id: id.to_owned(),
            valid: Box::new(valid),
        })
    }

    pub(super) fn current(&self) -> bool {
        (self.valid)()
    }
}

// The webview's navigation callback is the only long-lived owner. Releasing
// the page releases its route too, even if the renderer crashes mid-close.
thread_local! {
    static PREVIEWS: RefCell<Vec<(WeakView<NSView>, Weak<Route>)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn bind(view: &Webview, route: Weak<Route>) {
    let _ = view.with_webview(move |platform| {
        // SAFETY: Tauri lends the live WKWebView (an NSView) on the main
        // thread. Retain it only to create a zeroing weak reference.
        let Some(native) = (unsafe { Retained::retain(platform.inner().cast::<NSView>()) }) else {
            return;
        };
        PREVIEWS.with_borrow_mut(|views| {
            views.retain(|(child, route)| route.strong_count() > 0 && child.load().is_some());
            views.push((WeakView::from_retained(&native), route));
        });
    });
}

// A preview does not have a BrowserSession. Match its actual native child
// and recheck the originating terminal and grant immediately before a find.
pub(in crate::browser) fn can_find(view: &NSView, owner: &str, id: &str) -> bool {
    PREVIEWS.with_borrow(|views| {
        views.iter().any(|(child, route)| {
            child
                .load()
                .is_some_and(|native| std::ptr::eq(view, &*native))
                && route
                    .upgrade()
                    .is_some_and(|route| route.owner == owner && route.id == id && route.current())
        })
    })
}

fn action(key: u16, flags: Flags) -> Option<Action> {
    // macOS virtual key codes, independent of text entry and Caps Lock.
    let modifiers = flags & (Flags::Command | Flags::Option | Flags::Control | Flags::Shift);
    if modifiers == Flags::Command {
        match key {
            37 => Some(Action::Address), // L
            16 => Some(Action::History), // Y
            3 => Some(Action::Find),     // F
            15 => Some(Action::Reload),  // R
            33 => Some(Action::Back),    // [
            30 => Some(Action::Forward), // ]
            _ => None,
        }
    } else if key == 15 && modifiers == (Flags::Command | Flags::Shift) {
        Some(Action::HardReload)
    } else if modifiers == (Flags::Command | Flags::Shift)
        || modifiers == (Flags::Command | Flags::Option)
    {
        match key {
            33 => Some(Action::PreviousTab),
            30 => Some(Action::NextTab),
            _ => None,
        }
    } else if key == 48 && modifiers == Flags::Control {
        Some(Action::NextTab)
    } else if key == 48 && modifiers == (Flags::Control | Flags::Shift) {
        Some(Action::PreviousTab)
    } else {
        None
    }
}

fn focused_route(event: &NSEvent) -> Option<Arc<Route>> {
    let window = event.window(MainThreadMarker::new()?)?;
    if !window.isKeyWindow() {
        return None;
    }
    let target = window.firstResponder()?.downcast::<NSView>().ok()?;
    PREVIEWS.with_borrow(|views| {
        views.iter().find_map(|(child, route)| {
            let view = child.load()?;
            if view.window().as_deref() != Some(&*window)
                || view.isHiddenOrHasHiddenAncestor()
                || !(std::ptr::eq(&*target, &*view) || target.isDescendantOf(&view))
            {
                return None;
            }
            let size = view.visibleRect().size;
            if size.width <= 1.0 || size.height <= 1.0 {
                return None;
            }
            route.upgrade()
        })
    })
}

pub(in crate::browser) fn forward(event: &NSEvent) -> bool {
    if event.r#type() != NSEventType::KeyDown || PREVIEWS.with_borrow(|views| views.is_empty()) {
        return false;
    }
    let Some(action) = action(event.keyCode(), event.modifierFlags()) else {
        return false;
    };
    let Some(route) = focused_route(event) else {
        return false;
    };
    if !event.isARepeat() && route.current() {
        let _ = route.app.emit_to(
            EventTarget::webview(&route.owner),
            "misty://preview-command",
            PreviewAction {
                id: &route.id,
                action,
            },
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_chords_are_closed_and_require_exact_modifiers() {
        assert_eq!(action(37, Flags::Command), Some(Action::Address));
        assert_eq!(action(16, Flags::Command), Some(Action::History));
        assert_eq!(action(3, Flags::Command), Some(Action::Find));
        assert_eq!(action(15, Flags::Command), Some(Action::Reload));
        assert_eq!(
            action(15, Flags::Command | Flags::Shift),
            Some(Action::HardReload)
        );
        assert_eq!(action(15, Flags::Command | Flags::Option), None);
        assert_eq!(
            action(15, Flags::Command | Flags::Shift | Flags::Option),
            None
        );
        assert_eq!(
            serde_json::to_value(Action::HardReload).unwrap(),
            "hardReload"
        );
        assert_eq!(action(33, Flags::Command), Some(Action::Back));
        assert_eq!(action(30, Flags::Command), Some(Action::Forward));
        assert_eq!(action(48, Flags::Control), Some(Action::NextTab));
        assert_eq!(
            action(48, Flags::Control | Flags::Shift),
            Some(Action::PreviousTab)
        );
        assert_eq!(
            action(33, Flags::Command | Flags::Option),
            Some(Action::PreviousTab)
        );
        assert_eq!(
            action(30, Flags::Command | Flags::Shift),
            Some(Action::NextTab)
        );
        for key in 0..=127 {
            assert_eq!(action(key, Flags::empty()), None);
            assert_eq!(action(key, Flags::Control | Flags::Command), None);
            assert_eq!(action(key, Flags::Option), None);
            if !matches!(key, 37 | 16 | 3 | 15 | 33 | 30) {
                assert_eq!(action(key, Flags::Command), None);
            }
        }
    }

    #[test]
    fn only_a_page_id_and_a_preview_action_are_forwarded() {
        let payload = PreviewAction {
            id: "preview-x",
            action: Action::NextTab,
        };
        assert_eq!(
            serde_json::to_value(payload).unwrap(),
            serde_json::json!({
                "id": "preview-x", "action": "nextTab"
            })
        );
    }
}
