//! Looks inside an archive without unpacking it: what it holds, and the bytes of one file in it for
//! a preview. A zip is read by its own list. Everything else is read as a tar: gzipped ones here,
//! and the kinds only a tool on this computer reads (7z, rar, tar.bz2, tar.xz) as the plain tar
//! that tool writes out, so nothing in them ever reaches the disk. What an archive says of itself
//! isn't trusted: the items listed, their depth, the bytes read through and the time all have an
//! end, and an item that would land outside the archive's folder is left out and counted.
use std::{
    collections::HashSet,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::UNIX_EPOCH,
};

use chrono::TimeZone;
use misty_core::files::disk::CheckedFile as File;
use serde::Serialize;
use zip::ZipArchive;

use super::archive::{outside, safe_relative, too_big, unreadable};
use super::compress::{alone, format_of, installed, kill_group, Format, TOOL_TIME};
use super::entry::FileKind;
use super::info::FileHead;
use super::listing::io_text;
use super::progress::Stop;
use super::{display_name, failed, files_gate, gated};

const LISTED_MOST: usize = 20_000;
const DEEPEST: usize = 64;
const LONGEST_NAME: usize = 4096;
/// How much is read through to list or find something, once unpacked.
const THROUGH_MOST: u64 = 8 << 30;
/// The largest file in an archive that is previewed.
const SHOWN_MOST: u64 = 32 << 20;
const HEAD_MOST: u64 = 1 << 20;

/// Its path is its place in the archive, with a slash between names. A locked one needs a password,
/// which Files can't open.
#[derive(Clone, Debug, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveItem {
    pub path: String,
    pub kind: FileKind,
    #[ts(type = "number")]
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub modified_ms: Option<i64>,
    pub locked: bool,
}

/// `left_out` counts what isn't shown, since it would land outside the archive's folder or isn't a
/// file, folder or link. `cut` says there is more in it than is listed.
#[derive(Debug, Default, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveLook {
    pub items: Vec<ArchiveItem>,
    #[ts(type = "number")]
    pub left_out: u64,
    pub cut: bool,
}

/// An item's place in the archive as one text, which is how the page names it.
fn placed(relative: &Path) -> Option<String> {
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    let text = parts.join("/");
    (parts.len() <= DEEPEST && text.len() <= LONGEST_NAME).then_some(text)
}

#[derive(Default)]
struct Looking {
    look: ArchiveLook,
    seen: HashSet<String>,
}

impl Looking {
    fn add(&mut self, name: &str, item: impl FnOnce(String) -> Option<ArchiveItem>) {
        let relative = safe_relative(name);
        if relative
            .as_ref()
            .is_some_and(|relative| relative.starts_with("__MACOSX"))
        {
            return;
        }
        match relative.as_deref().and_then(placed).and_then(item) {
            // Unpacking keeps the first of two items at one place, so that is the one shown.
            Some(item) if self.seen.insert(item.path.clone()) => self.look.items.push(item),
            Some(item) if item.kind == FileKind::Folder => {}
            _ => self.look.left_out += 1,
        }
    }

    fn full(&mut self) -> bool {
        self.look.cut = self.look.items.len() >= LISTED_MOST;
        self.look.cut
    }
}

fn zip_ms(time: Option<zip::DateTime>) -> Option<i64> {
    let time = time?;
    chrono::Local
        .with_ymd_and_hms(
            i32::from(time.year()),
            u32::from(time.month()),
            u32::from(time.day()),
            u32::from(time.hour()),
            u32::from(time.minute()),
            u32::from(time.second()),
        )
        .earliest()
        .map(|time| time.timestamp_millis())
}

fn look_in_zip(file: File, stop: &Stop, found: &mut Looking) -> io::Result<()> {
    let mut zip = ZipArchive::new(file).map_err(unreadable)?;
    for index in 0..zip.len() {
        if stop.stopped() {
            return Err(gated::cancelled());
        }
        if found.full() {
            break;
        }
        let Ok(entry) = zip.by_index_raw(index) else {
            found.look.left_out += 1;
            continue;
        };
        let kind = if entry.is_dir() {
            FileKind::Folder
        } else if entry.is_symlink() {
            FileKind::Link
        } else {
            FileKind::File
        };
        found.add(entry.name(), |path| {
            Some(ArchiveItem {
                path,
                kind,
                size: if kind == FileKind::File {
                    entry.size()
                } else {
                    0
                },
                modified_ms: zip_ms(entry.last_modified()),
                locked: entry.encrypted(),
            })
        });
    }
    Ok(())
}

fn tar_kind(kind: tar::EntryType) -> Option<FileKind> {
    if kind.is_dir() {
        Some(FileKind::Folder)
    } else if kind.is_symlink() {
        Some(FileKind::Link)
    } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() || kind.is_hard_link()
    {
        Some(FileKind::File)
    } else {
        None
    }
}

