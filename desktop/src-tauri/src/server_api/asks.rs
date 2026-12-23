//! Requests to one other computer of the person's, and the transfers between two of them. A request
//! is signed with this device's key, names the one computer it is for and waits there for the
//! answer. Nothing here tries another computer, or sends the same request twice: what takes longer
//! than one request may is asked about again by the number that computer gave it.
use std::{sync::OnceLock, time::Duration};

use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};

use super::http::{Sent, Server, ServerError};
use super::segment;

/// The server waits up to 60 s for the other computer.
const LONGEST: Duration = Duration::from_secs(120);
const ALIVE: Duration = Duration::from_secs(15);
const WAIT: &str = "app.wait";
/// How often in a row asking about the answer may fail before it is given up.
const WAIT_TRIES: u32 = 5;
const WAIT_REST: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 2000 });
/// The computer took it on, and nobody can say any more what came of it.
const LOST: &str = "lost";

/// Why the other computer, or the server on its behalf, didn't do it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(crate) struct Refused {
    pub code: String,
    pub message: String,
}

impl From<ServerError> for Refused {
    fn from(error: ServerError) -> Self {
        Self {
            code: error.code,
            message: error.message,
        }
    }
}

#[derive(Deserialize)]
struct Told {
    ok: bool,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    error: Refused,
}

