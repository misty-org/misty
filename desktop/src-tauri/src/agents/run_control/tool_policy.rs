use serde_json::Value;

use super::run_taint::{url_asks, Taint};
use crate::engines::modes::ModeKind;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RunFacts {
    pub(crate) run_id: String,
    pub(crate) account: String,
    pub(crate) agent_id: String,
    pub(crate) task_id: String,
    pub(crate) mode_id: String,
    pub(crate) accepts_edits: bool,
    pub(crate) bypass: bool,
    pub(crate) planning: bool,
    pub(crate) person_prompt: String,
    pub(crate) parent_run_id: String,
    pub(crate) nested_worker_max_depth: Option<usize>,
    pub(crate) engine: bool,
    pub(crate) buddy: bool,
    pub(crate) conversation_id: String,
    pub(crate) is_bot: bool,
}

impl RunFacts {
    pub(crate) fn of_request(run_id: &str, body: &Value) -> Self {
        let text = |name: &str| {
            body.get(name)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let delegated = !text("delegated_from").is_empty() || !text("parent_run_id").is_empty();
        let mode = super::engine_modes::of_request(body);
        let kind = mode.map(|mode| mode.kind);
        let is_bot = body["is_bot"].as_bool() == Some(true)
            || body["caller"].as_str() == Some("bot")
            || body["bot_id"]
                .as_str()
                .is_some_and(|id| !id.trim().is_empty())
            || matches!(
                body["trigger"].as_str(),
                Some("bot" | "bot_schedule" | "automation")
            );
        Self {
            run_id: run_id.to_owned(),
            account: text("account"),
            agent_id: text("agent_id"),
            task_id: text("task_id"),
            mode_id: mode.map(|mode| mode.id.to_owned()).unwrap_or_default(),
            accepts_edits: matches!(kind, Some(ModeKind::Edits | ModeKind::NoAsking)),
            bypass: kind == Some(ModeKind::NoAsking),
            planning: kind == Some(ModeKind::Plans),
            person_prompt: if delegated {
                String::new()
            } else {
                text("prompt")
            },
            parent_run_id: text("parent_run_id"),
            // Set by the local desktop when launching the CLI, never by a tool argument.
            nested_worker_max_depth: body["engine"]["nested_worker_max_depth"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n > 0),
            conversation_id: text("conversation_id"),
            engine: body["engine"]["id"]
                .as_str()
                .is_some_and(|id| !id.is_empty()),
            buddy: body["buddy"].as_bool() == Some(true),
            is_bot,
        }
    }

    pub(crate) fn mode_kind(&self) -> ModeKind {
        if self.planning {
            ModeKind::Plans
        } else if self.bypass {
            ModeKind::NoAsking
        } else if self.accepts_edits {
            ModeKind::Edits
        } else {
            ModeKind::Asks
        }
    }
}

const EDIT_TOOLS: &[&str] = &[
    "file.create",
    "file.promote_attachment",
    "file.update",
    "file.upload",
    "media.fetch",
];

const ASK_MODE_STOPS: &[&str] = &[
    "agent.configure",
    "browser.act",
    "browser.fill_form",
    "browser.navigate",
    "browser.run",
    "browser.skill",
    "browser.steps",
    "browser.upload",
    "file.create",
    "file.promote_attachment",
    "file.update",
    "file.upload",
    "files.copy",
    "files.create_folder",
    "files.delete",
    "files.extract",
    "files.move",
    "files.rename",
    "files.restore",
    "files.tag",
    "files.trash",
    "files.write",
    "files.zip",
    "folder.send",
    "item.delete",
    "item.rename",
    "media.fetch",
    "message.send",
    "shell.run",
    "space.manage",
    "task.comment",
    "thread.create",
    "thread.post",
];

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
    "files.extract",
    "files.move",
    "files.rename",
    "files.restore",
    "files.tag",
    "files.trash",
    "files.write",
    "files.zip",
    "folder.send",
    "media.fetch",
    "screen.open",
    "shell.run",
    "task.add_link",
    "task.comment",
    "task.create",
    "task.duplicate",
    "task.move",
    "task.relate",
    "task.time",
    "task.update",
];

