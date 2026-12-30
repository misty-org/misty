use std::{
    env, io,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Profile {
    Release { version: String },
    Dev(String),
}

impl Profile {
    pub fn relative(&self) -> PathBuf {
        match self {
            Self::Release { version } => Path::new(RELEASE_FOLDER).join(version),
            Self::Dev(kind) => Path::new(DEV_FOLDER).join(kind),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Release { version } => format!("{RELEASE_FOLDER} {version}"),
            Self::Dev(kind) => format!("{DEV_FOLDER} {kind}"),
        }
    }
}

pub const DEV_FOLDER: &str = "dev";
pub const RELEASE_FOLDER: &str = "rel";
pub const SHARED_FOLDER: &str = "shared";
const UNVERSIONED: &str = "unversioned";

static PROFILE: OnceLock<Profile> = OnceLock::new();
static CONF_PROBLEM: OnceLock<Option<String>> = OnceLock::new();

pub fn choose_profile(app_version: &str) -> &'static Profile {
    PROFILE.get_or_init(|| profile_for(app_version, cfg!(debug_assertions), requested_kind()))
}

pub fn profile() -> &'static Profile {
    PROFILE.get_or_init(|| profile_for("", cfg!(debug_assertions), requested_kind()))
}

pub fn conf_problem() -> Option<&'static str> {
    CONF_PROBLEM.get_or_init(check_conf).as_deref()
}

fn check_conf() -> Option<String> {
    let root = misty_root_dir()?;
    let conf = match crate::files::conf::read(&root) {
        Ok(Some(conf)) => conf,
        Ok(None) => return None,
        Err(error) => return Some(error),
    };
    match conf.manifest.as_deref() {
        Some(crate::files::conf::MANIFEST) => {}
        Some(other) => {
            return Some(format!(
                "misty.conf follows layout {other}, which this Misty doesn't know (it reads {}). Update Misty.",
                crate::files::conf::MANIFEST
            ))
        }
        None => return Some("misty.conf names no MISTY_MANIFEST".into()),
    }
    match conf.root.as_deref() {
        Some(folder) => crate::files::conf::folder_of(folder, &root).err(),
        None => Some("misty.conf names no MISTY_ROOT".into()),
    }
}

pub fn profile_for(version: &str, debug: bool, kind: Option<String>) -> Profile {
    if debug {
        let kind = kind.filter(|kind| valid_name(kind));
        return Profile::Dev(kind.unwrap_or_else(|| "default".into()));
    }
    let version = if valid_name(version) {
        version
    } else {
        UNVERSIONED
    };
    Profile::Release {
        version: version.into(),
    }
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.chars().all(|c| c == '.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn requested_kind() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    if let Some(kind) = env::var("MISTY_PROFILE")
        .ok()
        .filter(|kind| !kind.is_empty())
    {
        return Some(kind);
    }
    let root = misty_root_dir()?;
    let named = crate::files::conf::read(&root).ok()??.root?;
    let folder = crate::files::conf::folder_of(&named, &root).ok()?;
    let mut parts = folder
        .iter()
        .map(|part| part.to_string_lossy().into_owned());
    match (parts.next(), parts.next()) {
        (Some(kind), Some(name)) if kind == DEV_FOLDER => Some(name),
        _ => None,
    }
}

pub fn normalize_asked(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "That path isn't a full one.",
        ));
    }
    if !crate::files::is_local_path(path) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Only this device's own drives can be opened.",
        ));
    }
    let mut normal = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Paths with .. in them aren't used.",
                ))
            }
            Component::CurDir => {}
            part => normal.push(part),
        }
    }
    Ok(normal)
}

pub fn misty_data_root() -> Option<PathBuf> {
    resolve_desktop_home_dir()
}

pub fn misty_root_in(data_root: &Path) -> PathBuf {
    crate::protocol::paths::misty_root_from_env_value(data_root)
}

pub fn misty_root_dir() -> Option<PathBuf> {
    crate::protocol::paths::misty_root()
}

pub fn misty_shared_dir(entry: &str) -> Option<PathBuf> {
    misty_root_dir().map(|root| root.join(SHARED_FOLDER).join(entry))
}

pub fn misty_home_dir() -> Option<PathBuf> {
    misty_root_dir().map(|root| root.join(profile().relative()))
}

pub fn misty_home_in(data_root: &Path) -> PathBuf {
    misty_root_in(data_root).join(profile().relative())
}

fn resolve_desktop_home_dir() -> Option<PathBuf> {
    if let Some(env_root) = env::var_os("MISTY_DATA_ROOT") {
        let trimmed = env_root.to_string_lossy();
        let trimmed = trimmed.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.file_name().is_some_and(|name| name == ".misty") {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        return Some(parent.to_path_buf());
                    }
                }
            }
            return Some(path);
        }
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

#[allow(clippy::disallowed_methods)]
fn home_for_tests() -> PathBuf {
    let home = env::temp_dir().join(format!("misty-test-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&home);
    std::fs::canonicalize(&home).unwrap_or(home)
}

/// Keeps only Misty's own data away from the person's, for tests that need the home folder to be the
/// real one.
pub fn isolate_data_for_tests() {
    let home = home_for_tests();
    unsafe {
        env::set_var("MISTY_DATA_ROOT", &home);
        env::remove_var("MISTY_PROFILE");
    }
}

pub fn isolate_for_tests() {
    let home = home_for_tests();
    unsafe {
        env::set_var("HOME", &home);
        env::set_var("USERPROFILE", &home);
        env::remove_var("MISTY_DATA_ROOT");
        env::remove_var("MISTY_PROFILE");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_build_uses_its_version_folder() {
        let beta = profile_for("0.1.0-beta.1", false, None);
        assert_eq!(beta.relative(), Path::new("rel/0.1.0-beta.1"));
        let stable = profile_for("0.2.0", false, Some("bench".into()));
        assert_eq!(stable.relative(), Path::new("rel/0.2.0"));
        assert_eq!(
            profile_for("", false, None).relative(),
            Path::new("rel/unversioned")
        );
    }

    #[test]
    fn a_debug_build_uses_the_dev_folder_it_is_asked_for() {
        assert_eq!(
            profile_for("0.1.0", true, None),
            Profile::Dev("default".into())
        );
        assert_eq!(
            profile_for("0.1.0", true, Some("bench".into())),
            Profile::Dev("bench".into())
        );
        assert_eq!(
            profile_for("0.1.0", true, Some("../x".into())),
            Profile::Dev("default".into())
        );
    }
}
