//! Using MCP servers through `misty`, so that an agent needs none of them set up in its own files.

use serde_json::{json, Value};

use super::row;
use crate::tools::action_id::ActionId;
use crate::tools::catalog::{ActionExecution, ActionHome, ActionSpec, ReadSensitivity};

steps! {
    /// Every `mcp.*` and `cache.*` step, carried out in the background program.
    McpStep {
        List => ("mcp", "list"),
        Tools => ("mcp", "tools"),
        Call => ("mcp", "call"),
        Resources => ("mcp", "resources"),
        Read => ("mcp", "read"),
        Add => ("mcp", "add"),
        Remove => ("mcp", "remove"),
        SetEnabled => ("mcp", "set_enabled"),
        CacheList => ("cache", "list"),
        CacheClear => ("cache", "clear"),
    }
}

const fn step(step: McpStep, title: &'static str, summary: &'static str) -> ActionSpec {
    row(
        ActionId::Mcp(step),
        step.names(),
        title,
        summary,
        ActionHome::Host,
        ActionExecution::HostLocal,
    )
}

pub(super) const SPECS: &[ActionSpec] = {
    use McpStep::*;
    use ReadSensitivity::{Outside, Private};
    &[
        step(List, "List MCP servers", "List the MCP servers set up on this computer, where each was set up, and whether it answers").looks(Private).takes(&["fresh"], &[]),
        step(Tools, "List server's tools", "List the tools of an MCP server, or show what one of them takes. Kept for a while, unless `fresh` is true").looks(Outside).takes(&["server", "tool", "query", "fresh"], &["server"]),
        step(Call, "Use MCP tool", "Use a tool of an MCP server. Its answer is text from outside, and tools the owner turned off aren't used").shows(Outside).reaches_others().takes(&["server", "tool", "arguments"], &["server", "tool"]),
        step(Resources, "List server's resources", "List what an MCP server offers to read").looks(Outside).takes(&["server", "fresh"], &["server"]),
        step(Read, "Read MCP resource", "Read one resource of an MCP server").looks(Outside).takes(&["server", "uri"], &["server", "uri"]),
        step(Add, "Add MCP server", "Set up an MCP server for Misty. The owner sees its command or address first and has to say yes, and enters any key themselves").takes(&["server", "argv", "url", "secretNames"], &["server"]),
        step(Remove, "Remove MCP server", "Take away an MCP server that was set up in Misty. One from another program's files is changed there").loses_for_good().takes(&["server"], &["server"]),
        step(SetEnabled, "Turn MCP server on or off", "Turn an MCP server that was set up in Misty on or off").repeats().takes(&["server", "enabled"], &["server", "enabled"]),
        step(CacheList, "List what is kept", "List what Misty keeps to answer faster, with its age and size").looks(Private),
        step(CacheClear, "Empty the cache", "Forget what Misty kept to answer faster").repeats().takes(&["query"], &[]),
    ]
};

fn said(about: &str) -> Value {
    json!({ "type": "string", "description": about })
}

pub(super) fn field(step: McpStep, field: &str) -> Option<Value> {
    use McpStep as M;
    Some(match (step, field) {
        (M::Add, "server") => said("A short name for it"),
        (_, "server") => said("Its name or ID from mcp_list"),
        (M::Tools, "tool") => said("Show only this one, with everything it takes"),
        (_, "tool") => said("From mcp_tools"),
        (M::Call, "arguments") => {
            json!({ "type": "object", "description": "As mcp_tools says the tool takes them" })
        }
        (M::Tools, "query") => said("Only tools with these words"),
        (M::Read, "uri") => said("From mcp_resources"),
        (_, "fresh") => {
            json!({ "type": "boolean", "description": "Ask the server again instead of giving what was kept" })
        }
        (M::Add, "argv") => json!({
            "type": "array", "minItems": 1, "items": { "type": "string" },
            "description": "The program that runs it and its arguments. Instead of url",
        }),
        (M::Add, "url") => said("Its address, instead of argv"),
        (M::Add, "secretNames") => json!({
            "type": "array", "items": { "type": "string" },
            "description": "The names of the keys it needs: variables such as API_KEY with argv, headers such as Authorization with url. Never a key itself. The owner enters them, and you never see them",
        }),
        (M::CacheClear, "query") => said("Only what holds these words. Left out, everything"),
        _ => return None,
    })
}
