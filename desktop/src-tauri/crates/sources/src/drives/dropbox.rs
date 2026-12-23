//! Dropbox (API v2). A new file is finished with the mode `add` and a strict conflict check, so
//! Dropbox itself refuses a name in use. What a request is about travels in a header, in JSON with
//! every character past ASCII escaped.
use std::sync::Arc;

use reqwest::{header, Response, StatusCode, Url};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{account_named, address, part, range, split, when, within, Account, Drive, Session};
use crate::{
    bytes::{Boxed, Stat},
    sums::SumKind,
    web, SourceError, SourceResult,
};

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = ".tag", default)]
    tag: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    server_modified: Option<String>,
    rev: Option<String>,
    content_hash: Option<String>,
    is_downloadable: Option<bool>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    entries: Vec<Entry>,
    #[serde(default)]
    cursor: String,
    #[serde(default)]
    has_more: bool,
}

#[derive(Deserialize)]
struct Started {
    session_id: String,
}

impl Entry {
    fn stat(&self, path: &str) -> Stat {
        Stat {
            path: path.to_owned(),
            name: split(path).1.to_owned(),
            folder: self.tag == "folder",
            size: self.size,
            modified: when(self.server_modified.as_deref()),
            etag: self.rev.clone(),
            online_only: self.is_downloadable == Some(false),
        }
    }
}

/// A path the way Dropbox writes it: the top is empty, and everything else starts with a slash.
fn slashed(full: &str) -> String {
    if full.is_empty() {
        String::new()
    } else {
        format!("/{full}")
    }
}

/// JSON a header can carry.
fn plain(value: &Value) -> String {
    let mut out = String::new();
    for unit in value.to_string().encode_utf16() {
        match u8::try_from(unit) {
            Ok(byte) if (0x20..0x7f).contains(&byte) => out.push(byte as char),
            _ => out.push_str(&format!("\\u{unit:04x}")),
        }
    }
    out
}

async fn refused(response: Response, name: &str) -> SourceError {
    let status = response.status();
    if status != StatusCode::CONFLICT {
        return web::status_error(status);
    }
    let why = match web::json::<Value>(response).await {
        Ok(body) => body["error_summary"].as_str().unwrap_or("").to_owned(),
        Err(error) => return error,
    };
    if why.contains("not_found") {
        SourceError::Missing
    } else if why.contains("conflict") {
        SourceError::Taken(name.to_owned())
    } else if why.contains("insufficient_space") {
        SourceError::Cloud("The storage is full.".into())
    } else if why.contains("no_write_permission") || why.contains("restricted_content") {
        SourceError::Refused
    } else {
        web::status_error(status)
    }
}

pub(super) struct Dropbox {
    account: Arc<Account>,
    root: String,
    api: Url,
    content: Url,
}

fn at(base: &Url, what: &str) -> SourceResult<Url> {
    address(&format!("{}/{what}", base.as_str().trim_end_matches('/')))
}

impl Dropbox {
    pub(super) fn new(
        account: Account,
        root: String,
        api: &str,
        content: &str,
    ) -> SourceResult<Self> {
        Ok(Self {
            account: Arc::new(account),
            root,
            api: address(api)?,
            content: address(content)?,
        })
    }

    async fn ask(
        &self,
        what: &str,
        body: Value,
        repeats: bool,
        name: &str,
    ) -> SourceResult<Response> {
        let url = at(&self.api, what)?;
        let response = self
            .account
            .send(repeats, |client| client.post(url.clone()).json(&body))
            .await?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(refused(response, name).await)
        }
    }

    async fn look(&self, full: &str) -> SourceResult<Entry> {
        let answer = self
            .ask(
                "files/get_metadata",
                json!({ "path": slashed(full) }),
                true,
                split(full).1,
            )
            .await?;
        web::json(answer).await
    }
}