fn look_in_tar(tar: &mut dyn Read, stop: &Stop, found: &mut Looking) -> io::Result<()> {
    let mut tar = tar::Archive::new(Through::new(tar, stop));
    for entry in tar.entries()? {
        if found.full() {
            break;
        }
        let entry = entry?;
        let header = entry.header();
        if header.entry_type().is_pax_global_extensions() {
            continue;
        }
        let kind = tar_kind(header.entry_type());
        let modified_ms = header
            .mtime()
            .ok()
            .and_then(|at| i64::try_from(at).ok())
            .and_then(|at| at.checked_mul(1000));
        let name = entry.path()?.to_string_lossy().into_owned();
        found.add(&name, |path| {
            Some(ArchiveItem {
                path,
                kind: kind?,
                size: if kind == Some(FileKind::File) {
                    entry.size()
                } else {
                    0
                },
                modified_ms,
                locked: false,
            })
        });
    }
    Ok(())
}

/// Stops a read that was cancelled, or that has gone through more than anyone would wait for.
struct Through<'a> {
    from: &'a mut dyn Read,
    left: u64,
    stop: &'a Stop,
}

impl<'a> Through<'a> {
    fn new(from: &'a mut dyn Read, stop: &'a Stop) -> Self {
        Self {
            from,
            left: THROUGH_MOST,
            stop,
        }
    }
}

impl Read for Through<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.stop.stopped() {
            return Err(io::Error::other(STOPPED));
        }
        if self.left == 0 {
            return Err(too_big());
        }
        let most = usize::try_from(self.left).unwrap_or(usize::MAX);
        let most = most.min(buffer.len());
        let read = self.from.read(&mut buffer[..most])?;
        self.left -= read as u64;
        Ok(read)
    }
}

// An interrupted read is tried again by whoever reads, so a stopped one can't be told that way.
const STOPPED: &str = "looking inside it was stopped";

/// The command that writes the archive to its output as a plain tar.
fn tool_as_tar(archive: &Path, format: Format) -> io::Result<Command> {
    let whole = installed(&["bsdtar"]).or_else(|| {
        cfg!(any(target_os = "macos", windows))
            .then(|| installed(&["tar"]))
            .flatten()
    });
    if let Some(tool) = whole {
        let mut from = std::ffi::OsString::from("@");
        from.push(archive);
        let mut command = Command::new(tool);
        command.arg("-cf").arg("-").arg(from);
        return Ok(command);
    }
    let name = display_name(archive).to_ascii_lowercase();
    let opener = match format {
        Format::OtherTar if name.ends_with("xz") => "xz",
        Format::OtherTar => "bzip2",
        _ => "bsdtar",
    };
    let tool = (format == Format::OtherTar)
        .then(|| installed(&[opener]))
        .flatten()
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("looking inside it needs {opener}, which isn't installed"),
            )
        })?;
    let mut command = Command::new(tool);
    command.arg("-dc").arg(archive);
    Ok(command)
}

fn through_tool<T>(
    mut command: Command,
    stop: &Stop,
    with: impl FnOnce(&mut dyn Read) -> io::Result<T>,
) -> io::Result<T> {
    const SAID_MOST: u64 = 64 * 1024;
    const REST_MOST: u64 = 1 << 20;
    alone(&mut command);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pid = child.id();
    let (Some(mut out), Some(mut errors)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(io::Error::other("the tool that opens it didn't start"));
    };
    let said = std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = (&mut errors).take(SAID_MOST).read_to_end(&mut said);
        let _ = io::copy(&mut errors, &mut io::sink());
        said
    });
    let finished = Arc::new(AtomicBool::new(false));
    let (tell, heard) = mpsc::channel::<()>();
    let watcher = {
        let finished = finished.clone();
        std::thread::spawn(move || {
            let _ = heard.recv_timeout(TOOL_TIME);
            if !finished.load(Ordering::SeqCst) {
                kill_group(pid);
            }
        })
    };
    stop.tell(tell.clone());
    let read = with(&mut out);
    if read.is_ok() {
        let _ = io::copy(&mut (&mut out).take(REST_MOST), &mut io::sink());
    }
    drop(out);
    finished.store(true, Ordering::SeqCst);
    let _ = tell.send(());
    let _ = watcher.join();
    // The child isn't waited for yet, so its id can't belong to anything else.
    if read.is_err() {
        kill_group(pid);
        let _ = child.kill();
    }
    let ended = child.wait()?;
    let said = said.join().unwrap_or_default();
    if stop.stopped() {
        return Err(gated::cancelled());
    }
    if ended.success() {
        return read;
    }
    let said = String::from_utf8_lossy(&said);
    let line = said.lines().map(str::trim).find(|line| !line.is_empty());
    match (read, line) {
        (_, Some(line)) => Err(io::Error::other(line.to_owned())),
        (Err(error), None) => Err(error),
        (Ok(_), None) => Err(io::Error::other("it couldn't be read to its end")),
    }
}

