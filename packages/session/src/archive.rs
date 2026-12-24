//! Zip archives on this phone: what is in one, unpacking it and making one, and a file's checksum. They
//! work on files the app already has in its own folders, whichever place those came from.
//!
//! What an archive says of itself isn't trusted: an item that would land outside its folder is left out
//! and counted, links are never made, and the bytes that really come out are what is counted.

use crate::storage::{going_on, to_the_end, Problem, Told, Transfer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Component, Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const LISTED_MOST: usize = 20_000;
const DEEPEST: usize = 64;
/// More than this doesn't belong on a phone, and an archive can say it is small and never end.
const UNPACKED_MOST: u64 = 8 << 30;
const PIECE: usize = 256 * 1024;

/// What goes into an archive, or came out of one. `path` has a slash between names.
#[derive(Deserialize, Serialize)]
pub struct Entry {
    path: String,
    folder: bool,
    /// Where its contents are on this phone. A folder has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Archive {
    Look {
        from: String,
    },
    /// Unpacks into a folder of the app's own. With `items` only those, each with all it holds.
    Unpack {
        from: String,
        into: String,
        items: Option<Vec<String>>,
        transfer: String,
    },
    Pack {
        entries: Vec<Entry>,
        to: String,
        transfer: String,
    },
    /// The SHA-256 of a file's contents.
    Sum {
        from: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    path: String,
    kind: &'static str,
    size: u64,
    /// Year, month, day, hour, minute and second, in no time zone, as a zip keeps it.
    modified: Option<[u16; 6]>,
    locked: bool,
}

fn unreadable(error: zip::result::ZipError) -> Problem {
    match error {
        zip::result::ZipError::Io(error) => error.into(),
        zip::result::ZipError::UnsupportedArchive(_) => {
            "It is packed in a way that Misty can\u{2019}t open on a phone.".into()
        }
        _ => "It is damaged, or it isn\u{2019}t a zip file.".into(),
    }
}

/// An item's place in the archive's own folder, or nothing when it would land outside.
fn inside(name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut path = PathBuf::new();
    for part in Path::new(&name).components() {
        match part {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    let depth = path.components().count();
    (depth > 0 && depth <= DEEPEST).then_some(path)
}

/// What a Mac adds for itself, which nobody put in.
fn is_junk(path: &Path) -> bool {
    path.starts_with("__MACOSX") || path.file_name().is_some_and(|name| name == ".DS_Store")
}

fn open(from: &str) -> Told<ZipArchive<BufReader<File>>> {
    ZipArchive::new(BufReader::new(File::open(from)?)).map_err(unreadable)
}

fn look(from: &str, stopped: &AtomicBool) -> Told<Value> {
    let mut zip = open(from)?;
    let mut items: Vec<Item> = Vec::new();
    let mut seen = HashSet::new();
    let mut left_out = 0;
    let mut cut = false;
    for index in 0..zip.len() {
        going_on(stopped)?;
        if items.len() >= LISTED_MOST {
            cut = true;
            break;
        }
        let Ok(entry) = zip.by_index_raw(index) else {
            left_out += 1;
            continue;
        };
        let Some(path) = inside(entry.name()) else {
            left_out += 1;
            continue;
        };
        if is_junk(&path) {
            continue;
        }
        let folder = entry.is_dir();
        if entry.is_symlink() || !seen.insert(path.clone()) {
            left_out += u64::from(!folder);
            continue;
        }
        items.push(Item {
            path: path.to_string_lossy().into_owned(),
            kind: if folder { "folder" } else { "file" },
            size: if folder { 0 } else { entry.size() },
            modified: entry.last_modified().map(|at| {
                [
                    at.year(),
                    at.month().into(),
                    at.day().into(),
                    at.hour().into(),
                    at.minute().into(),
                    at.second().into(),
                ]
            }),
            locked: entry.encrypted(),
        });
    }
    Ok(json!({ "items": items, "leftOut": left_out, "cut": cut }))
}

/// Copies to the end of `from`, and says how much that was.
fn copy(
    from: &mut impl Read,
    to: &mut impl Write,
    stopped: &AtomicBool,
    mut most: u64,
    mut told: impl FnMut(u64),
) -> Told<u64> {
    let mut piece = vec![0; PIECE];
    let mut all = 0;
    loop {
        going_on(stopped)?;
        let read = from.read(&mut piece)?;
        if read == 0 {
            return Ok(all);
        }
        if read as u64 > most {
            return Err("It unpacks to more than Misty takes on a phone.".into());
        }
        most -= read as u64;
        to.write_all(&piece[..read])?;
        all += read as u64;
        told(all);
    }
}

fn unpack(
    from: &str,
    into: &Path,
    items: Option<Vec<String>>,
    transfer: &Transfer,
    stopped: &AtomicBool,
) -> Told<Value> {
    let mut zip = open(from)?;
    let wanted: Option<Vec<PathBuf>> =
        items.map(|items| items.iter().filter_map(|item| inside(item)).collect());
    if wanted.as_ref().is_some_and(Vec::is_empty) {
        return Err("Choose something to extract.".into());
    }
    let mut total = 0;
    let mut chosen = Vec::new();
    let mut left_out = 0;
    let mut locked = 0;
    let mut seen = HashSet::new();
    for index in 0..zip.len() {
        let Ok(entry) = zip.by_index_raw(index) else {
            left_out += 1;
            continue;
        };
        let Some(path) = inside(entry.name()) else {
            left_out += u64::from(wanted.is_none());
            continue;
        };
        let is_wanted = wanted
            .as_ref()
            .is_none_or(|wanted| wanted.iter().any(|item| path.starts_with(item)));
        if !is_wanted || is_junk(&path) || (entry.is_dir() && !seen.insert(path.clone())) {
            continue;
        }
        if entry.encrypted() {
            locked += 1;
        } else if entry.is_symlink() || (!entry.is_dir() && !seen.insert(path.clone())) {
            left_out += 1;
        } else {
            total += if entry.is_dir() { 0 } else { entry.size() };
            chosen.push((index, path, entry.is_dir()));
        }
    }
    if chosen.is_empty() && locked > 0 {
        return Err("It is locked with a password, which Misty can\u{2019}t open.".into());
    }
    transfer.of(total);
    std::fs::create_dir_all(into)?;
    let mut made = Vec::new();
    let mut done = 0;
    for (index, path, folder) in chosen {
        going_on(stopped)?;
        let at = into.join(&path);
        let name = path.to_string_lossy().into_owned();
        if folder {
            std::fs::create_dir_all(&at)?;
            made.push(Entry {
                path: name,
                folder,
                at: None,
            });
            continue;
        }
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut entry = zip.by_index(index).map_err(unreadable)?;
        let mut file = File::create_new(&at)?;
        done += copy(
            &mut entry,
            &mut file,
            stopped,
            UNPACKED_MOST - done,
            |now| transfer.at(done + now),
        )?;
        made.push(Entry {
            path: name,
            folder,
            at: Some(at.to_string_lossy().into_owned()),
        });
    }
    Ok(json!({ "entries": made, "leftOut": left_out + locked }))
}

fn pack(entries: &[Entry], to: &str, transfer: &Transfer, stopped: &AtomicBool) -> Told<Value> {
    let total = entries
        .iter()
        .filter_map(|entry| std::fs::metadata(entry.at.as_ref()?).ok())
        .map(|about| about.len())
        .sum();
    transfer.of(total);
    let mut zip = ZipWriter::new(BufWriter::new(File::create(to)?));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut done = 0;
    for entry in entries {
        let path =
            inside(&entry.path).ok_or("One of the names can\u{2019}t be put in a zip file.")?;
        let name = path.to_string_lossy();
        let Some(at) = entry.at.as_ref().filter(|_| !entry.folder) else {
            zip.add_directory(name, options).map_err(unreadable)?;
            continue;
        };
        let mut file = File::open(at)?;
        let large = file.metadata()?.len() >= u64::from(u32::MAX);
        zip.start_file(name, options.large_file(large))
            .map_err(unreadable)?;
        done += copy(&mut file, &mut zip, stopped, u64::MAX, |now| {
            transfer.at(done + now)
        })?;
    }
    zip.finish().map_err(unreadable)?.flush()?;
    Ok(json!({ "size": std::fs::metadata(to)?.len() }))
}

struct Summing(Sha256);

impl Write for Summing {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn sum(from: &str, stopped: &AtomicBool) -> Told<Value> {
    let mut sum = Summing(Sha256::new());
    copy(&mut File::open(from)?, &mut sum, stopped, u64::MAX, |_| ())?;
    let hex: String = sum
        .0
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(json!(hex))
}

fn work(ask: Archive, stopped: &AtomicBool) -> Told<Value> {
    match ask {
        Archive::Look { from } => look(&from, stopped),
        Archive::Unpack {
            from,
            into,
            items,
            transfer,
        } => unpack(
            &from,
            Path::new(&into),
            items,
            &Transfer::new(transfer, 0),
            stopped,
        ),
        Archive::Pack {
            entries,
            to,
            transfer,
        } => {
            let made = pack(&entries, &to, &Transfer::new(transfer, 0), stopped);
            if made.is_err() {
                let _ = std::fs::remove_file(&to);
            }
            made
        }
        Archive::Sum { from } => sum(&from, stopped),
    }
}

pub async fn told(ask: Archive) -> Value {
    let done = to_the_end(|stopped: Arc<AtomicBool>| async move {
        tokio::task::spawn_blocking(move || work(ask, &stopped))
            .await
            .map_err(|_| Problem::from("Something went wrong. Try again."))?
    });
    match done.await {
        Ok(result) => json!({ "result": result }),
        Err(problem) => problem.told(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("misty-archive-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn what_was_packed_comes_out_the_same() {
        let folder = folder();
        std::fs::write(folder.join("a"), "hello").unwrap();
        let zip = text(&folder.join("made.zip"));
        let entries = vec![
            Entry {
                path: "Trip".into(),
                folder: true,
                at: None,
            },
            Entry {
                path: "Trip/a.txt".into(),
                folder: false,
                at: Some(text(&folder.join("a"))),
            },
        ];
        let made = told(Archive::Pack {
            entries,
            to: zip.clone(),
            transfer: "1".into(),
        })
        .await;
        assert!(made["result"]["size"].as_u64().unwrap() > 0, "{made}");
        let seen = told(Archive::Look { from: zip.clone() }).await;
        assert_eq!(seen["result"]["items"][1]["path"], "Trip/a.txt");
        assert_eq!(seen["result"]["items"][1]["size"], 5);
        let into = text(&folder.join("out"));
        let only = Some(vec!["Trip".to_owned()]);
        let out = told(Archive::Unpack {
            from: zip,
            into,
            items: only,
            transfer: "2".into(),
        })
        .await;
        assert_eq!(out["result"]["leftOut"], 0, "{out}");
        assert_eq!(
            std::fs::read_to_string(folder.join("out/Trip/a.txt")).unwrap(),
            "hello"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn a_file_that_is_no_zip_says_so() {
        let folder = folder();
        std::fs::write(folder.join("a.zip"), "not a zip").unwrap();
        let seen = told(Archive::Look {
            from: text(&folder.join("a.zip")),
        })
        .await;
        assert!(
            seen["detail"].as_str().unwrap().contains("damaged"),
            "{seen}"
        );
        let sum = told(Archive::Sum {
            from: text(&folder.join("a.zip")),
        })
        .await;
        assert_eq!(sum["result"].as_str().unwrap().len(), 64);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn nothing_lands_outside_its_folder() {
        assert_eq!(inside("./a\\b.txt"), Some(PathBuf::from("a/b.txt")));
        for name in ["../a", "/etc/a", "a/../../b", "", "."] {
            assert_eq!(inside(name), None, "{name}");
        }
    }
}
