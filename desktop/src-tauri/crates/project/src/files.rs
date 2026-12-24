use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

use ignore::overrides::OverrideBuilder;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};

use crate::disk;
use crate::path::resolve_workspace_path;

pub const MAX_READ_BYTES: usize = 1024 * 1024;
pub const MAX_INDEX_ENTRIES: usize = 20_000;
pub const MAX_SEARCH_RESULTS: usize = 200;

/// Held while a file is saved, so two saves never check the same version at once.
pub static SAVES: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ms: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation_revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFileContent {
    pub kind: String,
    pub text: Option<String>,
    pub size: u64,
    pub mtime_ms: i64,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Lets a table too large to load be read in pages of one version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIndexEntry {
    pub rel: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectSearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include: String,
    pub exclude: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSearchHit {
    pub path: String,
    pub line: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<[usize; 2]>,
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_os_junk(name: &str) -> bool {
    [".DS_Store", "Thumbs.db", "desktop.ini"]
        .iter()
        .any(|junk| name.eq_ignore_ascii_case(junk))
}

pub fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "apng" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp" | "ico"
    )
}

fn plain_spelling(path: &Path) -> &Path {
    #[cfg(windows)]
    {
        dunce::simplified(path)
    }
    #[cfg(not(windows))]
    {
        path
    }
}

/// Changes when the entry does: its place, identity, size and exact times. Nothing for an entry
/// that is neither a file nor a folder.
pub fn entry_revision(path: &Path, meta: &std::fs::Metadata) -> Option<String> {
    if !(meta.is_file() || meta.is_dir()) {
        return None;
    }
    let mut key = blake3::Hasher::new();
    key.update(plain_spelling(path).as_os_str().as_encoded_bytes());
    key.update(&[u8::from(meta.is_dir())]);
    key.update(&meta.len().to_le_bytes());
    key.update(
        &meta
            .modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos()
            .to_le_bytes(),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        key.update(&meta.dev().to_le_bytes());
        key.update(&meta.ino().to_le_bytes());
        key.update(&meta.ctime().to_le_bytes());
        key.update(&meta.ctime_nsec().to_le_bytes());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        key.update(&meta.file_attributes().to_le_bytes());
        key.update(&meta.creation_time().to_le_bytes());
    }
    Some(key.finalize().to_hex().to_string())
}

pub fn list_dir(root: &Path, relative: &str) -> Result<Vec<ProjectDirEntry>, String> {
    let dir = resolve_workspace_path(root, relative)?;
    list_folder(&dir, Some(root), true)
}

/// Why a file or folder couldn't be read, in the words a person gets to see.
fn unread(path: &Path, error: &std::io::Error) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    match error.kind() {
        std::io::ErrorKind::NotFound => format!("{name} isn't there anymore."),
        std::io::ErrorKind::PermissionDenied => format!("Misty isn't allowed to read {name}."),
        _ => format!("Couldn't read {name}: {error}"),
    }
}

