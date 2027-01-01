//! What Claude Code needs beyond what `ticket_start` makes for all.

use super::ticket_start::{Launch, Prepared};
use crate::engine::hosted::HostedSpec;
use crate::engine::items::Attachment;
use serde_json::Value;

pub const FRAMES: [&str; 4] = [
    "rate_limit_event",
    "system/init",
    "system/background_tasks_changed",
    "system/task_updated",
];

pub fn attachments(
    prompt: &str,
    images: &[String],
    folder: &str,
) -> Result<Vec<Attachment>, String> {
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let line = super::images::claude_stdin_message(prompt, images, std::path::Path::new(folder))?;
    let message: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
    Ok(message["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"].as_str() == Some("image"))
        .enumerate()
        .map(|(at, block)| Attachment {
            name: images.get(at).cloned().unwrap_or_default(),
            mime: block["source"]["media_type"].as_str().map(str::to_owned),
            path: images.get(at).cloned(),
            data: block["source"]["data"].as_str().map(str::to_owned),
        })
        .collect())
}

pub fn prepare(prepared: &mut Prepared, launch: &Launch) -> Result<(), String> {
    prepared.attachments = attachments(&prepared.req.prompt, &prepared.req.images, &launch.folder)?;
    let core = super::claude::core_launch(&prepared.req, &launch.permission)?;
    super::cleanup_staged_files(&prepared.cleanup);
    prepared.cleanup = core.cleanup;
    prepared.args = core.args;
    prepared.env.extend(core.env);
    prepared.extra_dirs = core.extra_dirs;
    Ok(())
}

pub fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
    let servers = super::claude::mcp_servers(&prepared.req);
    if !servers.is_empty() {
        spec.mcp = Value::Object(servers);
    }
    spec.budget_usd = launch.caps.turn_cost_usd;
    spec.reported_modes = super::modes::reported("claude").unwrap_or_default();
    spec.observe = FRAMES.iter().map(|frame| (*frame).to_owned()).collect();
}
