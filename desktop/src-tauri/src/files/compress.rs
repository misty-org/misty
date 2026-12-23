// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Compress and Extract, as Finder's Archive Utility does them: Compress makes a zip next to the
//! items ("name.zip" for one, "Archive.zip" for several), Extract opens an archive into a new
//! folder named after it. Zip and tar (plain or gzipped) are read here, written through open,
//! checked folder handles, with caps on the bytes and items one archive may unpack to. tar.bz2 and
//! tar.xz go to the system's own `tar`, and 7z and rar to `7z` or `unar` when one is installed,
//! with a time limit, and what they made is walked, so links that lead outside and anything that
//! isn't a file, a folder or a link are taken out. The person is told how many items were left out.
//!
//! What comes out of an archive with macOS's mark for downloaded files gets the same mark.
//!
//! Both work in a hidden item of their own, which takes its name only once it is whole, so a
//! stopped or failed one leaves nothing half made under that name.
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

use ::files::disk::{place, walk, CheckedDir, CheckedFile as File, ItemKind};
use ::files::quarantine::Mark;
use ::files::Access;

use super::archive::{
    link_stays_inside, outside, pack, refused, safe_relative, too_big, too_many, unpack_zip,
    Limits, Naming, Tally, Unpacker,
};
use super::listing::io_text;
use super::progress::{Op, Refuse, Stop};
use super::undo::{record, Change};
use super::unfinished::Unfinished;
use super::{display_name, failed, files_gate, gated};

pub(super) const TOOL_TIME: Duration = Duration::from_secs(30 * 60);

fn unpack_tar(reader: impl Read, into: &mut Unpacker<'_>) -> io::Result<()> {
    let mut tar = tar::Archive::new(reader);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let name = entry.path()?.to_string_lossy().into_owned();
        let relative = safe_relative(&name).ok_or_else(outside)?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            into.pass_over()?;
            continue;
        }
        if !into.wants(&relative)? {
            continue;
        }
        let points = entry.link_name()?.map(|points| points.into_owned());
        if kind.is_dir() {
            into.dir(&relative)?;
        } else if let (true, Some(points)) = (kind.is_symlink(), &points) {
            into.link(&relative, points)?;
        } else if let (true, Some(first)) = (kind.is_hard_link(), &points) {
            match safe_relative(&first.to_string_lossy()) {
                Some(first) => into.same_as(&relative, &first)?,
                None => into.skip()?,
            }
        } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() {
            let executable = entry.header().mode().is_ok_and(|mode| mode & 0o111 != 0);
            into.file(&relative, &mut entry, executable)?;
        } else {
            into.skip()?;
        }
    }
    into.finish()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Format {
    Zip,
    Tar,
    TarGz,
    OtherTar,
    SevenZip,
    Rar,
}

pub(super) fn format_of(name: &str) -> Option<(Format, &str)> {
    let lower = name.to_ascii_lowercase();
    let formats: [(&str, Format); 12] = [
        (".tar.gz", Format::TarGz),
        (".tgz", Format::TarGz),
        (".tar.bz2", Format::OtherTar),
        (".tbz2", Format::OtherTar),
        (".tbz", Format::OtherTar),
        (".tar.xz", Format::OtherTar),
        (".txz", Format::OtherTar),
        (".tar", Format::Tar),
        (".zip", Format::Zip),
        (".7z", Format::SevenZip),
        (".rar", Format::Rar),
        (".cbz", Format::Zip),
    ];
    formats.iter().find_map(|(ending, format)| {
        lower
            .ends_with(ending)
            .then(|| (*format, &name[..name.len() - ending.len()]))
    })
}

pub(super) fn installed(tools: &[&str]) -> Option<PathBuf> {
    tools.iter().find_map(|tool| which::which(tool).ok())
}

#[cfg(unix)]
pub(super) fn kill_group(pid: u32) {
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: kill takes a process group id and a signal and touches no memory; the group
        // is the tool's own, started with process_group(0).
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
}

#[cfg(not(unix))]
pub(super) fn kill_group(_pid: u32) {}

/// Starts the tool in a group of its own, so all of it can be stopped, and with no window.
pub(super) fn alone(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
}