/// One level of a folder. A workspace leaves out `.git` and links, and its entries carry the
/// revision that a later change to them has to name.
pub fn list_folder(
    dir: &Path,
    ignore_root: Option<&Path>,
    workspace: bool,
) -> Result<Vec<ProjectDirEntry>, String> {
    let entries = disk::read_dir(dir).map_err(|error| unread(dir, &error))?;
    let raw: Vec<(String, Option<std::fs::Metadata>)> = entries
        .flatten()
        .map(|entry| (entry.file_name().to_string_lossy().to_string(), entry))
        .filter(|(name, _)| !is_os_junk(name))
        .filter(|(name, entry)| {
            !workspace
                || (!name.eq_ignore_ascii_case(".git")
                    && entry
                        .file_type()
                        .is_ok_and(|kind| kind.is_dir() || kind.is_file()))
        })
        .map(|(name, entry)| (name, disk::metadata(entry.path()).ok()))
        .collect();
    let is_dir = |meta: &Option<std::fs::Metadata>| meta.as_ref().is_some_and(|m| m.is_dir());
    let ignored = match ignore_root {
        Some(root) => crate::git_ignore::ignored_names(
            dir,
            root,
            raw.iter().map(|(name, meta)| (name.as_str(), is_dir(meta))),
        ),
        None => Default::default(),
    };
    let mut out: Vec<ProjectDirEntry> = raw
        .into_iter()
        .map(|(name, meta)| ProjectDirEntry {
            is_dir: is_dir(&meta),
            size: meta.as_ref().map_or(0, |m| m.len()),
            mtime_ms: meta.as_ref().map_or(0, mtime_ms),
            ignored: ignored.contains(&name),
            mutation_revision: meta
                .as_ref()
                .filter(|_| workspace)
                .and_then(|m| entry_revision(&dir.join(&name), m)),
            name,
        })
        .collect();
    out.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

pub fn read_file(root: &Path, relative: &str) -> Result<ProjectFileContent, String> {
    let mut file = read_path(&resolve_workspace_path(root, relative)?, true)?;
    // Text that can't be saved back as it was opens as a binary file instead.
    let exact = |text: &String| {
        !text.contains('\0')
            && (file.truncated
                || file.revision.as_deref()
                    == Some(blake3::hash(text.as_bytes()).to_hex().as_str()))
    };
    if file.text.as_ref().is_some_and(|text| !exact(text)) {
        file.kind = "binary".into();
        file.text = None;
        file.revision = None;
    }
    Ok(file)
}

/// A file as text, or what else it is. Bytes that aren't text are shown as well as they can be, and
/// saving over them is refused because the text no longer matches the disk.
pub fn read_path(file: &Path, workspace: bool) -> Result<ProjectFileContent, String> {
    let meta = disk::metadata(file).map_err(|error| unread(file, &error))?;
    if workspace && (!meta.is_file() || disk::canonicalize(file).ok().as_deref() != Some(file)) {
        return Err("This workspace file cannot be read.".into());
    }
    let mut content = ProjectFileContent {
        kind: "image".into(),
        text: None,
        size: meta.len(),
        mtime_ms: mtime_ms(&meta),
        truncated: false,
        revision: None,
        range_revision: None,
    };
    if is_image(file) {
        return Ok(content);
    }
    let mut bytes = Vec::new();
    disk::open(file)
        .map_err(|error| format!("Couldn't open {}: {error}", file.display()))?
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Couldn't read {}: {error}", file.display()))?;
    let truncated = bytes.len() > MAX_READ_BYTES;
    bytes.truncate(MAX_READ_BYTES);
    if bytes[..bytes.len().min(8192)].contains(&0) {
        content.kind = "binary".into();
        return Ok(content);
    }
    content.kind = "text".into();
    content.text = Some(String::from_utf8_lossy(&bytes).to_string());
    content.revision = (workspace && !truncated).then(|| blake3::hash(&bytes).to_hex().to_string());
    content.truncated = truncated;
    Ok(content)
}

const CHANGED: &str =
    "This file changed on disk. Copy your edits or discard them and reopen the file.";
const INVALID: &str = "This workspace file is not editable.";

fn check_snapshot(path: &Path, expected: &str) -> Result<std::fs::Permissions, String> {
    let meta = disk::symlink_metadata(path).map_err(|_| CHANGED)?;
    if !meta.is_file()
        || meta.permissions().readonly()
        || disk::canonicalize(path).ok().as_deref() != Some(path)
    {
        return Err(INVALID.into());
    }
    if meta.len() != expected.len() as u64 {
        return Err(CHANGED.into());
    }
    let mut actual = Vec::with_capacity(expected.len());
    disk::open(path)
        .map_err(|_| INVALID)?
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut actual)
        .map_err(|_| INVALID)?;
    if actual != expected.as_bytes() {
        return Err(CHANGED.into());
    }
    Ok(meta.permissions())
}

/// Saves text over the version it was read at. Hold `SAVES`.
///
/// It writes beside the file and swaps it in, so the original is never cut short. Comparing the
/// exact bytes also refuses a lossy preview and an agent's edit made in the meantime.
pub fn save_existing_text(path: &Path, expected: &str, content: &str) -> Result<(), String> {
    if expected.len() > MAX_READ_BYTES || expected.contains('\0') {
        return Err(INVALID.into());
    }
    check_text(path, content)?;
    let permissions = check_snapshot(path, expected)?;
    if content == expected {
        return Ok(());
    }
    swap_in(path, content, Some(permissions), || {
        check_snapshot(path, expected).map(|_| ())
    })
}

fn check_text(path: &Path, content: &str) -> Result<(), String> {
    if content.len() > MAX_READ_BYTES || content.contains('\0') || is_image(path) {
        return Err(INVALID.into());
    }
    Ok(())
}

