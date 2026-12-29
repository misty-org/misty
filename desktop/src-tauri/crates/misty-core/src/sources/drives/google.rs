//! Google Drive (Drive API v3). Drive finds items by id, not by path, and lets two items in one
//! folder share a name, so a path is walked name by name and one that names two items is refused.
//! Google Docs and shortcuts have no bytes to copy: they are listed as online only.
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use reqwest::{header, Method, Url};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    account_named, address, handed, part, range, split, when, within, Account, Drive, Session,
};
use crate::sources::{
    cloud::Trashed,
    reach::{Boxed, Stat},
    sums::{plain_md5, SumKind},
    web, SourceError, SourceResult,
};

const FOLDER: &str = "application/vnd.google-apps.folder";
const FIELDS: &str = "id,name,mimeType,size,modifiedTime,md5Checksum,trashedTime,explicitlyTrashed";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    mime_type: String,
    size: Option<String>,
    modified_time: Option<String>,
    md5_checksum: Option<String>,
    trashed_time: Option<String>,
    /// It was put in the trash itself, not a folder it is in.
    #[serde(default)]
    explicitly_trashed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default)]
    files: Vec<Item>,
    next_page_token: Option<String>,
}

impl Item {
    fn folder(&self) -> bool {
        self.mime_type == FOLDER
    }

    fn stat(&self, path: &str) -> Stat {
        Stat {
            path: path.to_owned(),
            name: split(path).1.to_owned(),
            folder: self.folder(),
            size: self
                .size
                .as_deref()
                .and_then(|size| size.parse().ok())
                .unwrap_or(0),
            modified: when(self.modified_time.as_deref()),
            etag: self.md5_checksum.clone(),
            online_only: !self.folder()
                && self.mime_type.starts_with("application/vnd.google-apps."),
        }
    }
}

/// Whether a percent sign with `rest` after it would read as a slash, or as such a sign escaped.
fn like_a_slash(rest: &str) -> bool {
    let mut rest = rest;
    while let Some(inner) = rest.strip_prefix("25") {
        rest = inner;
    }
    rest.starts_with("2F")
}

/// A name may hold a slash there, which a path here can't, so it is written `%2F`. A name that
/// says `%2F` itself has its percent sign escaped, so each comes back as it was.
fn shown(name: &str) -> String {
    let mut shown = String::new();
    for (at, letter) in name.char_indices() {
        match letter {
            '/' => shown.push_str("%2F"),
            '%' if like_a_slash(&name[at + 1..]) => shown.push_str("%25"),
            other => shown.push(other),
        }
    }
    shown
}

fn real(name: &str) -> String {
    let mut real = String::new();
    let mut rest = name;
    while let Some(letter) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("%2F") {
            real.push('/');
            rest = after;
        } else if let Some(after) = rest.strip_prefix("%25").filter(|after| like_a_slash(after)) {
            real.push('%');
            rest = after;
        } else {
            real.push(letter);
            rest = &rest[letter.len_utf8()..];
        }
    }
    real
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub(super) struct Google {
    account: Arc<Account>,
    root: String,
    files: Url,
    uploads: Url,
    folders: Mutex<HashMap<String, String>>,
}

impl Google {
    pub(super) fn new(account: Account, root: String, base: &str) -> SourceResult<Self> {
        Ok(Self {
            account: Arc::new(account),
            root,
            files: address(&format!("{base}/drive/v3/files"))?,
            uploads: address(&format!("{base}/upload/drive/v3/files"))?,
            folders: Mutex::new(HashMap::new()),
        })
    }

    fn file(&self, id: &str) -> SourceResult<Url> {
        let mut url = self.files.clone();
        url.path_segments_mut()
            .map_err(|()| SourceError::Invalid("That isn't a web address.".into()))?
            .push(id);
        Ok(url)
    }

