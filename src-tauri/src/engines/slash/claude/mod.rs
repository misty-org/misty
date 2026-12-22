use std::path::PathBuf;

use serde_json::{json, Value};

use super::{turn, Command, Context};
use crate::engines::claude::control::{self, ANSWER};

mod dialogs;

pub use dialogs::ContextBreakdown;

pub const COMMANDS: &[Command] = &[
    turn("advisor", "Let Claude consult a stronger model at key moments")
        .hint("[fable|opus|sonnet|off]"),
    turn(
        "auto-mode-setup",
        "Teach auto mode about your environment, plus optional rule tweaks",
    )
    .hint("[--request-id <uuid>] (--wizard posture=… scope=… depth=… --propose | --expect-sha256 <64-hex> --apply-file <path>)"),
    turn("autocompact", "Configure the auto-compact window size").hint("[auto|<tokens>]"),
    turn(
        "compact",
        "Free up context by summarizing the conversation so far",
    )
    .hint("<optional custom summarization instructions>"),
    turn("config", "Set a setting by key").hint("key=value"),
    turn("output-style", "List output styles or switch to one").hint("[style]"),
    turn(
        "heapdump",
        "Dump the JS heap to the Desktop; on Linux with no Desktop folder, the home directory",
    ),
    turn(
        "init",
        "Initialize a new CLAUDE.md file with codebase documentation",
    ),
    turn("import", "Import config from another AI coding agent"),
    turn(
        "reload-skills",
        "Pick up skills added or changed on disk during this session",
    ),
    turn(
        "ultrareview",
        "Start a cloud agent that finds and verifies bugs in your branch (~5-15 min, $5-$25 USD) · Runs in a cloud session. See https://code.claude.com/docs/en/claude-code-on-the-web",
    ),
    turn(
        "security-review",
        "Complete a security review of the pending changes on the current branch",
    ),
    turn(
        "usage-credits",
        "Configure usage credits or request them from your admin when you hit a limit",
    ),
    turn(
        "insights",
        "Generate a report analyzing your Claude Code sessions",
    ),
    turn("recap", "Generate a one-line session recap now"),
    turn(
        "skill-doctor",
        "Show which loaded skills are unused and costing context",
    ),
    turn("goal", "Set a goal — keep working until the condition is met"),
    turn(
        "design-consent",
        "Grant Claude agent access to your Design projects",
    ),
    turn(
        "design-revoke",
        "Revoke Claude agent access to your Design projects",
    ),
    turn(
        "list-agents",
        "List subagents, teammates, and other Claude sessions you can message",
    ),
    turn(
        "team-onboarding",
        "Help teammates ramp on Claude Code with a guide from your usage",
    ),
];

pub fn breakdown_of(answer: &Value) -> ContextBreakdown {
    dialogs::breakdown(answer)
}

pub async fn context_breakdown(context: &Context) -> Result<ContextBreakdown, String> {
    let answer = ask(context, json!({ "subtype": "get_context_usage" })).await?;
    Ok(dialogs::breakdown(&answer))
}

fn folder(context: &Context) -> PathBuf {
    context
        .folder
        .clone()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

async fn ask(context: &Context, request: Value) -> Result<Value, String> {
    control::ask(
        &folder(context),
        context.session.as_deref(),
        request,
        ANSWER,
    )
    .await
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(true) => "Yes".into(),
        Value::Bool(false) => "No".into(),
        other => other.to_string(),
    }
}

fn field(value: &Value, key: &str) -> String {
    text(value.get(key).unwrap_or(&Value::Null))
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

