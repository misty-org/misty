//! The list of steps Claude keeps while it works. Live turns and imported sessions read it here, so both show the same.
//! `TodoWrite` writes the whole list at once. Newer versions add and change one step at a time, and Claude's desktop
//! app has a list of its own.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::engine::items::{TodoStatus, TodoStep};

const DESKTOP_PLAN: &str = "mcp__ccd_turn__update_plan";
const DESKTOP_END: &str = "mcp__ccd_turn__wrap_up";
/// Far more steps than anybody keeps.
const MOST_SAVED: usize = 500;

/// Whether this call changes the list and says how only once it is done.
pub fn changes_steps(tool: &str) -> bool {
    matches!(
        tool,
        "TaskCreate" | "TaskUpdate" | "TaskList" | DESKTOP_PLAN | DESKTOP_END
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Steps {
    steps: Vec<TodoStep>,
    /// What Claude said over the list.
    head: Option<String>,
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn status_of(value: &Value) -> Option<TodoStatus> {
    match value.as_str()? {
        "pending" => Some(TodoStatus::Pending),
        "in_progress" => Some(TodoStatus::Running),
        "completed" => Some(TodoStatus::Completed),
        _ => None,
    }
}

fn step(id: String, text: String, status: TodoStatus) -> TodoStep {
    TodoStep {
        id,
        text,
        status,
        note: None,
        depth: 0,
    }
}

/// The list a `TodoWrite` call writes.
pub fn whole_list(input: &Value) -> Vec<TodoStep> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, todo)| {
            Some(step(
                todo["id"]
                    .as_str()
                    .map_or_else(|| at.to_string(), str::to_owned),
                text_of(todo, "content")?,
                status_of(&todo["status"]).unwrap_or(TodoStatus::Pending),
            ))
        })
        .collect()
}

fn task_id(id: &str) -> String {
    format!("task-{id}")
}

/// A helper's result is only the words "Task #3 created successfully: Fix the login".
fn created_in_words(result: &Value) -> Option<(String, String)> {
    let (id, subject) = result
        .as_str()?
        .strip_prefix("Task #")?
        .split_once(" created successfully: ")?;
    let subject = subject.trim();
    (!id.is_empty() && !id.contains(char::is_whitespace) && !subject.is_empty())
        .then(|| (id.to_owned(), subject.to_owned()))
}

impl Steps {
    pub fn list(&self) -> &[TodoStep] {
        &self.steps
    }

    pub fn head(&self) -> Option<&str> {
        self.head.as_deref()
    }

