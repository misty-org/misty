//! OneDrive (Microsoft Graph v1.0). Items are named by their path under the drive's root, and every
//! change says `conflictBehavior=fail`, so a name in use is refused by OneDrive itself.
use std::sync::Arc;

use reqwest::{header, Method, Response, StatusCode, Url};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{
    account_named, address, handed, ours, part, range, split, when, within, Account, Drive, Session,
};
use crate::sources::{
    reach::{Boxed, Stat},
    sums::SumKind,
    web, SourceError, SourceResult,
};

const SELECT: &str = "id,name,size,lastModifiedDateTime,eTag,folder,file,package,remoteItem";
const FAIL: (&str, &str) = ("@microsoft.graph.conflictBehavior", "fail");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    last_modified_date_time: Option<String>,
    e_tag: Option<String>,
    folder: Option<Value>,
    file: Option<Value>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    value: Vec<Item>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Started {
    upload_url: String,
}

impl Item {
    fn stat(&self, path: &str) -> Stat {
        let folder = self.folder.is_some();
        Stat {
            path: path.to_owned(),
            name: split(path).1.to_owned(),
            folder,
            size: if folder { 0 } else { self.size },
            modified: when(self.last_modified_date_time.as_deref()),
            etag: self.e_tag.clone(),
            // A notebook, or a folder someone else shared, has no bytes of its own here.
            online_only: !folder && self.file.is_none(),
        }
    }
}

pub(super) struct OneDrive {
    account: Arc<Account>,
    root: String,
    base: Url,
}

fn refused(response: &Response, name: &str) -> SourceError {
    match response.status() {
        StatusCode::CONFLICT => SourceError::Taken(name.to_owned()),
        status => web::status_error(status),
    }
}

impl OneDrive {
    pub(super) fn new(account: Account, root: String, base: &str) -> SourceResult<Self> {
        Ok(Self {
            account: Arc::new(account),
            root,
            base: address(base)?,
        })
    }

    /// The address of the item at a full path, and of `what` about it (its children, its bytes).
    fn at(&self, full: &str, what: &str) -> SourceResult<Url> {
        let mut url = self.base.clone();
        {
            let mut parts = url
                .path_segments_mut()
                .map_err(|()| SourceError::Invalid("That isn't a web address.".into()))?;
            parts.pop_if_empty().extend(["me", "drive"]);
            if full.is_empty() {
                parts.push("root");
                if !what.is_empty() {
                    parts.push(what);
                }
            } else {
                parts.push("root:");
                let names: Vec<&str> = full.split('/').collect();
                let (last, folders) = names.split_last().unwrap_or((&"", &[]));
                parts.extend(folders);
                if what.is_empty() {
                    parts.push(last);
                } else {
                    parts.push(&format!("{last}:")).push(what);
                }
            }
        }
        Ok(url)
    }

    async fn find(&self, full: &str) -> SourceResult<Item> {
        let url = self.at(full, "")?;
        let response = self
            .account
            .send(true, |client| {
                client.get(url.clone()).query(&[("$select", SELECT)])
            })
            .await?;
        if response.status().is_success() {
            web::json(response).await
        } else {
            Err(web::status_error(response.status()))
        }
    }
}