    /// A folder that moved or went is no longer at the paths remembered for it.
    fn forget_folders(&self) {
        self.folders
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    async fn set_trashed(&self, id: &str, trashed: bool) -> SourceResult<()> {
        let url = self.file(id)?;
        let response = self
            .account
            .send(true, |client| {
                client
                    .request(Method::PATCH, url.clone())
                    .json(&json!({ "trashed": trashed }))
            })
            .await?;
        self.forget_folders();
        if response.status().is_success() {
            Ok(())
        } else {
            Err(web::status_error(response.status()))
        }
    }

    async fn query(&self, query: &str) -> SourceResult<Vec<Item>> {
        let mut found = Vec::new();
        let mut next: Option<String> = None;
        loop {
            let fields = format!("nextPageToken,files({FIELDS})");
            let response = self
                .account
                .send(true, |client| {
                    let mut asked = client.get(self.files.clone()).query(&[
                        ("q", query),
                        ("fields", &fields),
                        ("pageSize", "1000"),
                        ("spaces", "drive"),
                    ]);
                    if let Some(token) = &next {
                        asked = asked.query(&[("pageToken", token)]);
                    }
                    asked
                })
                .await?;
            if !response.status().is_success() {
                return Err(web::status_error(response.status()));
            }
            let page: Page = web::json(response).await?;
            found.extend(page.files);
            match page.next_page_token {
                Some(token) => next = Some(token),
                None => return Ok(found),
            }
        }
    }

    async fn named(&self, parent: &str, name: &str) -> SourceResult<Option<Item>> {
        let query = format!(
            "{} in parents and name = {} and trashed = false",
            quoted(parent),
            quoted(&real(name))
        );
        // Drive matches names without regard to case.
        let mut found = self.query(&query).await?;
        found.retain(|item| shown(&item.name) == name);
        match found.len() {
            0 | 1 => Ok(found.pop()),
            _ => Err(SourceError::SharedName(name.to_owned())),
        }
    }

    /// The id of the folder at a full path from the top of the drive.
    async fn folder(&self, full: &str) -> SourceResult<String> {
        let mut id = "root".to_owned();
        let mut walked = String::new();
        for name in full.split('/').filter(|name| !name.is_empty()) {
            walked = within(&walked, name);
            let known = self
                .folders
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&walked)
                .cloned();
            id = match known {
                Some(known) => known,
                None => {
                    let item = self
                        .named(&id, name)
                        .await?
                        .filter(Item::folder)
                        .ok_or(SourceError::Missing)?;
                    self.folders
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .insert(walked.clone(), item.id.clone());
                    item.id
                }
            };
        }
        Ok(id)
    }

    async fn find(&self, path: &str) -> SourceResult<Item> {
        let full = within(&self.root, path);
        if full.is_empty() {
            return Ok(Item {
                id: "root".into(),
                name: String::new(),
                mime_type: FOLDER.into(),
                size: None,
                modified_time: None,
                md5_checksum: None,
                trashed_time: None,
                explicitly_trashed: false,
            });
        }
        let (parent, name) = split(&full);
        let parent = self.folder(parent).await?;
        self.named(&parent, name).await?.ok_or(SourceError::Missing)
    }

    /// The folder a new item goes in and its name there, once nothing has that name.
    async fn free(&self, path: &str) -> SourceResult<(String, String)> {
        let full = within(&self.root, path);
        let (parent, name) = split(&full);
        let parent = self.folder(parent).await?;
        if self.named(&parent, name).await?.is_some() {
            return Err(SourceError::Taken(name.to_owned()));
        }
        Ok((parent, name.to_owned()))
    }
}

