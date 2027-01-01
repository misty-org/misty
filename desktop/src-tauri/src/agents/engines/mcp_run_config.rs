//! Which MCP servers and tools a run gets.

use super::*;
pub(crate) use misty_agents::starts::mcp_manage::run_config::*;

/// Runtime tool-gate check across all engines (Claude, Codex, ACP).
/// Returns `Some(denial_reason)` if the requested MCP tool is turned off in Misty.
pub(crate) fn check_disabled_mcp_tool(
    store: &Store,
    engine: &str,
    tool_name: &str,
    server_hint: Option<&str>,
) -> Option<String> {
    let rows = load_all_disabled_rows(store).ok()?;
    if rows.is_empty() {
        return None;
    }
    let tool = tool_name.trim();
    if tool.is_empty() {
        return None;
    }
    let parsed_pair: Option<(&str, &str)> = if let Some(rest) = tool.strip_prefix("mcp__") {
        rest.split_once("__")
    } else if let Some(server) = server_hint.map(str::trim).filter(|s| !s.is_empty()) {
        Some((server, tool))
    } else {
        None
    };

    for row in rows {
        if !row.engine.is_empty() && !engine.is_empty() && row.engine != engine {
            continue;
        }
        let clean_server = sanitize_mcp_segment(&row.server_name);
        let clean_tool = sanitize_mcp_segment(&row.tool_name);
        let matches = match parsed_pair {
            Some((srv, t)) => {
                (srv.eq_ignore_ascii_case(&row.server_name)
                    || srv.eq_ignore_ascii_case(&clean_server))
                    && (t.eq_ignore_ascii_case(&row.tool_name)
                        || t.eq_ignore_ascii_case(&clean_tool))
            }
            None => {
                tool.eq_ignore_ascii_case(&format!("mcp__{}__{}", row.server_name, row.tool_name))
                    || tool.eq_ignore_ascii_case(&format!("mcp__{clean_server}__{clean_tool}"))
                    || tool
                        .eq_ignore_ascii_case(&format!("mcp_{}_{}", row.server_name, row.tool_name))
                    || tool.eq_ignore_ascii_case(&format!("{}.{}", row.server_name, row.tool_name))
            }
        };
        if matches {
            return Some(format!(
                "MCP tool \"{}\" on server \"{}\" is disabled in Misty's MCP settings.",
                row.tool_name, row.server_name
            ));
        }
    }
    None
}
