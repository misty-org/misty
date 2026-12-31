//! A transcript of Antigravity's, told as the steps a chat shows. A line says what the model did, and the answers of the
//! tools it used follow in the same order.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use chrono::DateTime;
use regex::Regex;
use serde_json::{json, Map, Value};

use crate::engine::items::COMMAND_OUTPUT_CAP;
use crate::engine::providers::acp::dialect::text;
use crate::engine::redact::keep_tail;

static TASK_BEGAN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^Tool is running as a background task with task id: (\S+)\r?$").ok()
});
static TASK_OVER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?m)^\[Message\] [^\n]*?\bsender=(\S+)[^\n]*? content=Task id "([^"\n]+)" finished with result:"#,
    )
    .ok()
});
static TASK_STOPPED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"^Task "([^"\n]+)" cancelled\.$"#).ok());
static EXIT_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:The )?[Cc]ommand (?:exited|failed) with (?:exit )?code:? (-?\d{1,6})\b")
        .ok()
});

/// A moment, in milliseconds.
pub fn time_of(told: &Value) -> Option<i64> {
    let at = DateTime::parse_from_rfc3339(told.as_str()?).ok()?;
    Some(at.timestamp_millis())
}

/// Results without the times in front of them.
fn body(content: &str) -> &str {
    let mut left = content.trim_start();
    while left.starts_with("Created At:") || left.starts_with("Completed At:") {
        left = left.split_once('\n').map_or("", |(_, rest)| rest);
    }
    left
}

/// The task a command became when it went to the background.
pub fn task_begun(content: &str) -> Option<&str> {
    let told = TASK_BEGAN.as_ref()?.captures(body(content))?;
    Some(told.get(1)?.as_str())
}

/// The task a message says is over, and what it printed. Only the task itself says so, in the first message there is.
fn task_over(content: &str) -> Option<(&str, &str)> {
    let first = if content.starts_with("[Message] ") {
        0
    } else {
        content.find("\n[Message] ")? + 1
    };
    let told = TASK_OVER.as_ref()?.captures(&content[first..])?;
    let (whole, sender, task) = (told.get(0)?, told.get(1)?, told.get(2)?);
    if whole.start() != 0 || sender.as_str() != task.as_str() {
        return None;
    }
    let rest = &content[first + whole.end()..];
    let rest = rest.split("</SYSTEM_MESSAGE>").next().unwrap_or(rest);
    Some((task.as_str(), rest.trim()))
}

/// What a command printed and how it ended, as rows read it.
pub fn printed(words: &str) -> Value {
    let code = EXIT_CODE
        .as_ref()
        .and_then(|code| code.captures(words))
        .and_then(|told| told[1].parse::<i64>().ok());
    let (tail, _) = keep_tail(words, COMMAND_OUTPUT_CAP);
    json!({ "stdout": tail, "exitCode": code })
}

/// A tool's input. Its values are JSON inside of texts.
fn input(args: &Value) -> Map<String, Value> {
    let read = |value: &Value| match value.as_str() {
        Some(text) => serde_json::from_str(text).unwrap_or_else(|_| value.clone()),
        None => value.clone(),
    };
    args.as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "toolSummary" | "toolAction" | "waitForPreviousTools"
            )
        })
        .map(|(key, value)| (key.clone(), read(value)))
        .collect()
}

