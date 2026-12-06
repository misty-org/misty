use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::registry::download::{download_to, unpack};

const COMPLETE: &str = ".complete";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Build {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub bin: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ToolEntry {
    pub id: String,
    pub name: String,
    pub maker: String,
    pub source: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    pub version: String,
    pub platforms: BTreeMap<String, Build>,
}

impl ToolEntry {
    pub fn build(&self) -> Option<&Build> {
        self.platforms.get(platform()?)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Installed {
    pub sha256: String,
    pub version: String,
    pub bin: String,
}

pub fn platform() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("macos-x86_64")
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(all(windows, target_arch = "aarch64")) {
        Some("windows-aarch64")
    } else {
        None
    }
}

pub fn catalog() -> Vec<ToolEntry> {
    let Value::Array(entries) = super::current().tools() else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<ToolEntry>(entry).ok())
        .filter(|entry| valid_id(&entry.id))
        .filter(|entry| {
            entry
                .build()
                .is_some_and(|build| relative(&build.bin).is_some())
        })
        .collect()
}

pub fn entry(id: &str) -> Option<ToolEntry> {
    catalog().into_iter().find(|entry| entry.id == id)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 63
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn relative(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    (!path.as_os_str().is_empty()
        && !path.to_string_lossy().contains('\\')
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_))))
    .then(|| path.to_path_buf())
}

fn tools_dir() -> Option<PathBuf> {
    file_access::paths::misty_shared_dir("tools")
}

pub fn tool_dir(id: &str) -> Option<PathBuf> {
    valid_id(id).then_some(())?;
    tools_dir().map(|dir| dir.join(id))
}

pub fn installed(id: &str) -> Option<Installed> {
    installed_in(&tool_dir(id)?)
}

pub(crate) fn tool_path(id: &str) -> Option<PathBuf> {
    program_in(&tool_dir(id)?)
}

pub(crate) fn program_dirs() -> Vec<PathBuf> {
    catalog()
        .iter()
        .filter_map(|entry| tool_path(&entry.id))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect()
}

pub(crate) fn search_path() -> std::ffi::OsString {
    let system = crate::engines::resolve::search_path();
    let dirs = program_dirs()
        .into_iter()
        .chain(std::env::split_paths(&system));
    std::env::join_paths(dirs).unwrap_or(system)
}

#[allow(
    clippy::disallowed_methods,
    reason = "checks whether git on this computer is Apple's stand-in, which lives outside the gate"
)]
fn apple_stand_in_without_tools(path: &Path) -> bool {
    if !cfg!(target_os = "macos") || path != Path::new("/usr/bin/git") {
        return false;
    }
    std::process::Command::new("/usr/bin/xcode-select")
        .arg("-p")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| !status.success())
        .unwrap_or(true)
}

pub(crate) fn git_program() -> Option<PathBuf> {
    tool_path("git").or_else(|| {
        crate::engines::resolve::find_program("git")
            .filter(|path| !apple_stand_in_without_tools(path))
    })
}

pub(crate) fn gh_program() -> Option<PathBuf> {
    tool_path("gh").or_else(|| crate::engines::resolve::find_program("gh"))
}

pub(crate) fn found_elsewhere(id: &str) -> Option<PathBuf> {
    match id {
        "git" => crate::engines::resolve::find_program("git")
            .filter(|path| !apple_stand_in_without_tools(path)),
        other => crate::engines::resolve::find_program(other),
    }
    .filter(|path| tool_dir(id).is_none_or(|dir| !path.starts_with(dir)))
}

