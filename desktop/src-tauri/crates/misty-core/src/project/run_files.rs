//! What files were before a run touched them, so that its edits can be reviewed.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::disk;
use crate::project::run_snapshots::{self as snapshots, Record};

const MOST_PATHS: usize = 2_000;
const MOST_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Before {
    Text {
        text: String,
    },
    /// The file wasn't there.
    Absent,
    /// It was there, but it isn't text, is very large, or git ignores it.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileBefore {
    pub path: String,
    #[serde(flatten)]
    pub before: Before,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFiles {
    /// The folder that the paths here start from.
    pub folder: String,
    /// Where that is inside the folder that was asked about.
    pub inside: String,
    /// How long ago the run began, in milliseconds. Clocks of two computers can differ.
    pub age: u64,
    pub files: Vec<FileBefore>,
    /// Every file that is different since the run began. Only known once it ended.
    pub changed: Vec<String>,
}

fn git_text(error: git2::Error) -> String {
    error.message().to_owned()
}

fn tree<'a>(repository: &'a git2::Repository, id: &str) -> Result<git2::Tree<'a>, String> {
    repository
        .find_tree(git2::Oid::from_str(id).map_err(git_text)?)
        .map_err(git_text)
}

fn before(repository: &git2::Repository, tree: &git2::Tree, path: &str) -> Before {
    let relative = Path::new(path);
    let Ok(entry) = tree.get_path(relative) else {
        // A file the snapshot leaves out looks like one that wasn't there.
        let left_out = repository.is_path_ignored(relative).unwrap_or(true)
            || repository
                .workdir()
                .and_then(|folder| disk::symlink_metadata(folder.join(relative)).ok())
                .is_some_and(|meta| !meta.is_file() || meta.len() > MOST_BYTES as u64);
        return if left_out {
            Before::Unknown
        } else {
            Before::Absent
        };
    };
    // A link's content is only where it points.
    if entry.filemode() == 0o120000 {
        return Before::Unknown;
    }
    let Ok(blob) = repository.find_blob(entry.id()) else {
        return Before::Unknown;
    };
    match std::str::from_utf8(blob.content()) {
        Ok(text) if text.len() <= MOST_BYTES && !text.contains('\0') => Before::Text {
            text: text.to_owned(),
        },
        _ => Before::Unknown,
    }
}

/// What is different between a run's two snapshots, by its path inside `below`.
fn changed(
    repository: &git2::Repository,
    record: &Record,
    below: &Path,
) -> Result<Vec<String>, String> {
    let (Some(before), Some(after)) = (&record.before, &record.after) else {
        return Ok(Vec::new());
    };
    let diff = repository
        .diff_tree_to_tree(
            Some(&tree(repository, before)?),
            Some(&tree(repository, after)?),
            None,
        )
        .map_err(git_text)?;
    let paths: BTreeSet<String> = diff
        .deltas()
        .flat_map(|delta| [delta.old_file().path_bytes(), delta.new_file().path_bytes()])
        .flatten()
        .filter_map(|path| String::from_utf8(path.to_vec()).ok())
        .filter_map(|path| relative(Path::new(&path).strip_prefix(below).ok()?))
        .collect();
    Ok(paths.into_iter().take(MOST_PATHS).collect())
}

/// A path with `/` between its parts, or nothing when it could lead out of its folder.
fn relative(path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    parts.map(|parts| parts.join("/"))
}

/// How the folder that was asked about and a run's folder meet: where the shared part begins, where
/// that is inside the first, and where it is inside the second.
fn shared(asked: &Path, of_run: &Path) -> Option<(PathBuf, String, PathBuf)> {
    let real = |path: &Path| disk::canonicalize(path).ok();
    let (asked, of_run) = (real(asked)?, real(of_run)?);
    if let Ok(inside) = of_run.strip_prefix(&asked) {
        let inside = relative(inside)?;
        return Some((of_run, inside, PathBuf::new()));
    }
    let below = asked.strip_prefix(&of_run).ok()?.to_path_buf();
    Some((asked, String::new(), below))
}

