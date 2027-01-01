//! What the tests of this module share: places in temporary folders, and a WebDAV server on this
//! computer that keeps its files in memory.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use misty_core::sources::store::{self, Seen};

use super::*;
use crate::server_api::fake_server::{self, Fake, Reply};

/// The places of this run of the tests, in a temporary folder of their own.
pub(super) fn opened() -> &'static Sources {
    let dir = scratch("misty-sources-data-");
    cloud::set_credentials(|_, _| Ok(BTreeMap::new()));
    Sources::open(&dir).unwrap()
}

pub(super) fn scratch(prefix: &str) -> PathBuf {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .unwrap()
        .keep();
    std::fs::canonicalize(dir).unwrap()
}

pub(super) fn folder_place(name: &str, contents: bool) -> (PathBuf, Source) {
    let root = scratch("misty-sources-");
    let origin = Origin::Local {
        path: root.clone(),
        volume: None,
    };
    let source = opened()
        .add(SourceKind::Folder, name, origin, contents)
        .unwrap();
    (root, source)
}

pub(super) fn far_place(name: &str, endpoint: &str) -> Source {
    let origin = Origin::Cloud {
        service: "webdav".into(),
        account: name.into(),
        root: String::new(),
        options: BTreeMap::from([("endpoint".to_owned(), endpoint.to_owned())]),
    };
    opened()
        .add(SourceKind::Network, name, origin, false)
        .unwrap()
}

/// Puts files in a place's store as its indexing would, without touching the disk.
pub(super) fn indexed(source: &Source, files: &[(&str, u64, Option<&str>)]) -> Arc<store::Store> {
    let kept = opened().store(&source.id).unwrap();
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    for (path, size, _) in files {
        let mut folder = store::parent_of(path);
        while !folder.is_empty() {
            let entry = known(folder, store::FOLDER, 0);
            seen.insert(folder.to_owned(), entry);
            folder = store::parent_of(folder);
        }
        seen.insert((*path).to_owned(), known(path, store::FILE, *size));
    }
    let seen: Vec<Seen> = seen.into_values().collect();
    kept.put(kept.begin_walk().unwrap(), &seen).unwrap();
    for (path, _, content) in files {
        if content.is_some() {
            kept.set_content(path, *content, 2).unwrap();
        }
    }
    kept
}

fn known(path: &str, kind: i64, size: u64) -> Seen {
    Seen {
        path: path.to_owned(),
        kind,
        size,
        modified: 1,
        inode: None,
    }
}

/// The same, with the files themselves too.
pub(super) fn written(source: &Source, root: &Path, files: &[(&str, &[u8], Option<&str>)]) {
    for (path, bytes, _) in files {
        let full = store::absolute(root, path).unwrap();
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, bytes).unwrap();
    }
    let files: Vec<_> = files
        .iter()
        .map(|(path, bytes, content)| (*path, bytes.len() as u64, *content))
        .collect();
    indexed(source, &files);
}

/// A path to what is there: bytes, or nothing for a folder.
pub(super) type Kept = Arc<Mutex<BTreeMap<String, Option<Vec<u8>>>>>;

fn prop(path: &str, bytes: Option<&[u8]>) -> String {
    let kind = match bytes {
        None => "<D:resourcetype><D:collection/></D:resourcetype>".to_owned(),
        Some(bytes) => format!(
            "<D:resourcetype/><D:getcontentlength>{}</D:getcontentlength><D:getetag>\"{}\"</D:getetag>",
            bytes.len(),
            blake3::hash(bytes).to_hex()
        ),
    };
    let slash = if bytes.is_none() { "/" } else { "" };
    format!(
        "<D:response><D:href>/{path}{slash}</D:href><D:propstat><D:prop><D:getlastmodified>Mon, 01 Jan 2024 00:00:00 GMT</D:getlastmodified>{kind}</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>"
    )
}

