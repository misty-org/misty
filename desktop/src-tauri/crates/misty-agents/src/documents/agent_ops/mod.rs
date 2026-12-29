//! The words agents edit Library files with, carried out by the Office engines.
//!
//! An agent says what to do and where ("after this passage", "B3", "the title"), never where a caret stands. A step
//! that can't be done stops the whole call, and since every call works on its own copy of the file, nothing of it is
//! saved then. The engines' own form, `{action, payload}` and for slides `{type, …}`, still works.

mod docs;
mod docs_place;
mod fields;
mod sheets;
mod slides;

use serde_json::{json, Value};

pub(crate) use docs_place::markdown_marks_removed;
pub(crate) use slides::shapes_of;

use fields::{read_step, Step, Wrong};

/// What came of a call: whether the file changed, and what an agent needs for its next one.
#[derive(Default)]
pub(crate) struct Done {
    pub changed: bool,
    pub count: usize,
    /// What the steps made, such as the ID of a new shape. Only what is still called that in the saved file is here: a
    /// document's IDs and those of charts are other ones once it is read again.
    pub made: Vec<Value>,
}

impl Done {
    /// Adds what an engine said about one of its actions.
    fn add(&mut self, result: &Value) {
        if result["changed"].as_bool().unwrap_or(false) {
            self.changed = true;
            self.count += result["count"].as_u64().unwrap_or(1) as usize;
        }
    }

    pub fn data(&self) -> Value {
        let mut out = json!({ "changed": self.changed, "count": self.count });
        if !self.made.is_empty() {
            out["made"] = json!(self.made);
        }
        out
    }
}

/// Runs an action of an engine, as it calls them.
trait Engine {
    fn raw(&mut self, action: &str, payload: &Value, done: &mut Done) -> Result<(), String>;
    fn step(&mut self, op: &fields::Op, done: &mut Done) -> Result<(), Wrong>;
}

fn run(domain: &'static str, ops: &[Value], engine: &mut dyn Engine) -> Result<Done, String> {
    let mut done = Done::default();
    for (index, value) in ops.iter().enumerate() {
        let wrong = match read_step(domain, value) {
            Err(why) => why,
            Ok(Step::Raw { action, payload }) => match engine.raw(action, &payload, &mut done) {
                Ok(()) => continue,
                Err(why) => format!("`{action}`: {why}"),
            },
            Ok(Step::Op(op)) => {
                let result = engine
                    .step(&op, &mut done)
                    .and_then(|()| op.nothing_left_out());
                match result {
                    Ok(()) => continue,
                    Err(Wrong::Shape(why)) => {
                        format!("`{}`: {why} It takes: {}.", op.name(), op.takes())
                    }
                    Err(Wrong::Failed(why)) => format!("`{}`: {why}", op.name()),
                }
            }
        };
        let rest = if ops.len() > 1 {
            " None of the steps was saved."
        } else {
            ""
        };
        return Err(format!("ops[{index}] {wrong}{rest}"));
    }
    Ok(done)
}

/// Steps for the document in `bytes`, and the changed file if there is one.
pub(crate) fn edit_docs(
    bytes: &[u8],
    author: Option<&str>,
    ops: &[Value],
) -> Result<(Done, Option<Vec<u8>>), String> {
    let mut editor = docs::Editor::open(bytes, author)?;
    let done = run("docs", ops, &mut editor)?;
    let file = done.changed.then(|| editor.file()).transpose()?;
    Ok((done, file))
}

/// Whether every step is in the engine's own form.
pub(crate) fn all_raw(domain: &'static str, ops: &[Value]) -> bool {
    ops.iter()
        .all(|value| matches!(read_step(domain, value), Ok(Step::Raw { .. })))
}

/// The Docs engine's own actions, on the document open as `session`.
struct Actions<'a>(&'a str);

impl Engine for Actions<'_> {
    fn raw(&mut self, action: &str, payload: &Value, done: &mut Done) -> Result<(), String> {
        let session = self.0.to_owned();
        let result = misty_office::docs::action(session, action.to_owned(), Some(payload.clone()))?;
        done.add(&result);
        Ok(())
    }

    fn step(&mut self, _: &fields::Op, _: &mut Done) -> Result<(), Wrong> {
        Err(Wrong::Failed(
            "it can't be in one call with `action` steps.".to_owned(),
        ))
    }
}

pub(crate) fn run_docs_actions(session: &str, ops: &[Value]) -> Result<Done, String> {
    run("docs", ops, &mut Actions(session))
}

/// Steps for the spreadsheet open as `session`.
pub(crate) fn edit_sheets(session: &str, ops: &[Value]) -> Result<Done, String> {
    run("sheets", ops, &mut sheets::Editor::new(session))
}

/// Steps for the presentation open as `session`, and the changed file if there is one.
pub(crate) fn edit_slides(session: &str, ops: &[Value]) -> Result<(Done, Option<Vec<u8>>), String> {
    let mut editor = slides::Editor::new(session);
    let mut done = run("slides", ops, &mut editor)?;
    let file = done.changed.then(|| editor.finish(&mut done)).transpose()?;
    Ok((done, file))
}

#[cfg(test)]
mod tests;