impl Drive for Google {
    fn account(&self) -> Boxed<'_, String> {
        Box::pin(async move {
            let url = self.file("root")?;
            let response = self
                .account
                .send(true, |client| {
                    client.get(url.clone()).query(&[("fields", "id")])
                })
                .await?;
            if !response.status().is_success() {
                return Err(web::status_error(response.status()));
            }
            let top: Value = web::json(response).await?;
            account_named(&top["id"])
        })
    }

    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move { Ok(self.find(path).await?.stat(path.trim_matches('/'))) })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let id = self.folder(&within(&self.root, path)).await?;
            let query = format!("{} in parents and trashed = false", quoted(&id));
            let items = self.query(&query).await?;
            Ok(items
                .iter()
                .map(|item| item.stat(&within(path.trim_matches('/'), &shown(&item.name))))
                .collect())
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let item = self.find(path).await?;
            let stat = item.stat(path);
            if stat.folder || stat.online_only {
                return Err(SourceError::Invalid(format!(
                    "{} opens only in Google Drive.",
                    stat.name
                )));
            }
            let len = len.min(stat.size.saturating_sub(offset));
            if len == 0 {
                return Ok(Vec::new());
            }
            let url = self.file(&item.id)?;
            let response = self
                .account
                .send(true, |client| {
                    client
                        .get(url.clone())
                        .query(&[("alt", "media")])
                        .header(header::RANGE, range(offset, len))
                })
                .await?;
            part(response, offset, len).await
        })
    }

    fn sum_kind(&self) -> SumKind {
        SumKind::Md5
    }

    fn sum<'a>(&'a self, path: &'a str) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            let item = self.find(path).await?;
            Ok(item.md5_checksum.as_deref().and_then(plain_md5))
        })
    }

    fn make_folder<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let (parent, name) = self.free(path).await?;
            let body = json!({ "name": real(&name), "mimeType": FOLDER, "parents": [parent] });
            let response = self
                .account
                .send(false, |client| client.post(self.files.clone()).json(&body))
                .await?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(web::status_error(response.status()))
            }
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let item = self.find(from).await?;
            let (old, _) = split(from.trim_matches('/'));
            let old = self.folder(&within(&self.root, old)).await?;
            let (new, name) = self.free(to).await?;
            let url = self.file(&item.id)?;
            let body = json!({ "name": real(&name) });
            let response = self
                .account
                .send(false, |client| {
                    let asked = client.request(Method::PATCH, url.clone()).json(&body);
                    if old == new {
                        asked
                    } else {
                        asked.query(&[("addParents", &new), ("removeParents", &old)])
                    }
                })
                .await?;
            self.forget_folders();
            if response.status().is_success() {
                Ok(())
            } else {
                Err(web::status_error(response.status()))
            }
        })
    }

    fn trash<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let id = self.find(path).await?.id;
            self.set_trashed(&id, true).await
        })
    }

    fn trashed(&self) -> Boxed<'_, Option<Vec<Trashed>>> {
        Box::pin(async move {
            // Others can put what they shared in their own trash, which isn't this account's to empty.
            let items = self.query("trashed = true and 'me' in owners").await?;
            Ok(Some(
                items
                    .iter()
                    .filter(|item| item.explicitly_trashed)
                    .map(|item| Trashed {
                        id: item.id.clone(),
                        name: item.name.clone(),
                        path: String::new(),
                        folder: item.folder(),
                        size: item.stat("").size,
                        trashed_at: when(item.trashed_time.as_deref()),
                    })
                    .collect(),
            ))
        })
    }

    fn untrash<'a>(&'a self, id: &'a str) -> Boxed<'a, ()> {
        Box::pin(self.set_trashed(id, false))
    }

    fn delete_trashed<'a>(&'a self, id: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let url = self.file(id)?;
            // Asked again first: it may have been brought back since the list was made.
            let response = self
                .account
                .send(true, |client| {
                    client.get(url.clone()).query(&[("fields", "trashed")])
                })
                .await?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok(());
            }
            if !response.status().is_success() {
                return Err(web::status_error(response.status()));
            }
            let now: Value = web::json(response).await?;
            if now["trashed"] != true {
                return Err(SourceError::Changed);
            }
            let response = self
                .account
                .send(true, |client| client.delete(url.clone()))
                .await?;
            if response.status().is_success() || response.status() == reqwest::StatusCode::NOT_FOUND
            {
                Ok(())
            } else {
                Err(web::status_error(response.status()))
            }
        })
    }

    fn begin<'a>(&'a self, path: &'a str, size: u64) -> Boxed<'a, Box<dyn Session>> {
        Box::pin(async move {
            let (parent, name) = self.free(path).await?;
            let body = json!({ "name": real(&name), "parents": [parent.clone()] });
            let response = self
                .account
                .send(false, |client| {
                    client
                        .post(self.uploads.clone())
                        .query(&[("uploadType", "resumable")])
                        .header("X-Upload-Content-Length", size)
                        .json(&body)
                })
                .await?;
            if !response.status().is_success() {
                return Err(web::status_error(response.status()));
            }
            let session = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| SourceError::Cloud("The storage didn't start the upload.".into()))?;
            Ok(Box::new(Upload {
                url: handed(session)?,
                size,
                taken: Taken {
                    files: self.files.clone(),
                    account: self.account.clone(),
                    parent,
                    name,
                },
            }) as Box<dyn Session>)
        })
    }
}