const DELETE_WORDS: &[&str] = &[
    "delete", "remove", "purge", "unlink", "rm", "rmdir", "erase", "destroy", "wipe", "shred",
];

const DELETES_NO_FILE: &[&str] = &["item.delete"];

const MEMORY_READS: &[&str] = &["artifacts.list", "artifacts.read"];

const MEMORY_WRITES: &[&str] = &["artifacts.save", "artifacts.open"];

pub(crate) fn deletes(name: &str) -> bool {
    !name.starts_with("app.")
        && !DELETES_NO_FILE.contains(&name)
        && name.split(['.', '_', '-']).any(|word| {
            DELETE_WORDS
                .iter()
                .any(|delete| word.eq_ignore_ascii_case(delete))
        })
}

fn delete_decision(_facts: &RunFacts, _name: &str) -> Decision {
    Decision::Refuse {
        code: "delete_off",
        message: "Agents never permanently delete files. Move what should go with the files trash \
tool: files go to the system Trash, where the person looks them over and deletes them themselves. \
Nothing was deleted."
            .to_owned(),
    }
}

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

pub(crate) const URL_TOOLS: &[&str] = &["browser.navigate", "screen.open", "web.fetch"];

fn consequential_goal(goal: &str) -> bool {
    static WORDS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    WORDS
        .get_or_init(|| {
            regex::Regex::new(r"(?i)\b(buy|purchas|pay (for|the|now|with|it)|payment|checkout|check out|order|book(ing)?|reserve|send|e-?mail|message|post|publish|tweet|share|invite|delete|remove|cancel|unsubscribe|subscribe|sign ?up|register|apply for|transfer|donate|submit (an? )?(application|order|payment|form))")
                .expect("a fixed pattern")
        })
        .is_match(goal)
}

pub(crate) fn kind_of(description: &str) -> &'static str {
    static KINDS: std::sync::OnceLock<[(regex::Regex, &'static str); 3]> =
        std::sync::OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        [
            (regex::Regex::new(r"(?i)\b(pay|buy|purchase|order|checkout|check out|donate|transfer|subscribe)\b").expect("a fixed pattern"), "payment"),
            (regex::Regex::new(r"(?i)\b(delete|remove|erase|discard|trash|cancel)\b").expect("a fixed pattern"), "delete"),
            (regex::Regex::new(r"(?i)\b(publish|post|tweet|share|make public)\b").expect("a fixed pattern"), "publish"),
        ]
    });
    kinds
        .iter()
        .find(|(words, _)| words.is_match(description))
        .map_or("send", |(_, kind)| kind)
}

#[derive(Debug, PartialEq)]
pub(crate) enum Decision {
    Run,
    Ask { kind: &'static str, why: String },
    Refuse { code: &'static str, message: String },
}

fn ask(why: &str) -> Decision {
    Decision::Ask {
        kind: "action",
        why: why.to_owned(),
    }
}

fn text<'a>(input: &'a Value, name: &str) -> &'a str {
    input.get(name).and_then(Value::as_str).unwrap_or("")
}

