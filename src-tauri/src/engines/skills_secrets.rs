use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedSkillEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: String,
}

fn parse_skill_md(path: &Path, scope: &str) -> Option<SharedSkillEntry> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("skill")
        .to_owned();
    let mut description = String::new();
    if let Some(rest) = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n")) {
        if let Some(end) = rest.find("\n---") {
            for line in rest[..end].lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if key == "name" && !val.is_empty() {
                        name = val.to_owned();
                    } else if key == "description" && !val.is_empty() {
                        description = val.to_owned();
                    }
                }
            }
        }
    }
    let id = format!("{scope}:{name}");
    Some(SharedSkillEntry {
        id,
        name,
        description,
        scope: scope.to_owned(),
        path: path.to_string_lossy().into_owned(),
    })
}

fn scan_skills_root(root: &Path, scope: &str, out: &mut Vec<SharedSkillEntry>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let skill_md = entry.path().join("SKILL.md");
        if skill_md.is_file() {
            if let Some(parsed) = parse_skill_md(&skill_md, scope) {
                out.push(parsed);
            }
        }
    }
}

#[tauri::command]
pub async fn skills_discover(folder: Option<String>) -> Result<Vec<SharedSkillEntry>, String> {
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        if let Some(home) = dirs::home_dir() {
            scan_skills_root(&home.join(".agents").join("skills"), "user", &mut out);
            scan_skills_root(&home.join(".claude").join("skills"), "user", &mut out);
        }
        if let Some(dir) = folder.filter(|d| !d.trim().is_empty()) {
            let root = PathBuf::from(dir);
            scan_skills_root(&root.join(".agents").join("skills"), "project", &mut out);
            scan_skills_root(&root.join(".claude").join("skills"), "project", &mut out);
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn onepassword_resolve(reference: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let trimmed = reference.trim();
        if !trimmed.starts_with("op://") || trimmed.split('/').count() < 5 {
            return Err("Invalid 1Password reference (expected op://vault/item/field).".into());
        }
        let output = Command::new("op")
            .args(["read", trimmed])
            .output()
            .map_err(|err| format!("Couldn't run 1Password CLI (`op`): {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            return Err(if stderr.is_empty() {
                "1Password CLI failed to read that reference.".into()
            } else {
                stderr
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim_end_matches('\n').to_owned())
    })
    .await
    .map_err(|err| err.to_string())?
}
