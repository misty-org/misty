// Local-only adaptation of Orca skill-discovery-summary, skill-install-destinations
// and skill-install-preview. The renderer cannot supply a destination path.
use crate::{
    app::runtime::MistyRuntime,
    engines::store,
    project::{person_window, workspace_folder, workspace_spelling},
};
use ::files::{
    disk::{checked::CheckedDir, place::rename_new},
    Access,
};
use serde::Deserialize;
use std::{
    ffi::OsStr,
    io::{Read, Write},
    path::{Component, Path},
    time::UNIX_EPOCH,
};
use tauri::{Manager, Runtime, Webview};

const LIMIT: usize = 256 * 1024;
const OWNER: &str = "The account, profile or Space changed. Reopen Skills.";
const FOLDER: &str = "Choose a workspace already linked to this account.";
const STALE: &str = "This skill changed or is no longer available. Refresh Skills.";
const INVALID: &str = "Choose a local SKILL.md in a supported skill folder.";
const WRITE: &str = "Couldn't create a new skill in that folder.";
const EXISTS: &str = "A file or folder already uses this name. Choose another skill name.";

#[derive(Deserialize)]
struct Scope(String, String, String, Option<String>);
impl Scope {
    fn checked<R: Runtime>(view: &Webview<R>, raw: &str) -> Result<Self, String> {
        person_window(view)?;
        let scope: Self = serde_json::from_str(raw).map_err(|_| OWNER)?;
        scope.check(view.label())?;
        Ok(scope)
    }
    fn check(&self, label: &str) -> Result<(), String> {
        let Self(account, profile, window, space) = self;
        if account.is_empty()
            || profile.is_empty()
            || window.is_empty()
            || crate::agents::run_control::windows::account_of_window(label).as_ref()
                != Some(account)
            || !crate::browser::app_windows::window_state(label).is_some_and(|s| {
                let current = s
                    .space
                    .as_deref()
                    .filter(|k| !matches!(*k, "none" | "personal"));
                s.profile == *profile && s.window_id == *window && current == space.as_deref()
            })
        {
            return Err(OWNER.into());
        }
        Ok(())
    }
}

fn checked_dir(root: &Path, access: Access) -> Result<CheckedDir, String> {
    let dir = CheckedDir::open(root, access).map_err(|_| FOLDER)?;
    if workspace_spelling(dir.path()) != workspace_spelling(root) {
        return Err(FOLDER.into());
    }
    Ok(dir)
}

// Only open regular, non-linked skill files inside a recognized provider root.
// No arbitrary path grants or traversal into plugin, command or tool folders.
fn read_manifest(
    root: &Path,
    path: &Path,
    workspace: bool,
    updated_at: u64,
) -> Result<String, String> {
    let relative = workspace_spelling(path)
        .strip_prefix(workspace_spelling(root))
        .map_err(|_| INVALID)?;
    let parts = relative
        .components()
        .map(|p| match p {
            Component::Normal(v) => v
                .to_str()
                .filter(|v| !v.contains([':', '\\']))
                .ok_or(INVALID),
            _ => Err(INVALID),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let dirs = match parts.as_slice() {
        [".agents" | ".claude" | ".codex" | ".grok" | ".cursor", "skills", dirs @ ..] => dirs,
        [".gemini", "config" | "antigravity-cli", "skills", dirs @ ..] if !workspace => dirs,
        [".gemini", "skills", dirs @ ..] if !workspace => dirs,
        [".agent" | ".github", "skills", dirs @ ..] if workspace => dirs,
        [".skills" | "skills", dirs @ ..] if workspace => dirs,
        _ => return Err(INVALID.into()),
    };
    if !(2..=5).contains(&dirs.len())
        || !matches!(dirs.last().copied(), Some("SKILL.md" | "skill.md"))
        || dirs.iter().any(|s| {
            (s.starts_with('.') && *s != ".system")
                || matches!(*s, "node_modules" | "target")
                || s.chars().any(char::is_control)
        })
    {
        return Err(INVALID.into());
    }
    let mut dir = checked_dir(root, Access::Read)?;
    let (leaf, parents) = parts.split_last().ok_or(INVALID)?;
    for parent in parents {
        dir = dir
            .child(OsStr::new(parent), Access::Read)
            .map_err(|_| STALE)?;
    }
    let file = dir.open_file(OsStr::new(leaf)).map_err(|_| STALE)?;
    let check = |meta: std::fs::Metadata| -> Result<(), String> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() != 1 {
                return Err(INVALID.into());
            }
        }
        if meta.len() > LIMIT as u64 {
            return Err("SKILL.md exceeds the 256 KiB review limit.".into());
        }
        let stamp = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map(|v| v.as_millis() as u64);
        if stamp != Some(updated_at) {
            return Err(STALE.into());
        }
        Ok(())
    };
    check(file.metadata().map_err(|_| STALE)?)?;
    let mut text = String::new();
    (&file)
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| "Expected a UTF-8 skill file.")?;
    if text.len() > LIMIT || text.contains('\0') {
        return Err(INVALID.into());
    }
    check(file.metadata().map_err(|_| STALE)?)?;
    Ok(text)
}