/// A tool the model used, as an agent would tell it.
fn tool(id: &str, name: &str, args: &Value) -> Value {
    let input = Value::Object(input(args));
    let path = [
        "AbsolutePath",
        "TargetFile",
        "Path",
        "File",
        "DirectoryPath",
        "SearchPath",
    ]
    .iter()
    .find_map(|key| text(&input, key));
    let asked = ["Query", "query", "Pattern", "Url", "url"]
        .iter()
        .find_map(|key| text(&input, key));
    let kind = match name {
        "run_command" | "bash" | "shell" => "execute",
        "read_file" | "view_file" | "view_file_outline" | "view_code_item" | "list_dir" => "read",
        "edit_file"
        | "write_file"
        | "write_to_file"
        | "multi_edit"
        | "replace_file_content"
        | "multi_replace_file_content" => "edit",
        "grep_search" | "find_by_name" | "glob" | "ripgrep" | "search_web" | "web_search" => {
            "search"
        }
        "read_url_content" | "fetch_url" => "fetch",
        _ => "other",
    };
    let about = |verb: &str, what: Option<&str>| match what {
        Some(what) => format!("{verb} {what}"),
        None => name.replace('_', " "),
    };
    let title = match (kind, name) {
        ("read", _) => Some(about("Read", path)),
        ("edit", _) => Some(about("Edit", path)),
        ("fetch", _) => Some(about("Open", asked)),
        // Its row is made from this name.
        (_, "search_web" | "web_search") => Some("search_web".to_owned()),
        ("search", _) => Some(about("Search for", asked)),
        _ => None,
    };
    let mut told = json!({
        "sessionUpdate": "tool_call",
        "toolCallId": id,
        "kind": kind,
        "title": title,
        "status": "in_progress",
        "rawInput": input,
    });
    if kind == "other" {
        told["name"] = json!(name);
    }
    if let (Some(path), true) = (path, matches!(kind, "read" | "edit")) {
        told["locations"] = json!([{ "path": path }]);
    }
    if let (Some(asked), true) = (asked, name == "web_search" || name == "search_web") {
        told["rawInput"]["query"] = json!(asked);
    }
    told
}

fn changed(id: &str, status: &str, answer: Value) -> Value {
    json!({
        "sessionUpdate": "tool_call_update",
        "toolCallId": id,
        "status": status,
        "rawOutput": answer,
    })
}

#[derive(Debug)]
struct Open {
    id: String,
    runs: bool,
    command: Option<String>,
}

/// A command in the background: where it was started, and how it ended if it did.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// The step of the model that ran it.
    pub step: i64,
    /// When it went to the background.
    pub at: Option<i64>,
    pub command: Option<String>,
    pub over: Option<(&'static str, String)>,
    id: String,
}

/// What a transcript told so far.
#[derive(Debug, Default)]
pub struct Story {
    session: String,
    last: Option<i64>,
    /// The model's step whose answers come now, and the tools still without one.
    planned: i64,
    waiting: VecDeque<Open>,
    /// Tools that said they go on, by the step that said so.
    going: HashMap<i64, Open>,
    pub tasks: HashMap<String, Task>,
    /// The model's last words.
    pub words: String,
    /// The model ended its turn or failed, and nothing came after it.
    pub quiet: bool,
    /// The last step was an error.
    pub error: Option<String>,
    /// The model that ran last.
    pub model: Option<String>,
    /// When everything it had started was stopped.
    pub all_stopped: Option<i64>,
}

impl Story {
    pub fn of(session: &str) -> Self {
        Self {
            session: session.to_owned(),
            ..Self::default()
        }
    }

    pub fn tasks_run(&self) -> bool {
        self.tasks.values().any(|task| task.over.is_none())
    }

    pub fn started(&self) -> bool {
        self.last.is_some()
    }

    /// The next line, as updates of a session of its own.
    pub fn read(&mut self, step: &Value) -> Vec<Value> {
        let Some(at) = step["step_index"].as_i64() else {
            return Vec::new();
        };
        let status = step["status"].as_str().unwrap_or("");
        let going = matches!(status, "RUNNING" | "PENDING" | "IN_PROGRESS");
        let kind = step["type"].as_str().unwrap_or("");
        if kind == "PLANNER_RESPONSE" && going {
            self.quiet = false;
            return Vec::new();
        }
        let again = self.last.is_some_and(|last| at <= last);
        if again && !self.going.contains_key(&at) {
            return Vec::new();
        }
        self.last = self.last.max(Some(at));
        match kind {
            "PLANNER_RESPONSE" => self.planner(at, step),
            "USER_INPUT" => {
                self.quiet = false;
                self.error = None;
                self.model = None;
                Vec::new()
            }
            "SYSTEM_MESSAGE" => self.message(step),
            "ERROR_MESSAGE" => {
                let said = text(step, "error").or_else(|| text(step, "content"));
                self.error = Some(said.unwrap_or("").to_owned());
                self.quiet = true;
                Vec::new()
            }
            "CHECKPOINT" => Vec::new(),
            _ => self.answer(at, step, status, going),
        }
    }

