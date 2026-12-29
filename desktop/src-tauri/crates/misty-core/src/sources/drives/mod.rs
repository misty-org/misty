//! Google Drive, OneDrive and Dropbox, each over its own web interface. Misty speaks to them itself
//! because every write here must be able to refuse: a new file never lands over one that is there,
//! a big file goes up in pieces, and a listing says each file's size and date. An access token is
//! sent only to the service's own hosts, and never to an address a service answers with unless that
//! address is one of them.
mod dropbox;
mod google;
mod onedrive;

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard},
};

use reqwest::{Client, RequestBuilder, Response, StatusCode, Url};

use crate::sources::{
    cloud::Trashed,
    reach::{Boxed, Stat},
    sums::SumKind,
    web, SourceError, SourceId, SourceResult,
};

/// A piece of an upload: a multiple of what Google (256 KiB) and OneDrive (320 KiB) take.
pub(crate) const PIECE: usize = 10 * 1024 * 1024;
/// A token this close to its end may run out on the way.
const TOKEN_MARGIN_MS: i64 = 60_000;

const OWN_PAGE: &str = "This storage opens its trash only on its own page.";

pub(crate) trait Drive: Send + Sync {
    /// A name the service gives the signed-in account, which no other account has.
    fn account(&self) -> Boxed<'_, String>;
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat>;
    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>>;
    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>>;
    fn sum_kind(&self) -> SumKind;
    /// The checksum the service gives for a file, when it has worked one out.
    fn sum<'a>(&'a self, path: &'a str) -> Boxed<'a, Option<String>>;
    /// Makes one folder in a folder that is there. Fails with `Taken` when the name is in use.
    fn make_folder<'a>(&'a self, path: &'a str) -> Boxed<'a, ()>;
    /// Moves an item to a free name in a folder that is there.
    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> Boxed<'a, ()>;
    /// Whether `rename` can change only the capitals of a name.
    fn respells(&self) -> bool {
        false
    }
    /// Moves an item to the trash the service keeps.
    fn trash<'a>(&'a self, path: &'a str) -> Boxed<'a, ()>;
    /// What is in that trash, or nothing where only the service's own page shows it.
    fn trashed(&self) -> Boxed<'_, Option<Vec<Trashed>>> {
        Box::pin(async { Ok(None) })
    }
    /// Brings an item back from the trash to the folder it was in.
    fn untrash<'a>(&'a self, _: &'a str) -> Boxed<'a, ()> {
        Box::pin(async { Err(SourceError::Invalid(OWN_PAGE.into())) })
    }
    /// Deletes an item in the trash for good.
    fn delete_trashed<'a>(&'a self, _: &'a str) -> Boxed<'a, ()> {
        Box::pin(async { Err(SourceError::Invalid(OWN_PAGE.into())) })
    }
    /// Starts a new file of `size` bytes in a folder that is there.
    fn begin<'a>(&'a self, path: &'a str, size: u64) -> Boxed<'a, Box<dyn Session>>;
}

/// An upload under way. Nothing shows under the file's name until the last piece is in.
pub(crate) trait Session: Send {
    fn send<'a>(&'a mut self, offset: u64, piece: Vec<u8>, last: bool) -> Boxed<'a, ()>;
    fn cancel<'a>(&'a mut self) -> Boxed<'a, ()>;
}

/// The signed-in side of a drive: its token, asked for again before it runs out and when the
/// service refuses it, since a long upload or listing can outlive one.
pub(crate) struct Account {
    client: Client,
    source: Option<SourceId>,
    token: Mutex<Token>,
}

#[derive(Clone)]
struct Token {
    text: String,
    ends_at_ms: Option<i64>,
}

impl Token {
    fn of(secrets: &BTreeMap<String, String>) -> SourceResult<Self> {
        Ok(Self {
            text: crate::sources::cloud::need(secrets, "access_token")?.to_owned(),
            ends_at_ms: secrets
                .get("expires_at")
                .and_then(|at| at.parse::<i64>().ok())
                .map(|seconds| seconds * 1000),
        })
    }

    fn ends(&self) -> bool {
        self.ends_at_ms
            .is_some_and(|at| at <= crate::sources::now_ms() + TOKEN_MARGIN_MS)
    }
}

