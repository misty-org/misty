//! How a run reaches Misty's server: with its own short-lived pass, once again when the network or a full minute
//! was the only trouble, and with an answer an agent can act on.

use std::time::Duration;

use reqwest::{header, Method, StatusCode};
use serde_json::{json, Value};

use super::{DispatchContext, HostMcpRun, HostMcpServer};
use crate::host::mcp::mcp_call::{
    change_key, change_sent, note_held, note_space_name, note_unreachable,
};
use crate::host::remote::realtime::{pause, retry_after, MOST_WAIT};

/// How often something is sent again when no answer came.
const MOST_AGAIN: u32 = 2;
/// More than any answer of the server's own.
const MOST_ANSWER: usize = 32 * 1024 * 1024;

/// One request to the server with a run's pass.
#[derive(Default)]
struct PassRequest<'a> {
    method: Method,
    url: &'a str,
    body: Option<Value>,
    approval: Option<&'a str>,
    key: Option<String>,
    headers: &'a [(String, String)],
    /// A change the agent makes, so it matters whether it happened when no answer comes.
    changes: bool,
    /// The most an answer may hold, and how long it may take, when it is a file.
    file: Option<(usize, Duration)>,
}

/// Why the server didn't do what a run asked. No status means it never answered.
#[derive(Debug)]
pub(super) struct PassFailure {
    pub(super) status: u16,
    pub(super) code: String,
    message: String,
}

/// What a code of the server means to an agent, and what to do about it.
fn in_words(code: &str) -> Option<&'static str> {
    Some(match code {
        "invalid_request" | "invalid_input" | "invalid" => {
            "a value isn't one it takes. Check the IDs, dates and allowed values, then try again"
        }
        "not_found" | "space_not_found" => "there is nothing with that ID that the owner can open",
        "forbidden" | "read_only" => "the owner isn't allowed to do that in this Space",
        "version_conflict" | "conflict" => {
            "it changed since you read it. Read it again, then make your change on what it says now"
        }
        "in_trash" => "it is in the Trash. Restore it first",
        "storage_limit" | "space_storage_quota_exceeded" | "owner_storage_quota_exceeded" => {
            "there is no room left for files"
        }
        "direct_transfer_unavailable" => "it can't take files right now",
        "run_stopped" => "the owner stopped this run",
        "limit_reached" => "the owner's limit of changes for this hour is reached",
        "run_pass_space_forbidden" | "bot_space_forbidden" => "this run may not use that Space",
        "run_pass_forbidden" => "agents may not do that",
        "rate_limited" | "too_many_requests" => {
            "there are too many requests right now. Wait a minute"
        }
        "not_authenticated" | "invalid_run_pass" | "unauthorized" => "this run's pass is over",
        "internal_error" => "something went wrong there. Try again later",
        _ => return None,
    })
}

pub(crate) const UNREACHABLE: &str = "Could not reach Misty server";

impl PassFailure {
    fn read(status: StatusCode, text: &str) -> Self {
        let body = serde_json::from_str::<Value>(text).unwrap_or_default();
        let word = |names: &[&str]| {
            names
                .iter()
                .find_map(|name| body[*name].as_str().filter(|word| !word.trim().is_empty()))
                .unwrap_or_default()
                .to_owned()
        };
        let code = word(&["code", "error"]);
        let said = word(&["reason", "message"]);
        let field = word(&["field"]);
        let said = match (said.is_empty(), in_words(&code)) {
            (false, _) => said,
            (true, Some(words)) => words.to_owned(),
            (true, None) if !code.is_empty() => code.replace('_', " "),
            _ => crate::host::runs::wakes::clip_text(text.trim(), 300),
        };
        let about = if field.is_empty() {
            String::new()
        } else {
            format!(" (`{field}`)")
        };
        let code_shown = if code.is_empty() {
            status.as_u16().to_string()
        } else {
            code.clone()
        };
        Self {
            status: status.as_u16(),
            code,
            message: format!(
                "Misty's server said no ({code_shown}): {}{about}.",
                said.trim_end_matches('.')
            ),
        }
    }

    fn lost(why: &str) -> Self {
        Self {
            status: 0,
            code: String::new(),
            message: format!("{UNREACHABLE}: {why}"),
        }
    }

    /// The owner stopped the run, or the family it belongs to.
    pub(super) fn stopped(&self) -> bool {
        self.code == "run_stopped"
    }

