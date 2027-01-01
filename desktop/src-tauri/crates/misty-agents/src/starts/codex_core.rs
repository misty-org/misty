//! What Codex needs beyond what `ticket_start` makes for all.

use super::ticket_start::{mode_of, Launch, Prepared};
use crate::engine::harness::{RuntimePolicy, Selection};
use crate::engine::hosted::HostedSpec;
use crate::engine::items::Attachment;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::PathBuf;

pub const FRAMES: [&str; 2] = [
    "account/rateLimits/updated",
    "item/autoApprovalReview/completed",
];

pub fn skills_for(text: &str, folder: &str) -> Vec<(String, String)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    super::catalog::codex_skills_named(text, &home, Some(std::path::Path::new(folder)))
        .into_iter()
        .map(|(name, path)| (name, path.to_string_lossy().into_owned()))
        .collect()
}

pub fn attachments(images: &[String], folder: &str) -> Vec<Attachment> {
    images
        .iter()
        .filter_map(|raw| {
            let path = super::images::absolutize_image_path(raw, std::path::Path::new(folder))?;
            Some(Attachment {
                name: raw.clone(),
                mime: None,
                path: Some(path.to_string_lossy().into_owned()),
                data: None,
            })
        })
        .collect()
}

pub fn prepare(prepared: &mut Prepared, launch: &Launch, command: &std::process::Command) {
    prepared.bin = PathBuf::from(command.get_program());
    prepared.args = command.get_args().map(OsString::from).collect();
    prepared.config =
        super::codex_app::sandbox::permission_profile(&prepared.req).unwrap_or(Value::Null);
    prepared.identity = json!({ "args": prepared.args, "config": prepared.config });
    prepared.attachments = attachments(&prepared.req.images, &launch.folder);
}

pub fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
    spec.selection = Selection::new(
        prepared.req.model.clone(),
        prepared.req.effort.clone(),
        prepared.req.service_tier.clone(),
    );
    spec.policy = RuntimePolicy::of(mode_of(&launch.permission), true);
    spec.system = prepared.req.system.clone();
    let mut config = prepared.config.clone();
    if let Some(before_turn) = launch.rollback_before_turn.as_ref() {
        if !config.is_object() {
            config = json!({});
        }
        if let Some(obj) = config.as_object_mut() {
            obj.insert("misty_rollback_before_turn".to_owned(), json!(before_turn));
        }
    }
    spec.thread_config = config;
    spec.observe = FRAMES.iter().map(|frame| (*frame).to_owned()).collect();
}
