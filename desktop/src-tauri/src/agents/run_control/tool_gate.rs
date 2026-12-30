use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};

use serde_json::Value;
use tauri::AppHandle;

use super::{
    auto_judge::{self, AutoJudgeRequest, JudgeDecision},
    decision_log::{self, DecisionSource, LoggedDecision, NewDecision},
    local_tools::{LocalToolCall, LocalToolOutcome},
    page_check::{self, Checked},
    run_taint,
    tool_policy::{decide, prepared_input, Decision, RunFacts},
    tool_question::{page_refs, question_text, Controls},
};
use crate::browser::agent_pages::action_confirm as confirm;
use crate::engines::native_domains;
use misty_core::protocol::agent_runs::AgentReads;
use misty_core::storage::store::Store;

/// Agents start each other two levels deep at most. The run at the top counts in every check of taint and budget.
const MAX_FAMILY: usize = 1 + 2;

#[derive(Clone, Debug)]
pub(crate) struct ActiveCall {
    pub(crate) facts: RunFacts,
    pub(crate) tool: String,
}

fn active() -> &'static Mutex<HashMap<String, ActiveCall>> {
    static ACTIVE: OnceLock<Mutex<HashMap<String, ActiveCall>>> = OnceLock::new();
    ACTIVE.get_or_init(Default::default)
}

/// One click on a chat's page. The person is asked about everything it would change for others, also when the page
/// names none of the usual kinds.
pub(crate) const PAGE_CLICK: &str = "browser.click";

pub(crate) fn begin_active(id: &str, facts: &RunFacts, tool: &str) {
    active()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            id.to_owned(),
            ActiveCall {
                facts: facts.clone(),
                tool: tool.to_owned(),
            },
        );
}

pub(crate) fn end_active(id: &str) {
    active()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(id);
}

pub(crate) fn active_call(id: &str) -> Option<ActiveCall> {
    active()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(id)
        .cloned()
}

pub(crate) async fn facts_of_run(_app: &AppHandle, run_id: &str) -> RunFacts {
    facts_of_request(run_id)
}

fn facts_of_request(run_id: &str) -> RunFacts {
    crate::engines::runs::request_of(run_id).map_or_else(
        || RunFacts {
            run_id: run_id.to_owned(),
            ..RunFacts::default()
        },
        |body| RunFacts::of_request(run_id, &body),
    )
}

async fn family(app: &AppHandle, facts: &RunFacts) -> Vec<String> {
    family_with(facts, |run| async move {
        facts_of_run(app, &run).await.parent_run_id
    })
    .await
}

/// The run the person started, which a run is or works for.
pub(crate) async fn root_run(app: &AppHandle, facts: &RunFacts) -> String {
    family(app, facts).await.pop().unwrap_or_default()
}

async fn family_with<F, Parent>(facts: &RunFacts, mut parent_of: F) -> Vec<String>
where
    F: FnMut(String) -> Parent,
    Parent: std::future::Future<Output = String>,
{
    let mut runs = vec![facts.run_id.clone()];
    let mut parent = facts.parent_run_id.clone();
    while !parent.is_empty() && runs.len() < MAX_FAMILY && !runs.contains(&parent) {
        runs.push(parent.clone());
        parent = parent_of(parent.clone()).await;
    }
    runs
}

pub(super) fn rejected(code: &str, message: String) -> LocalToolOutcome {
    LocalToolOutcome::Rejected {
        code: code.to_owned(),
        message,
    }
}

fn refusal_of(answer: confirm::Answer, title: &str) -> Option<LocalToolOutcome> {
    match answer {
        confirm::Answer::Allowed => None,
        confirm::Answer::Refused => Some(rejected("approval_declined", format!("The user declined “{title}”. Do not retry it; continue without it or ask the user."))),
        confirm::Answer::Unanswered => Some(rejected("approval_expired", format!("The approval request for “{title}” expired without an answer, which counts as declined. Call the tool again to ask the user again."))),
    }
}

pub(crate) enum Admission {
    Run(Value),
    Done(LocalToolOutcome),
}