    /// The server understood and said no. Trying again changes nothing.
    pub(super) fn refused(&self) -> bool {
        (400..500).contains(&self.status) && !matches!(self.status, 401 | 408 | 425 | 429)
    }
}

impl std::fmt::Display for PassFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// What came back, whatever it says.
struct Answer {
    status: StatusCode,
    /// How long the server asks to be left alone.
    wait: Option<Duration>,
    /// Where the file that was asked for is kept.
    kept_at: Option<url::Url>,
    body: Vec<u8>,
}

/// The address of a file the server sends its reader on to. Only a server on this computer, which is one being worked
/// on, may keep its files without a secure connection.
fn file_address(asked: &str, place: &str) -> Option<url::Url> {
    let asked = url::Url::parse(asked).ok()?;
    let address = asked.join(place).ok()?;
    let plain = asked.scheme() == "http" && address.scheme() == "http";
    (address.scheme() == "https" || plain).then_some(address)
}

/// The name of the Space a request was about, which the server sends along for what the owner is told later.
fn space_name(headers: &header::HeaderMap) -> Option<String> {
    let sent = headers.get("misty-space-name")?.to_str().ok()?;
    let pair = format!("name={sent}");
    let (_, name) = url::form_urlencoded::parse(pair.as_bytes()).next()?;
    (!name.trim().is_empty()).then(|| name.into_owned())
}

/// Reads an answer without ever holding more than `most`.
pub(super) async fn read_at_most(
    mut answer: reqwest::Response,
    most: usize,
) -> Result<Vec<u8>, String> {
    let too_large = || format!("it is over the limit of {} MB", most / (1024 * 1024));
    if answer
        .content_length()
        .is_some_and(|size| size > most as u64)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(part) = answer
        .chunk()
        .await
        .map_err(|why| why.without_url().to_string())?
    {
        if body.len() + part.len() > most {
            return Err(too_large());
        }
        body.extend_from_slice(&part);
    }
    Ok(body)
}