fn swap_in(
    path: &Path,
    content: &str,
    permissions: Option<std::fs::Permissions>,
    still_right: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let folder = path.parent().ok_or(INVALID)?;
    let temp = folder.join(format!(".misty-{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut staged = disk::create_private(&temp).map_err(|_| "Couldn't stage this file.")?;
    let outcome = (|| -> Result<(), String> {
        staged
            .write_all(content.as_bytes())
            .and_then(|()| staged.sync_all())
            .map_err(|_| "Couldn't save the complete file.")?;
        drop(staged);
        if let Some(permissions) = permissions {
            #[cfg(unix)]
            let permissions = {
                use std::os::unix::fs::PermissionsExt;
                std::fs::Permissions::from_mode(permissions.mode() & 0o777)
            };
            disk::set_permissions(&temp, permissions).map_err(|_| INVALID)?;
        }
        still_right()?;
        disk::rename(&temp, path).map_err(|_| "Couldn't replace this file.".into())
    })();
    if outcome.is_err() {
        let _ = disk::remove_file(&temp);
    }
    outcome
}

pub fn write_file(
    root: &Path,
    relative: &str,
    expected: Option<&str>,
    content: &str,
) -> Result<String, String> {
    let _guard = SAVES.lock().unwrap_or_else(|e| e.into_inner());
    let path = resolve_workspace_path(root, relative)?;
    if let Some(previous) = expected {
        save_existing_text(&path, previous, content)?;
    } else {
        check_text(&path, content)?;
        let permissions = disk::symlink_metadata(&path).ok().map(|m| m.permissions());
        swap_in(&path, content, permissions, || Ok(()))?;
    }
    Ok(blake3::hash(content.as_bytes()).to_hex().to_string())
}

pub fn create_file(root: &Path, relative: &str, content: &str) -> Result<(), String> {
    let path = resolve_workspace_path(root, relative)?;
    if disk::exists(&path) {
        return Err("A file with that name already exists.".into());
    }
    if let Some(parent) = path.parent() {
        disk::create_dir_all(parent).map_err(|e| format!("Couldn't create folder: {e}"))?;
    }
    disk::write(&path, content).map_err(|e| format!("Couldn't create file: {e}"))
}

pub fn create_folder(root: &Path, relative: &str) -> Result<(), String> {
    let path = resolve_workspace_path(root, relative)?;
    if disk::exists(&path) {
        return Err("A folder with that name already exists.".into());
    }
    disk::create_dir_all(&path).map_err(|e| format!("Couldn't create folder: {e}"))
}

pub fn rename_entry(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let src = resolve_workspace_path(root, from)?;
    let dst = resolve_workspace_path(root, to)?;
    if !disk::exists(&src) {
        return Err("That path no longer exists.".into());
    }
    if disk::exists(&dst) {
        return Err("The destination already exists.".into());
    }
    disk::rename(&src, &dst).map_err(|e| format!("Couldn't rename: {e}"))
}

pub fn delete_entry(root: &Path, relative: &str) -> Result<(), String> {
    let canonical_root = disk::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let target = resolve_workspace_path(root, relative)?;
    if target == canonical_root {
        return Err("Can't delete the workspace folder itself.".into());
    }
    if target.is_dir() {
        disk::remove_dir_all(&target).map_err(|e| format!("Couldn't delete folder: {e}"))
    } else {
        disk::remove_file(&target).map_err(|e| format!("Couldn't delete file: {e}"))
    }
}

pub fn index_files(root: &Path) -> Result<Vec<ProjectIndexEntry>, String> {
    let canonical_root = disk::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    Ok(walk(&canonical_root, Listing::Editor))
}

/// Which entries a walk leaves out, besides what Git ignores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// Hidden names.
    Folder,
    /// Hidden names, links, and names that a workspace's other actions refuse.
    Workspace,
    /// Only Git's own folder and the system's files, so `.github` and `.env.example` are found.
    Editor,
}

/// Every file and folder that Git wouldn't ignore, up to a limit.
pub fn walk(root: &Path, listing: Listing) -> Vec<ProjectIndexEntry> {
    let editor = listing == Listing::Editor;
    let mut out = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(!editor)
        .require_git(editor)
        .follow_links(false)
        .filter_entry(move |entry| {
            if editor {
                let name = entry.file_name().to_string_lossy();
                return !(name.eq_ignore_ascii_case(".git")
                    || name == "node_modules"
                    || name == "target"
                    || is_os_junk(&name));
            }
            if listing == Listing::Workspace
                && (!entry
                    .file_type()
                    .is_some_and(|kind| kind.is_dir() || kind.is_file())
                    || entry.file_name().to_str().is_none_or(|name| {
                        name.contains([':', '\\']) || name.eq_ignore_ascii_case(".git")
                    }))
            {
                return false;
            }
            !(entry.file_type().is_some_and(|kind| kind.is_dir())
                && (entry.file_name() == "node_modules" || entry.file_name() == "target"))
        })
        .build();
    for entry in walker.flatten() {
        let path = entry.path();
        if path == root {
            continue;
        }
        out.push(ProjectIndexEntry {
            rel: path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/"),
            name: entry.file_name().to_string_lossy().to_string(),
            is_dir: entry.file_type().is_some_and(|kind| kind.is_dir()),
        });
        if out.len() >= MAX_INDEX_ENTRIES {
            break;
        }
    }
    out
}

// Folder search escapes commas along with the glob metacharacters. An escaped comma belongs to
// the same literal folder, never another pattern.
fn pattern_list(list: &str) -> impl Iterator<Item = &str> {
    let mut escaped = false;
    list.split(move |ch: char| {
        let split = ch == ',' && !escaped;
        escaped = ch == '\\' && !escaped;
        split
    })
    .map(str::trim)
    .filter(|entry| !entry.is_empty())
}

pub fn search_text(
    root: &Path,
    query: &str,
    options: ProjectSearchOptions,
    listing: Listing,
) -> Result<Vec<ProjectSearchHit>, String> {
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    if query.len() > 2048 || options.include.len() > 512 || options.exclude.len() > 512 {
        return Err("Shorten the search or file filters.".into());
    }
    let mut pat = if options.regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if options.whole_word {
        pat = format!(r"\b(?:{pat})\b");
    }
    let expression = regex::RegexBuilder::new(&pat)
        .case_insensitive(!options.case_sensitive)
        .size_limit(1024 * 1024)
        .dfa_size_limit(1024 * 1024)
        .build()
        .map_err(|_| "Check your search expression.")?;
    if expression.is_match("") {
        return Err("Use a search expression that matches some text.".into());
    }
    let canonical_root = disk::canonicalize(root).map_err(|_| "Workspace folder not found.")?;
    let mut filters = OverrideBuilder::new(&canonical_root);
    for (list, exclude) in [(&options.include, false), (&options.exclude, true)] {
        for item in pattern_list(list) {
            if item.starts_with(['!', '#']) {
                return Err("Enter file globs without ! or # prefixes.".into());
            }
            let glob = if exclude {
                format!("!{item}")
            } else {
                item.to_owned()
            };
            filters
                .add(&glob)
                .map_err(|_| "Check your include and exclude filters.")?;
        }
    }
    let filters = filters.build().map_err(|_| "Check your file filters.")?;
    let mut hits = Vec::new();
    for entry in walk(&canonical_root, listing) {
        if entry.is_dir || filters.matched(Path::new(&entry.rel), false).is_ignore() {
            continue;
        }
        let read = if listing == Listing::Editor {
            read_file(&canonical_root, &entry.rel)
        } else {
            let path = canonical_root.join(&entry.rel);
            if !disk::symlink_metadata(&path)
                .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_READ_BYTES as u64)
            {
                continue;
            }
            read_path(&path, true)
        };
        let Ok(file) = read else {
            continue;
        };
        let Some(content) = file.text.filter(|_| !file.truncated) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if let Some(found) = expression.find(line) {
                // The editor and the page both count UTF-16 units.
                let prefix = &line[..found.start()];
                let start = prefix.char_indices().rev().nth(38).map_or(0, |(i, _)| i);
                let text: String = line[start..].chars().take(220).collect();
                let offset = line[start..found.start()].encode_utf16().count();
                let end = (offset + found.as_str().encode_utf16().count())
                    .min(text.encode_utf16().count());
                hits.push(ProjectSearchHit {
                    path: entry.rel.clone(),
                    line: index + 1,
                    text,
                    column: Some(prefix.encode_utf16().count() + 1),
                    highlight: Some([offset, end]),
                });
                if hits.len() >= MAX_SEARCH_RESULTS {
                    return Ok(hits);
                }
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_checks_expected_snapshot_and_searches() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), "src/app.ts", "const hello = 'world';\n").unwrap();
        let read = read_file(dir.path(), "src/app.ts").unwrap();
        assert_eq!(read.text.as_deref(), Some("const hello = 'world';\n"));
        assert!(write_file(dir.path(), "src/app.ts", Some("wrong"), "next").is_err());
        write_file(
            dir.path(),
            "src/app.ts",
            Some("const hello = 'world';\n"),
            "const hello = 'misty';\n",
        )
        .unwrap();
        let hits = search_text(
            dir.path(),
            "misty",
            ProjectSearchOptions::default(),
            Listing::Workspace,
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "src/app.ts");
        assert_eq!(hits[0].line, 1);
    }

    #[test]
    fn find_in_folder_keeps_nested_names_and_glob_characters_literal() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for folder in [
            "src/a,b[1]",
            "src/a,b1",
            "nested/src/a,b[1]",
            "b1",
            "src/a,b[1]/docs",
        ] {
            let path = root.join(folder);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(path.join("file.ts"), "needle").unwrap();
        }
        let hits = search_text(
            &root,
            "needle",
            ProjectSearchOptions {
                include: r"src/a\,b\[1\]/**".into(),
                ..Default::default()
            },
            Listing::Workspace,
        )
        .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().all(|hit| hit.path.starts_with("src/a,b[1]/")));
        assert_eq!(
            pattern_list(r"a\,b,c").collect::<Vec<_>>(),
            vec![r"a\,b", "c"]
        );
    }
    #[test]
    fn filters_by_glob_and_regex_and_reports_editor_columns() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        for name in ["demo.rs", "other.rs", "demo.js", ".secret"] {
            std::fs::write(
                root.join(name),
                "ignored\n🪸Hello World and hello world\nhellos world",
            )
            .unwrap();
        }
        let hits = search_text(
            &root,
            "[H]ello",
            ProjectSearchOptions {
                regex: true,
                case_sensitive: true,
                whole_word: true,
                include: "*.rs".into(),
                exclude: "other.rs".into(),
            },
            Listing::Workspace,
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "demo.rs");
        assert_eq!(hits[0].line, 2);
        assert_eq!(hits[0].column, Some(3));
        assert_eq!(hits[0].highlight, Some([2, 7]));
        assert!(search_text(
            &root,
            "(",
            ProjectSearchOptions {
                regex: true,
                ..Default::default()
            },
            Listing::Workspace,
        )
        .is_err());
        assert_eq!(
            search_text(
                &root,
                "hello",
                ProjectSearchOptions {
                    whole_word: true,
                    ..Default::default()
                },
                Listing::Workspace
            )
            .unwrap()
            .len(),
            3
        );
    }

    #[test]
    fn text_that_is_not_utf8_opens_but_never_saves_over_itself() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("old.txt"), [b'a', 0xe9, b'b']).unwrap();
        assert_eq!(read_file(dir.path(), "old.txt").unwrap().kind, "binary");
        let path = std::fs::canonicalize(dir.path()).unwrap().join("old.txt");
        let read = read_path(&path, true).unwrap();
        assert_eq!(read.kind, "text");
        let shown = read.text.unwrap();
        assert!(write_file(dir.path(), "old.txt", Some(&shown), "changed").is_err());
        assert_eq!(
            std::fs::read(dir.path().join("old.txt")).unwrap(),
            [b'a', 0xe9, b'b']
        );
    }

    #[test]
    fn editor_finds_hidden_files_that_a_workspace_leaves_out() {
        let dir = tempfile::tempdir().unwrap();
        create_file(dir.path(), ".github/ci.yml", "needle\n").unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "needle\n").unwrap();
        let found = |listing| {
            search_text(
                dir.path(),
                "needle",
                ProjectSearchOptions::default(),
                listing,
            )
            .unwrap()
            .into_iter()
            .map(|hit| hit.path)
            .collect::<Vec<_>>()
        };
        assert_eq!(found(Listing::Editor), [".github/ci.yml"]);
        assert!(found(Listing::Workspace).is_empty());
        let index = index_files(dir.path()).unwrap();
        assert!(index.iter().any(|entry| entry.rel == ".github/ci.yml"));
        assert!(!index.iter().any(|entry| entry.rel.starts_with(".git/")));
    }
}