impl Drive for Dropbox {
    fn account(&self) -> Boxed<'_, String> {
        Box::pin(async move {
            let response = self
                .ask("users/get_current_account", Value::Null, true, "")
                .await?;
            let about: Value = web::json(response).await?;
            account_named(&about["account_id"])
        })
    }

    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            let full = within(&self.root, path);
            let clean = path.trim_matches('/');
            if full.is_empty() {
                // Dropbox has nothing to say about the top itself.
                return Ok(Stat {
                    folder: true,
                    ..Stat::default()
                });
            }
            Ok(self.look(&full).await?.stat(clean))
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let clean = path.trim_matches('/');
            let mut answer = self
                .ask(
                    "files/list_folder",
                    json!({ "path": slashed(&within(&self.root, path)), "limit": 2000 }),
                    true,
                    clean,
                )
                .await?;
            let mut found = Vec::new();
            loop {
                let page: Page = web::json(answer).await?;
                found.extend(
                    page.entries
                        .iter()
                        .filter(|entry| entry.tag != "deleted")
                        .map(|entry| entry.stat(&within(clean, &entry.name))),
                );
                if !page.has_more {
                    return Ok(found);
                }
                answer = self
                    .ask(
                        "files/list_folder/continue",
                        json!({ "cursor": page.cursor }),
                        true,
                        clean,
                    )
                    .await?;
            }
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let stat = self.stat(path).await?;
            if stat.folder || stat.online_only {
                return Err(SourceError::Invalid(format!(
                    "{} opens only in Dropbox.",
                    stat.name
                )));
            }
            let len = len.min(stat.size.saturating_sub(offset));
            if len == 0 {
                return Ok(Vec::new());
            }
            let url = at(&self.content, "files/download")?;
            let about = plain(&json!({ "path": slashed(&within(&self.root, path)) }));
            let response = self
                .account
                .send(true, |client| {
                    client
                        .post(url.clone())
                        .header("Dropbox-API-Arg", &about)
                        .header(header::RANGE, range(offset, len))
                })
                .await?;
            if response.status() == StatusCode::CONFLICT {
                return Err(refused(response, &stat.name).await);
            }
            part(response, offset, len).await
        })
    }

    fn sum_kind(&self) -> SumKind {
        SumKind::Blocks
    }

    fn sum<'a>(&'a self, path: &'a str) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            let entry = self.look(&within(&self.root, path)).await?;
            Ok(entry.content_hash)
        })
    }

    fn make_folder<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let full = within(&self.root, path);
            self.ask(
                "files/create_folder_v2",
                json!({ "path": slashed(&full), "autorename": false }),
                false,
                split(&full).1,
            )
            .await
            .map(drop)
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let to = within(&self.root, to);
            self.ask(
                "files/move_v2",
                json!({
                    "from_path": slashed(&within(&self.root, from)),
                    "to_path": slashed(&to),
                    "autorename": false,
                }),
                false,
                split(&to).1,
            )
            .await
            .map(drop)
        })
    }

    /// A delete here goes to Dropbox's deleted files.
    fn trash<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let full = within(&self.root, path);
            self.ask(
                "files/delete_v2",
                json!({ "path": slashed(&full) }),
                false,
                split(&full).1,
            )
            .await
            .map(drop)
        })
    }

    fn begin<'a>(&'a self, path: &'a str, _: u64) -> Boxed<'a, Box<dyn Session>> {
        Box::pin(async move {
            let mut upload = Upload {
                account: self.account.clone(),
                content: self.content.clone(),
                to: slashed(&within(&self.root, path)),
                session: String::new(),
            };
            let answer = upload
                .post("files/upload_session/start", json!({ "close": false }), &[])
                .await?;
            upload.session = web::json::<Started>(answer).await?.session_id;
            Ok(Box::new(upload) as Box<dyn Session>)
        })
    }
}

struct Upload {
    account: Arc<Account>,
    content: Url,
    to: String,
    session: String,
}

impl Upload {
    async fn post(&self, what: &str, about: Value, piece: &[u8]) -> SourceResult<Response> {
        let url = at(&self.content, what)?;
        let about = plain(&about);
        let response = self
            .account
            .send(false, |client| {
                client
                    .post(url.clone())
                    .header("Dropbox-API-Arg", &about)
                    .header(header::CONTENT_TYPE, "application/octet-stream")
                    .header(header::CONTENT_LENGTH, piece.len())
                    .body(piece.to_vec())
            })
            .await?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(refused(response, split(&self.to).1).await)
        }
    }
}

impl Session for Upload {
    fn send<'a>(&'a mut self, offset: u64, piece: Vec<u8>, last: bool) -> Boxed<'a, ()> {
        Box::pin(async move {
            let cursor = json!({ "session_id": self.session, "offset": offset });
            if last {
                let commit = json!({
                    "path": self.to,
                    "mode": "add",
                    "autorename": false,
                    "mute": true,
                    "strict_conflict": true,
                });
                self.post(
                    "files/upload_session/finish",
                    json!({ "cursor": cursor, "commit": commit }),
                    &piece,
                )
                .await
                .map(drop)
            } else {
                self.post(
                    "files/upload_session/append_v2",
                    json!({ "cursor": cursor, "close": false }),
                    &piece,
                )
                .await
                .map(drop)
            }
        })
    }

    /// A session nobody finishes is dropped by Dropbox after some days, and never shows.
    fn cancel<'a>(&'a mut self) -> Boxed<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_carries_any_name_in_plain_ascii() {
        let text = plain(&json!({ "path": "/Caf\u{e9} \u{1f600}" }));
        assert_eq!(text, "{\"path\":\"/Caf\\u00e9 \\ud83d\\ude00\"}");
        assert_eq!(slashed(""), "");
        assert_eq!(slashed("a"), "/a");
    }
}
