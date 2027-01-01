//! What Muse asks: whether it may do something, and questions for the person.

use serde_json::{json, Map, Value};

use crate::engine::approval_action::{ApprovalAction, ReviewChange};
use crate::engine::approvals::RequestKind;
use crate::engine::items::{Question, QuestionOption};
use crate::engine::providers::acp::client_policy;

use super::steps;
use super::wire;

/// The longest answer in the person's own words that Muse takes.
const LONGEST_ANSWER: usize = 500;

/// One thing Muse wants to do, in the shape the shared folder checks read.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub kind: RequestKind,
    pub tool: String,
    pub call: Value,
    pub rule: Option<String>,
    pub prompt: String,
    pub reason: Option<String>,
    pub action: Option<ApprovalAction>,
    /// Muse itself says that a person must look at this, or what it says doesn't fit together. No mode and no rule
    /// answers then.
    pub person_only: bool,
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

pub fn wanted(approval: &wire::Approval) -> Wanted {
    let subject = &approval.subject;
    let args = steps::args_of(&approval.raw_args);
    let about = subject["kind"].as_str().unwrap_or("");
    let access = subject["access"].as_str().unwrap_or("");
    let tool = approval
        .tool_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| if about.is_empty() { "tool" } else { about }.to_owned());
    let shell = about == "shell" || steps::is_shell(&tool);
    let told = text(&subject["command"]);
    let typed = steps::command_of(&args);
    let command = told.clone().or_else(|| typed.clone());
    let path = text(&subject["path"]);
    let kind = if shell {
        "execute"
    } else if about == "fileAccess" && path.is_some() {
        match access {
            "read" => "read",
            "write" | "edit" | "create" | "modify" => "edit",
            "delete" | "remove" => "delete",
            _ => "other",
        }
    } else {
        "other"
    };

    let mut input = match &args {
        Value::Object(fields) => fields.clone(),
        Value::Null => Map::new(),
        other => Map::from_iter([("input".to_owned(), other.clone())]),
    };
    if shell {
        input.insert("command".to_owned(), json!(command));
    }
    let locations: Vec<Value> = path.iter().map(|path| json!({ "path": path })).collect();
    let title = match (&command, &path) {
        (Some(command), _) if shell => command.clone(),
        (_, Some(path)) if kind != "other" => format!("{tool} {path}"),
        _ => tool.clone(),
    };
    let call = json!({
        "toolCallId": approval.item_id,
        "title": title,
        "kind": kind,
        "rawInput": input,
        "locations": locations,
    });

    // A command that isn't the one the tool was called with is shown with both, and only a person decides.
    let differs = shell
        && matches!((&told, &typed), (Some(told), Some(typed)) if told.trim() != typed.trim());
    let mut lines = vec![match (kind, &command, &path) {
        ("execute", Some(command), _) => format!("Run {command}"),
        ("execute", None, _) => "Run a command".to_owned(),
        ("read", _, Some(path)) => format!("Read {path}"),
        ("edit", _, Some(path)) => format!("Change {path}"),
        ("delete", _, Some(path)) => format!("Delete {path}"),
        _ => format!("Use {tool}"),
    }];
    if differs {
        lines.extend(typed.map(|typed| format!("Asked for as: {typed}")));
    }
    if matches!(kind, "execute" | "other") {
        lines.extend(path.as_ref().map(|path| match access {
            "" => format!("In {path}"),
            access => format!("Needs {access} access to {path}"),
        }));
    }
    lines.extend(text(&subject["host"]).map(|host| format!("Connects to {host}")));
    lines.extend(text(&subject["target"]).map(|target| format!("For {target}")));
    if approval.protected_write {
        lines.push("This changes a protected file.".to_owned());
    }

    let kind = client_policy::request_kind(&call);
    Wanted {
        rule: client_policy::rule_of(&call),
        action: action(
            kind,
            subject,
            &args,
            command.as_deref(),
            path.as_deref(),
            shell,
        )
        .filter(|_| !differs),
        prompt: lines.join("\n"),
        reason: text(&args["description"]),
        person_only: approval.protected_write || approval.judge_escalated || differs,
        kind,
        tool,
        call,
    }
}

/// What the person can look through before allowing it. `None` when Muse doesn't tell all of it.
fn action(
    kind: RequestKind,
    subject: &Value,
    args: &Value,
    command: Option<&str>,
    path: Option<&str>,
    shell: bool,
) -> Option<ApprovalAction> {
    let action = if shell {
        ApprovalAction::Command {
            command: command?.to_owned(),
            cwd: text(&subject["workspaceRoot"]),
        }
    } else {
        let path = path?.to_owned();
        let after = steps::after_of(args)?.to_owned();
        let change = match steps::before_of(args) {
            Some(before) => ReviewChange::Edit {
                path,
                before: before.to_owned(),
                after,
                replace_all: args["replace_all"] == true || args["replaceAll"] == true,
            },
            None => ReviewChange::Write { path, after },
        };
        ApprovalAction::FileChange {
            changes: vec![change],
        }
    };
    action.reviewable(kind).then_some(action)
}