/// Reads any archive but a zip as a plain tar.
pub(super) fn as_tar<T>(
    file: File,
    archive: &Path,
    format: Format,
    stop: &Stop,
    with: impl FnOnce(&mut dyn Read) -> io::Result<T>,
) -> io::Result<T> {
    match format {
        Format::Zip => Err(io::Error::other("a zip isn't read as a tar")),
        Format::Tar => with(&mut io::BufReader::new(file)),
        Format::TarGz => with(&mut flate2::read::GzDecoder::new(io::BufReader::new(file))),
        Format::OtherTar | Format::SevenZip | Format::Rar => {
            drop(file);
            through_tool(tool_as_tar(archive, format)?, stop, with)
        }
    }
}

fn opened(archive: &Path) -> io::Result<(File, Format)> {
    let name = display_name(archive);
    let (format, _) = format_of(&name).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "it isn't an archive Files can open",
        )
    })?;
    Ok((files_gate::open_read(archive)?, format))
}

pub(crate) fn look(archive: &Path, stop: &Stop) -> Result<ArchiveLook, String> {
    let told = |error: io::Error| failed(archive, io_text(&error));
    let (file, format) = opened(archive).map_err(told)?;
    let mut found = Looking::default();
    let read = if format == Format::Zip {
        look_in_zip(file, stop, &mut found)
    } else {
        as_tar(file, archive, format, stop, |tar| {
            look_in_tar(tar, stop, &mut found)
        })
    };
    if stop.stopped() {
        return Err(failed(archive, STOPPED));
    }
    match read {
        Err(error) if found.look.items.is_empty() => return Err(told(error)),
        Err(_) => found.look.cut = true,
        Ok(()) => {}
    }
    Ok(found.look)
}

fn found_in_zip(file: File, wanted: &Path, most: u64) -> io::Result<Option<Vec<u8>>> {
    let mut zip = ZipArchive::new(file).map_err(unreadable)?;
    let index = (0..zip.len()).find(|index| {
        zip.name_for_index(*index)
            .and_then(safe_relative)
            .is_some_and(|relative| relative == wanted)
    });
    let Some(index) = index else {
        return Ok(None);
    };
    let entry = zip.by_index(index).map_err(unreadable)?;
    if entry.is_dir() || entry.is_symlink() {
        return Ok(None);
    }
    start_of(entry, most).map(Some)
}

fn found_in_tar(
    tar: &mut dyn Read,
    stop: &Stop,
    wanted: &Path,
    most: u64,
) -> io::Result<Option<Vec<u8>>> {
    let mut tar = tar::Archive::new(Through::new(tar, stop));
    for entry in tar.entries()? {
        let entry = entry?;
        if safe_relative(&entry.path()?.to_string_lossy()).as_deref() != Some(wanted) {
            continue;
        }
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse()) {
            return Ok(None);
        }
        return start_of(entry, most).map(Some);
    }
    Ok(None)
}

fn start_of(from: impl Read, most: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Up to `most` bytes of one file in the archive.
fn bytes_of(archive: &Path, item: &str, most: u64) -> io::Result<Vec<u8>> {
    let wanted = safe_relative(item).ok_or_else(outside)?;
    let (file, format) = opened(archive)?;
    let found = if format == Format::Zip {
        found_in_zip(file, &wanted, most)?
    } else {
        let stop = Stop::default();
        let mut found = None;
        let read = as_tar(file, archive, format, &stop, |tar| {
            found = found_in_tar(tar, &stop, &wanted, most)?;
            Ok(())
        });
        // Finding it ends the read early, which the tool may take for a failure of its own.
        if found.is_none() {
            read?;
        }
        found
    };
    found.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "that file isn't in the archive any more",
        )
    })
}

/// The start of a file in the archive, for a text preview.
pub(crate) fn head(archive: &Path, item: &str, limit: u64) -> Result<FileHead, String> {
    let limit = limit.clamp(1, HEAD_MOST);
    let mut bytes = bytes_of(archive, item, limit + 1)
        .map_err(|error| failed(Path::new(item), io_text(&error)))?;
    let truncated = bytes.len() as u64 > limit;
    bytes.truncate(limit as usize);
    Ok(FileHead {
        binary: bytes.contains(&0),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        truncated,
    })
}

type Shown = (String, Arc<Vec<u8>>);

/// The file last previewed, since a player asks for its parts one by one.
static LAST: Mutex<Option<Shown>> = Mutex::new(None);

/// A whole file in the archive, for a preview.
pub(crate) fn file(archive: &Path, item: &str) -> io::Result<Arc<Vec<u8>>> {
    let meta = files_gate::stat(archive)?;
    let changed = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let key = format!("{}\0{}\0{changed}\0{item}", archive.display(), meta.len());
    let last = || LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((kept, bytes)) = &*last() {
        if *kept == key {
            return Ok(bytes.clone());
        }
    }
    let bytes = bytes_of(archive, item, SHOWN_MOST + 1)?;
    if bytes.len() as u64 > SHOWN_MOST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "it's too big to preview without extracting it",
        ));
    }
    let bytes = Arc::new(bytes);
    *last() = Some((key, bytes.clone()));
    Ok(bytes)
}

/// The name of a file in an archive, if that is what the text says.
pub(super) fn named(item: &str) -> Option<PathBuf> {
    safe_relative(item)
}

#[cfg(test)]
#[path = "archive_look_tests.rs"]
mod archive_look_tests;
