pub(crate) use misty_agents::starts::run_control::tool_policy::*;
use serde_json::Value;

const PLAN_MODE: &str = "Plan mode is read-only. Put this action in the plan as a step instead.";
/// How much of a long text a question or a check carries.
pub(super) const MOST_CHECKED: usize = 4_000;

const PLAN_REFUSES: &[&str] = &[
    "browser.act",
    "browser.fill_form",
    "browser.navigate",
    "browser.request_user_action",
    "browser.run",
    "browser.skill",
    "browser.steps",
    "browser.upload",
    "files.copy",
    "files.create_folder",
    "files.delete",
    "files.edit",
    "files.extract",
    "files.move",
    "files.rename",
    "files.restore",
    "files.tag",
    "files.trash",
    "files.write",
    "files.zip",
    "folder.send",
    "screen.open",
    "shell.run",
];

const DELETE_WORDS: &[&str] = &[
    "delete", "remove", "purge", "unlink", "rm", "rmdir", "erase", "destroy", "wipe", "shred",
];

const MEMORY_WRITES: &[&str] = &["artifacts.save", "artifacts.open"];

pub(crate) fn deletes(name: &str) -> bool {
    !name.starts_with("app.")
        && name.split(['.', '_', '-']).any(|word| {
            DELETE_WORDS
                .iter()
                .any(|delete| word.eq_ignore_ascii_case(delete))
        })
}

fn refuse(code: &'static str, message: &str) -> Decision {
    Decision::Refuse {
        code,
        message: message.to_owned(),
    }
}

const NO_DELETING: &str =
    "Agents never permanently delete files. Move what should go with the files trash \
tool: files go to the system Trash, where the person looks them over and deletes them themselves. \
Nothing was deleted.";

pub(crate) const COMPUTER_READS: &[&str] = &[
    "computer.screenshot",
    "computer.list_displays",
    "computer.get_app_state",
    "computer.wait",
    "computer.annotate",
    "computer.clear_annotations",
    "computer.show_diagram",
    "computer.show_image",
    "computer.show_3d",
    "computer.dismiss_card",
    "computer.say",
];

pub(crate) const COMPUTER_ACTS: &[&str] = &[
    "computer.mouse_move",
    "computer.left_click",
    "computer.right_click",
    "computer.middle_click",
    "computer.double_click",
    "computer.drag",
    "computer.scroll",
    "computer.type_text",
    "computer.press_key",
    "computer.press_element",
    "computer.set_element_value",
    "computer.open_app",
    "computer.sequence",
];

fn consequential_goal(goal: &str) -> bool {
    static WORDS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    WORDS
        .get_or_init(|| {
            regex::Regex::new(r"(?i)\b(buy|purchas|pay (for|the|now|with|it)|payment|checkout|check out|order|book(ing)?|reserve|send|e-?mail|message|post|publish|tweet|share|invite|delete|remove|cancel|unsubscribe|subscribe|sign ?up|register|apply for|transfer|donate|submit (an? )?(application|order|payment|form))")
                .expect("a fixed pattern")
        })
        .is_match(goal)
}

