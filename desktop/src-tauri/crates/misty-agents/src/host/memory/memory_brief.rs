//! What a Bot's job, and a chat started from another device, begin with from the owner's memory. It is marked
//! reference data in the first message and never part of the instructions. An open-web research Bot starts without
//! it, and when it can't be loaded the job says so instead of carrying on without it.
//!
//! A Bot starts with what its Spaces share. What only its owner knows it looks up when it needs it, and from then on
//! what it does in a Space asks first. Were it handed all of that, every job would ask about everything, whatever its
//! owner allowed.

use crate::tools::{Page, ReadSource, RuleValue, TaintState};
use serde_json::{json, Value};

use crate::host::remote::realtime::Realtime;
use crate::host::runs::run_family::asked_spaces;

pub(crate) struct MemoryBrief {
    pub(crate) text: String,
    /// Where it came from, as `crate::engine::memory_brief::origin` says it.
    pub(crate) from: Value,
}

impl MemoryBrief {
    /// Whoever reads it has read where it came from.
    pub(crate) fn mark(&self, taint: &mut TaintState) {
        mark(&self.from, taint);
    }
}

fn memory(space_id: &str, name: &str, private: bool) -> ReadSource {
    ReadSource {
        space_id: space_id.to_owned(),
        name: name.to_owned(),
        page: Page::Memory,
        place: String::new(),
        private,
        share_outside: if space_id.is_empty() {
            RuleValue::Yes
        } else {
            RuleValue::Ask
        },
    }
}

pub(crate) fn mark(from: &Value, taint: &mut TaintState) {
    if !from.is_object() {
        return;
    }
    for space in from["spaces"].as_array().into_iter().flatten() {
        let text = |name: &str| space[name].as_str().unwrap_or_default();
        taint.read(memory(text("id"), text("name"), false));
    }
    if from["private"].as_bool() != Some(false) {
        taint.read(memory("", "", true));
    }
}

/// `spaces` are those of a Bot's card, where none named means every one. A chat of the owner's own has no card.
pub(crate) async fn fetch(
    realtime: &Realtime,
    session: &str,
    asked: &str,
    spaces: Option<&[String]>,
) -> Result<Option<MemoryBrief>, String> {
    let mut body = json!({ "session_id": session, "asked": asked });
    if let Some(spaces) = spaces {
        body["space_ids"] = asked_spaces(spaces);
        body["shared_only"] = json!(true);
    }
    let brief = realtime
        .call("/me/memory-brief", body)
        .await
        .map_err(|why| {
            format!("Could not load Misty memory for this run ({why}). Check your connection and try again.")
        })?;
    Ok(
        crate::engine::memory_brief::render(&brief).map(|text| MemoryBrief {
            text,
            from: crate::engine::memory_brief::origin(&brief),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brief_marks_only_what_it_was_made_of() {
        let marks = |brief: Value| {
            let mut taint = TaintState::default();
            mark(&crate::engine::memory_brief::origin(&brief), &mut taint);
            taint
        };
        let nothing = marks(json!({ "private": false, "spaces": [] }));
        assert_eq!(nothing, TaintState::default());
        let shared = marks(json!({ "private": false, "spaces": [{ "id": "s", "name": "Home" }] }));
        assert_eq!(shared.sources, [memory("s", "Home", false)]);
        assert!(!shared.is_private());
        assert!(marks(json!({ "private": true, "spaces": [] })).is_private());
        // An older server doesn't say, so it counts as private.
        assert!(marks(json!({})).is_private());
        // A chat that started without memory read none.
        let mut taint = TaintState::default();
        mark(&Value::Null, &mut taint);
        assert_eq!(taint, TaintState::default());
    }
}