static INSTALLING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub fn installing() -> Vec<String> {
    INSTALLING
        .lock()
        .map(|held| held.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn begin(id: &str) -> bool {
    INSTALLING
        .lock()
        .map(|mut held| held.insert(id.to_string()))
        .unwrap_or(false)
}

pub fn end(id: &str) {
    if let Ok(mut held) = INSTALLING.lock() {
        held.remove(id);
    }
}

pub fn up_to_date(entry: &ToolEntry) -> bool {
    match (installed(&entry.id), entry.build()) {
        (Some(held), Some(build)) => held.sha256.eq_ignore_ascii_case(&build.sha256),
        _ => false,
    }
}

pub async fn install(
    entry: &ToolEntry,
    progress: &impl Fn(u64, u64),
    unpacking: &impl Fn(),
) -> Result<PathBuf, String> {
    let build = entry
        .build()
        .ok_or_else(|| format!("{} has no build for this computer.", entry.name))?;
    let root = tools_dir().ok_or_else(|| "Misty has no folder for tools.".to_string())?;
    place(
        &root,
        &entry.id,
        &entry.name,
        &entry.version,
        build,
        progress,
        unpacking,
    )
    .await
}

pub(crate) fn installed_in(dir: &Path) -> Option<Installed> {
    let text = file_access::fs::read_to_string(dir.join(COMPLETE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub(crate) fn program_in(dir: &Path) -> Option<PathBuf> {
    let held = installed_in(dir)?;
    let path = dir.join(relative(&held.bin)?);
    file_access::fs::is_file(&path).then_some(path)
}

pub(crate) async fn place(
    root: &Path,
    id: &str,
    name: &str,
    version: &str,
    build: &Build,
    progress: &impl Fn(u64, u64),
    unpacking: &impl Fn(),
) -> Result<PathBuf, String> {
    let bin =
        relative(&build.bin).ok_or_else(|| format!("{name}'s listing isn't one Misty can use."))?;
    let gz = build.url.ends_with(".tar.gz");
    let bare = build.url.rsplit('/').next() == Some(build.bin.as_str());
    if !gz && !bare && !build.url.ends_with(".zip") {
        return Err(format!("{name}'s listing isn't one Misty can use."));
    }
    let dir = root.join(id);
    let staging = root.join(format!(".{id}.new"));
    let download = root.join(format!(
        ".{}.download.{}",
        id,
        if gz {
            "tar.gz"
        } else if bare {
            "bin"
        } else {
            "zip"
        }
    ));
    file_access::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    if file_access::fs::exists(&staging) {
        file_access::fs::remove_dir_all(&staging).map_err(|error| error.to_string())?;
    }
    let hash = match download_to(&build.url, &download, build.size, progress, None).await {
        Ok(hash) => hash,
        Err(error) => {
            let _ = file_access::fs::remove_file(&download);
            return Err(error);
        }
    };
    if !hash.eq_ignore_ascii_case(&build.sha256) {
        let _ = file_access::fs::remove_file(&download);
        return Err(
            "The download didn't match its published checksum, so it was thrown away. Try again."
                .into(),
        );
    }
    unpacking();
    file_access::fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    let unpacked = if bare {
        file_access::fs::rename(&download, staging.join(&bin)).map_err(|error| error.to_string())
    } else {
        unpack(&download, &staging).await
    };
    let _ = file_access::fs::remove_file(&download);
    let placed = unpacked.and_then(|()| {
        let program = staging.join(&bin);
        if !file_access::fs::is_file(&program) {
            return Err(format!("{name}'s download doesn't hold its program."));
        }
        make_executable(&program)?;
        let marker = Installed {
            sha256: build.sha256.to_ascii_lowercase(),
            version: version.to_owned(),
            bin: build.bin.clone(),
        };
        let text = serde_json::to_string(&marker).map_err(|error| error.to_string())?;
        file_access::fs::write(staging.join(COMPLETE), text).map_err(|error| error.to_string())
    });
    if let Err(error) = placed {
        let _ = file_access::fs::remove_dir_all(&staging);
        return Err(error);
    }
    if file_access::fs::exists(&dir) {
        file_access::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    file_access::fs::rename(&staging, &dir).map_err(|error| error.to_string())?;
    Ok(dir.join(bin))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    file_access::fs::set_permissions(path, file_access::fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<(), String> {
    Ok(())
}

pub fn remove(id: &str) -> Result<(), String> {
    let dir = tool_dir(id).ok_or_else(|| "Misty doesn't know that tool.".to_string())?;
    if file_access::fs::exists(&dir) {
        file_access::fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tools_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_runs_only_from_inside_its_own_folder() {
        assert!(relative("gh_2.106.0_macOS_arm64/bin/gh").is_some());
        assert!(relative("bin/gh.exe").is_some());
        assert!(relative("../gh").is_none());
        assert!(relative("/usr/bin/gh").is_none());
        assert!(relative("bin\\gh.exe").is_none());
        assert!(relative("").is_none());
    }

    #[test]
    fn tool_ids_are_plain_names() {
        assert!(valid_id("gh"));
        assert!(valid_id("git"));
        assert!(!valid_id("../gh"));
        assert!(!valid_id("Gh"));
        assert!(!valid_id(""));
    }

    #[test]
    fn a_tool_without_a_build_here_is_not_listed() {
        let entry: ToolEntry = serde_json::from_value(serde_json::json!({
            "id": "git", "name": "Git", "maker": "Git for Windows",
            "source": "https://github.com/git-for-windows/git", "version": "2.56.1.windows.1",
            "platforms": { "windows-x86_64": { "url": "https://github.com/git-for-windows/git/releases/download/v2.56.1.windows.1/MinGit-2.56.1-64-bit.zip", "sha256": "4a92850b6e917da4fd010669b614b55dccf5b0ec333a534cc4be4700dfefdafd", "size": 39849768, "bin": "cmd/git.exe" } }
        }))
        .unwrap();
        assert_eq!(
            entry.build().is_some(),
            cfg!(all(windows, target_arch = "x86_64"))
        );
    }
}
