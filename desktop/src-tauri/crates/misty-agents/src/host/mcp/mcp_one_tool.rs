//! Misty as one tool, for agents whose shell can't reach it. It takes what an agent with the command types in its shell,
//! and there is nothing else to call.

use std::borrow::Cow;
use std::sync::Arc;

use rmcp::model::{JsonObject, MetaObject, Tool, ToolAnnotations};
use serde_json::json;

pub(crate) const NAME: &str = "misty";

/// What holds the command. Agents' own shells call theirs `command`, and a call that has one is taken for a shell's.
pub(crate) const FIELD: &str = "run";

/// Some agents cut a longer description.
const ABOUT: &str = include_str!("one_tool.md");

pub(crate) fn definition(planning: bool) -> Tool {
    let input: JsonObject = json!({
        "type": "object",
        "properties": {
            FIELD: {
                "type": "string",
                "description": "What to type after `misty`, such as: open example.com"
            },
            "input": {
                "type": "string",
                "description": "Long text for a command that has - in its place"
            }
        },
        "required": [FIELD],
        "additionalProperties": false
    })
    .as_object()
    .cloned()
    .unwrap_or_default();
    let mut tool = Tool::new(NAME.to_owned(), Cow::Borrowed(ABOUT), Arc::new(input));
    tool.title = Some("Misty".to_owned());
    tool.annotations = Some(
        ToolAnnotations::with_title("Misty")
            .read_only(planning)
            .destructive(false)
            .idempotent(false)
            .open_world(true),
    );
    // Agents that keep tools behind a search of their own have this one at hand from the start.
    let mut meta = JsonObject::new();
    meta.insert("anthropic/alwaysLoad".to_owned(), json!(true));
    tool.meta = Some(MetaObject(meta));
    tool
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_description_is_short_enough_to_be_read_whole() {
        assert!(ABOUT.len() < 2000, "{}", ABOUT.len());
        assert!(ABOUT.contains("help"));
    }

    #[test]
    fn every_command_it_names_is_real() {
        for line in ABOUT.lines().filter_map(|line| line.strip_prefix("  ")) {
            let line = line.split("   ").next().unwrap_or(line);
            for words in crate::tools::command_line::split(line).unwrap() {
                assert!(
                    crate::tools::command_line::action_of(&words).is_ok(),
                    "{line}"
                );
            }
        }
    }
}
