//! What the person types in a terminal of their own, outside any chat. `command::person` makes sure it is them. Each
//! command is a run of its own for as long as it takes, with the person's own rights and sign-in, and is written down as
//! started from the terminal. What can't be brought back is only done after they said yes to it there.

use serde_json::{json, Value};

use super::{
    outcome_of, refused_result_json, CallOutcome, CallToClear, Cleared, HostMcpRun, HostMcpServer,
    RunNow,
};
use crate::tools::{
    ActionSafety, ActionSpec, BotCardScope, CallerKind, FixedLimit, PermissionMode,
};

/// Where such a run says it came from.
pub(crate) const ORIGIN: &str = "terminal";
/// How its token begins. Misty makes every token, and no other run gets one like it.
const TOKEN: &str = "term_";
/// The answer that holds a question for the person instead of a result.
pub(crate) const CONFIRM: &str = "confirm";

tokio::task_local! {
    /// The question the person said yes to just now.
    pub(crate) static SAID_YES: Option<String>;
}

/// The parts of Misty that need no chat. The rest works on a chat's folder, its pages or its agents, or shows what
/// other programs of the person have on their screen.
const DOMAINS: [&str; 42] = [
    "albums",
    "app",
    "automations",
    "background",
    "build",
    "cache",
    "calendar",
    "computers",
    "copies",
    "devices",
    "engines",
    "extensions",
    "git",
    "goals",
    "health",
    "hub",
    "inbox",
    "issues",
    "jobs",
    "knowledge",
    "library",
    "mcp",
    "me",
    "memory",
    "pages",
    "panes",
    "processes",
    "server",
    "spaces",
    "storage",
    "syncs",
    "tables",
    "tabs",
    "teams",
    "theme",
    "toolkit",
    "turns",
    "usage",
    "voice",
    "windows",
    "workflows",
    "workspaces",
];

/// Whether the person can use this from their own terminal.
pub(crate) fn serves(spec: &ActionSpec) -> bool {
    let here = match spec.domain {
        "bots" => matches!(
            spec.action,
            "list"
                | "get"
                | "job_history"
                | "job_stop"
                | "groups_list"
                | "group_create"
                | "group_update"
                | "group_archive"
        ),
        "worktree" => matches!(spec.action, "leftovers" | "sweep"),
        domain => DOMAINS.contains(&domain),
    };
    here && spec.fixed_limit != FixedLimit::Never
        && (spec.host_executable() || spec.window_executable() || spec.desktop_executable())
}

pub(super) fn is_person(config: &HostMcpRun) -> bool {
    config.origin_kind == ORIGIN && config.run_token.starts_with(TOKEN)
}

/// What keeps the connections of this run apart from others'. A chat keeps its token from message to message.
pub(super) fn chat_of(config: &HostMcpRun) -> &str {
    chat_of_token(&config.run_token)
}

pub(super) fn chat_of_token(token: &str) -> &str {
    if token.starts_with(TOKEN) {
        ORIGIN
    } else {
        token
    }
}

/// What a call names, in one line for a question.
fn named(input: &Value) -> String {
    let parts = input.as_object().into_iter().flatten();
    let parts: Vec<String> = parts
        .map(|(name, value)| match value.as_str() {
            Some(text) => format!("{name} {text:?}"),
            None => format!("{name} {value}"),
        })
        .collect();
    crate::engine::redact::clip(&parts.join(", "), 1500)
}

impl HostMcpServer {
    /// Begins a run for one command of the person's, and gives its token.
    pub(crate) fn begin_for_person(&self) -> Result<String, String> {
        let control = self.control()?;
        let signed_in = control.realtime.status();
        let known = signed_in.signed_in && signed_in.account.is_some_and(|who| !who.is_empty());
        let Some(base) = signed_in.api_base.filter(|_| known) else {
            return Err(
                "Nobody is signed in to Misty on this computer. Open Misty and sign in.".to_owned(),
            );
        };
        let token = crate::host::remote::remote_control::random_id(TOKEN);
        self.register_run(HostMcpRun {
            run_token: token.clone(),
            job_id: token.clone(),
            bot_id: String::new(),
            session_id: String::new(),
            provider: String::new(),
            caller: CallerKind::OrdinaryChat,
            mode: PermissionMode::Bypass,
            card: BotCardScope::default(),
            daily_minutes_limit: 0,
            daily_usd_limit_cents: 0,
            // It has none. The server is asked with the person's own sign-in on this computer.
            run_pass_token: String::new(),
            api_base: Some(base),
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: ORIGIN.to_owned(),
            parent_job_id: String::new(),
            family_id: String::new(),
            depth: 0,
            inside_ask_turn: false,
        });
        Ok(token)
    }