#[derive(Debug, PartialEq)]
pub(crate) enum Decision {
    Run,
    Refuse { code: &'static str, message: String },
}

pub(crate) fn prepared_input(name: &str, input: &Value) -> Value {
    if name == "browser.act"
        && input["allowConsequential"] == true
        && !consequential_goal(text(input, "goal"))
    {
        let mut cleared = input.clone();
        cleared["allowConsequential"] = Value::Bool(false);
        return cleared;
    }
    input.clone()
}

fn private_address_refusal(facts: &RunFacts, url: &str) -> Option<Decision> {
    let host = super::run_taint::private_host(url)?;
    if facts.person_prompt.to_lowercase().contains(&host) {
        return None;
    }
    Some(Decision::Refuse {
        code: "private_address",
        message: format!("{host} is a private address, and agents open those only when the person's own request names it. Nothing was opened."),
    })
}

/// The window trims action names before lookup. Use the same action for routing,
/// per-skill checks and approval decisions, including a Unicode BOM.
pub(crate) fn action_of(input: &Value) -> &str {
    input["action"]
        .as_str()
        .unwrap_or("")
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

fn is_known_action(domain: &str, action: &str) -> bool {
    domain == "help" || misty_agents::tools::lookup(domain, action).is_some()
}

pub(crate) fn action_safety_for_input(
    domain: &str,
    action: &str,
    input: &Value,
) -> misty_agents::tools::ActionSafety {
    if domain == "help" {
        return misty_agents::tools::ActionSafety::Read;
    }
    misty_agents::tools::lookup(domain, action)
        .map_or(misty_agents::tools::ActionSafety::Write, |spec| {
            spec.effective_safety(input)
        })
}

pub(crate) fn orchestration_offered(facts: &RunFacts, action: &str) -> bool {
    let Some(schema) = misty_agents::tools::orchestration::action(action) else {
        return false;
    };
    (facts.parent_run_id.is_empty() || schema["worker"] == true)
        && (!facts.planning || schema["read"] == true)
}

/// What is refused before anyone is asked: a tool that isn't there, one Misty never allows, and a change in plan mode.
pub(crate) fn refused_first(
    facts: &RunFacts,
    domain: &str,
    action: &str,
    input: &Value,
) -> Option<(&'static str, String)> {
    if !is_known_action(domain, action) {
        return Some((
            "unknown_action",
            format!("Unknown action '{domain}.{action}' is refused by Misty."),
        ));
    }
    if let Some(spec) = misty_agents::tools::lookup(domain, action)
        .filter(|spec| spec.fixed_limit == misty_agents::tools::FixedLimit::Never)
    {
        return Some((
            "not_allowed",
            format!("{} is permanently disallowed by Misty.", spec.full_name()),
        ));
    }
    (facts.planning
        && action_safety_for_input(domain, action, input)
            != misty_agents::tools::ActionSafety::Read)
        .then(|| ("plan_mode", PLAN_MODE.to_owned()))
}

/// A tool's input as the shared catalog has it: only its own fields, with secrets out and long text cut, and the
/// run's folder for the project, which the app's tools leave out.
pub(super) fn gate_params(
    spec: &misty_agents::tools::ActionSpec,
    input: &Value,
    folder: &str,
) -> Value {
    let mut params = serde_json::Map::new();
    for field in spec.allowed_fields {
        let value: Value = match input.get(*field) {
            Some(Value::String(text)) => misty_agents::engine::redact::clip(
                &misty_agents::engine::redact::redact_secrets(text),
                MOST_CHECKED,
            )
            .into(),
            Some(value) => value.clone(),
            None if *field == misty_agents::tools::PROJECT_ID_FIELD => folder.into(),
            None if spec.required_fields.contains(field) => "".into(),
            None => continue,
        };
        params.insert((*field).to_owned(), value);
    }
    Value::Object(params)
}

/// A tool of Misty's domains that the app carries out itself, held to what the shared rules refuse in every mode.
fn decide_in_app(facts: &RunFacts, domain: &str, input: &Value) -> Decision {
    use misty_agents::tools::{
        BotCardScope, CallerKind, GateDecision, GateInput, PermissionMode, TaintState,
    };
    use misty_core::project::repo_scripts::{read_agent_worktree_policy, AgentWorktreePolicy};
    let action = action_of(input);
    if let Some((code, message)) = refused_first(facts, domain, action, input) {
        return Decision::Refuse { code, message };
    }
    if (domain, action) == ("worktree", "create")
        && read_agent_worktree_policy() == AgentWorktreePolicy::Never
    {
        return refuse(
            "worktree_policy_never",
            "Creating git worktrees by agents is turned off in Hub › Git.",
        );
    }
    let Some(spec) = misty_agents::tools::lookup(domain, action) else {
        return Decision::Run;
    };
    let folder = crate::engines::runs::folder_of(&facts.run_id).unwrap_or_default();
    let mut params = gate_params(spec, input, &folder.to_string_lossy());
    // The app's own tools say what a call lacks. Here it is only decided whether the call may run.
    for field in spec.required_fields {
        if params[*field] == "" {
            params[*field] = "?".into();
        }
    }
    let decision = misty_agents::tools::evaluate_call(&GateInput {
        caller: if facts.is_bot {
            CallerKind::Bot
        } else {
            CallerKind::OrdinaryChat
        },
        mode: PermissionMode::Ask,
        domain,
        action,
        params: &params,
        taint: &TaintState::default(),
        card: &BotCardScope::default(),
        target_bot_card: None,
        involved_teams: None,
        script_is_approved: false,
        permit: None,
        tab_url: None,
    });
    match decision {
        GateDecision::Allow | GateDecision::Ask { .. } => Decision::Run,
        GateDecision::Deny { reason } | GateDecision::LimitReached { reason } => {
            refuse("not_allowed", &reason)
        }
    }
}

fn decide_orchestration(facts: &RunFacts, input: &Value) -> Decision {
    let action = action_of(input);
    if !orchestration_offered(facts, action) {
        return refuse(
            "orchestration_not_allowed",
            "This coordination action is unavailable in this run.",
        );
    }
    match action {
        "send" if input["followUp"] == true && !orchestration_offered(facts, "worker-start") => {
            refuse(
                "orchestration_not_allowed",
                "Only a coordinator with delegation can request a follow-up.",
            )
        }
        "dispatch" | "worker-start"
            if super::worker_target::Selection::requested(input).is_err() =>
        {
            refuse("invalid_worktree", super::worker_target::INVALID)
        }
        "dispatch" | "worker-start"
            if input.get("worktree").is_some_and(|placement| {
                !matches!(placement.as_str(), Some("new-child" | "new-top-level"))
            }) =>
        {
            refuse(
                "invalid_worktree",
                "Use new-child or new-top-level for a detached checkout.",
            )
        }
        _ => Decision::Run,
    }
}

/// What may not happen whoever said yes. The background program has already asked about the rest.
pub(crate) fn decide(facts: &RunFacts, name: &str, input: &Value) -> Decision {
    if name == "agent.orchestration" {
        return decide_orchestration(facts, input);
    }
    if let Some(domain) = name.strip_prefix("app.misty.") {
        return decide_in_app(facts, domain, input);
    }
    if MEMORY_WRITES.contains(&name) && facts.planning {
        return refuse(
            "plan_mode",
            "Plan mode is read-only. Put what to remember in the plan instead.",
        );
    }
    if deletes(name) {
        return refuse("delete_off", NO_DELETING);
    }
    let acts = COMPUTER_ACTS.contains(&name);
    if (acts || COMPUTER_READS.contains(&name)) && !facts.buddy {
        return refuse(
            "buddy_off",
            "Screen control is off for this message. The person turns it on when they send.",
        );
    }
    if facts.planning && (acts || PLAN_REFUSES.contains(&name)) {
        return refuse("plan_mode", PLAN_MODE);
    }
    if matches!(name, "browser.navigate" | "screen.open") {
        if let Some(refused) = private_address_refusal(facts, text(input, "url")) {
            return refused;
        }
    }
    Decision::Run
}

#[cfg(test)]
#[path = "tool_policy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tool_policy_files_tests.rs"]
mod files_tests;