impl Drive for OneDrive {
    fn account(&self) -> Boxed<'_, String> {
        Box::pin(async move { account_named(&self.find("").await?.id.into()) })
    }

    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            let item = self.find(&within(&self.root, path)).await?;
            Ok(item.stat(path.trim_matches('/')))
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let mut url = self.at(&within(&self.root, path), "children")?;
            url.query_pairs_mut()
                .append_pair("$select", SELECT)
                .append_pair("$top", "200");
            let mut found = Vec::new();
            loop {
                let response = self
                    .account
                    .send(true, |client| client.get(url.clone()))
                    .await?;
                if !response.status().is_success() {
                    return Err(web::status_error(response.status()));
                }
                let page: Page = web::json(response).await?;
                found.extend(
                    page.value
                        .iter()
                        .map(|item| item.stat(&within(path.trim_matches('/'), &item.name))),
                );
                match page.next {
                    Some(next) => url = ours(&next, &self.base)?,
                    None => return Ok(found),
                }
            }
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let stat = self.stat(path).await?;
            if stat.folder || stat.online_only {
                return Err(SourceError::Invalid(format!(
                    "{} opens only in OneDrive.",
                    stat.name
                )));
            }
            let len = len.min(stat.size.saturating_sub(offset));
            if len == 0 {
                return Ok(Vec::new());
            }
            let url = self.at(&within(&self.root, path), "content")?;
            // This answers with a redirect to where the bytes are; the client drops the token there.
            let response = self
                .account
                .send(true, |client| {
                    client
                        .get(url.clone())
                        .header(header::RANGE, range(offset, len))
                })
                .await?;
            part(response, offset, len).await
        })
    }

    fn sum_kind(&self) -> SumKind {
        SumKind::QuickXor
    }

    fn sum<'a>(&'a self, path: &'a str) -> Boxed<'a, Option<String>> {
        Box::pin(async move {
            let item = self.find(&within(&self.root, path)).await?;
            Ok(item
                .file
                .and_then(|file| file["hashes"]["quickXorHash"].as_str().map(str::to_owned)))
        })
    }

    fn make_folder<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let full = within(&self.root, path);
            let (parent, name) = split(&full);
            let url = self.at(parent, "children")?;
            let body = json!({ "name": name, "folder": {}, FAIL.0: FAIL.1 });
            let response = self
                .account
                .send(false, |client| client.post(url.clone()).json(&body))
                .await?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(refused(&response, name))
            }
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let (from, to) = (within(&self.root, from), within(&self.root, to));
            let (old, _) = split(&from);
            let (parent, name) = split(&to);
            let mut body = json!({ "name": name });
            if old != parent {
                body["parentReference"] = json!({ "id": self.find(parent).await?.id });
            }
            let url = self.at(&from, "")?;
            let response = self
                .account
                .send(false, |client| {
                    client
                        .request(Method::PATCH, url.clone())
                        .query(&[FAIL])
                        .json(&body)
                })
                .await?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(refused(&response, name))
            }
        })
    }

    fn respells(&self) -> bool {
        true
    }

    /// A delete here goes to OneDrive's recycle bin.
    fn trash<'a>(&'a self, path: &'a str) -> Boxed<'a, ()> {
        Box::pin(async move {
            let url = self.at(&within(&self.root, path), "")?;
            let response = self
                .account
                .send(false, |client| client.delete(url.clone()))
                .await?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(web::status_error(response.status()))
            }
        })
    }

    fn begin<'a>(&'a self, path: &'a str, size: u64) -> Boxed<'a, Box<dyn Session>> {
        Box::pin(async move {
            let full = within(&self.root, path);
            let name = split(&full).1.to_owned();
            if size == 0 {
                // An upload session can't carry an empty file.
                return Ok(Box::new(Empty {
                    url: self.at(&full, "content")?,
                    account: self.account.clone(),
                    name,
                }) as Box<dyn Session>);
            }
            let url = self.at(&full, "createUploadSession")?;
            let body = json!({ "item": { FAIL.0: FAIL.1 } });
            let response = self
                .account
                .send(false, |client| client.post(url.clone()).json(&body))
                .await?;
            if !response.status().is_success() {
                return Err(refused(&response, &name));
            }
            let started: Started = web::json(response).await?;
            Ok(Box::new(Upload {
                url: handed(&started.upload_url)?,
                size,
                name,
            }) as Box<dyn Session>)
        })
    }
}

struct Empty {
    url: Url,
    account: Arc<Account>,
    name: String,
}

impl Session for Empty {
    fn send<'a>(&'a mut self, _: u64, _: Vec<u8>, _: bool) -> Boxed<'a, ()> {
        Box::pin(async move {
            let response = self
                .account
                .send(false, |client| {
                    client
                        .put(self.url.clone())
                        .query(&[FAIL])
                        .header(header::CONTENT_LENGTH, 0)
                        .header(header::CONTENT_TYPE, "application/octet-stream")
                })
                .await?;
            if response.status().is_success() {
                Ok(())
            } else {
                Err(refused(&response, &self.name))
            }
        })
    }

    fn cancel<'a>(&'a mut self) -> Boxed<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

struct Upload {
    url: Url,
    size: u64,
    name: String,
}

impl Session for Upload {
    fn send<'a>(&'a mut self, offset: u64, piece: Vec<u8>, last: bool) -> Boxed<'a, ()> {
        Box::pin(async move {
            let client = web::client()?;
            let end = offset + piece.len() as u64 - 1;
            // The session's address is its own permission; it must not see the token.
            let response = web::send(true, || {
                client
                    .put(self.url.clone())
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {offset}-{end}/{}", self.size),
                    )
                    .body(piece.clone())
            })
            .await?;
            match (response.status().as_u16(), last) {
                (200 | 201, true) | (202, false) => Ok(()),
                _ => Err(refused(&response, &self.name)),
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