fn run_tool(archive: &Path, mut command: Command, stop: &Stop) -> Result<(), String> {
    alone(&mut command);
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| failed(archive, error))?;
    let pid = child.id();
    let (tell, heard) = mpsc::channel::<()>();
    type Ended = Option<(io::Result<std::process::ExitStatus>, Vec<u8>)>;
    let ended: Arc<Mutex<Ended>> = Arc::default();
    let waiter = {
        let (tell, ended) = (tell.clone(), ended.clone());
        let stderr = child.stderr.take();
        std::thread::spawn(move || {
            let mut said = Vec::new();
            if let Some(mut stderr) = stderr {
                let _ = (&mut stderr).take(64 * 1024).read_to_end(&mut said);
                let _ = io::copy(&mut stderr, &mut io::sink());
            }
            let status = child.wait();
            *ended
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((status, said));
            let _ = tell.send(());
        })
    };
    stop.tell(tell);
    let woke = heard.recv_timeout(TOOL_TIME);
    let finished = ended
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    let Some((status, said)) = finished else {
        kill_group(pid);
        let _ = waiter.join();
        return Err(match woke {
            Ok(()) => failed(archive, "unpacking was stopped"),
            Err(_) => failed(archive, "unpacking took too long"),
        });
    };
    let _ = waiter.join();
    let status = status.map_err(|error| failed(archive, error))?;
    if status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&said);
    let line = said
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("it couldn't be opened");
    Err(failed(archive, line))
}

fn tool_command(archive: &Path, folder: &Path, format: Format) -> Result<Command, String> {
    let missing = |tool: &str| {
        failed(
            archive,
            format!("opening it needs {tool}, which isn't installed"),
        )
    };
    let mut command = match format {
        Format::OtherTar => {
            let tar = installed(&["tar"]).ok_or_else(|| missing("tar"))?;
            let mut command = Command::new(tar);
            command.arg("-xf").arg(archive).arg("-C").arg(folder);
            return Ok(command);
        }
        Format::SevenZip | Format::Rar => {
            let seven = installed(&["7z", "7zz", "7za"]);
            let unar = installed(&["unar"]);
            let (first, second) = if format == Format::Rar {
                (unar, seven)
            } else {
                (seven, unar)
            };
            match first.or(second) {
                Some(tool) if tool.file_stem().is_some_and(|stem| stem == "unar") => {
                    let mut command = Command::new(tool);
                    command
                        .arg("-quiet")
                        .arg("-no-directory")
                        .arg("-output-directory")
                        .arg(folder);
                    command
                }
                Some(tool) => {
                    let mut command = Command::new(tool);
                    command
                        .arg("x")
                        .arg("-y")
                        .arg(format!("-o{}", folder.display()));
                    command
                }
                None => return Err(missing("7-Zip or The Unarchiver")),
            }
        }
        Format::Zip | Format::Tar | Format::TarGz => {
            return Err(failed(archive, "Files opens it itself"))
        }
    };
    command.arg(archive);
    Ok(command)
}

/// Answers how many items it took out.
fn tidy_tool_output(folder: &Path, limits: Limits, stop: &Stop) -> io::Result<u64> {
    let mut tally = Tally::default();
    walk::walk(folder, Access::Write, walk::WalkFor::Files, &mut |step| {
        if stop.stopped() {
            return Err(gated::cancelled());
        }
        tally.entries += 1;
        if tally.entries > limits.entries {
            return Err(too_many());
        }
        match step.item.kind {
            ItemKind::Link => {
                let target = step.dir.read_link(&step.item.name)?;
                if !link_stays_inside(step.depth, &target) {
                    step.dir.remove_file(&step.item.name)?;
                    tally.skipped += 1;
                }
            }
            ItemKind::Other => {
                step.dir.remove_file(&step.item.name)?;
                tally.skipped += 1;
            }
            ItemKind::File => {
                tally.bytes = tally.bytes.saturating_add(step.item.len);
                if tally.bytes > limits.bytes {
                    return Err(too_big());
                }
            }
            ItemKind::Dir => {}
        }
        Ok(walk::WalkFlow::Continue)
    })?;
    Ok(tally.skipped)
}

fn refuse_place(place: &Path, refuse: Refuse) -> io::Result<()> {
    match refuse(place) {
        Some(what) => Err(io::Error::other(format!(
            "unpacking it here would add or change {what}, so nothing was unpacked"
        ))),
        None => Ok(()),
    }
}