/// Says which other computer a files tool would change, since its paths alone don't show it.
fn other_computers(input: &Value) -> String {
    let (from, to) = (
        text(input, "computer").trim(),
        text(input, "to_computer").trim(),
    );
    let named = |name| match name {
        "this" => "this computer",
        name => name,
    };
    let (from, to) = (named(from), named(to));
    match (from, to) {
        ("" | "this computer", "") => String::new(),
        (from, "") => format!("This is on {from}, not on this computer."),
        ("", to) => format!("This goes from this computer to {to}."),
        (from, to) => format!("This goes from {from} to {to}."),
    }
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
    let mut input = input.clone();
    if let Some(fields) = input.as_object_mut() {
        // Only the gate may say that the person agreed to lose unsaved work.
        fields.remove(crate::engines::native_domains::UNSAVED_IN);
    }
    input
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

pub(crate) fn orchestration_offered(facts: &RunFacts, action: &str) -> bool {
    let Some(schema) = crate::engines::domain_router::orchestration_schema(action) else {
        return false;
    };
    (facts.parent_run_id.is_empty() || schema["worker"] == true)
        && (!facts.planning || schema["read"] == true)
}

pub(crate) fn decide(facts: &RunFacts, taint: &Taint, name: &str, input: &Value) -> Decision {
    if name == "agent.orchestration" {
        let action = crate::engines::domain_router::action_of(input);
        if !orchestration_offered(facts, action) {
            return Decision::Refuse {
                code: "orchestration_not_allowed",
                message: "This coordination action is unavailable in this run.".into(),
            };
        }
        return match action {
            "send" if input["followUp"] == true => {
                if !orchestration_offered(facts, "worker-start") {
                    return Decision::Refuse {
                        code: "orchestration_not_allowed",
                        message: "Only a coordinator with delegation can request a follow-up."
                            .into(),
                    };
                }
                match decide(facts, taint, "agent.delegate", input) {
                    Decision::Run => ask("Send a follow-up? A finished worker will start a new local session with its earlier answer."),
                    decision => decision,
                }
            }
            "worker-stop" => ask("Stop this run's delegated worker?"),
            "worker-abandon" => {
                ask("Abandon this assignment? Its local worker may continue running.")
            }
            "reset" => ask("Clear the selected local coordination records from this run?"),
            "dispatch" | "worker-start"
                if input.get("repo").is_some() || input.get("baseBranch").is_some() =>
            {
                let Ok(Some(target)) = super::worker_target::Selection::requested(input) else {
                    return Decision::Refuse {
                        code: "invalid_worktree",
                        message: super::worker_target::INVALID.into(),
                    };
                };
                if input["browser"] == true {
                    return Decision::Refuse {
                        code: "invalid_worktree",
                        message: "Disable the browser for a detached checkout.".into(),
                    };
                }
                match decide(facts, taint, "agent.delegate", input) {
                    denied @ Decision::Refuse { .. } => denied,
                    _ => ask(&target.prompt()),
                }
            }
            "dispatch" | "worker-start" if input.get("worktree").is_some() => {
                if !matches!(
                    input["worktree"].as_str(),
                    Some("new-child" | "new-top-level")
                ) || input["browser"] == true
                {
                    return Decision::Refuse {
                        code: "invalid_worktree",
                        message: "Use new-child or new-top-level with browser disabled for a detached checkout.".into(),
                    };
                }
                match decide(facts, taint, "agent.delegate", input) {
                    denied @ Decision::Refuse { .. } => denied,
                    _ if input["worktree"] == "new-top-level" => ask("Start a supervised worker in a top-level worktree? It starts at the parent repository's base commit and stays on this computer."),
                    _ => ask("Start a supervised worker in a separate local checkout? It starts at the parent repository's base commit and leaves a worktree on this computer."),
                }
            }
            "dispatch" | "worker-start" => decide(facts, taint, "agent.delegate", input),
            _ => Decision::Run,
        };
    }
    if name == "agent.delegate" && !facts.parent_run_id.is_empty() {
        // Only a direct scoped delegation, never the coordinator's wider
        // dispatch or lifecycle powers. Even auto mode requires a decision.
        if facts.planning
            || !facts.engine
            || facts.buddy
            || input["browser"] != false
            || !input["tasks"].as_array().is_some_and(|tasks| {
                (1..=3).contains(&tasks.len())
                    && tasks
                        .iter()
                        .all(|t| t.is_object() && t.get("worktree").is_none())
            })
        {
            return Decision::Refuse {
                code: "nested_worker_not_allowed",
                message: "Nested workers require local acting mode and browser false without a new checkout.".into(),
            };
        }
        return ask("Allow this worker to start local helpers for the listed tasks?");
    }
    if name == "agent.stop" {
        if facts.planning || !facts.parent_run_id.is_empty() {
            return Decision::Refuse {
                code: "stop_not_allowed",
                message: "Only an acting parent may stop its own delegated task.".into(),
            };
        }
        return ask("Stop this run's delegated task?");
    }
    if let Some(domain) = name.strip_prefix("app.misty.") {
        use crate::engines::domain_router::{
            action_of, action_safety_for_input, is_known_action, ActionSafety,
        };
        let action = action_of(input);
        if !is_known_action(domain, action) {
            return Decision::Refuse {
                code: "unknown_action",
                message: format!("Unknown action '{domain}.{action}' is refused by Misty."),
            };
        }
        if let Some(spec) = misty_tools::lookup(domain, action) {
            // Hardcoded un-bypassable Fixed Limits checked BEFORE every mode.
            match spec.fixed_limit {
                misty_tools::FixedLimit::Never => {
                    return Decision::Refuse {
                        code: "disallowed_action",
                        message: format!(
                            "{} is permanently disallowed by Misty.",
                            spec.full_name()
                        ),
                    };
                }
                misty_tools::FixedLimit::NeverForBots if facts.is_bot => {
                    return Decision::Refuse {
                        code: "bot_disallowed",
                        message: format!(
                            "{} is disallowed for Bots in every mode.",
                            spec.full_name()
                        ),
                    };
                }
                _ => {}
            }
            if domain == "app" && action == "navigate" {
                if let Some(page) = input.get("page").and_then(Value::as_str) {
                    if !misty_tools::valid_desktop_pages().contains(&page) {
                        return Decision::Refuse {
                            code: "invalid_page",
                            message: format!("Unknown desktop page '{page}'."),
                        };
                    }
                }
            }
            if domain == "app" && action == "settings_update" {
                if let Some(key) = input.get("key").and_then(Value::as_str) {
                    if !misty_tools::writable_setting_allowlist().contains(&key) {
                        return Decision::Refuse {
                            code: "protected_setting",
                            message: format!("Setting '{key}' cannot be modified by agents."),
                        };
                    }
                }
            }
            if domain == "worktree"
                && action == "remove"
                && facts.is_bot
                && input.get("force").and_then(Value::as_bool) == Some(true)
            {
                return Decision::Refuse {
                    code: "bot_disallowed",
                    message: "Bots cannot force-remove git worktrees.".to_owned(),
                };
            }
            if domain == "forge" && action == "branch_push" && facts.is_bot {
                let branch = input
                    .get("branch")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if misty_tools::is_protected_default_branch(branch) {
                    return Decision::Refuse {
                        code: "bot_disallowed",
                        message: format!("Bots can never push to protected branch '{branch}'."),
                    };
                }
            }
            if spec.fixed_limit == misty_tools::FixedLimit::AlwaysAsk {
                if facts.planning {
                    return Decision::Refuse {
                        code: "plan_mode",
                        message:
                            "Plan mode is read-only. Put this action in the plan as a step instead."
                                .to_owned(),
                    };
                }
                return ask(&format!(
                    "{} always requires your approval, even in bypass mode.",
                    spec.full_name()
                ));
            }
            if taint.private_read
                && matches!(
                    spec.audience,
                    misty_tools::ResultAudience::SpaceMembers
                        | misty_tools::ResultAudience::External
                )
                && spec.effective_safety(input) != misty_tools::ActionSafety::Read
            {
                if facts.planning {
                    return Decision::Refuse {
                        code: "plan_mode",
                        message:
                            "Plan mode is read-only. Put this action in the plan as a step instead."
                                .to_owned(),
                    };
                }
                return ask(
                    "This run read private information and wants to share content with others.",
                );
            }
            if domain == "browser" && action == "search" && taint.private_read {
                return ask(
                    "This run read private data; sending a web search requires your approval.",
                );
            }
        }
        match action_safety_for_input(domain, action, input) {
            ActionSafety::Read => return Decision::Run,
            ActionSafety::Write => {
                if facts.planning {
                    return Decision::Refuse {
                        code: "plan_mode",
                        message:
                            "Plan mode is read-only. Put this action in the plan as a step instead."
                                .to_owned(),
                    };
                }
                return if facts.accepts_edits {
                    Decision::Run
                } else {
                    ask(&format!("Allow {domain}.{action}?"))
                };
            }
            ActionSafety::Admin => {
                if facts.planning {
                    return Decision::Refuse {
                        code: "plan_mode",
                        message:
                            "Plan mode is read-only. Put this action in the plan as a step instead."
                                .to_owned(),
                    };
                }
                return if facts.bypass {
                    Decision::Run
                } else {
                    ask(&format!("Allow {domain}.{action}?"))
                };
            }
            ActionSafety::Destructive => {
                if facts.planning {
                    return Decision::Refuse {
                        code: "plan_mode",
                        message:
                            "Plan mode is read-only. Put this action in the plan as a step instead."
                                .to_owned(),
                    };
                }
                return Decision::Ask {
                    kind: "delete",
                    why: format!("Confirm destructive action {domain}.{action}."),
                };
            }
        }
    }
    if MEMORY_READS.contains(&name) {
        return Decision::Run;
    }
    if MEMORY_WRITES.contains(&name) {
        return if facts.planning {
            Decision::Refuse {
                code: "plan_mode",
                message: "Plan mode is read-only. Put what to remember in the plan instead."
                    .to_owned(),
            }
        } else {
            Decision::Run
        };
    }
    if deletes(name) {
        return delete_decision(facts, name);
    }
    let computer = COMPUTER_ACTS.contains(&name) || COMPUTER_READS.contains(&name);
    if computer && !facts.buddy {
        return Decision::Refuse {
            code: "buddy_off",
            message:
                "Screen control is off for this message. The person turns it on when they send."
                    .to_owned(),
        };
    }
    if facts.planning && COMPUTER_ACTS.contains(&name) {
        return Decision::Refuse {
            code: "plan_mode",
            message: "Plan mode is read-only. Put this action in the plan as a step instead."
                .to_owned(),
        };
    }
    if COMPUTER_ACTS.contains(&name) {
        return if facts.bypass {
            Decision::Run
        } else {
            ask("This acts on your screen with Misty's cursor.")
        };
    }
    if facts.planning && PLAN_REFUSES.contains(&name) {
        return Decision::Refuse {
            code: "plan_mode",
            message: "Plan mode is read-only. Put this action in the plan as a step instead."
                .to_owned(),
        };
    }
    let url = text(input, "url");
    if URL_TOOLS.contains(&name) && !url.is_empty() {
        if name != "web.fetch" {
            if let Some(refused) = private_address_refusal(facts, url) {
                return refused;
            }
        }
        if let Some(why) = url_asks(url, taint) {
            return Decision::Ask {
                kind: "action",
                why,
            };
        }
    }
    if name == "browser.run" {
        for found in super::run_taint::urls_in_code(text(input, "code")) {
            if let Some(why) = url_asks(&found, taint) {
                return Decision::Ask {
                    kind: "action",
                    why,
                };
            }
        }
    }
    if name == "agent.configure" && !text(input, "instructions").trim().is_empty() {
        return ask("These instructions go into the agent's every run.");
    }
    if name == "browser.act"
        && input["allowConsequential"] == true
        && consequential_goal(text(input, "goal"))
    {
        return Decision::Ask {
            kind: kind_of(text(input, "goal")),
            why: String::new(),
        };
    }
    if name.starts_with("files.") && ASK_MODE_STOPS.contains(&name) && !facts.bypass {
        return ask(&other_computers(input));
    }
    if facts.bypass {
        return Decision::Run;
    }
    let opens_page = name == "browser.navigate" || name == "screen.open";
    if (facts.accepts_edits && (EDIT_TOOLS.contains(&name) || opens_page))
        || (facts.engine && opens_page)
    {
        return Decision::Run;
    }
    if ASK_MODE_STOPS.contains(&name) || (name == "screen.open" && !url.is_empty()) {
        return ask("");
    }
    Decision::Run
}

#[cfg(test)]
#[path = "tool_policy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tool_policy_files_tests.rs"]
mod files_tests;
