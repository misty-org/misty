use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::registry::download::{download_to, unpack};

const COMPLETE: &str = ".complete";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Build {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub bin: String,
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

fn relative(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    (!path.as_os_str().is_empty()
        && !path.to_string_lossy().contains('\\')
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_))))
    .then(|| path.to_path_buf())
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

#[cfg(test)]
#[path = "builds_tests.rs"]
mod builds_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_runs_only_from_inside_its_own_folder() {
        assert!(relative("gh_2.106.0_macOS_arm64/bin/gh").is_some());
        assert!(relative("bin/gh.exe").is_some());
        assert!(relative("../gh").is_none());
        assert!(relative("/usr/bin/gh").is_none());
        assert!(relative("bin\\gh.exe").is_none());
        assert!(relative("").is_none());
    }
}
