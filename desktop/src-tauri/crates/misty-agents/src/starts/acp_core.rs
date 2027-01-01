//! What the engines on the Agent Client Protocol need beyond what `ticket_start` makes for all.

use super::ticket_start::{writable_roots, Launch, Prepared};
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::hosted::HostedSpec;
use crate::engine::items::Attachment;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;

pub fn attachments(images: &[String], folder: &str) -> Result<Vec<Attachment>, String> {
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

pub fn deny_rules(req: &super::SendRequest) -> Result<Vec<OsString>, String> {
    let absolute = |path: &std::path::Path| path.to_string_lossy().replace('\\', "/");
    Ok(super::folder_answers::rules_for(req, absolute)?
        .into_iter()
        .flat_map(|rule| [OsString::from("--deny"), OsString::from(rule)])
        .collect())
}

pub async fn prepare(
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

pub fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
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
    spec.writable = writable_roots(&launch.agent, Some(PathBuf::from(&launch.folder)))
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
