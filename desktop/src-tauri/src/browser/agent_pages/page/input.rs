//! Real mouse and keyboard input for an agent's page. It reaches the page through Chromium, so it
//! works while the person uses another window, and the person's own input stays locked out.

use super::AgentPage;
use crate::browser::BrowserSessionState;
use serde_json::{json, Value};
use tauri::Manager;

#[path = "keys.rs"]
mod keys;
use keys::{key, mouse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::browser) enum Click {
    Once,
    Twice,
    Right,
}

impl AgentPage {
    fn locked(&self) -> bool {
        self.app()
            .state::<BrowserSessionState>()
            .sessions
            .lock()
            .is_ok_and(|sessions| {
                sessions
                    .get(self.id())
                    .is_some_and(|page| page.agent_input_locked)
            })
    }

    async fn ignore_person(&self, ignore: bool) -> Result<Value, String> {
        self.cdp("Input.setIgnoreInputEvents", json!({ "ignore": ignore }))
            .await
    }

    pub(in crate::browser) fn set_locked(&self, locked: bool) {
        let page = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = page.ignore_person(locked).await;
        });
    }

    /// Sends events one after another. The lock on the person's input would keep these out too, so it is
    /// open just that long.
    async fn send(&self, method: &'static str, events: Vec<Value>) -> Result<(), String> {
        let locked = self.locked();
        if locked {
            self.ignore_person(false).await?;
        }
        let mut sent = Ok(());
        for event in events {
            sent = self.cdp(method, event).await.map(|_| ());
            if sent.is_err() {
                break;
            }
        }
        if locked && self.locked() {
            let _ = self.ignore_person(true).await;
        }
        sent
    }

    pub(in crate::browser) async fn move_mouse(&self, x: f64, y: f64) -> Result<(), String> {
        let moved = mouse("mouseMoved", x, y, "none", 0, 0);
        self.send("Input.dispatchMouseEvent", vec![moved]).await
    }

    pub(in crate::browser) async fn click(&self, x: f64, y: f64, how: Click) -> Result<(), String> {
        let (button, held, times) = match how {
            Click::Once => ("left", 1, 1),
            Click::Twice => ("left", 1, 2),
            Click::Right => ("right", 2, 1),
        };
        let events = (1..=times)
            .flat_map(|count| {
                [
                    mouse("mousePressed", x, y, button, held, count),
                    mouse("mouseReleased", x, y, button, 0, count),
                ]
            })
            .collect();
        self.send("Input.dispatchMouseEvent", events).await
    }

    /// Presses or releases one button at a point.
    pub(in crate::browser) async fn button(
        &self,
        (x, y): (f64, f64),
        button: &str,
        down: bool,
    ) -> Result<(), String> {
        let held = match button {
            "right" => 2,
            "middle" => 4,
            _ => 1,
        };
        let event = if down {
            mouse("mousePressed", x, y, button, held, 1)
        } else {
            mouse("mouseReleased", x, y, button, 0, 1)
        };
        self.send("Input.dispatchMouseEvent", vec![event]).await
    }

    pub(in crate::browser) async fn wheel(
        &self,
        (x, y): (f64, f64),
        (across, down): (f64, f64),
    ) -> Result<(), String> {
        let mut turned = mouse("mouseWheel", x, y, "none", 0, 0);
        turned["deltaX"] = json!(across);
        turned["deltaY"] = json!(down);
        self.send("Input.dispatchMouseEvent", vec![turned]).await
    }

    /// Takes hold at one point and lets go at another, in steps small enough for a page to follow.
    pub(in crate::browser) async fn drag(
        &self,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Result<(), String> {
        const STEPS: u32 = 12;
        self.button(from, "left", true).await?;
        let mut moved = Ok(());
        for step in 1..=STEPS {
            let part = f64::from(step) / f64::from(STEPS);
            let (x, y) = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            let event = mouse("mouseMoved", x, y, "left", 1, 0);
            moved = self.send("Input.dispatchMouseEvent", vec![event]).await;
            if moved.is_err() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(16)).await;
        }
        // The button never stays down, whatever went wrong on the way.
        let released = self.button(to, "left", false).await;
        moved.and(released)
    }

    /// Puts text where the cursor is.
    pub(in crate::browser) async fn insert(&self, text: &str) -> Result<(), String> {
        self.send("Input.insertText", vec![json!({ "text": text })])
            .await
    }

    /// Presses one of the keys of `keys::key` where the focus is.
    pub(in crate::browser) async fn press(&self, name: &str) -> Result<(), String> {
        let key = key(name).ok_or("That key can't be pressed.")?;
        let event = |kind: &str| {
            json!({
                "type": kind,
                "key": key.key,
                "code": key.code,
                "windowsVirtualKeyCode": key.virtual_key,
            })
        };
        let mut down = event(if key.text.is_some() {
            "keyDown"
        } else {
            "rawKeyDown"
        });
        if let Some(text) = key.text {
            down["text"] = json!(text);
            down["unmodifiedText"] = json!(text);
        }
        self.send("Input.dispatchKeyEvent", vec![down, event("keyUp")])
            .await
    }
}
