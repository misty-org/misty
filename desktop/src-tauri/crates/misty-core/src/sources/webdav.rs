//! What a WebDAV share needs beyond reading: putting a file of any size and moving things without
//! ever landing on something. A new file goes up under a hidden name and is then moved with
//! `Overwrite: F`, which makes the server refuse a name in use.
use std::collections::BTreeMap;

use reqwest::{header, Body, Method, RequestBuilder, StatusCode, Url};
use tokio::{sync::mpsc, task::JoinHandle};

use crate::sources::{names, web, SourceError, SourceResult};

#[derive(Clone)]
pub(crate) struct Webdav {
    base: Url,
    user: Option<String>,
    password: Option<String>,
}

impl Webdav {
    pub(crate) fn new(
        endpoint: &str,
        root: &str,
        secrets: &BTreeMap<String, String>,
    ) -> SourceResult<Self> {
        let bad = || {
            SourceError::Invalid(
                "Write the server's web address, such as https://nas.local/dav.".into(),
            )
        };
        let mut base = Url::parse(endpoint).map_err(|_| bad())?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(bad());
        }
        base.path_segments_mut()
            .map_err(|()| bad())?
            .pop_if_empty()
            .extend(root.split('/').filter(|part| !part.is_empty()));
        let secret = |key: &str| secrets.get(key).filter(|value| !value.is_empty()).cloned();
        let (user, password) = (secret("username"), secret("password"));
        if (user.is_some() || password.is_some()) && !web::private(&base) {
            return Err(SourceError::Invalid(
                "That address isn't encrypted, so anyone on the way could read the password. Use one that starts with https."
                    .into(),
            ));
        }
        Ok(Self {
            base,
            user,
            password,
        })
    }

    fn at(&self, path: &str, folder: bool) -> SourceResult<Url> {
        let mut url = self.base.clone();
        {
            let mut parts = url
                .path_segments_mut()
                .map_err(|()| SourceError::Invalid("That isn't a web address.".into()))?;
            parts.extend(path.split('/').filter(|part| !part.is_empty()));
            if folder {
                parts.push("");
            }
        }
        Ok(url)
    }

    fn ask(&self, method: Method, url: Url) -> SourceResult<RequestBuilder> {
        let asked = web::client()?.request(method, url);
        Ok(match &self.user {
            Some(user) => asked.basic_auth(user, self.password.as_ref()),
            None => asked,
        })
    }

    pub(crate) async fn rename(&self, from: &str, to: &str, folder: bool) -> SourceResult<()> {
        let method = Method::from_bytes(b"MOVE")
            .map_err(|_| SourceError::Cloud("The storage can't do that.".into()))?;
        let response = self
            .ask(method, self.at(from, folder)?)?
            .header("Destination", self.at(to, folder)?.as_str())
            .header("Overwrite", "F")
            .send()
            .await
            .map_err(web::failed)?;
        match response.status() {
            StatusCode::PRECONDITION_FAILED => {
                Err(SourceError::Taken(names::name_of(to).to_owned()))
            }
            StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED => Err(
                SourceError::Cloud("This server can't move or rename things.".into()),
            ),
            status if status.is_success() && status != StatusCode::MULTI_STATUS => Ok(()),
            status => Err(web::status_error(status)),
        }
    }

    pub(crate) async fn delete(&self, path: &str, folder: bool) -> SourceResult<()> {
        let response = self
            .ask(Method::DELETE, self.at(path, folder)?)?
            .send()
            .await
            .map_err(web::failed)?;
        match response.status() {
            // The server's list of what it kept, and nothing of it says the rest is gone.
            StatusCode::MULTI_STATUS => Err(SourceError::Cloud(
                "The server couldn't delete all of it.".into(),
            )),
            status if status.is_success() => Ok(()),
            status => Err(web::status_error(status)),
        }
    }

    /// Starts sending a file of `size` bytes to `to`, whose folder is there.
    pub(crate) fn upload(&self, to: &str, size: u64) -> SourceResult<WebdavUpload> {
        let hidden = crate::sources::cloud::beside(to);
        let (pieces, receiver) = mpsc::channel::<std::io::Result<Vec<u8>>>(2);
        let body = Body::wrap_stream(futures_util::stream::unfold(
            receiver,
            |mut receiver| async move { receiver.recv().await.map(|piece| (piece, receiver)) },
        ));
        let request = self
            .ask(Method::PUT, self.at(&hidden, false)?)?
            .header(header::CONTENT_LENGTH, size)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(body);
        Ok(WebdavUpload {
            share: self.clone(),
            hidden,
            to: to.to_owned(),
            pieces,
            sending: tokio::spawn(async move {
                let response = request.send().await.map_err(web::failed)?;
                if response.status().is_success() {
                    Ok(())
                } else {
                    Err(web::status_error(response.status()))
                }
            }),
            left: size,
        })
    }
}

pub(crate) struct WebdavUpload {
    share: Webdav,
    hidden: String,
    to: String,
    pieces: mpsc::Sender<std::io::Result<Vec<u8>>>,
    sending: JoinHandle<SourceResult<()>>,
    left: u64,
}

fn answered(sent: Result<SourceResult<()>, tokio::task::JoinError>) -> SourceResult<()> {
    sent.unwrap_or_else(|_| Err(SourceError::Cloud("The upload stopped.".into())))
}

impl WebdavUpload {
    pub(crate) async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.left = self
            .left
            .checked_sub(bytes.len() as u64)
            .ok_or(SourceError::Changed)?;
        if self.pieces.send(Ok(bytes)).await.is_ok() {
            return Ok(());
        }
        // The server answered before it had the whole file, so its answer says why.
        answered((&mut self.sending).await).and(Err(SourceError::Offline(
            "The connection to the storage was lost.".into(),
        )))
    }

    pub(crate) async fn finish(self) -> SourceResult<()> {
        let Self {
            share,
            hidden,
            to,
            pieces,
            sending,
            left,
        } = self;
        let sent = if left > 0 {
            let _ = pieces.send(Err(std::io::Error::other("cut short"))).await;
            let _ = sending.await;
            Err(SourceError::Changed)
        } else {
            drop(pieces);
            answered(sending.await)
        };
        let done = match sent {
            Ok(()) => share.rename(&hidden, &to, false).await,
            error => error,
        };
        if done.is_err() {
            let _ = share.delete(&hidden, false).await;
        }
        done
    }

    pub(crate) async fn abandon(self) {
        self.sending.abort();
        let _ = self.sending.await;
        drop(self.pieces);
        let _ = self.share.delete(&self.hidden, false).await;
    }
}