/// Every path at or below one.
fn whole(files: &BTreeMap<String, Option<Vec<u8>>>, path: &str) -> Vec<String> {
    let below = format!("{path}/");
    files
        .keys()
        .filter(|at| *at == path || at.starts_with(&below))
        .cloned()
        .collect()
}

/// The path as it is spelled there, part by part, when a disk finds it however it is written.
fn spelled(files: &BTreeMap<String, Option<Vec<u8>>>, path: &str, folds: bool) -> String {
    let mut found = String::new();
    for name in path.split('/').filter(|_| folds) {
        let next = if found.is_empty() {
            name.to_owned()
        } else {
            format!("{found}/{name}")
        };
        let same = files.keys().find(|at| store::same_name(at, &next));
        found = same.cloned().unwrap_or(next);
    }
    if folds {
        found
    } else {
        path.to_owned()
    }
}

/// Starts the server, with `/` as its top folder. It won't give out a file named "unreadable", and
/// one named "restless" is another version each time it was read.
pub(super) async fn webdav() -> (Fake, Kept) {
    webdav_where(false).await
}

/// The same server, on a disk that takes no note of capitals when `folds`.
pub(super) async fn webdav_where(folds: bool) -> (Fake, Kept) {
    let kept: Kept = Arc::new(Mutex::new(BTreeMap::from([(String::new(), None)])));
    let files = kept.clone();
    let fake = fake_server::start(move |seen, origin| {
        let mut files = files.lock().unwrap();
        let path = spelled(&files, seen.decoded_path().trim_matches('/'), folds);
        let status = match seen.method.as_str() {
            "PROPFIND" => {
                let Some(item) = files.get(&path) else {
                    return Reply::bytes(404, b"");
                };
                let mut body = prop(&path, item.as_deref());
                if seen.header("depth") == Some("1") {
                    for (at, item) in files.iter() {
                        if !at.is_empty() && *at != path && store::parent_of(at) == path {
                            body += &prop(at, item.as_deref());
                        }
                    }
                }
                let xml = format!(
                    "<?xml version=\"1.0\"?><D:multistatus xmlns:D=\"DAV:\">{body}</D:multistatus>"
                );
                return Reply::bytes(207, xml.as_bytes()).with("content-type", "application/xml");
            }
            "GET" => {
                let Some(Some(bytes)) = files.get(&path).cloned() else {
                    return Reply::bytes(404, b"");
                };
                if path.ends_with("unreadable") {
                    return Reply::bytes(403, b"");
                }
                if path.ends_with("restless") {
                    files.insert(path, Some(bytes.iter().map(|byte| byte ^ 1).collect()));
                }
                let range = seen.header("range").and_then(|range| {
                    let (start, end) = range.strip_prefix("bytes=")?.split_once('-')?;
                    Some((start.parse::<usize>().ok()?, end.parse::<usize>().ok()?))
                });
                return match range {
                    Some((start, end)) => {
                        Reply::bytes(206, &bytes[start..bytes.len().min(end + 1)])
                    }
                    None => Reply::bytes(200, &bytes),
                };
            }
            "PUT" => {
                files.insert(path, Some(seen.body.clone()));
                201
            }
            "MKCOL" if files.contains_key(&path) => 405,
            "MKCOL" => {
                files.insert(path, None);
                201
            }
            "MOVE" => {
                let to = seen.header("destination").unwrap_or("");
                let to = to.trim_start_matches(origin).trim_matches('/');
                let to = percent_encoding::percent_decode_str(to)
                    .decode_utf8_lossy()
                    .into_owned();
                if files.contains_key(&to) {
                    412
                } else if files.contains_key(&path) {
                    for at in whole(&files, &path) {
                        if let Some(item) = files.remove(&at) {
                            files.insert(format!("{to}{}", &at[path.len()..]), item);
                        }
                    }
                    201
                } else {
                    404
                }
            }
            "DELETE" => {
                for at in whole(&files, &path) {
                    files.remove(&at);
                }
                204
            }
            _ => 405,
        };
        Reply::bytes(status, b"")
    })
    .await;
    (fake, kept)
}
