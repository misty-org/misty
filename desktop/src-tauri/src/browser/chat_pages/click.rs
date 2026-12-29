//! Clicking on a chat's page, with the cursor the person can follow. The page itself says what a click would do, and
//! the person is asked first when it would send, publish, delete or share something. Payments are never clicked.

use std::time::Instant;

use chrono::{Duration, Utc};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::{about, check, open::sign_in_at, pages, ready, Step};
use crate::agents::run_control::tool_gate;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::call;
use crate::browser::bot_pages::{act, read, sign_in};
use crate::browser::{
    execute_agent_request, register_agent_grant, revoke_execution_grant,
    BrowserAgentExecuteRequest, BrowserAgentGrantRequest, BrowserSessionState,
};

const STEPS: &str = "browser.steps";
/// The owner has three minutes to answer, and the click a little time of its own.
const GRANTED_MINUTES: i64 = 5;

/// Names what to click for the page's own runtime. A ref keeps the look it had in the snapshot, so a control that
/// changed since is refused.
const CHOOSE: &str = r#"
let el = null;
try { el = pick(args.selector); } catch { return JSON.stringify({ ok: false, error: "That isn't a CSS selector or a ref from a snapshot." }); }
if (!el) return JSON.stringify({ ok: false, error: "Nothing on the page matches that selector." });
const page = globalThis.__mistyAgentPageV1;
if (!page.state.documentId) page.state.documentId = args.document;
const ref = /^(?:ref=)?(e\d{1,7})$/.exec(args.selector.trim())?.[1] ?? page.register(el);
return JSON.stringify({ ok: true, ref, document: page.state.documentId, name: page.describe(el) });
"#;

pub(super) async fn click(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let selector = step.text("selector");
    if selector.is_empty() {
        return Err(
            "Say what to click with selector: a ref from browser_snapshot, or a CSS selector."
                .to_owned(),
        );
    }
    let facts = tool_gate::facts_of_run(app, &step.run_id).await;
    if facts.planning {
        return Err("This chat only plans now, so nothing is clicked.".to_owned());
    }
    let (tab, view) = match ready(app, step).await? {
        (tab, Ok(view)) => (tab, view),
        (_, Err(answer)) => return Ok(answer),
    };
    let args = json!({ "selector": selector, "document": uuid::Uuid::new_v4().to_string() });
    let chosen = read::ask(&view, args, CHOOSE).await?;
    if let Some(page) = pages().get_mut(&tab) {
        page.clicked = Some(Instant::now());
    }
    let agent = facts.agent_id.clone();
    let pass = Pass::new(app, step, &tab, &view, facts)?;
    let done = execute_agent_request(
        app.clone(),
        app.state::<BrowserSessionState>(),
        BrowserAgentExecuteRequest {
            scope_id: tab.clone(),
            grant_id: pass.id.clone(),
            agent_id: agent,
            operation: STEPS.to_owned(),
            input: json!({
                "documentId": chosen["document"],
                "steps": [{ "action": "click", "ref": chosen["ref"] }],
                "allowConsequential": true,
                "includeSnapshot": false,
            }),
            policy_call: Some(pass.id.clone()),
            policy: crate::browser::PagePolicy::default(),
        },
    )
    .await?;
    drop(pass);
    let asked = answer_dialog(&view, &done).await;
    if asked.is_none() {
        clicked(&done)?;
    }
    act::settled(&view).await;
    match check(step, &tab, &view).await {
        Ok(None) => {}
        Ok(Some(answer)) => return Ok(answer),
        Err(why) if why == sign_in::STILL_LOADING => {
            return Ok(json!({
                "tabId": tab,
                "url": sign_in_at(&tab, &view)?["url"],
                "title": "",
                "clicked": chosen["name"],
                "loading": true,
                "message": why,
            }));
        }
        Err(why) => return Err(why),
    }
    let mut answer = about(&tab, &view);
    answer["clicked"] = chosen["name"].clone();
    if let Some(message) = asked {
        answer["message"] = json!(message);
    }
    Ok(answer)
}

/// Whether the click was made, or why not.
pub(super) fn clicked(done: &Value) -> Result<(), String> {
    let said = |why: &Value| {
        why.as_str()
            .filter(|why| !why.is_empty())
            .unwrap_or("The page couldn't be clicked. Look at it again.")
            .to_owned()
    };
    if done["tool_error"].is_object() {
        return Err(said(&done["tool_error"]["message"]));
    }
    let step = &done["steps"][0];
    if step["ok"] == true {
        Ok(())
    } else {
        Err(said(&step["error"]))
    }
}

/// Answers a dialog the click opened, since the page does nothing until then. Leaving a page is accepted, and a
/// question the page asks is declined.
async fn answer_dialog(view: &AgentPage, done: &Value) -> Option<String> {
    let dialog = done["heldDialog"]
        .as_object()
        .or_else(|| done["dialog"].as_object())?;
    let leaving = dialog.get("kind").and_then(Value::as_str) == Some("beforeunload");
    view.answer_dialog(leaving, None).await;
    let _ = call(view, "acting", json!({ "on": false }), false).await;
    if leaving {
        return None;
    }
    let words: String = dialog
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    Some(format!(
        "The page asked “{words}”, and Misty said no to it. Tell the person if they have to do this step."
    ))
}

/// What lets one click reach the page. It ends with the click, or when nobody waits for it any more.
struct Pass<'a> {
    app: &'a AppHandle,
    scope: &'a str,
    view: AgentPage,
    id: String,
}

impl<'a> Pass<'a> {
    fn new(
        app: &'a AppHandle,
        step: &Step,
        scope: &'a str,
        view: &AgentPage,
        mut facts: crate::agents::run_control::tool_policy::RunFacts,
    ) -> Result<Self, String> {
        let agent = facts.agent_id.clone();
        facts.account.clone_from(&step.account);
        facts.conversation_id.clone_from(&step.chat);
        let id = format!("chat-click-{}", uuid::Uuid::new_v4().simple());
        tool_gate::begin_active(&id, &facts, tool_gate::PAGE_CLICK);
        let pass = Self {
            app,
            scope,
            view: view.clone(),
            id,
        };
        register_agent_grant(
            app.clone(),
            app.state::<BrowserSessionState>(),
            BrowserAgentGrantRequest {
                id: view.id().to_owned(),
                scope_id: scope.to_owned(),
                grant_id: pass.id.clone(),
                agent_id: agent,
                capabilities: vec![STEPS.to_owned()],
                expires_at: (Utc::now() + Duration::minutes(GRANTED_MINUTES)).to_rfc3339(),
            },
        )?;
        Ok(pass)
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        tool_gate::end_active(&self.id);
        let state = self.app.state::<BrowserSessionState>();
        if let Err(error) = revoke_execution_grant(self.app, &state, self.scope, &self.id) {
            eprintln!("A click's pass couldn't be taken back: {error}");
        }
        let view = self.view.clone();
        tauri::async_runtime::spawn(async move {
            if view.held_dialog().await.is_none() {
                let _ = call(&view, "acting", json!({ "on": false }), false).await;
            }
        });
    }
}