fn built() -> Result<reqwest::Client, String> {
    crate::config::proxy::apply_to_client(
        reqwest::Client::builder()
            .user_agent(concat!("Misty/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(ALIVE)
            .tcp_keepalive(ALIVE)
            .timeout(LONGEST),
    )
    .build()
    .map_err(|error| error.to_string())
}

fn client() -> Result<reqwest::Client, String> {
    // Each test has a runtime of its own, and a kept connection doesn't outlive the one it began in.
    if cfg!(test) {
        return built();
    }
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = built()?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

fn refused(code: &str, message: impl Into<String>) -> Refused {
    Refused {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// The number of a request that computer is still working on.
fn still_working(answer: &Value) -> Option<&str> {
    let fields = answer.as_object().filter(|fields| fields.len() == 1)?;
    fields.get("stillWorking")?.as_str()
}

/// Whether asking about an answer failed on the way, so that it says nothing about the work.
fn on_the_way(code: &str) -> bool {
    matches!(
        code,
        "offline"
            | "asleep"
            | "gone"
            | "timeout"
            | "busy"
            | "rate_limited"
            | "stopping"
            | "internal_error"
            | "invalid_answer"
    )
}

impl Server {
    /// Asks `device`, and only that one, to do `op`, and waits as long as it works on it. Dropping
    /// this stops the wait, and nothing more is asked.
    pub(crate) async fn ask_device(
        &self,
        device: &str,
        op: &str,
        args: &Value,
    ) -> Result<Value, Refused> {
        let answer = self.ask_once(device, op, args).await?;
        let Some(id) = still_working(&answer) else {
            return Ok(answer);
        };
        let (asked, mut failed) = (json!({ "id": id }), 0);
        loop {
            match self.ask_once(device, WAIT, &asked).await {
                Ok(answer) if still_working(&answer).is_some() => failed = 0,
                Ok(answer) => return Ok(answer),
                Err(error) if on_the_way(&error.code) && failed < WAIT_TRIES => {
                    failed += 1;
                    tokio::time::sleep(WAIT_REST).await;
                }
                // An answer that got lost on the way isn't kept there.
                Err(error) if error.code == "not_found" || on_the_way(&error.code) => {
                    return Err(refused(LOST, error.message));
                }
                Err(error) => return Err(error),
            }
        }
    }

    async fn ask_once(&self, device: &str, op: &str, args: &Value) -> Result<Value, Refused> {
        let client = client().map_err(|error| refused("internal_error", error))?;
        let request = uuid::Uuid::new_v4().simple().to_string();
        let proof = crate::account::session::proof::host_proof(
            self.base(),
            &request,
            device,
            op,
            args.to_string().as_bytes(),
        )
        .map_err(|error| refused("invalid_proof", error))?;
        let body = json!({ "request_id": request, "op": op, "args": args, "proof": proof });
        let answer = self
            .request_through(
                Some(&client),
                Method::POST,
                &format!("/me/computers/{}/requests", segment(device)),
                Sent::Json(body),
                &[],
            )
            .await?;
        if !(200..300).contains(&answer.status) {
            return Err(ServerError::of_answer(answer.status, &answer.body).into());
        }
        match serde_json::from_slice(&answer.body) {
            Ok(Told {
                ok: true, result, ..
            }) => Ok(result),
            Ok(Told { error, .. }) => Err(error),
            Err(_) => Err(refused(
                "invalid_answer",
                "The answer wasn't one Misty can read.",
            )),
        }
    }

    /// Opens the way for one file or folder between two of the person's devices.
    pub(crate) async fn open_transfer(&self, from: &str, to: &str) -> Result<String, Refused> {
        #[derive(Deserialize)]
        struct Made {
            id: String,
        }
        let made: Made = self
            .json(
                Method::POST,
                "/me/files/transfers",
                Some(json!({ "from_device_id": from, "to_device_id": to })),
            )
            .await?;
        Ok(made.id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake_server::{self, Fake, Reply};
    use super::*;

    /// Answers one after the other, each to one request.
    async fn answering(answers: Vec<Value>) -> Fake {
        let left = std::sync::Mutex::new(answers.into_iter());
        fake_server::start(move |_, _| {
            let next = left.lock().unwrap().next();
            Reply::json(200, next.expect("one request too many"))
        })
        .await
    }

    fn ops(fake: &Fake) -> Vec<(String, Value)> {
        fake.seen()
            .iter()
            .map(|seen| {
                assert_eq!(seen.path, "/v1/me/computers/dev_1/requests");
                let body = seen.json();
                (
                    body["op"].as_str().unwrap().to_owned(),
                    body["args"].clone(),
                )
            })
            .collect()
    }

    fn error(code: &str) -> Value {
        json!({ "ok": false, "error": { "code": code, "message": "Words." } })
    }

    #[tokio::test]
    async fn long_work_is_waited_for_and_never_asked_for_again() {
        let working = json!({ "ok": true, "result": { "stillWorking": "app_1" } });
        let fake = answering(vec![
            working.clone(),
            working,
            error("offline"),
            json!({ "ok": true, "result": [1] }),
        ])
        .await;
        let args = json!({ "paths": ["/a"] });
        let answer = fake
            .signed_in("ada")
            .ask_device("dev_1", "files.trash", &args)
            .await;
        assert_eq!(answer, Ok(json!([1])));
        let wait = ("app.wait".to_owned(), json!({ "id": "app_1" }));
        assert_eq!(
            ops(&fake),
            [
                ("files.trash".to_owned(), args),
                wait.clone(),
                wait.clone(),
                wait
            ]
        );
    }

    #[tokio::test]
    async fn a_no_after_a_long_wait_is_the_answer_and_a_lost_one_says_so() {
        for (code, wanted) in [("failed", "failed"), ("not_found", LOST)] {
            let working = json!({ "ok": true, "result": { "stillWorking": "app_1" } });
            let fake = answering(vec![working, error(code)]).await;
            let answer = fake
                .signed_in("ada")
                .ask_device("dev_1", "files.trash", &json!({}))
                .await;
            assert_eq!(answer.unwrap_err().code, wanted);
        }
    }

    #[test]
    fn only_the_whole_answer_counts_as_still_working() {
        assert_eq!(still_working(&json!({ "stillWorking": "a" })), Some("a"));
        let other = json!({ "stillWorking": "a", "entries": [] });
        assert_eq!(still_working(&other), None);
        assert_eq!(still_working(&json!([])), None);
    }
}
