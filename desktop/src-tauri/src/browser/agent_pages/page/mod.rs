//! One page an agent works on, in the agents' own Chromium profile.
//!
//! Every read and act goes over Chromium's DevTools protocol inside this process. No port is
//! opened for it.

use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use url::Url;

pub(crate) mod dialogs;
pub(in crate::browser) mod frames;
pub(in crate::browser) mod input;
pub(in crate::browser) mod record;
pub(in crate::browser) mod rules;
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
        let (id, url) = (self.id.clone(), url.to_string());
        let _ = self.app.run_on_main_thread(move || {
            misty_cef::live::navigate_on_ui_thread(&id, &url);
        });
    }

    /// Puts files in the file field that the page script chose last.
    pub(in crate::browser) async fn put_files(&self, files: &[String]) -> Result<(), String> {
        let context = self.main_world().await?;
        let field = self
            .cdp(
                "Runtime.evaluate",
                json!({
                    "expression": "globalThis.__mistyAgentPageV1?.state?.chosen",
                    "contextId": context,
                }),
            )
            .await?;
        let object = field["result"]["objectId"]
            .as_str()
            .ok_or("The page changed before this step. Look at it again.")?;
        self.cdp(
            "DOM.setFileInputFiles",
            json!({ "files": files, "objectId": object }),
        )
        .await
        .map(|_| ())
    }

    /// The page that many places away in this page's history.
    pub(in crate::browser) async fn in_history(&self, away: i64) -> Result<(i64, Url), String> {
        let history = self.cdp("Page.getNavigationHistory", json!({})).await?;
        let none = || {
            let way = if away < 0 { "before" } else { "after" };
            format!("There is no page {way} this one.")
        };
        let at = history["currentIndex"].as_i64().unwrap_or(0) + away;
        let entry = usize::try_from(at)
            .ok()
            .and_then(|at| history["entries"].get(at))
            .ok_or_else(none)?;
        let url = entry["url"]
            .as_str()
            .and_then(|url| Url::parse(url).ok())
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .ok_or_else(none)?;
        Ok((entry["id"].as_i64().unwrap_or(0), url))
    }

    async fn held_dialog(&self) -> Option<Value> {
        self.on_main(misty_cef::live::held_dialog_on_ui_thread)
            .await
            .ok()
            .flatten()
    }

    async fn answer_dialog(&self, accept: bool, text: Option<String>) {
        let _ = self
            .on_main(move |id| misty_cef::live::answer_dialog_on_ui_thread(id, accept, text))
            .await;
    }
}

/// A new document needs its lock and ring drawn again, and what covers it cleared away.
pub(crate) fn note_load(app: &AppHandle, id: &str, loading: bool) {
    if !loading && crate::browser::bot_pages::is_bot_page(id) {
        if let Ok(page) = AgentPage::open(app, id) {
            crate::browser::agent_pages::page_agent::answer_consent_after_load(page);
        }
        return;
    }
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
    world::forget(id);
    dialogs::forget(id);
    record::forget(id);
    rules::forget(id);
}
