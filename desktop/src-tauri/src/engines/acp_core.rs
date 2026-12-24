//! What the engines on the Agent Client Protocol need beyond the shared session in `live_runs`.

use std::ffi::OsString;
use std::path::PathBuf;

use engine::acp::client_policy;
use engine::engine::{AcpFlavor, EngineKind};
use engine::gate::{GateAsk, GateVerdict};
use engine::hosted::HostedSpec;
use engine::items::Attachment;
use serde_json::{json, Value};

use super::gate_policy;
use super::live_runs::{writable_roots, Launch, Prepared};

pub(super) fn verdict(ask: &GateAsk, roots: &[PathBuf], planning: bool) -> GateVerdict {
    client_policy::verdict(&ask.input, roots, planning && !ask.plan_approved)
}

pub(super) fn touches(ask: &GateAsk) -> (gate_policy::RequestKind, gate_policy::Touches) {
    let kind = match client_policy::request_kind(&ask.input) {
        engine::approvals::RequestKind::FileRead => gate_policy::RequestKind::FileRead,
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
    spec.mcp = prepared.req.mcp_servers.clone().unwrap_or(Value::Null);
    spec.system = prepared.req.system.clone();
    spec.writable = writable_roots(&launch.run_id, Some(PathBuf::from(&launch.folder)))
        .into_iter()
        .skip(1)
        .collect();
    spec.observe = vec!["session/update:available_commands_update".to_owned()];
}

#[cfg(test)]
#[path = "acp_core_tests.rs"]
mod tests;