impl Account {
    fn new(source: Option<&SourceId>, secrets: &BTreeMap<String, String>) -> SourceResult<Self> {
        Ok(Self {
            client: web::client()?,
            source: source.cloned(),
            token: Mutex::new(Token::of(secrets)?),
        })
    }

    fn held(&self) -> MutexGuard<'_, Token> {
        self.token
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn token(&self) -> SourceResult<String> {
        let mut token = self.held();
        if let Some(source) = self.source.as_ref().filter(|_| token.ends()) {
            *token = Token::of(&crate::sources::cloud::secrets(source, None)?)?;
        }
        Ok(token.text.clone())
    }

    /// Another token than the one the service refused, if this place can get one.
    fn token_after(&self, refused: &str) -> SourceResult<Option<String>> {
        let Some(source) = &self.source else {
            return Ok(None);
        };
        let mut token = self.held();
        if token.text == refused {
            *token = Token::of(&crate::sources::cloud::secrets(source, Some(refused))?)?;
        }
        Ok(Some(token.text.clone()).filter(|fresh| fresh != refused))
    }

    /// Sends a request with the token. `repeats` is as in `web::send`.
    async fn send(
        &self,
        repeats: bool,
        build: impl Fn(&Client) -> RequestBuilder,
    ) -> SourceResult<Response> {
        let token = self.token()?;
        let answer = web::send(repeats, || build(&self.client).bearer_auth(&token)).await?;
        if answer.status() != StatusCode::UNAUTHORIZED {
            return Ok(answer);
        }
        match self.token_after(&token)? {
            Some(fresh) => web::send(repeats, || build(&self.client).bearer_auth(&fresh)).await,
            None => Ok(answer),
        }
    }
}

pub(crate) fn drive(
    service: &str,
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    source: Option<&SourceId>,
) -> SourceResult<Box<dyn Drive>> {
    let account = Account::new(source, secrets)?;
    let root = root.trim_matches('/').to_owned();
    let base = |ours: &str| test_base(options).unwrap_or_else(|| ours.to_owned());
    Ok(match service {
        "gdrive" => Box::new(google::Google::new(
            account,
            root,
            &base("https://www.googleapis.com"),
        )?),
        "onedrive" => Box::new(onedrive::OneDrive::new(
            account,
            root,
            &base("https://graph.microsoft.com/v1.0"),
        )?),
        _ => Box::new(dropbox::Dropbox::new(
            account,
            root,
            &base("https://api.dropboxapi.com/2"),
            &base("https://content.dropboxapi.com/2"),
        )?),
    })
}

/// Where a test's stand-in for a service listens. Only an address on this computer counts, so a
/// place can never be pointed at someone else's server.
fn test_base(options: &BTreeMap<String, String>) -> Option<String> {
    let base = options.get("test_base")?;
    let url = Url::parse(base).ok()?;
    (url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
        .then(|| base.trim_end_matches('/').to_owned())
}

fn account_named(account: &serde_json::Value) -> SourceResult<String> {
    account
        .as_str()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| SourceError::Cloud("The storage didn't say whose account it is.".into()))
}

fn address(text: &str) -> SourceResult<Url> {
    Url::parse(text).map_err(|_| SourceError::Invalid("That isn't a web address.".into()))
}

/// Reads an address a service answered with, which carries its own secret: https only, or this
/// computer when the service is a test's.
fn handed(text: &str) -> SourceResult<Url> {
    address(text).and_then(|url| {
        if web::private(&url) {
            Ok(url)
        } else {
            Err(SourceError::Cloud(
                "The storage answered with an address Misty won't send files to.".into(),
            ))
        }
    })
}

/// As `handed`, for an address the token itself goes to: it must be on the service's own host.
fn ours(text: &str, base: &Url) -> SourceResult<Url> {
    handed(text).and_then(|url| {
        if url.origin() == base.origin() {
            Ok(url)
        } else {
            Err(SourceError::Cloud(
                "The storage answered with an address that isn't its own.".into(),
            ))
        }
    })
}