impl HostMcpServer {
    /// Asks the server something for a run. Changes an agent makes go through [`Self::change_on_server`].
    pub(super) async fn ask_server(
        &self,
        config: &HostMcpRun,
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, PassFailure> {
        let request = PassRequest {
            method,
            url,
            body,
            ..PassRequest::default()
        };
        self.send_with_pass(config, &request).await
    }

    /// Something an agent's call only looks up, though it is asked with a POST. It may be asked again at any time.
    pub(super) async fn look_on_server(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        url: &str,
        body: Value,
    ) -> Result<Value, PassFailure> {
        let request = PassRequest {
            method: Method::POST,
            url,
            body: Some(body),
            approval: ctx.approved_question_id,
            ..PassRequest::default()
        };
        self.send_with_pass(config, &request).await
    }

    /// Something an agent's call reads or changes, with the owner's yes when there was one, and a key the server
    /// knows a repeated change by.
    pub(super) async fn change_on_server(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, PassFailure> {
        self.change_with_headers(config, ctx, &[], method, url, body)
            .await
    }

    async fn change_with_headers(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        headers: &[(String, String)],
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, PassFailure> {
        let changes = method != Method::GET;
        let request = PassRequest {
            changes,
            method,
            url,
            body,
            approval: ctx.approved_question_id,
            key: ctx
                .idempotency_key
                .filter(|key| changes && !key.trim().is_empty())
                .map(change_key),
            headers,
            file: None,
        };
        self.send_with_pass(config, &request).await
    }

    pub(super) async fn run_pass_json(
        &self,
        config: &HostMcpRun,
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        let request = PassRequest {
            changes: method != Method::GET,
            method,
            url,
            body,
            ..PassRequest::default()
        };
        self.send_with_pass(config, &request)
            .await
            .map_err(|why| why.to_string())
    }

    pub(super) async fn run_pass_json_ctx(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        self.change_on_server(config, ctx, method, url, body)
            .await
            .map_err(|why| why.to_string())
    }

    pub(super) async fn run_pass_json_with_headers(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        extra_headers: &[(String, String)],
        method: Method,
        url: &str,
        body: Option<Value>,
    ) -> Result<Value, String> {
        self.change_with_headers(config, ctx, extra_headers, method, url, body)
            .await
            .map_err(|why| why.to_string())
    }

    /// A file's bytes. The server sends the reader on to where files are kept.
    pub(super) async fn run_pass_bytes(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        url: &str,
        most: usize,
        time: Duration,
    ) -> Result<Vec<u8>, PassFailure> {
        let request = PassRequest {
            method: Method::GET,
            url,
            approval: ctx.approved_question_id,
            file: Some((most, time)),
            ..PassRequest::default()
        };
        self.fetch_with_pass(config, &request).await
    }

    async fn send_with_pass(
        &self,
        config: &HostMcpRun,
        request: &PassRequest<'_>,
    ) -> Result<Value, PassFailure> {
        // Boxed, since it is big and every tool that asks the server would hold copies of it on its stack.
        let body = Box::pin(self.fetch_with_pass(config, request)).await?;
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(json!({ "ok": true }));
        }
        serde_json::from_slice(&body).map_err(|why| PassFailure {
            status: 200,
            code: String::new(),
            message: format!("Could not read what Misty's server answered: {why}"),
        })
    }

    async fn send_once(
        &self,
        config: &HostMcpRun,
        request: &PassRequest<'_>,
    ) -> Result<Answer, String> {
        let pass = self.current_run_pass(config);
        let mut sending = self
            .http_client()
            .request(request.method.clone(), request.url)
            .header(header::AUTHORIZATION, format!("Bearer {pass}"));
        if let Some(question) = request.approval.filter(|id| !id.trim().is_empty()) {
            sending = sending.header("Misty-Approval", question);
        }
        if let Some(key) = &request.key {
            sending = sending.header("Idempotency-Key", key);
        }
        let reads = self.reads_to_tell(config);
        if let Some((said, _)) = &reads {
            sending = sending.header("Misty-Run-Reads", said);
        }
        for (name, value) in request.headers {
            if !name.trim().is_empty() && !value.trim().is_empty() {
                sending = sending.header(name.as_str(), value.as_str());
            }
        }
        if let Some(payload) = &request.body {
            sending = sending.json(payload);
        }
        if let Some((_, time)) = request.file {
            sending = sending.timeout(time);
        }
        let answer = sending
            .send()
            .await
            .map_err(|why| why.without_url().to_string())?;
        let status = answer.status();
        if let Some((_, knows)) = reads.filter(|_| status.is_success() || status.is_redirection()) {
            self.reads_told(config, knows);
        }
        let wait = retry_after(answer.headers());
        if let Some(name) = space_name(answer.headers()) {
            note_space_name(name);
        }
        let kept_at = request
            .file
            .filter(|_| status.is_redirection())
            .and_then(|_| answer.headers().get(header::LOCATION)?.to_str().ok())
            .and_then(|place| file_address(request.url, place));
        let most = match request.file {
            Some((most, _)) if status.is_success() => most,
            _ => MOST_ANSWER,
        };
        let body = read_at_most(answer, most).await?;
        Ok(Answer {
            status,
            wait,
            kept_at,
            body,
        })
    }

    /// Reads a file from where files are kept. The address is good for this file alone, and the run's pass is only for
    /// Misty's own server, so it isn't sent along.
    async fn read_kept_file(
        &self,
        address: url::Url,
        most: usize,
        time: Duration,
    ) -> Result<Vec<u8>, String> {
        let answer = self
            .http_client()
            .get(address)
            .timeout(time)
            .send()
            .await
            .map_err(|why| why.without_url().to_string())?;
        if !answer.status().is_success() {
            return Err(format!(
                "the file store answered {}",
                answer.status().as_u16()
            ));
        }
        read_at_most(answer, most).await
    }

    /// What the person typed in their own terminal goes with their own sign-in on this computer. No agent's run gets here.
    async fn fetch_as_person(
        &self,
        config: &HostMcpRun,
        request: &PassRequest<'_>,
    ) -> Result<Vec<u8>, PassFailure> {
        let no = |message: String| PassFailure {
            status: 0,
            code: String::new(),
            message,
        };
        if request.file.is_some() || !request.headers.is_empty() {
            return Err(no(
                "Files don't go through a terminal yet. Open Misty for that.".to_owned(),
            ));
        }
        let base = config.api_base.as_deref().unwrap_or_default();
        let path = request.url.strip_prefix(base.trim_end_matches('/'));
        let Some(path) = path.filter(|path| path.starts_with('/')) else {
            return Err(no("That isn't on Misty's server.".to_owned()));
        };
        let control = self.control().map_err(no)?;
        let body = request.body.clone().unwrap_or(Value::Null);
        let sent = request.changes.then(|| change_sent(false));
        let heard = control
            .realtime
            .call_method(request.method.clone(), path, body)
            .await;
        let status = heard.as_ref().err().and_then(|why| why.status());
        if let Some(sent) = sent {
            if heard.is_ok() || status.is_some_and(|status| (400..500).contains(&status)) {
                sent.answered();
            }
        }
        match heard {
            Ok(Value::Null) => Ok(Vec::new()),
            Ok(answer) => Ok(answer.to_string().into_bytes()),
            Err(why) => Err(match status.map(StatusCode::from_u16) {
                Some(Ok(status)) => {
                    PassFailure::read(status, &json!({ "code": why.code() }).to_string())
                }
                _ => {
                    note_unreachable();
                    PassFailure::lost(&why.to_string())
                }
            }),
        }
    }

    /// The one way a run reaches the server. A pass that ran out is renewed once. Without an answer, the same thing is
    /// sent again only when that can't do it twice.
    async fn fetch_with_pass(
        &self,
        config: &HostMcpRun,
        request: &PassRequest<'_>,
    ) -> Result<Vec<u8>, PassFailure> {
        if super::person::is_person(config) {
            return self.fetch_as_person(config, request).await;
        }
        // Dropped without an answer, it leaves in doubt whether the change happened.
        let sent = request.changes.then(|| change_sent(request.key.is_some()));
        let answered = |sent: Option<crate::host::mcp::mcp_call::ChangeSent>| {
            if let Some(sent) = sent {
                sent.answered();
            }
        };
        let harmless = !request.changes || request.key.is_some();
        let (mut renewed, mut again, mut waited) = (false, 0, Duration::ZERO);
        loop {
            let mut asked = self.send_once(config, request).await;
            if let (Ok(answer), Some((most, time))) = (&mut asked, request.file) {
                if let Some(address) = answer.kept_at.take() {
                    match self.read_kept_file(address, most, time).await {
                        Ok(bytes) => return Ok(bytes),
                        Err(why) => asked = Err(why),
                    }
                }
            }
            let answer = match asked {
                Ok(answer) => answer,
                Err(_) if harmless && again < MOST_AGAIN => {
                    again += 1;
                    tokio::time::sleep(pause(again)).await;
                    continue;
                }
                Err(why) => {
                    note_unreachable();
                    return Err(PassFailure::lost(&why));
                }
            };
            let status = answer.status;
            if status.is_success() {
                answered(sent);
                return Ok(answer.body);
            }
            if status == StatusCode::UNAUTHORIZED && !renewed {
                if let Some(control) = self.control_opt() {
                    if let Some(fresh) = control.renew_run_pass(&config.job_id).await {
                        self.update_run_pass(config, fresh);
                        renewed = true;
                        continue;
                    }
                }
            }
            let failure = PassFailure::read(status, &String::from_utf8_lossy(&answer.body));
            if status == StatusCode::TOO_MANY_REQUESTS {
                // It wasn't even looked at, so waiting and asking again is always right.
                let wait = answer.wait.unwrap_or(Duration::from_secs(1)) + pause(1);
                if waited + wait <= MOST_WAIT {
                    waited += wait;
                    tokio::time::sleep(wait).await;
                    continue;
                }
            }
            let gateway =
                matches!(status.as_u16(), 408 | 502 | 503 | 504) && failure.code.is_empty();
            let in_progress = failure.code == "request_in_progress";
            if (gateway || in_progress) && harmless && again < MOST_AGAIN {
                again += 1;
                tokio::time::sleep(pause(again)).await;
                continue;
            }
            if status.is_server_error() {
                note_unreachable();
            }
            if matches!(
                failure.code.as_str(),
                "approval_required" | "document_refused"
            ) {
                note_held(serde_json::from_slice(&answer.body).unwrap_or_default());
            }
            match failure.code.as_str() {
                // The server can't say either, now or ever.
                "request_unknown" | "idempotency_key_reused" => {
                    if let Some(sent) = sent {
                        sent.lost_for_good();
                    }
                }
                _ if in_progress || status.is_server_error() || status.as_u16() == 408 => {}
                _ => answered(sent),
            }
            return Err(failure);
        }
    }
}

#[cfg(test)]
#[path = "mcp_pass_tests.rs"]
mod tests;