/// Whether two parts of one request are about the very same thing, so that one answer counts for both.
pub fn same_thing(one: &wire::Approval, other: &wire::Approval) -> bool {
    let bare = |approval: &wire::Approval| {
        let mut subject = approval.subject.clone();
        if let Some(fields) = subject.as_object_mut() {
            fields.remove("stages");
        }
        subject
    };
    one.approval_id == other.approval_id
        && one.tool_name == other.tool_name
        && one.raw_args == other.raw_args
        && one.protected_write == other.protected_write
        && one.judge_escalated == other.judge_escalated
        && bare(one) == bare(other)
}

/// The choice that allows this one time only. Never one that Muse would keep as a rule of its own.
pub fn allow_choice(choices: &[wire::Choice]) -> Option<&str> {
    choices
        .iter()
        .find(|choice| {
            choice.decision == "approved" && matches!(choice.scope.as_str(), "once" | "")
        })
        .map(|choice| choice.choice_id.as_str())
}

/// The choice that refuses, without a rule that refuses it from now on.
pub fn refuse_choice(choices: &[wire::Choice]) -> Option<&str> {
    ["denied", "abort"]
        .iter()
        .find_map(|decision| {
            let alike = || choices.iter().filter(|choice| choice.decision == *decision);
            alike()
                .find(|choice| choice.scope == "once")
                .or_else(|| alike().next())
        })
        .map(|choice| choice.choice_id.as_str())
}

pub fn questions(asked: &wire::UserInput) -> Vec<Question> {
    asked
        .questions
        .iter()
        .enumerate()
        .map(|(index, one)| Question {
            id: one.id.clone(),
            header: Some(one.header.trim().to_owned())
                .filter(|header| !header.is_empty())
                .or_else(|| Some(format!("Q{}", index + 1))),
            question: one.question.trim().to_owned(),
            options: one
                .options
                .iter()
                .map(|option| QuestionOption {
                    id: None,
                    label: option.label.clone(),
                    description: option
                        .description
                        .clone()
                        .filter(|words| !words.trim().is_empty()),
                    preview: None,
                })
                .collect(),
            multiple: one.selection.mode == "multiple",
            free_text: true,
        })
        .collect()
}

/// The person's answers as Muse wants them. They come by the question's words or its ID.
pub fn answers(asked: &wire::UserInput, given: &Value) -> Result<Value, &'static str> {
    let given = given.as_object().ok_or("answers must be an object")?;
    let mut out = Vec::new();
    for one in &asked.questions {
        let said = given
            .get(one.question.trim())
            .or_else(|| given.get(&one.question))
            .or_else(|| given.get(&one.id))
            .unwrap_or(&Value::Null);
        let said: Vec<&str> = match said {
            Value::String(said) => vec![said],
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            Value::Null => Vec::new(),
            _ => return Err("unsupported answer"),
        };
        let offered = |said: &&str| one.options.iter().any(|option| option.label == *said);
        let chosen: Vec<&str> = said.iter().copied().filter(|said| offered(said)).collect();
        let own = said
            .iter()
            .copied()
            .filter(|said| !offered(said))
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_owned();
        if chosen.is_empty() && own.is_empty() {
            return Err("Muse needs an answer to every question");
        }
        if own.chars().count() > LONGEST_ANSWER {
            return Err("Muse takes at most 500 characters of your own words");
        }
        let multiple = one.selection.mode == "multiple";
        let least = one.selection.min_selections.unwrap_or(0);
        let most = one.selection.max_selections.unwrap_or(usize::MAX);
        if !chosen.is_empty()
            && ((!multiple && chosen.len() > 1) || chosen.len() < least || chosen.len() > most)
        {
            return Err("Muse needs another number of choices");
        }
        let mut answer = json!({ "questionId": one.id });
        if let Some(only) = chosen.first() {
            if multiple {
                answer["selectedLabels"] = json!(chosen);
            } else {
                answer["selectedLabel"] = json!(only);
            }
        }
        if !own.is_empty() {
            let field = if chosen.is_empty() {
                "freeText"
            } else {
                "note"
            };
            answer[field] = json!(own);
        }
        out.push(answer);
    }
    Ok(json!(out))
}
