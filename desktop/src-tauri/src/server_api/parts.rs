//! The parts of one file or folder on its way between two of the person's devices. The server
//! passes each part from the device that sends it to the one that reads it and keeps nothing, so
//! either request may wait for the other end. Neither what is in a part nor whose file it is goes
//! into an address or a log.
use std::time::Duration;

use reqwest::Method;

use super::http::{Sent, Server, ServerError};
use super::segment;

pub(crate) const MOST_IN_PART: usize = 8 * 1024 * 1024;
const LAST: &str = "X-Misty-Last";
const HASH: &str = "X-Misty-Hash";

/// The server waits up to 50 s for the other end and allows a part 90 s in all.
const LONGEST: Duration = Duration::from_secs(150);
const ALIVE: Duration = Duration::from_secs(15);

pub(crate) struct Part {
    pub bytes: Vec<u8>,
    /// The BLAKE3 of the whole item, which only the last part has.
    pub hash: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Parts {
    server: Server,
    client: reqwest::Client,
    transfer: String,
}

impl Parts {
    pub(crate) fn new(server: Server, transfer: &str) -> Result<Self, String> {
        let known = (8..=256).contains(&transfer.len())
            && transfer
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
        if !known {
            return Err("That isn't a transfer Misty knows.".into());
        }
        let client = crate::config::proxy::apply_to_client(
            reqwest::Client::builder()
                .user_agent(concat!("Misty/", env!("CARGO_PKG_VERSION")))
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(ALIVE)
                .tcp_keepalive(ALIVE)
                .timeout(LONGEST),
        )
        .build()
        .map_err(|error| error.to_string())?;
        Ok(Self {
            server,
            client,
            transfer: transfer.to_owned(),
        })
    }

    fn path(&self, part: u32) -> String {
        format!(
            "/me/files/transfers/{}/parts/{part}",
            segment(&self.transfer)
        )
    }

    /// Sends one part, and returns once the other device has it.
    pub(crate) async fn put(
        &self,
        part: u32,
        bytes: bytes::Bytes,
        hash: Option<&str>,
    ) -> Result<(), ServerError> {
        let headers: Vec<(&str, &str)> = match hash {
            Some(hash) => vec![(LAST, "1"), (HASH, hash)],
            None => Vec::new(),
        };
        let answer = self
            .server
            .request_through(
                Some(&self.client),
                Method::PUT,
                &self.path(part),
                Sent::Bytes(bytes),
                &headers,
            )
            .await?;
        if (200..300).contains(&answer.status) {
            Ok(())
        } else {
            Err(ServerError::of_answer(answer.status, &answer.body))
        }
    }

    /// Reads one part whole. One that broke off on the way is an error, and may be asked for again.
    pub(crate) async fn get(&self, part: u32) -> Result<Part, ServerError> {
        let answer = self
            .server
            .request_through(
                Some(&self.client),
                Method::GET,
                &self.path(part),
                Sent::Nothing,
                &[],
            )
            .await?;
        if answer.status != 200 {
            return Err(ServerError::of_answer(answer.status, &answer.body));
        }
        let bad = || {
            ServerError::new(
                200,
                "bad_answer",
                "The server sent a part Misty can't read.",
            )
        };
        if answer.body.len() > MOST_IN_PART {
            return Err(bad());
        }
        let text = |name: &str| {
            answer
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok())
        };
        let hash = match (text(LAST), text(HASH)) {
            (None, _) => None,
            (Some("1"), Some(hash))
                if hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
            {
                Some(hash.to_ascii_lowercase())
            }
            _ => return Err(bad()),
        };
        // Only an empty item has an empty part, and that part is its last.
        if answer.body.is_empty() && hash.is_none() {
            return Err(bad());
        }
        Ok(Part {
            bytes: answer.body,
            hash,
        })
    }

    /// Ends the transfer for both devices.
    pub(crate) async fn end(&self) -> Result<(), ServerError> {
        self.server
            .request(
                Method::DELETE,
                &format!("/me/files/transfers/{}", segment(&self.transfer)),
                None,
            )
            .await
            .map(drop)
    }
}