/// Looks at everything unpacked into `root` as it will be once that is at `place`.
fn refuse_inside(root: &CheckedDir, place: &Path, refuse: Refuse) -> io::Result<()> {
    refuse_place(place, refuse)?;
    walk::walk(
        root.path(),
        Access::Read,
        walk::WalkFor::Files,
        &mut |step| match refuse(&place.join(step.relative)) {
            Some(what) => Err(refused(step.relative, &what)),
            None => Ok(walk::WalkFlow::Continue),
        },
    )
}

/// Gives the new folder its name, or the next free one, once nothing in it is refused there.
fn take_name(
    parent: &CheckedDir,
    made: &OsStr,
    root: &CheckedDir,
    stem: &str,
    refuse: Option<Refuse>,
) -> io::Result<OsString> {
    let Some(refuse) = refuse else {
        return place::rename_keep_both(parent, made, parent, OsStr::new(stem));
    };
    for name in files_gate::names_like(stem) {
        let name = OsString::from(name);
        if files_gate::holds(parent, &name)? {
            continue;
        }
        if name != stem {
            refuse_inside(root, &parent.path().join(&name), refuse)?;
        }
        match place::rename_new(parent, made, parent, &name) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("every name like that one is taken"))
}

/// Unpacks into `root`, which will be at `place` once it is whole, and answers how many items were
/// left out.
fn fill(
    file: File,
    archive: &Path,
    root: &CheckedDir,
    place: &Path,
    format: Format,
    only: Option<HashSet<PathBuf>>,
    op: &mut Op,
) -> Result<u64, String> {
    let stop = op.stop();
    let refuse = op.refuses();
    let mark = Mark::of(&file).map_err(|error| failed(archive, io_text(&error)))?;
    if let Some(mark) = &mark {
        mark.put_on_folder(root)
            .map_err(|error| failed(archive, io_text(&error)))?;
    }
    let limits = Limits::for_folder(root.path());
    let some = only.is_some();
    let read_here = matches!(format, Format::Zip | Format::Tar | Format::TarGz);
    let unpacked = if read_here || some {
        let mut progress = |bytes: u64, item: &str| op.advance(bytes, item);
        let mut into = Unpacker::new(root, limits, &stop, &mut progress)
            .with_links()
            .only(only)
            .refusing(place.to_path_buf(), refuse)
            .marked(mark);
        let read = if format == Format::Zip {
            unpack_zip(file, &mut into)
        } else {
            super::archive_look::as_tar(file, archive, format, &stop, |tar| {
                unpack_tar(tar, &mut into)
            })
        };
        read.and_then(|()| {
            if some && into.picked == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "what you picked isn't in it any more",
                ));
            }
            Ok(into.tally.skipped)
        })
    } else {
        drop(file);
        run_tool(archive, tool_command(archive, root.path(), format)?, &stop)?;
        tidy_tool_output(root.path(), limits, &stop).and_then(|left_out| {
            if let Some(refuse) = refuse {
                refuse_inside(root, place, refuse)?;
            }
            if let Some(mark) = &mark {
                mark.put_inside(root, &mut || !stop.stopped())?;
            }
            Ok(left_out)
        })
    };
    unpacked.map_err(|error| {
        if files_gate::is_cancel(&error) {
            failed(archive, "unpacking was stopped")
        } else {
            failed(archive, io_text(&error))
        }
    })
}

/// Answers with the folder it made and how many of the archive's items couldn't be put in it.
pub(crate) fn extract(window: &str, archive: &Path, op: &mut Op) -> Result<(PathBuf, u64), String> {
    extract_only(window, archive, None, op)
}

/// As `extract`, for some of the items, each with all it holds, where it was in the archive.
pub(crate) fn extract_some(
    window: &str,
    archive: &Path,
    items: &[String],
    op: &mut Op,
) -> Result<(PathBuf, u64), String> {
    let only = items
        .iter()
        .map(|item| safe_relative(item).ok_or_else(|| failed(archive, outside())))
        .collect::<Result<HashSet<_>, String>>()?;
    if only.is_empty() {
        return Err("Choose something to extract.".into());
    }
    extract_only(window, archive, Some(only), op)
}