    /// Why the person is asked before this call. None for everything that can be undone.
    pub(super) async fn question_for_person(
        &self,
        config: &HostMcpRun,
        spec: &ActionSpec,
        input: &Value,
    ) -> Option<String> {
        if spec.domain == "mcp" && spec.action == "add" {
            return super::servers::before_adding(input);
        }
        if let Some(why) = self.would_lose(config, spec, input).await {
            return Some(format!("{why} {}", named(input)));
        }
        (spec.effective_safety(input) == ActionSafety::Destructive)
            .then(|| format!("{}: {}", spec.title, named(input)))
    }

    /// The rules for agents say nothing about the person. Theirs are what the server lets them do, and a yes where
    /// something would be gone.
    pub(super) async fn clear_for_person(
        &self,
        now: RunNow,
        call: &CallToClear<'_>,
    ) -> Result<Cleared, CallOutcome> {
        let name = call.spec.full_name();
        if !serves(call.spec) {
            let why = format!("{name} works only in a chat with an agent in Misty.");
            return Err(outcome_of(refused_result_json(
                &name,
                "only_in_a_chat",
                &why,
            )));
        }
        let question = self
            .question_for_person(&now.config, call.spec, call.arguments)
            .await;
        if let Some(question) = question {
            let said = SAID_YES.try_with(|yes| yes.as_ref() == Some(&question));
            if said != Ok(true) {
                return Err(outcome_of(json!({
                    "content": [{ "type": "text", "text": question }],
                    "structuredContent": { "status": CONFIRM, "action": name },
                    "isError": true,
                })));
            }
        }
        tracing::info!(event = "host.command.terminal", action = %name, "the person ran a command from their terminal");
        if let Some(control) = self.control_opt() {
            control.record_audit("", &name, "", "allowed", "from the terminal");
        }
        Ok(Cleared {
            config: now.config,
            taint: now.taint,
            permit: None,
            plan: None,
            owner_approved: true,
            exactly: true,
            asked: false,
            question_id: None,
            by_permit: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::lookup;

    #[test]
    fn a_terminal_reaches_what_needs_no_chat_and_nothing_else() {
        for (domain, action, goes) in [
            ("teams", "task_create", true),
            ("mcp", "call", true),
            ("bots", "list", true),
            ("bots", "ask", false),
            ("command", "run", false),
            ("files", "read", false),
            ("secrets", "request", false),
            ("agents", "start", false),
            ("browser", "open", false),
            ("terminals", "read", false),
            ("chats", "read", false),
        ] {
            assert_eq!(
                serves(lookup(domain, action).unwrap()),
                goes,
                "{domain}.{action}"
            );
        }
        let known = |domain: &&str| {
            crate::tools::catalog()
                .iter()
                .any(|spec| spec.domain == *domain)
        };
        assert!(DOMAINS.iter().all(known));
    }

    #[tokio::test]
    async fn only_what_would_be_gone_is_asked_about() {
        let server = HostMcpServer::default();
        let token = "term_test";
        let mut config = crate::host::mcp::mcp_server::tests::chat_in(std::path::Path::new("/"));
        config.run_token = token.to_owned();
        config.origin_kind = ORIGIN.to_owned();
        let ask = |domain: &'static str, action: &'static str, input: Value| {
            let (server, config) = (&server, &config);
            async move {
                let spec = lookup(domain, action).unwrap();
                server.question_for_person(config, spec, &input).await
            }
        };
        let made = json!({ "title": "Fix it" });
        assert_eq!(ask("teams", "task_create", made).await, None);
        let gone = ask(
            "spaces",
            "delete",
            json!({ "spaceId": "s1", "name": "Design" }),
        )
        .await;
        assert!(gone.unwrap().contains("Design"));
        let added = json!({ "server": "files", "argv": ["npx", "files"] });
        assert!(ask("mcp", "add", added)
            .await
            .unwrap()
            .contains("npx files"));
    }
}
