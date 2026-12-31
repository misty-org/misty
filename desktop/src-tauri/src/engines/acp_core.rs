//! What the engines on the Agent Client Protocol need beyond what `ticket_start` makes for all.

use std::ffi::OsString;
use std::path::PathBuf;

use misty_agents::engine::providers::acp::client_policy;
use misty_agents::engine::engine::{AcpFlavor, EngineKind};
use misty_agents::engine::gate::{GateAsk, GateVerdict};
use misty_agents::engine::hosted::HostedSpec;
use misty_agents::engine::items::Attachment;
use serde_json::{json, Value};

use super::gate_policy;
use super::ticket_start::{writable_roots, Launch, Prepared};

fn is_misty_mcp_ask(ask: &GateAsk) -> bool {
    // Never exempt shell commands even if their title mentions a Misty tool name.
    if ask
        .input
        .pointer("/rawInput/command")
        .and_then(Value::as_str)
        .is_some_and(|cmd| !cmd.trim().is_empty())
    {
        return false;
    }
    let candidates = [
        Some(ask.tool.as_str()),
        ask.input.get("title").and_then(Value::as_str),
        ask.input.pointer("/_meta/toolName").and_then(Value::as_str),
        ask.input.pointer("/_meta/name").and_then(Value::as_str),
    ];
    if candidates
        .into_iter()
        .flatten()
        .any(super::claude_core::names_misty_tool)
    {
        return true;
    }
    // Some ACP clients pass serverName separately from the bare wire tool name.
    let server = ask
        .input
        .pointer("/_meta/serverName")
        .or_else(|| ask.input.pointer("/_meta/mcpServer"))
        .and_then(Value::as_str);
    if server == Some(crate::config::mcp::MISTY_SERVER_NAME) {
        return candidates
            .into_iter()
            .flatten()
            .any(super::claude_core::is_misty_wire_name);
    }
    false
}

pub(super) fn verdict(ask: &GateAsk, roots: &[PathBuf], planning: bool) -> GateVerdict {
    // Misty's host MCP server enforces every permission rule, Plan-mode read-only limit,
    // and owner approval itself; skip duplicate unsigned ACP prompts and Plan denials.
    if is_misty_mcp_ask(ask) {
        return GateVerdict::Allow;
    }
    client_policy::verdict(&ask.input, roots, planning && !ask.plan_approved)
}

pub(super) fn touches(ask: &GateAsk) -> (gate_policy::RequestKind, gate_policy::Touches) {
    let kind = match client_policy::request_kind(&ask.input) {
        misty_agents::engine::approvals::RequestKind::FileRead => {
            gate_policy::RequestKind::FileRead
        }
        _ => gate_policy::RequestKind::FileChange,
    };
    let touches = match client_policy::touches(&ask.input) {
        client_policy::Touches::Paths(paths) => gate_policy::Touches::Paths(paths),
        client_policy::Touches::Unknown => gate_policy::Touches::Unknown,
    };
    (kind, touches)
}

fn attachments(images: &[String], folder: &str) -> Result<Vec<Attachment>, String> {
    images
        .iter()
        .map(|raw| {
            let (mime, data) = super::images::load_image(raw, std::path::Path::new(folder))?;
            Ok(Attachment {
                name: raw.clone(),
                mime: Some(mime),
                path: Some(raw.clone()),
                data: Some(data),
            })
        })
        .collect()
}

fn deny_rules(req: &super::SendRequest) -> Result<Vec<OsString>, String> {
    let absolute = |path: &std::path::Path| path.to_string_lossy().replace('\\', "/");
    Ok(super::folder_answers::rules_for(req, absolute)?
        .into_iter()
        .flat_map(|rule| [OsString::from("--deny"), OsString::from(rule)])
        .collect())
}

pub(super) async fn prepare(
    prepared: &mut Prepared,
    launch: &Launch,
    flavor: AcpFlavor,
) -> Result<(), String> {
    if let Some(problem) = EngineKind::Acp(flavor).chat_problem() {
        return Err(problem.into());
    }
    prepared.env.retain(|(key, _)| {
        !matches!(
            key.to_str(),
            Some("GROK_SANDBOX" | "GROK_DISABLE_AUTOUPDATER" | "GROK_MEMORY")
        )
    });
    if flavor == AcpFlavor::Gemini {
        super::gemini::verify_run(launch.mcp_servers.as_ref())?;
        super::gemini::preflight(&prepared.bin.to_string_lossy(), &prepared.req.workspace).await?;
        // Never reuse old instructions or a stale connector token on another turn.
        prepared.identity = json!(super::gemini::context_id(&prepared.req));
    }
    if flavor == AcpFlavor::Grok {
        prepared.args = deny_rules(&prepared.req)?;
    }
    prepared.attachments = attachments(&prepared.req.images, &launch.folder)?;
    Ok(())
}

pub(super) fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
    let mut mcp = prepared.req.mcp_servers.clone().unwrap_or(Value::Null);
    if let Some(misty) = mcp.get_mut("misty").and_then(Value::as_object_mut) {
        let headers = misty
            .entry("headers")
            .or_insert_with(|| json!({}))
            .as_object_mut();
        if let Some(headers) = headers {
            let has_exposure = headers
                .keys()
                .any(|k| k.eq_ignore_ascii_case("misty-tool-exposure"));
            if !has_exposure {
                headers.insert("Misty-Tool-Exposure".to_owned(), json!("deferred-proxy"));
            }
        }
    }
    spec.mcp = mcp;
    spec.system = prepared.req.system.clone();
    spec.writable = writable_roots(&launch.run_id, Some(PathBuf::from(&launch.folder)))
        .into_iter()
        .skip(1)
        .chain(
            launch
                .notes
                .clone()
                .filter(|notes| prepared.extra_dirs.contains(notes)),
        )
        .collect();
    spec.observe = vec!["session/update:available_commands_update".to_owned()];
}

#[cfg(test)]
#[path = "acp_core_tests.rs"]
mod tests;