/// The text of `paths` before a run began, and once it `ended`, what it left different. `asked` is
/// the folder the answer is for: nothing outside it is told.
pub fn run_files(
    root: &Path,
    record: &Record,
    asked: Option<&Path>,
    paths: &[String],
    ended: bool,
) -> Result<Option<RunFiles>, String> {
    let Some(start) = record.before.as_deref() else {
        return Ok(None);
    };
    let of_run = PathBuf::from(&record.folder);
    disk::check_read(&of_run).map_err(|error| error.to_string())?;
    let (folder, inside, below) = match asked {
        None => (of_run.clone(), String::new(), PathBuf::new()),
        Some(asked) => match shared(asked, &of_run) {
            Some(shared) => shared,
            None => return Ok(None),
        },
    };
    let repository = snapshots::repository(root, &of_run)?;
    let start = tree(&repository, start)?;
    let files = paths
        .iter()
        .take(MOST_PATHS)
        .filter(|path| !path.is_empty() && relative(Path::new(path)).is_some())
        .filter_map(|path| {
            Some(FileBefore {
                before: before(&repository, &start, &relative(&below.join(path))?),
                path: path.clone(),
            })
        })
        .collect();
    let changed = if ended {
        changed(&repository, record, &below)?
    } else {
        Vec::new()
    };
    Ok(Some(RunFiles {
        folder: folder.to_string_lossy().into_owned(),
        inside,
        age: u64::try_from(snapshots::now_ms() - record.started_at).unwrap_or(0),
        files,
        changed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_shows_what_its_files_were_and_what_it_changed() {
        let root = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let at = |name: &str| folder.path().join(name);
        std::fs::create_dir(at("src")).unwrap();
        for (name, text) in [
            (".gitignore", "local.txt\n"),
            ("local.txt", "mine"),
            ("a.txt", "one\n"),
            ("gone.txt", "here\n"),
            ("src/b.txt", "b\n"),
        ] {
            std::fs::write(at(name), text).unwrap();
        }
        std::fs::write(at("picture"), [0, 159, 146, 150]).unwrap();
        snapshots::begin_record(
            root.path(),
            "run".into(),
            "me".into(),
            "chat".into(),
            folder.path(),
        );
        std::fs::write(at("a.txt"), "two\n").unwrap();
        std::fs::write(at("new.txt"), "new\n").unwrap();
        std::fs::write(at("src/b.txt"), "B\n").unwrap();
        std::fs::remove_file(at("gone.txt")).unwrap();

        let ask = |asked: Option<&Path>, paths: &[&str], ended| {
            let record = snapshots::read_record(root.path(), "run").unwrap();
            let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            run_files(root.path(), &record, asked, &paths, ended).unwrap()
        };
        let text = |text: &str| Before::Text { text: text.into() };
        let states = |files: Option<RunFiles>| -> Vec<Before> {
            files
                .unwrap()
                .files
                .into_iter()
                .map(|file| file.before)
                .collect()
        };
        let paths = [
            "a.txt",
            "new.txt",
            "gone.txt",
            "local.txt",
            "picture",
            "../out",
        ];
        assert_eq!(
            states(ask(None, &paths, false)),
            [
                text("one\n"),
                Before::Absent,
                text("here\n"),
                Before::Unknown,
                Before::Unknown,
            ]
        );
        assert!(ask(None, &[], false).unwrap().changed.is_empty());
        snapshots::finish_record(root.path(), "run");
        let ended = ask(None, &[], true).unwrap();
        assert_eq!(ended.changed, ["a.txt", "gone.txt", "new.txt", "src/b.txt"]);

        // Only what is in the folder that was asked about.
        let src = ask(Some(&at("src")), &["b.txt", "../a.txt"], true).unwrap();
        assert_eq!(
            (src.inside.as_str(), src.changed.as_slice()),
            ("", &["b.txt".to_owned()][..])
        );
        assert!(src.folder.ends_with("src"));
        assert_eq!(states(Some(src)), [text("b\n")]);
        let above = ask(folder.path().parent(), &["a.txt"], true).unwrap();
        assert_eq!(
            above.inside,
            folder.path().file_name().unwrap().to_str().unwrap()
        );
        assert!(ask(Some(root.path()), &["a.txt"], true).is_none());
    }
}