#[tauri::command]
pub async fn skills_review<R: Runtime>(
    webview: Webview<R>,
    scope: String,
    folder: Option<String>,
    path: String,
    updated_at: u64,
) -> Result<String, String> {
    let owner = Scope::checked(&webview, &scope)?;
    let workspace = folder.is_some();
    let root = match folder {
        Some(folder) => workspace_folder(&webview, &owner.0, &folder).await?,
        None => dirs::home_dir().ok_or(INVALID)?,
    };
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    tokio::task::spawn_blocking(move || {
        let validate = || -> Result<(), String> {
            owner.check(&label)?;
            if workspace {
                let conn = db.connect().map_err(|_| FOLDER)?;
                if !store::in_linked_project(&conn, &owner.0, &root)? {
                    return Err(FOLDER.into());
                }
            }
            Ok(())
        };
        validate()?;
        let text = read_manifest(&root, Path::new(&path), workspace, updated_at)?;
        validate()?;
        Ok(text)
    })
    .await
    .map_err(|_| STALE)?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectSkill {
    destination: String,
    name: String,
    description: String,
    instructions: String,
    preview: String,
}

impl ProjectSkill {
    fn validate(&self) -> Result<(), String> {
        let name = self.name.as_str();
        if !matches!(self.destination.as_str(), "agents" | "claude")
            || name.is_empty()
            || name.len() > 64
            || name.starts_with('-')
            || name.ends_with('-')
            || name.contains("--")
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || matches!(name, "prn" | "con" | "aux" | "nul")
            || name
                .strip_prefix("com")
                .or_else(|| name.strip_prefix("lpt"))
                .is_some_and(|n| n.len() == 1 && n.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("Choose a valid skill name and destination.".into());
        }
        if self.description.trim().is_empty()
            || self.description.len() > 1024
            || self.description.chars().any(char::is_control)
            || self.instructions.trim().is_empty()
            || self.instructions.contains(['\r', '\0'])
            || self.instructions.len() > LIMIT
            || self.preview.len() > LIMIT
        {
            return Err("Enter a short description and UTF-8 instructions up to 256 KiB.".into());
        }
        let description = serde_json::to_string(&self.description).map_err(|_| INVALID)?;
        let expected=format!("---\nname: {name}\ndescription: {description}\ndisable-model-invocation: true\n---\n\n{}\n",self.instructions);
        if self.preview != expected {
            return Err("Review the current SKILL.md before creating it.".into());
        }
        Ok(())
    }
}

fn install(
    root: &Path,
    request: &ProjectSkill,
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    request.validate()?;
    if root.parent().is_none()
        || root
            .components()
            .any(|c| c.as_os_str().eq_ignore_ascii_case(OsStr::new(".git")))
        || dirs::home_dir().as_deref().map(workspace_spelling) == Some(workspace_spelling(root))
    {
        return Err(FOLDER.into());
    }
    let mut parent = checked_dir(root, Access::Write)?;
    let target = if request.destination == "agents" {
        ".agents"
    } else {
        ".claude"
    };
    for name in [target, "skills"] {
        check()?;
        let next = OsStr::new(name);
        if parent
            .metadata(next)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            parent.create_dir(next).map_err(|_| WRITE)?;
        }
        parent = parent.child(next, Access::Write).map_err(|_| WRITE)?;
    }
    // Stage under a hidden, unique directory. Only the no-replace rename
    // publishes the complete skill. Never merge into an existing directory.
    let name = OsStr::new(&request.name);
    match parent.metadata(name) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Ok(_) => return Err(EXISTS.into()),
        _ => return Err(WRITE.into()),
    }
    let temp = format!(".misty-{:032x}.tmp", rand::random::<u128>());
    let staging = OsStr::new(&temp);
    check()?;
    parent.create_dir(staging).map_err(|_| WRITE)?;
    let dir = parent.child(staging, Access::Write).map_err(|_| WRITE)?;
    let manifest = OsStr::new("SKILL.md");
    let mut file = dir.create_file(manifest).map_err(|_| WRITE)?;
    let result = (|| {
        file.write_all(request.preview.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|_| WRITE)?;
        drop(file);
        check()?;
        rename_new(&parent, staging, &parent, name).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                EXISTS.to_owned()
            } else {
                WRITE.to_owned()
            }
        })
    })();
    if result.is_err() {
        let _ = dir.remove_file(manifest);
        let _ = parent.remove_dir(staging);
    }
    result
}

#[tauri::command]
pub async fn skills_create_project<R: Runtime>(
    webview: Webview<R>,
    scope: String,
    folder: String,
    request: ProjectSkill,
) -> Result<(), String> {
    let owner = Scope::checked(&webview, &scope)?;
    let root = workspace_folder(&webview, &owner.0, &folder).await?;
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    tokio::task::spawn_blocking(move || {
        let _guard = crate::project::files::workspace_save::SAVES
            .lock()
            .map_err(|_| WRITE)?;
        let conn = db.connect().map_err(|_| FOLDER)?;
        install(&root, &request, || {
            owner.check(&label)?;
            if !store::in_linked_project(&conn, &owner.0, &root)? {
                return Err(FOLDER.into());
            }
            Ok(())
        })
    })
    .await
    .map_err(|_| WRITE)?
}

#[cfg(test)]
#[path = "skill_manifest_tests.rs"]
mod tests;
