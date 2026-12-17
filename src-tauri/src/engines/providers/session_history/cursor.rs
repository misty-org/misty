//! Native cursor validation adapted from T3 AgentSessionImporter, 3230a8a3.
//! Copyright (c) 2026 T3 Tools Inc. MIT. A review receipt is never a CLI ID.
use super::*;
use crate::{config::channels, engines};
use serde_json::Value;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct Cursor {
    pub id: String,
    path: PathBuf,
    length: usize,
    digest: String,
}

pub(crate) fn default_provider(engine: &str) -> bool {
    let home = crate::config::support::home_dir();
    let dir = match engine {
        "claude" => engines::engine_home(Some("CLAUDE_CONFIG_DIR"), ".claude") == home.join(".claude"),
        "codex" => engines::codex_home() == home.join(".codex")
            && engines::engine_home(Some("CODEX_HOME"), ".codex") == home.join(".codex"),
        _ => false,
    };
    dir && channels::read_config().is_ok_and(|config| {
        config.section(engine).is_some_and(|section| matches!(section.current.as_deref(),
            None | Some("" | channels::LOCAL_PROVIDER_ID | channels::LEGACY_LOCAL_CONFIG_TOML_ID)))
    })
}

fn valid_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|value| {
        value.hyphenated().to_string() == id
            && matches!(value.get_version_num(), 1..=8)
            && value.get_variant() == uuid::Variant::RFC4122
    })
}

fn named(root: &Path, path: &Path, folder: &str, engine: &str, id: &str) -> bool {
    let Ok(relative) = path.strip_prefix(root) else { return false };
    if engine == "claude" {
        // Claude Code encodes the cwd in its project directory. Refuse
        // sidechains, subagent logs and hashed/ambiguous long directory names.
        let encoded: String = folder.chars().map(|ch| if ch.is_ascii_alphanumeric() {ch} else {'-'}).collect();
        return encoded.len() <= 200 && relative == Path::new(&encoded).join(format!("{id}.jsonl"));
    }
    let parts: Vec<_> = relative.iter().map(|s| s.to_str().unwrap_or("")).collect();
    if engine != "codex" || parts.len() != 4 {
        return false;
    }
    let date = format!("{}-{}-{}", parts[0], parts[1], parts[2]);
    parts[..3].iter().zip([4,2,2]).all(|(s,n)| s.len()==n && s.bytes().all(|c| c.is_ascii_digit()))
        && parts[3].strip_prefix(&format!("rollout-{date}T"))
            .and_then(|suffix| suffix.strip_suffix(&format!("-{id}.jsonl")))
            .is_some_and(|time| time.len()==8 && time.bytes().enumerate().all(|(n,b)| if n==2||n==5 { b==b'-' } else {b.is_ascii_digit()}))
}

// Called after transcript::messages has verified every recorded cwd and
// rejected a mixture of provider identities. Require the native header too.
pub(super) fn from_source(root: &Path, engine: &str, folder: &str, path: &Path, raw: &str) -> Option<Cursor> {
    if !matches!(engine, "claude" | "codex") {return None}
    let mut session = None;
    for line in raw.lines().filter(|line| !line.trim().is_empty()) {
        let row: Value = serde_json::from_str(line).ok()?;
        let id = match engine {
            "claude" => {
                if row["isSidechain"] == true || row.get("agentId").is_some_and(|v| !v.is_null()) {
                    return None;
                }
                if !matches!(row["type"].as_str(), Some("assistant" | "user")) {continue;}
                if row["cwd"] != folder { return None; }
                row["sessionId"].as_str()?
            }
            "codex" if row["type"] == "session_meta" => {
                let p = &row["payload"];
                if session.is_some() || p["cwd"] != folder
                    || p.get("model_provider").is_some_and(|v| v != "openai")
                    || p["source"].is_object() || !p["parent_thread_id"].is_null() {
                    return None;
                }
                p["id"].as_str()?
            }
            _ => continue,
        };
        if session.as_deref().is_some_and(|s| s != id) { return None; }
        if session.is_none() { session = Some(id.to_owned()); }
    }
    let id = session?;
    if !valid_id(&id) || !named(root,path,folder,engine,&id) {return None;}
    Some(Cursor {id,path:path.to_owned(),length:raw.len(),digest:blake3::hash(raw.as_bytes()).to_hex().to_string()})
}

impl Cursor {
    // A resumed CLI may append new turns. Only the approved prefix and the
    // same provider/cwd may be reused, even after a cold desktop restart.
    pub(crate) fn verify(&self, engine: &str, folder: &str) -> Result<(),String> {
        let home = crate::config::support::home_dir();
        let root = match engine {
            "claude" => home.join(".claude/projects"),
            "codex" => home.join(".codex/sessions"),
            _ => return Err(CHANGED.into()),
        };
        if !default_provider(engine) {return Err(CHANGED.into());}
        self.verify_file(&root,engine,folder)
    }
    fn verify_file(&self, root:&Path, engine:&str, folder:&str) -> Result<(),String> {
        if !valid_id(&self.id) || !named(root,&self.path,folder,engine,&self.id) {
            return Err(CHANGED.into());
        }
        let mut budget=u64::MAX;
        let raw = reader::contents(&self.path,&mut budget).ok_or(CHANGED)?;
        if raw.as_bytes().get(..self.length).map(|p| blake3::hash(p).to_hex().to_string()).as_ref()!=Some(&self.digest)
            || transcript::messages(engine,Path::new(folder),&raw).is_none()
            || from_source(root,engine,folder,&self.path,&raw).is_none_or(|v| v.id!=self.id) {
            return Err(CHANGED.into());
        }
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn verify_file_for_test(&self, root: &Path, engine: &str, folder: &str) -> Result<(), String> {
        self.verify_file(root, engine, folder)
    }
}