enum Judged {
    Run(Value),
    Refused(LocalToolOutcome),
    Ask(&'static str, String, Value),
}

fn judge(store: &Store, facts: &RunFacts, runs: &[String], name: &str, input: Value) -> Judged {
    if name == "agent.delegate" && !facts.parent_run_id.is_empty() {
        let limit = facts
            .nested_worker_max_depth
            .unwrap_or(MAX_FAMILY - 1)
            .min(MAX_FAMILY - 1);
        // The requested child's depth is the length of its parent's ancestry including itself.
        if runs.len() > limit {
            return Judged::Refused(rejected(
                "nested_worker_depth_exceeded",
                format!("The worker depth limit is {limit}. Finish the task in this worker."),
            ));
        }
    }
    let taint = run_taint::load(store, runs);
    match decide(facts, &taint, name, &input) {
        Decision::Run => Judged::Run(input),
        Decision::Refuse { code, message } => Judged::Refused(rejected(code, message)),
        Decision::Ask { kind, why } => Judged::Ask(kind, why, input),
    }
}

async fn ask(
    app: &AppHandle,
    store: &Store,
    facts: &RunFacts,
    runs: &[String],
    call: &LocalToolCall,
    kind: &'static str,
    why: &str,
) -> Option<LocalToolOutcome> {
    let scope = call.input["scopeId"].as_str().unwrap_or("");
    let refs = page_refs(&call.name, &call.input);
    let controls: Controls = if refs.is_empty() {
        Controls::new()
    } else {
        crate::browser::page_controls(app, scope, &refs).await
    };
    let text = match question_text(&call.name, &call.input, &controls) {
        Ok(text) => text,
        Err(message) => return Some(rejected("question_too_long", message.to_owned())),
    };
    let site = crate::browser::scope_site(app, scope);
    let answer = confirm::ask_tool(
        app,
        confirm::ToolAsk {
            account: &facts.account,
            kind,
            control: &text,
            reason: why,
            site: &site,
            agent_id: &facts.agent_id,
            task_id: &facts.task_id,
            conversation_id: &facts.conversation_id,
        },
    )
    .await;
    let title = super::tool_question::tool_title(&call.name);
    let summary = decision_log::summarize_tool_call(&call.name, &call.input);
    let folder = crate::engines::runs::folder_of(&call.run_id)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let engine_id = crate::engines::runs::request_of(&call.run_id)
        .and_then(|body| body["engine"]["id"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let (logged_decision, logged_reason) = match answer {
        confirm::Answer::Allowed => (LoggedDecision::Allow, "Approved by you."),
        confirm::Answer::Refused => (LoggedDecision::Deny, "Declined by you."),
        confirm::Answer::Unanswered => (LoggedDecision::Deny, "Approval request expired."),
    };
    let _ = decision_log::record(
        store,
        NewDecision {
            account: &facts.account,
            conversation_id: &facts.conversation_id,
            run_id: &facts.run_id,
            folder: &folder,
            engine: &engine_id,
            tool: &call.name,
            summary: &summary,
            decision: logged_decision,
            source: DecisionSource::User,
            reason: logged_reason,
            rule_matched: None,
            auto_approved: false,
            hardcoded_guardrail: false,
        },
    );
    if let Some(refused) = refusal_of(answer, &title) {
        return Some(refused);
    }
    if let Some(url) = call.input["url"].as_str() {
        run_taint::approve_host(store, runs, url);
    }
    if call.name == "browser.run" {
        for url in run_taint::urls_in_code(call.input["code"].as_str().unwrap_or("")) {
            run_taint::approve_host(store, runs, &url);
        }
    }
    None
}

/// Whether the owner still has to be asked about a call that the rules here ask about. The documents alone decide about
/// other pages than Work, and a call the owner said yes to is asked about again only when it would lose work that isn't
/// saved, which nobody but this computer sees.
fn still_asks(allowed: bool, approved: bool, own_work: bool, unsaved: bool) -> bool {
    let decided_there = allowed && !own_work;
    let agreed = approved && !unsaved;
    !decided_there && !agreed
}

/// Whether a call may run. `host_checked` when `HostMcpServer` already evaluated permissions for
/// this call (skipping a redundant round-trip back into `AgentRunCheck`), and `owner_agreed` when
/// the owner already signed yes to exactly this call. What may never happen is still refused, and
/// `misty_core::files::agent_ask` still prompts for any ungranted outside folder.
pub(crate) async fn admit(
    app: &AppHandle,
    store: &Store,
    facts: &RunFacts,
    call: &LocalToolCall,
    owner_agreed: bool,
) -> Admission {
    admit_with_host_check(app, store, facts, call, owner_agreed, false).await
}

pub(crate) async fn admit_from_host(
    app: &AppHandle,
    store: &Store,
    facts: &RunFacts,
    call: &LocalToolCall,
    owner_agreed: bool,
) -> Admission {
    admit_with_host_check(app, store, facts, call, owner_agreed, true).await
}

async fn admit_with_host_check(
    app: &AppHandle,
    store: &Store,
    facts: &RunFacts,
    call: &LocalToolCall,
    owner_agreed: bool,
    host_checked: bool,
) -> Admission {
    if let Some(message) = super::take_over::refusal(&call.run_id, &call.name) {
        return Admission::Done(rejected("taken_over", message.to_owned()));
    }
    if (call.name.starts_with("browser.")
        || call.name.starts_with("screen.")
        || call.name == "app.misty.browser")
        && crate::browser::bot_browser::is_bot_paused(&facts.account, &facts.agent_id)
    {
        return Admission::Done(rejected(
            "taken_over",
            super::take_over::TAKEN_OVER.to_owned(),
        ));
    }
    let runs = family(app, facts).await;
    let input = prepared_input(&call.name, &call.input);
    let folder = crate::engines::runs::folder_of(&call.run_id).unwrap_or_default();
    let folder_str = folder.to_string_lossy().into_owned();
    let engine_id = crate::engines::runs::request_of(&call.run_id)
        .and_then(|body| body["engine"]["id"].as_str().map(str::to_owned))
        .unwrap_or_default();
    let judged = match judge(store, facts, &runs, &call.name, input.clone()) {
        Judged::Refused(outcome) => {
            if facts.auto_judge {
                let reason = match &outcome {
                    LocalToolOutcome::Rejected { message, .. } => message.as_str(),
                    _ => "Refused by policy.",
                };
                let summary = decision_log::summarize_tool_call(&call.name, &input);
                let _ = decision_log::record(
                    store,
                    NewDecision {
                        account: &facts.account,
                        conversation_id: &facts.conversation_id,
                        run_id: &facts.run_id,
                        folder: &folder_str,
                        engine: &engine_id,
                        tool: &call.name,
                        summary: &summary,
                        decision: LoggedDecision::Deny,
                        source: DecisionSource::Guardrail,
                        reason,
                        rule_matched: None,
                        auto_approved: false,
                        hardcoded_guardrail: true,
                    },
                );
            }
            return Admission::Done(outcome);
        }
        judged => judged,
    };
    let why = match &judged {
        Judged::Ask(_, why, _) => why.as_str(),
        _ => "",
    };
    let step = page_check::step_of(&call.name, &input, &folder_str, why);
    let taint = run_taint::load(store, &runs);
    let read_outside = taint.read_outside();
    let checked = if owner_agreed || host_checked {
        Checked::Allowed {
            approved: owner_agreed,
            reads: AgentReads::default(),
        }
    } else {
        page_check::check(facts, &call.call_id, step.as_ref(), read_outside).await
    };
    let (allowed, approved) = match checked {
        Checked::Here => (false, false),
        Checked::Refused(outcome, reads) => {
            run_taint::absorb(store, &runs, &reads);
            return Admission::Done(outcome);
        }
        Checked::Allowed { approved, reads } => {
            run_taint::absorb(store, &runs, &reads);
            (true, approved)
        }
    };
    let own_work = step.is_none_or(|step| step.page == misty_agents::tools::Page::MyWork);
    match judged {
        Judged::Run(input) => Admission::Run(input),
        Judged::Refused(outcome) => Admission::Done(outcome),
        Judged::Ask(kind, why, mut input) => {
            let removal = native_domains::removal_of(&call.run_id, &call.name, &input).await;
            let unsaved = removal
                .as_ref()
                .is_some_and(|removal| removal.unsaved.is_some());
            if !still_asks(allowed, approved, own_work, unsaved) {
                return Admission::Run(input);
            }
            let mut why = removal
                .as_ref()
                .map_or(why, |removal| removal.question.clone());
            if facts.auto_judge && !facts.is_bot && !unsaved {
                let judge_req = AutoJudgeRequest {
                    account: facts.account.clone(),
                    run_id: facts.run_id.clone(),
                    conversation_id: facts.conversation_id.clone(),
                    folder: folder_str.clone(),
                    engine_id: engine_id.clone(),
                    tool: call.name.clone(),
                    input: input.clone(),
                    touches_paths: Vec::new(),
                    person_prompt: facts.person_prompt.clone(),
                    taint_private_read: taint.private_read,
                    taint_outside_read: taint.page_read,
                    is_bot: facts.is_bot,
                };
                let outcome = auto_judge::evaluate(store, &judge_req).await;
                match outcome.decision {
                    JudgeDecision::Allow => return Admission::Run(input),
                    JudgeDecision::Deny => {
                        return Admission::Done(rejected("auto_policy_denied", outcome.reason));
                    }
                    JudgeDecision::Ask => {
                        if !outcome.reason.is_empty() && !why.contains(&outcome.reason) {
                            if why.is_empty() {
                                why = outcome.reason;
                            } else {
                                why = format!("{why}\n{}", outcome.reason);
                            }
                        }
                    }
                }
            }
            if let Some(refused) = ask(app, store, facts, &runs, call, kind, &why).await {
                return Admission::Done(refused);
            }
            if let Some(folder) = removal.and_then(|removal| removal.unsaved) {
                input[native_domains::UNSAVED_IN] = Value::from(folder.to_string_lossy());
            }
            Admission::Run(input)
        }
    }
}

pub(crate) async fn note_result(
    app: &AppHandle,
    store: &Store,
    facts: &RunFacts,
    call: &LocalToolCall,
) {
    let runs = family(app, facts).await;
    let site = crate::browser::scope_site(app, call.input["scopeId"].as_str().unwrap_or(""));
    run_taint::note_call(store, &runs, &call.name, &call.input, &site);
}

fn store(app: &AppHandle) -> Store {
    use tauri::Manager;
    app.state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store()
}

/// Marks a run that memory was read into.
pub(crate) async fn note_memory(app: &AppHandle, facts: &RunFacts) {
    run_taint::note_memory(&store(app), &family(app, facts).await);
}

/// Marks a run that was told what the page the person has open shows. `site` is empty for Misty's own pages.
pub(crate) async fn note_on_page(app: &AppHandle, facts: &RunFacts, site: &str) {
    run_taint::note_on_page(&store(app), &family(app, facts).await, site);
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AgentSettings {
    pub(crate) confirm_kinds: Option<Vec<String>>,
    pub(crate) keep_awake: Option<bool>,
}

pub(crate) fn agent_settings(store: &Store) -> AgentSettings {
    let read = || -> Option<Value> {
        let connection = store.connect().ok()?;
        let document: String = connection
            .query_row(
                "SELECT document FROM settings_state WHERE scope = 'device:agent-settings'",
                [],
                |row| row.get(0),
            )
            .ok()?;
        serde_json::from_str(&document).ok()
    };
    let Some(document) = read() else {
        return AgentSettings::default();
    };
    let settings = &document["settings"];
    AgentSettings {
        confirm_kinds: settings["agent_confirm_kinds"].as_array().map(|kinds| {
            kinds
                .iter()
                .filter_map(|kind| kind.as_str().map(str::to_owned))
                .collect()
        }),
        keep_awake: settings["keep_awake_for_agents"].as_bool(),
    }
}

fn agent_documents(store: &Store, account: &str) -> Vec<Value> {
    let read = || -> rusqlite::Result<Vec<Value>> {
        let connection = store.connect()?;
        let mut statement = connection
            .prepare("SELECT document FROM agent_chats WHERE account = ?1 AND kind = 'agent'")?;
        let rows = statement.query_map([account], |row| row.get::<_, String>(0))?;
        Ok(rows
            .flatten()
            .filter_map(|text| serde_json::from_str(&text).ok())
            .collect())
    };
    read().unwrap_or_default()
}

fn site_grants(store: &Store, facts: &RunFacts) -> Vec<confirm::SiteGrant> {
    let documents = agent_documents(store, &facts.account);
    let builtin = || {
        documents
            .iter()
            .find(|row| row["system_managed"] == true)
            .and_then(|row| row["id"].as_str())
            .unwrap_or("")
    };
    let own = if facts.agent_id.is_empty() || facts.agent_id == "misty-unified" {
        builtin()
    } else {
        facts.agent_id.as_str()
    };
    grants_of(&documents, own)
}

fn grants_of(documents: &[Value], agent: &str) -> Vec<confirm::SiteGrant> {
    documents
        .iter()
        .filter(|row| {
            row["id"]
                .as_str()
                .is_some_and(|id| id.starts_with("sitegrant_"))
        })
        .filter(|row| {
            !agent.is_empty() && row["agent_id"] == agent && row["scope_kind"] == "origin"
        })
        .filter_map(|row| {
            let kind = match row["action"].as_str()? {
                "browser.send" => "send",
                "browser.delete" => "delete",
                "browser.publish" => "publish",
                _ => return None,
            };
            Some(confirm::SiteGrant {
                kind: kind.to_owned(),
                origin: row["scope_id"].as_str()?.to_owned(),
            })
        })
        .collect()
}

pub(crate) fn page_policy(store: &Store, policy_call: Option<&str>) -> crate::browser::PagePolicy {
    let settings = agent_settings(store);
    let call = policy_call.and_then(active_call);
    let grant_set = call.as_ref().map(|call| confirm::GrantSet {
        mode: if call.facts.bypass { "auto" } else { "ask" }.to_owned(),
        grants: if call.facts.bypass {
            site_grants(store, &call.facts)
        } else {
            Vec::new()
        },
    });
    let ask_rest = call
        .as_ref()
        .is_some_and(|call| call.tool == PAGE_CLICK && !call.facts.bypass);
    crate::browser::PagePolicy {
        call,
        ask_rest,
        confirm_kinds: settings.confirm_kinds,
        grant_set,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_mode_comes_only_from_an_open_call() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::at(directory.path().join("misty.db"));
        assert!(page_policy(&store, None).grant_set.is_none());
        assert!(page_policy(&store, Some("nobody")).grant_set.is_none());
        let facts = RunFacts {
            run_id: "r".into(),
            accepts_edits: true,
            bypass: true,
            ..RunFacts::default()
        };
        begin_active("open", &facts, "browser.steps");
        assert_eq!(
            page_policy(&store, Some("open")).grant_set.unwrap().mode,
            "auto"
        );
        end_active("open");
        assert!(page_policy(&store, Some("open")).grant_set.is_none());
    }

    #[test]
    fn settings_read_natively_with_safe_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::at(directory.path().join("misty.db"));
        let unset = agent_settings(&store);
        assert!(unset.confirm_kinds.is_none());
        store
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO settings_state(scope,revision,document) VALUES('device:agent-settings',1,?1)",
                [json!({ "settings": { "app_actions_ask": true } }).to_string()],
            )
            .unwrap();
        let read = agent_settings(&store);
        assert!(read.confirm_kinds.is_none());
    }

    #[test]
    fn only_this_agents_grants_on_an_exact_origin_count() {
        let rows = [
            json!({ "id": "sitegrant_a", "agent_id": "a", "action": "browser.send", "scope_kind": "origin", "scope_id": "https://mail.example" }),
            json!({ "id": "sitegrant_b", "agent_id": "b", "action": "browser.send", "scope_kind": "origin", "scope_id": "https://other.example" }),
            json!({ "id": "sitegrant_c", "agent_id": "a", "action": "payment", "scope_kind": "origin", "scope_id": "https://pay.example" }),
            json!({ "id": "other", "agent_id": "a", "action": "browser.send", "scope_kind": "origin", "scope_id": "https://nope.example" }),
        ];
        let grants = grants_of(&rows, "a");
        assert_eq!(grants.len(), 1);
        assert_eq!(grants[0].origin, "https://mail.example");
        assert!(grants_of(&rows, "").is_empty());
    }
}

#[cfg(test)]
#[path = "tool_gate_tests.rs"]
mod more_tests;

#[cfg(test)]
#[path = "tool_gate_judge_tests.rs"]
mod judge_tests;