fn extract_only(
    window: &str,
    archive: &Path,
    only: Option<HashSet<PathBuf>>,
    op: &mut Op,
) -> Result<(PathBuf, u64), String> {
    let told = |error: io::Error| failed(archive, io_text(&error));
    let name = display_name(archive);
    let (format, stem) =
        format_of(&name).ok_or_else(|| failed(archive, "it isn't an archive Files can open"))?;
    let stem = if stem.trim().is_empty() {
        "Archive"
    } else {
        stem
    };
    let (folder_path, _) = gated::split(archive).map_err(told)?;
    let parent = files_gate::dir(folder_path, Access::Write).map_err(told)?;
    let file = files_gate::open_read(archive).map_err(told)?;
    let place = parent.path().join(stem);
    if let Some(refuse) = op.refuses() {
        refuse_place(&place, refuse).map_err(told)?;
    }
    op.set_total(file.metadata().map(|meta| meta.len()).unwrap_or(0));
    let made = Unfinished::new(parent.path());
    parent.create_dir(made.name()).map_err(told)?;
    let root = parent.child(made.name(), Access::Write).map_err(told)?;
    let left_out = fill(file, archive, &root, &place, format, only, op)?;
    let landed = take_name(&parent, made.name(), &root, stem, op.refuses()).map_err(told)?;
    let folder = folder_path.join(landed);
    record(window, "Extract", Change::Created(folder.clone()));
    super::search::note_added(&folder);
    Ok((folder, left_out))
}

pub(crate) fn compress(window: &str, sources: &[PathBuf], op: &mut Op) -> Result<PathBuf, String> {
    let first = sources
        .first()
        .ok_or_else(|| "Choose something to compress.".to_owned())?;
    let told = |error: io::Error| failed(first, io_text(&error));
    let (folder, _) = gated::split(first).map_err(told)?;
    let dir = files_gate::dir(folder, Access::Write).map_err(told)?;
    for source in sources {
        let (parent, name) = files_gate::parent(source, Access::Read).map_err(told)?;
        if place::sits_in(&dir, &parent, &name) {
            return Err(failed(
                source,
                "a folder can't be put in a zip inside itself",
            ));
        }
    }
    let name = match sources {
        [one] => format!("{}.zip", display_name(one)),
        _ => "Archive.zip".to_owned(),
    };
    let stop = op.stop();
    let total = sources
        .iter()
        .filter_map(|source| {
            walk::tree_size_checked(source, walk::WalkFor::Files, &|| stop.stopped()).ok()
        })
        .map(|(bytes, _)| bytes)
        .sum();
    op.set_total(total);
    let zip = Unfinished::new(dir.path());
    let mut progress = |bytes: u64, item: &str| op.advance(bytes, item);
    let made = pack(
        sources,
        &dir,
        Naming::Exact(&zip.name().to_string_lossy()),
        walk::WalkFor::Files,
        &stop,
        &mut progress,
    )
    .and_then(|_| place::rename_keep_both(&dir, zip.name(), &dir, OsStr::new(&name)));
    match made {
        Ok(landed) => {
            let target = folder.join(landed);
            record(window, "Compress", Change::Created(target.clone()));
            super::search::note_added(&target);
            Ok(target)
        }
        Err(error) if files_gate::is_cancel(&error) => {
            Err(failed(first, "compressing was stopped"))
        }
        Err(error) => Err(told(error)),
    }
}

#[cfg(test)]
#[path = "compress_tests.rs"]
mod compress_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_told_by_their_ending() {
        assert_eq!(format_of("Photos.zip"), Some((Format::Zip, "Photos")));
        assert_eq!(format_of("src.tar.gz"), Some((Format::TarGz, "src")));
        assert_eq!(format_of("src.TGZ"), Some((Format::TarGz, "src")));
        assert_eq!(format_of("src.tar.xz"), Some((Format::OtherTar, "src")));
        assert_eq!(format_of("old.rar"), Some((Format::Rar, "old")));
        assert_eq!(format_of("notes.txt"), None);
    }

    #[test]
    fn links_made_by_a_tool_stay_inside() {
        assert!(link_stays_inside(0, Path::new("a/b")));
        assert!(link_stays_inside(1, Path::new("../b")));
        assert!(!link_stays_inside(0, Path::new("../b")));
        assert!(!link_stays_inside(3, Path::new("/etc/passwd")));
        assert!(!link_stays_inside(0, Path::new("in/../../etc")));
        assert!(!link_stays_inside(1, Path::new("in/..")));
    }
}