/// `path` inside the folder a place starts at, without slashes around it.
fn within(root: &str, path: &str) -> String {
    let path = path.trim_matches('/');
    match (root.is_empty(), path.is_empty()) {
        (true, _) => path.to_owned(),
        (_, true) => root.to_owned(),
        _ => format!("{root}/{path}"),
    }
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn when(text: Option<&str>) -> i64 {
    text.and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map_or(0, |time| time.timestamp_millis())
}

fn range(offset: u64, len: u64) -> String {
    format!("bytes={offset}-{}", offset + len - 1)
}

/// The bytes of a ranged answer. A service that ignores the range sends the file from its start,
/// which is only right when that is what was asked for.
async fn part(response: Response, offset: u64, len: u64) -> SourceResult<Vec<u8>> {
    use futures_util::StreamExt;
    match response.status().as_u16() {
        206 => web::whole(response, len as usize).await,
        200 => {
            let mut stream = response.bytes_stream();
            let mut skip = offset;
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(web::failed)?;
                let from = skip.min(chunk.len() as u64);
                skip -= from;
                let left = len as usize - bytes.len();
                let kept = &chunk[from as usize..];
                bytes.extend_from_slice(&kept[..kept.len().min(left)]);
                if bytes.len() as u64 == len {
                    break;
                }
            }
            Ok(bytes)
        }
        416 => Ok(Vec::new()),
        _ => Err(web::status_error(response.status())),
    }
}

pub(crate) struct DriveUpload {
    session: Box<dyn Session>,
    size: u64,
    sent: u64,
    held: Vec<u8>,
}

impl DriveUpload {
    pub(crate) fn new(session: Box<dyn Session>, size: u64) -> Self {
        Self {
            session,
            size,
            sent: 0,
            held: Vec::new(),
        }
    }

    pub(crate) async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        self.held.extend_from_slice(&bytes);
        if self.sent + self.held.len() as u64 > self.size {
            return Err(SourceError::Changed);
        }
        // The last piece waits for `finish`, since it is the one that makes the file appear.
        while self.held.len() > PIECE {
            let rest = self.held.split_off(PIECE);
            let piece = std::mem::replace(&mut self.held, rest);
            self.session.send(self.sent, piece, false).await?;
            self.sent += PIECE as u64;
        }
        Ok(())
    }

    pub(crate) async fn finish(mut self) -> SourceResult<()> {
        if self.sent + self.held.len() as u64 != self.size {
            let _ = self.session.cancel().await;
            return Err(SourceError::Changed);
        }
        let piece = std::mem::take(&mut self.held);
        let sent = self.session.send(self.sent, piece, true).await;
        if sent.is_err() {
            let _ = self.session.cancel().await;
        }
        sent
    }

    pub(crate) async fn abandon(mut self) {
        let _ = self.session.cancel().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_can_stand_in_for_a_service() {
        let base = |text: &str| test_base(&BTreeMap::from([("test_base".into(), text.into())]));
        assert_eq!(
            base("http://127.0.0.1:81/x/").as_deref(),
            Some("http://127.0.0.1:81/x")
        );
        assert_eq!(base("https://evil.example"), None);
        assert_eq!(base("http://127.0.0.1.evil.example"), None);
    }

    #[test]
    fn the_token_goes_only_to_the_service_itself() {
        let base = address("https://graph.microsoft.com/v1.0").unwrap();
        assert!(ours("https://graph.microsoft.com/v1.0/next?$skip=2", &base).is_ok());
        assert!(ours("https://graph.microsoft.com.evil.example/", &base).is_err());
        assert!(ours("http://graph.microsoft.com/", &base).is_err());
        assert!(handed("https://upload.example/session").is_ok());
        assert!(handed("http://upload.example/session").is_err());
    }

    #[test]
    fn paths_sit_inside_the_folder_a_place_starts_at() {
        assert_eq!(within("", "/a/b/"), "a/b");
        assert_eq!(within("Work", ""), "Work");
        assert_eq!(within("Work", "a"), "Work/a");
        assert_eq!(split("a/b/c"), ("a/b", "c"));
        assert_eq!(split("c"), ("", "c"));
        assert_eq!(when(Some("1970-01-01T00:00:01.5Z")), 1500);
    }
}