/// Drive takes a second item of the same name without a word, so the name is looked for once more
/// just before the last piece makes the new file appear.
struct Taken {
    files: Url,
    account: Arc<Account>,
    parent: String,
    name: String,
}

impl Taken {
    async fn check(&self) -> SourceResult<()> {
        let query = format!(
            "{} in parents and name = {} and trashed = false",
            quoted(&self.parent),
            quoted(&real(&self.name))
        );
        let response = self
            .account
            .send(true, |client| {
                client
                    .get(self.files.clone())
                    .query(&[("q", query.as_str()), ("fields", "files(id,name)")])
            })
            .await?;
        if !response.status().is_success() {
            return Err(web::status_error(response.status()));
        }
        let page: Page = web::json(response).await?;
        if page.files.iter().any(|item| shown(&item.name) == self.name) {
            return Err(SourceError::Taken(self.name.clone()));
        }
        Ok(())
    }
}

struct Upload {
    url: Url,
    size: u64,
    taken: Taken,
}

impl Session for Upload {
    fn send<'a>(&'a mut self, offset: u64, piece: Vec<u8>, last: bool) -> Boxed<'a, ()> {
        Box::pin(async move {
            if last {
                self.taken.check().await?;
            }
            let span = if piece.is_empty() {
                format!("bytes */{}", self.size)
            } else {
                format!(
                    "bytes {offset}-{}/{}",
                    offset + piece.len() as u64 - 1,
                    self.size
                )
            };
            let client = web::client()?;
            let response = web::send(true, || {
                client
                    .put(self.url.clone())
                    .header(header::CONTENT_RANGE, &span)
                    .header(header::CONTENT_LENGTH, piece.len())
                    .body(piece.clone())
            })
            .await?;
            match (response.status().as_u16(), last) {
                (200 | 201, true) => Ok(()),
                (308, false) => {
                    let kept = response
                        .headers()
                        .get(header::RANGE)
                        .and_then(|value| value.to_str().ok()?.rsplit('-').next()?.parse().ok());
                    if kept == Some(offset + piece.len() as u64 - 1) {
                        Ok(())
                    } else {
                        Err(SourceError::Cloud(
                            "The storage lost part of the upload. Try again.".into(),
                        ))
                    }
                }
                _ => Err(web::status_error(response.status())),
            }
        })
    }

    fn cancel<'a>(&'a mut self) -> Boxed<'a, ()> {
        Box::pin(async move {
            let client = web::client()?;
            let _ = client.delete(self.url.clone()).send().await;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_quoted_for_a_query_and_slashes_shown() {
        assert_eq!(quoted("it's a \\ b"), "'it\\'s a \\\\ b'");
        assert_eq!(shown("a/b"), "a%2Fb");
        assert_eq!(real("a%2Fb"), "a/b");
    }

    #[test]
    fn a_name_that_says_percent_2f_is_not_one_with_a_slash() {
        assert_eq!(shown("a%2Fb"), "a%252Fb");
        for name in [
            "a/b",
            "a%2Fb",
            "a%252Fb",
            "%25252F",
            "%/",
            "/2F",
            "%25/",
            "%2525",
            "100%",
            "a%2fb",
            "caf\u{e9}%2F/",
        ] {
            assert!(!shown(name).contains('/'), "{name}");
            assert_eq!(real(&shown(name)), name);
        }
    }
}
