//! One page an agent works on, in the agents' own Chromium profile.
//!
//! Every read and act goes over Chromium's DevTools protocol inside this process. No port is
//! opened for it.

use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use url::Url;

pub(in crate::browser) mod frames;
pub(in crate::browser) mod input;
mod view;
mod world;

const CLOSED: &str = "Browser tab is not running.";
const ANSWER: Duration = Duration::from_secs(60);

#[derive(Clone)]
pub(crate) struct AgentPage {
    app: AppHandle,
    id: String,
}

impl AgentPage {
    pub(crate) fn open(app: &AppHandle, id: &str) -> Result<Self, String> {
        let page = Self {
            app: app.clone(),
            id: id.to_owned(),
        };
        page.tab().map(|_| page)
    }

    fn tab(&self) -> Result<misty_cef::tab::TabSnapshot, String> {
        misty_cef::CefBrowserManager::global()
            .and_then(|chromium| chromium.tabs.get(&self.id))
            .ok_or_else(|| CLOSED.to_owned())
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn app(&self) -> &AppHandle {
        &self.app
    }

    /// The Misty window the page is shown in.
    pub(crate) fn window(&self) -> String {
        self.app
            .state::<crate::browser::BrowserSessionState>()
            .sessions
            .lock()
            .ok()
            .and_then(|sessions| sessions.get(&self.id).map(|page| page.window.clone()))
            .unwrap_or_default()
    }

    pub(crate) fn url(&self) -> Result<Url, String> {
        Url::parse(&self.tab()?.url).map_err(|error| error.to_string())
    }

    pub(crate) fn title(&self) -> String {
        self.tab().map(|tab| tab.title).unwrap_or_default()
    }

    async fn on_main<T: Send + 'static>(
        &self,
        work: impl FnOnce(&str) -> T + Send + 'static,
    ) -> Result<T, String> {
        let id = self.id.clone();
        let (send, receive) = tokio::sync::oneshot::channel();
        self.app
            .run_on_main_thread(move || {
                let _ = send.send(work(&id));
            })
            .map_err(|error| error.to_string())?;
        receive.await.map_err(|_| CLOSED.to_owned())
    }

    pub(in crate::browser) async fn cdp(
        &self,
        method: &'static str,
        params: Value,
    ) -> Result<Value, String> {
        self.cdp_in(None, method, params).await
    }

    async fn cdp_in(
        &self,
        session: Option<&str>,
        method: &'static str,
        params: Value,
    ) -> Result<Value, String> {
        let session = session.map(str::to_owned);
        let answer = self
            .on_main(move |id| {
                misty_cef::live::send_cdp_on_ui_thread(id, session.as_deref(), method, &params)
            })
            .await?
            .ok_or(CLOSED)?;
        tokio::time::timeout(ANSWER, answer)
            .await
            .map_err(|_| "The page took too long to answer.".to_owned())?
            .map_err(|_| CLOSED.to_owned())?
    }

    /// The value of an expression in the page's own world.
    pub(crate) async fn evaluate(&self, expression: String) -> Result<Value, String> {
        self.evaluate_in(None, None, expression).await
    }

    async fn evaluate_in(
        &self,
        session: Option<&str>,
        context: Option<i64>,
        expression: String,
    ) -> Result<Value, String> {
        let mut params = json!({
            "expression": expression, "awaitPromise": true, "returnByValue": true,
            "userGesture": true,
        });
        if let Some(context) = context {
            params["contextId"] = json!(context);
        }
        let answer = self.cdp_in(session, "Runtime.evaluate", params).await?;
        if answer["exceptionDetails"].is_object() {
            return Err("The page could not run that.".to_owned());
        }
        Ok(answer["result"]["value"].clone())
    }

    /// Runs a script without waiting for it.
    pub(crate) fn run(&self, script: impl Into<String>) {
        let (page, script) = (self.clone(), script.into());
        tauri::async_runtime::spawn(async move {
            let _ = page.evaluate(script).await;
        });
    }

    pub(in crate::browser) fn navigate(&self, url: &Url) {
        let url = url.to_string();
        self.act(move |id| misty_cef::live::navigate_on_ui_thread(id, &url));
    }

    pub(super) fn back(&self) {
        self.act(misty_cef::live::go_back_on_ui_thread);
    }

    pub(super) fn forward(&self) {
        self.act(misty_cef::live::go_forward_on_ui_thread);
    }

    pub(super) fn reload(&self) {
        self.act(|id| misty_cef::live::reload_on_ui_thread(id, false));
    }

    fn act(&self, work: impl FnOnce(&str) -> bool + Send + 'static) {
        let id = self.id.clone();
        let _ = self.app.run_on_main_thread(move || {
            work(&id);
        });
    }

    pub(in crate::browser) async fn held_dialog(&self) -> Option<Value> {
        self.on_main(misty_cef::live::held_dialog_on_ui_thread)
            .await
            .ok()
            .flatten()
    }

    pub(in crate::browser) async fn answer_dialog(
        &self,
        accept: bool,
        text: Option<String>,
    ) -> Option<Value> {
        self.on_main(move |id| misty_cef::live::answer_dialog_on_ui_thread(id, accept, text))
            .await
            .ok()
            .flatten()
    }
}

/// A new document makes what an agent saw stale, and needs its lock and ring drawn again.
pub(crate) fn note_load(app: &AppHandle, id: &str, loading: bool) {
    let state = app.state::<crate::browser::BrowserSessionState>();
    let (locked, controlled) = {
        let Ok(mut sessions) = state.sessions.lock() else {
            return;
        };
        let Some(session) = sessions.get_mut(id) else {
            return;
        };
        if session.loading == loading {
            return;
        }
        session.loading = loading;
        if loading {
            session.snapshot_generation = session.snapshot_generation.wrapping_add(1);
            session.element_targets.clear();
            return;
        }
        (
            session.agent_input_locked,
            crate::browser::agent_controls_page(session),
        )
    };
    if !crate::browser::is_agent_page(id) {
        return;
    }
    let Ok(page) = AgentPage::open(app, id) else {
        return;
    };
    crate::browser::apply_agent_input_lock(&page, locked);
    crate::browser::sync_agent_ring(app, id, controlled);
    if controlled {
        crate::browser::agent_pages::page_agent::answer_consent_after_load(page);
    }
}

pub(crate) fn forget(id: &str) {
    frames::forget_tab(id);
    view::forget(id);
    world::forget(id);
}

/// Wakes whoever waits on a page the moment it opens a dialog, since a held page answers nothing.
pub(crate) fn dialogs_held() -> &'static tokio::sync::broadcast::Sender<()> {
    static HELD: std::sync::OnceLock<tokio::sync::broadcast::Sender<()>> =
        std::sync::OnceLock::new();
    HELD.get_or_init(|| tokio::sync::broadcast::channel(16).0)
}

/// What every document an agent opens runs before its own scripts: the console, network and
/// dialog watchers the agents' tools read.
pub(crate) fn start_script() -> String {
    format!(
        "{}\n{}",
        misty_page_runtime::PAGE,
        misty_page_runtime::WEBMCP
    )
}
