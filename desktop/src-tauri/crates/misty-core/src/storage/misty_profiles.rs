use std::{
    cmp::Ordering,
    io,
    path::{Path, PathBuf},
};

use crate::files::{
    conf, fs,
    paths::{self, Profile, RELEASE_FOLDER},
};

use crate::storage::misty_home::Trash;

#[derive(Debug, Default)]
pub struct ProfileReport {
    pub started_from: Option<PathBuf>,
    pub retired: Vec<String>,
    pub kept: Vec<String>,
}

pub fn open_profile() -> io::Result<ProfileReport> {
    if let Some(problem) = paths::conf_problem() {
        return Err(io::Error::other(problem.to_owned()));
    }
    let root = paths::misty_root_dir()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
    open_at(&root, paths::profile(), &Trash::for_this_system())
}

pub(crate) fn open_at(root: &Path, profile: &Profile, trash: &Trash) -> io::Result<ProfileReport> {
    let mut report = ProfileReport::default();
    fs::create_dir_all(root)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    }
    let home = root.join(profile.relative());
    if !fs::is_dir(&home) {
        if let Profile::Release { version } = profile {
            if let Some(source) = newest_before(root, version) {
                start_from(&source, &home)?;
                report.started_from = Some(source);
            }
        }
    }

    if !fs::exists(conf::path(root)) {
        conf::write_root(root, &profile.relative())?;
    } else if let Profile::Release { .. } = profile {
        let named = conf::read(root)
            .ok()
            .flatten()
            .and_then(|conf| conf.root)
            .and_then(|named| conf::folder_of(&named, root).ok());
        if named.as_deref().is_some_and(|folder| {
            folder.starts_with(RELEASE_FOLDER) && folder != profile.relative()
        }) {
            conf::write_root(root, &profile.relative())?;
        }
    }

    if let Profile::Release { version } = profile {
        retire_old_versions(root, version, trash, &mut report);
    }
    Ok(report)
}

fn start_from(source: &Path, home: &Path) -> io::Result<()> {
    let name = home
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let staging = home.with_file_name(format!(".{name}.opening"));
    if fs::symlink_metadata(&staging).is_ok() {
        fs::remove_dir_all(&staging)?;
    }
    if let Some(parent) = staging.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy_tree(source, &staging)?;
    relink(&staging, source, home)?;
    fs::rename(&staging, home)
}

#[cfg(unix)]
fn relink(folder: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(folder) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        let target = fs::read_link(folder)?;
        if let Ok(rest) = target.strip_prefix(from) {
            fs::remove_file(folder)?;
            fs::symlink(to.join(rest), folder)?;
        }
        return Ok(());
    }
    if !meta.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(folder)? {
        relink(&entry?.path(), from, to)?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn relink(_folder: &Path, _from: &Path, _to: &Path) -> io::Result<()> {
    Ok(())
}

fn release_versions(root: &Path) -> Vec<(Version, String)> {
    let Ok(entries) = fs::read_dir(root.join(RELEASE_FOLDER)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter_map(|name| Some((Version::parse(&name)?, name)))
        .collect()
}

fn newest_before(root: &Path, version: &str) -> Option<PathBuf> {
    let current = Version::parse(version)?;
    release_versions(root)
        .into_iter()
        .filter(|(older, _)| older.cmp(&current) == Ordering::Less)
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, name)| root.join(RELEASE_FOLDER).join(name))
}

fn retire_old_versions(root: &Path, version: &str, trash: &Trash, report: &mut ProfileReport) {
    let Some(current) = Version::parse(version) else {
        return;
    };
    let mut older: Vec<(Version, String)> = release_versions(root)
        .into_iter()
        .filter(|(parsed, _)| parsed.cmp(&current) == Ordering::Less)
        .collect();
    older.sort_by(|(a, _), (b, _)| b.cmp(a));
    let batch = format!(
        "Misty old versions {}",
        chrono::Local::now().format("%Y-%m-%d %H.%M.%S")
    );
    for (_, name) in older.into_iter().skip(1) {
        let relative = format!("{RELEASE_FOLDER}/{name}");
        match trash.take(&root.join(RELEASE_FOLDER).join(&name), &batch, &relative) {
            Ok(()) => report.retired.push(relative),
            Err(_) => report.kept.push(relative),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    fn parse(text: &str) -> Option<Self> {
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, pre.split('.').map(str::to_string).collect()),
            None => (text, Vec::new()),
        };
        let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
        let core = [parts.next()??, parts.next()??, parts.next()??];
        if parts.next().is_some() {
            return None;
        }
        Some(Self { core, pre })
    }

    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let order = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(a), Ok(b)) => a.cmp(&b),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    fn release(version: &str) -> Profile {
        crate::files::paths::profile_for(version, false, None)
    }

    fn version_order(a: &str, b: &str) -> Ordering {
        Version::parse(a).unwrap().cmp(&Version::parse(b).unwrap())
    }

    #[test]
    fn versions_order_the_semver_way() {
        assert_eq!(
            version_order("0.1.0-beta.2", "0.1.0-beta.10"),
            Ordering::Less
        );
        assert_eq!(version_order("0.1.0-beta.9", "0.1.0-rc.1"), Ordering::Less);
        assert_eq!(version_order("0.1.0-rc.1", "0.1.0"), Ordering::Less);
        assert_eq!(version_order("0.1.0", "0.1.1"), Ordering::Less);
        assert!(Version::parse("default").is_none());
    }

    #[test]
    fn a_new_version_starts_from_the_last_one_and_old_ones_retire() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join(".misty");
        let trash = Trash::Folder(base.path().join("Trash"));
        for version in ["0.1.0-beta.1", "0.1.0-beta.2", "0.1.0-beta.3"] {
            let data = root.join("rel").join(version).join("data");
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(data.join("misty.db"), version).unwrap();
        }
        crate::files::conf::write_root(&root, Path::new("rel/0.1.0-beta.3")).unwrap();

        let report = open_at(&root, &release("0.1.0"), &trash).unwrap();

        let home = root.join("rel/0.1.0");
        assert_eq!(report.started_from, Some(root.join("rel/0.1.0-beta.3")));
        assert_eq!(
            std::fs::read_to_string(home.join("data/misty.db")).unwrap(),
            "0.1.0-beta.3"
        );
        assert!(root.join("rel/0.1.0-beta.3").is_dir());
        assert!(!root.join("rel/0.1.0-beta.1").exists());
        assert!(!root.join("rel/0.1.0-beta.2").exists());
        assert_eq!(report.retired.len(), 2);
        let conf = crate::files::conf::read(&root).unwrap().unwrap();
        assert_eq!(conf.root.as_deref(), Some("~/.misty/rel/0.1.0"));
    }

    #[test]
    fn a_dev_build_leaves_a_dev_folder_named_in_misty_conf_alone() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join(".misty");
        std::fs::create_dir_all(&root).unwrap();
        crate::files::conf::write_root(&root, Path::new("dev/bench")).unwrap();
        let trash = Trash::Folder(base.path().join("Trash"));

        open_at(&root, &Profile::Dev("default".into()), &trash).unwrap();

        let conf = crate::files::conf::read(&root).unwrap().unwrap();
        assert_eq!(conf.root.as_deref(), Some("~/.misty/dev/bench"));
    }
}