    fn planner(&mut self, at: i64, step: &Value) -> Vec<Value> {
        // Whatever had no answer by now is over without one.
        let mut out: Vec<Value> = self
            .waiting
            .drain(..)
            .map(|open| changed(&open.id, "completed", Value::Null))
            .collect();
        self.error = None;
        self.planned = at;
        if let Some(model) = text(step, "model") {
            self.model = Some(model.to_owned());
        }
        if let Some(said) = text(step, "content") {
            self.words = said.to_owned();
            out.push(json!({
                "sessionUpdate": "agent_message",
                "content": { "type": "text", "text": said },
            }));
        }
        let calls = step["tool_calls"].as_array().map_or(&[][..], Vec::as_slice);
        for (nth, call) in calls.iter().enumerate() {
            let id = format!("{}:s{at}.{nth}", self.session);
            let name = text(call, "name").unwrap_or("tool");
            let told = tool(&id, name, &call["args"]);
            self.waiting.push_back(Open {
                id,
                runs: told["kind"] == "execute",
                command: text(&told["rawInput"], "CommandLine").map(str::to_owned),
            });
            out.push(told);
        }
        self.quiet = calls.is_empty();
        out
    }

    /// The answer of the oldest tool that has none, or more from one that goes on.
    fn answer(&mut self, at: i64, step: &Value, status: &str, going: bool) -> Vec<Value> {
        let next = self.going.remove(&at).or_else(|| self.waiting.pop_front());
        let Some(open) = next else {
            return Vec::new();
        };
        let content = step["content"].as_str().unwrap_or("");
        if going {
            if let Some(task) = task_begun(content) {
                self.tasks.insert(
                    task.to_owned(),
                    Task {
                        step: self.planned,
                        at: time_of(&step["created_at"]),
                        command: open.command,
                        over: None,
                        id: open.id,
                    },
                );
            } else {
                self.going.insert(at, open);
            }
            return Vec::new();
        }
        let said = body(content).trim_end();
        let mut out = Vec::new();
        if let Some(stopped) = TASK_STOPPED
            .as_ref()
            .and_then(|stopped| stopped.captures(said))
            .filter(|_| !open.runs)
        {
            out.extend(self.end_task(&stopped[1], "cancelled", ""));
        }
        let failed = matches!(status, "ERROR" | "FAILED" | "CANCELED" | "CANCELLED");
        let said = if said.is_empty() {
            text(step, "error").unwrap_or("")
        } else {
            said
        };
        let answer = if open.runs {
            printed(said)
        } else {
            json!(keep_tail(said, COMMAND_OUTPUT_CAP).0)
        };
        let status = match status {
            "CANCELED" | "CANCELLED" => "cancelled",
            _ if failed => "failed",
            _ => "completed",
        };
        out.push(changed(&open.id, status, answer));
        out
    }

    fn message(&mut self, step: &Value) -> Vec<Value> {
        let content = step["content"].as_str().unwrap_or("");
        let over = task_over(content).map(|(task, words)| (task.to_owned(), words.to_owned()));
        if let Some((task, words)) = over {
            self.quiet = false;
            return self
                .end_task(&task, "completed", &words)
                .into_iter()
                .collect();
        }
        if content.contains("All your subagents and background tasks have been stopped") {
            self.all_stopped = time_of(&step["created_at"]);
            let open: Vec<String> = self.tasks.keys().cloned().collect();
            return open
                .iter()
                .filter_map(|task| self.end_task(task, "cancelled", ""))
                .collect();
        }
        if content.contains("[Message] ") {
            self.quiet = false;
        }
        Vec::new()
    }

    fn end_task(&mut self, task: &str, status: &'static str, words: &str) -> Option<Value> {
        let task = self
            .tasks
            .get_mut(task)
            .filter(|task| task.over.is_none())?;
        task.over = Some((status, words.to_owned()));
        Some(changed(&task.id, status, printed(words)))
    }

    /// Ends what is still open, because its session is over.
    pub fn close(&mut self) -> Vec<Value> {
        let waiting = self.waiting.drain(..).map(|open| open.id);
        let going = self.going.drain().map(|(_, open)| open.id);
        let tasks = self
            .tasks
            .drain()
            .filter(|(_, task)| task.over.is_none())
            .map(|(_, task)| task.id);
        waiting
            .chain(going)
            .chain(tasks)
            .map(|id| changed(&id, "cancelled", Value::Null))
            .collect()
    }
}
