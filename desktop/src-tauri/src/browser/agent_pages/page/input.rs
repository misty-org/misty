//! Real mouse and keyboard input for an agent's page. It reaches the page through Chromium, so it
//! works while the person uses another window, and the person's own input stays locked out.

use super::AgentPage;
use crate::browser::BrowserSessionState;
use serde_json::{json, Value};
use tauri::Manager;

#[path = "keys.rs"]
mod keys;
use keys::{key, mouse};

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

    pub(in crate::browser) async fn click(&self, x: f64, y: f64) -> Result<(), String> {
        let press = mouse("mousePressed", x, y, "left", 1, 1);
        let release = mouse("mouseReleased", x, y, "left", 0, 1);
        self.send("Input.dispatchMouseEvent", vec![press, release])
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