    /// Takes over the steps Claude Code saved for a session that goes on.
    pub fn saved_in(folder: &Path) -> Self {
        #[derive(Deserialize)]
        struct Saved {
            id: String,
            subject: String,
            status: String,
            #[serde(default)]
            metadata: Value,
        }
        let Ok(files) = std::fs::read_dir(folder) else {
            return Self::default();
        };
        let mut numbered: Vec<_> = files
            .filter_map(Result::ok)
            .map(|file| file.path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "json"))
            .filter_map(|path| Some((path.file_stem()?.to_str()?.parse::<u64>().ok()?, path)))
            .collect();
        numbered.sort_unstable_by_key(|(number, _)| *number);
        let steps = numbered
            .into_iter()
            .take(MOST_SAVED)
            .filter_map(|(_, path)| {
                serde_json::from_slice::<Saved>(&std::fs::read(path).ok()?).ok()
            })
            .filter(|saved| {
                matches!(
                    saved.metadata["_internal"],
                    Value::Null | Value::Bool(false)
                )
            })
            .filter_map(|saved| {
                let subject = saved.subject.trim();
                let status = status_of(&Value::from(saved.status))?;
                (!subject.is_empty())
                    .then(|| step(task_id(saved.id.trim()), subject.to_owned(), status))
            })
            .collect();
        Self { steps, head: None }
    }

    /// Applies a call that worked. `result` is what Claude Code noted about it, or its words. True when the list changed
    /// or was told again.
    pub fn apply(&mut self, tool: &str, input: &Value, result: &Value) -> bool {
        match tool {
            "TaskCreate" => self.created(input, result),
            "TaskUpdate" => self.updated(input, result),
            "TaskList" => self.listed(result),
            DESKTOP_PLAN => self.planned(input),
            DESKTOP_END => self.checked_off(),
            _ => false,
        }
    }

    fn created(&mut self, input: &Value, result: &Value) -> bool {
        let said = created_in_words(result);
        let task = &result["task"];
        let id = text_of(task, "id").or_else(|| said.as_ref().map(|(id, _)| id.clone()));
        let text = text_of(task, "subject")
            .or_else(|| said.map(|(_, subject)| subject))
            .or_else(|| text_of(input, "subject"));
        let (Some(id), Some(text)) = (id, text) else {
            return false;
        };
        let id = task_id(&id);
        // The two kinds of list don't mix.
        self.steps.retain(|step| step.id.starts_with("task-"));
        self.head = None;
        match self.steps.iter_mut().find(|step| step.id == id) {
            Some(known) => *known = step(id, text, TodoStatus::Pending),
            None => self.steps.push(step(id, text, TodoStatus::Pending)),
        }
        true
    }

    fn updated(&mut self, input: &Value, result: &Value) -> bool {
        let refused = result["success"] == false
            || result
                .as_str()
                .is_some_and(|words| !words.starts_with("Updated task #"));
        if refused {
            return false;
        }
        let Some(id) = text_of(input, "taskId").or_else(|| text_of(result, "taskId")) else {
            return false;
        };
        let id = task_id(&id);
        let Some(at) = self.steps.iter().position(|step| step.id == id) else {
            return false;
        };
        if input["status"] == "deleted" {
            self.steps.remove(at);
            return true;
        }
        let before = self.steps[at].clone();
        if let Some(text) = text_of(input, "subject") {
            self.steps[at].text = text;
        }
        if let Some(status) = status_of(&input["status"]) {
            self.steps[at].status = status;
        }
        self.steps[at] != before
    }

    fn listed(&mut self, result: &Value) -> bool {
        let Some(tasks) = result["tasks"].as_array() else {
            return false;
        };
        let steps: Vec<TodoStep> = tasks
            .iter()
            .filter_map(|task| {
                Some(step(
                    task_id(&text_of(task, "id")?),
                    text_of(task, "subject")?,
                    status_of(&task["status"])?,
                ))
            })
            .collect();
        if steps.is_empty() && self.steps.is_empty() {
            return false;
        }
        self.steps = steps;
        self.head = None;
        true
    }

    /// The desktop app's list: written whole at first, then moved on by one, or by the steps' places.
    fn planned(&mut self, input: &Value) -> bool {
        if let Some(items) = input["items"].as_array() {
            self.steps = items
                .iter()
                .enumerate()
                .filter_map(|(at, item)| {
                    Some(step(
                        format!("step-{}", at + 1),
                        text_of(item, "content")?,
                        status_of(&item["status"]).unwrap_or(TodoStatus::Pending),
                    ))
                })
                .collect();
            self.head = text_of(input, "intro").or_else(|| text_of(input, "intent"));
            return true;
        }
        let place = |value: &Value| {
            value
                .as_u64()
                .and_then(|place| usize::try_from(place).ok())
                .map(|place| format!("step-{place}"))
        };
        let before = self.steps.clone();
        for id in input["done"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(place)
        {
            self.set(&id, TodoStatus::Completed);
        }
        if let Some(id) = place(&input["start"]) {
            self.set(&id, TodoStatus::Running);
        }
        if input["advance"] == true {
            for step in &mut self.steps {
                if step.status == TodoStatus::Running {
                    step.status = TodoStatus::Completed;
                }
            }
            if let Some(next) = self
                .steps
                .iter_mut()
                .find(|step| step.status == TodoStatus::Pending)
            {
                next.status = TodoStatus::Running;
            }
        }
        self.steps != before
    }

    fn set(&mut self, id: &str, status: TodoStatus) {
        if let Some(step) = self.steps.iter_mut().find(|step| step.id == id) {
            step.status = status;
        }
    }

    /// Ending a turn there checks its whole list off.
    fn checked_off(&mut self) -> bool {
        let mut changed = false;
        for step in &mut self.steps {
            if step.id.starts_with("step-") && step.status != TodoStatus::Completed {
                step.status = TodoStatus::Completed;
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
