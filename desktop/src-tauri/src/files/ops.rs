// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! New Folder, New File, Rename and Duplicate, as Finder does them: a name that is taken is
//! refused (never replaced), a rename that only changes case is allowed on a disk that ignores
//! case, and a duplicate is named "name copy.ext", then "name copy 2.ext". Each one is noted for
//! Undo and for the search index.
use std::{
    ffi::OsString,
    io,
    path::{Component, Path, PathBuf},
};

use misty_core::files::disk::place;
use misty_core::files::Access;

use super::entry::{files_entry_for, FileEntry};
use super::listing::io_text;
use super::transfer::Failure;
use super::undo::{self, Change};
use super::{failed, files_gate};

pub(crate) fn valid_name(name: &str) -> Result<&str, String> {
    if name.trim().is_empty() {
        return Err("Enter a name.".into());
    }
    if name.contains('\0') || name.contains('/') || (cfg!(windows) && name.contains('\\')) {
        return Err("A name can't hold a slash.".into());
    }
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(_)), None) => Ok(name),
        _ => Err("Choose a different name.".into()),
    }
}

fn taken(name: &str) -> String {
    format!("The name {name} is already taken.")
}

fn entry(path: &Path) -> Result<FileEntry, String> {
    files_entry_for(path).map_err(|error| failed(path, io_text(&error)))
}

pub(crate) fn create(
    window: &str,
    dir: &Path,
    name: &str,
    make_folder: bool,
) -> Result<FileEntry, String> {
    let name = valid_name(name)?;
    let folder =
        files_gate::dir(dir, Access::Write).map_err(|error| failed(dir, io_text(&error)))?;
    let wanted = OsString::from(name);
    let made = if make_folder {
        folder.create_dir(&wanted)
    } else {
        folder.create_file(&wanted).map(drop)
    };
    let path = folder.path().join(name);
    made.map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => taken(name),
        _ => failed(&path, io_text(&error)),
    })?;
    undo::record(
        window,
        if make_folder {
            "New Folder"
        } else {
            "New File"
        },
        Change::Created(path.clone()),
    );
    super::search::note_added(&path);
    entry(&path)
}

pub(crate) fn rename(window: &str, path: &Path, name: &str) -> Result<FileEntry, String> {
    let name = valid_name(name)?;
    let (folder, from) =
        files_gate::parent(path, Access::Write).map_err(|error| failed(path, io_text(&error)))?;
    folder
        .metadata(&from)
        .map_err(|error| failed(path, io_text(&error)))?;
    let to = OsString::from(name);
    if to == from {
        return entry(path);
    }
    place::rename_new(&folder, &from, &folder, &to).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => taken(name),
        _ => failed(path, io_text(&error)),
    })?;
    let target = path.with_file_name(name);
    undo::record(
        window,
        "Rename",
        Change::Renamed {
            from: path.to_path_buf(),
            to: target.clone(),
        },
    );
    super::search::note_renamed(path, &target);
    entry(&target)
}

pub(crate) fn copy_name(name: &str, folder: bool, counter: u32) -> String {
    let suffix = if counter <= 1 {
        " copy".to_owned()
    } else {
        format!(" copy {counter}")
    };
    match name.rsplit_once('.') {
        Some((stem, ext)) if !folder && !stem.is_empty() && !ext.is_empty() => {
            format!("{stem}{suffix}.{ext}")
        }
        _ => format!("{name}{suffix}"),
    }
}

/// The names a copy beside its original may have, the first choice first.
pub(crate) fn copy_names(name: String, folder: bool) -> impl Iterator<Item = OsString> {
    (1..=9999u32).map(move |counter| OsString::from(copy_name(&name, folder, counter)))
}

/// Copies each item beside itself, and says which copies were made and what went wrong with the
/// rest. Each copy is whole or isn't there.
pub(crate) fn duplicate_each(paths: &[PathBuf]) -> (Vec<PathBuf>, Vec<Failure>) {
    let mut made = Vec::new();
    let mut failures = Vec::new();
    for source in paths {
        let Some(dir) = source.parent() else {
            failures.push(Failure::new(source, "A drive can't be duplicated."));
            continue;
        };
        let names = copy_names(super::display_name(source), files_gate::is_dir(source));
        match super::transfer::copy_whole(source, dir, names, &mut |_, _| true) {
            Ok(target) => {
                super::search::note_added(&target);
                made.push(target);
            }
            Err(error) => failures.push(Failure::new(source, io_text(&error))),
        }
    }
    (made, failures)
}

/// Duplicates items for a Files window, and notes it for Undo. If any couldn't be copied, the error
/// says so, though the rest were.
pub(crate) fn duplicate(window: &str, paths: &[PathBuf]) -> Result<Vec<String>, String> {
    let (made, failures) = duplicate_each(paths);
    if !made.is_empty() {
        undo::record(window, "Duplicate", Change::Copied(made.clone()));
    }
    match failures.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(made.iter().map(|path| path.display().to_string()).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_are_named_as_finder_names_them() {
        assert_eq!(copy_name("report.pdf", false, 1), "report copy.pdf");
        assert_eq!(copy_name("report.pdf", false, 2), "report copy 2.pdf");
        assert_eq!(copy_name("Makefile", false, 1), "Makefile copy");
        assert_eq!(copy_name(".bashrc", false, 1), ".bashrc copy");
        assert_eq!(copy_name("src.v2", true, 3), "src.v2 copy 3");
    }

    #[test]
    fn a_name_is_one_item() {
        assert!(valid_name("notes.txt").is_ok());
        assert!(valid_name("  ").is_err());
        assert!(valid_name("a/b").is_err());
        assert!(valid_name("..").is_err());
        assert!(valid_name(".").is_err());
    }
}
