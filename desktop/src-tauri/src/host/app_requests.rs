//! What another of the person's devices asks of Files here, through the background program. It never goes to a
//! window: the checks, the question to the person and the files are all in this part of the app.
use protocol::{AppSide, ClientMessage, HostEvent, Refusal, Reply};
use serde_json::Value;

use super::commands::{too_large, AppRequest, LARGEST_ANSWER};
use crate::files::remote::{devices::Here, remote_files};

const AT_ONCE: usize = 24;
static TURNS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(AT_ONCE);

/// Takes what is for Files. Anything else is for a window.
pub(super) fn route(event: &HostEvent) -> bool {
    let HostEvent::AppRequest { id, op } = event else {
        return false;
    };
    if !op.starts_with("files.") {
        return false;
    }
    super::in_background(take(id.clone()));
    true
}

async fn take(id: String) {
    let Ok(hub) = super::current() else {
        return;
    };
    let by = AppSide::Files;
    // The host gives it up after a few seconds, so it is taken before it waits for a turn. Another Misty that is
    // open may have been faster.
    let taken = hub
        .request(ClientMessage::AppRequestTake { id: id.clone(), by })
        .await;
    let Ok(Reply::Json(asked)) = taken else {
        return;
    };
    let result = match serde_json::from_str::<Option<AppRequest>>(&asked) {
        Ok(None) => return,
        Ok(Some(request)) => {
            let _turn = TURNS.acquire().await;
            tauri::async_runtime::spawn_blocking(move || answer(request))
                .await
                .unwrap_or_else(|_| Err(refusal("failed", "Something went wrong there.")))
        }
        Err(_) => Err(refusal("invalid", "That request can't be read.")),
    };
    let _ = hub
        .request(ClientMessage::AppRequestAnswer { id, by, result })
        .await;
}

fn refusal(code: &str, why: &str) -> Refusal {
    Refusal {
        code: code.into(),
        why: why.into(),
    }
}

fn answer(request: AppRequest) -> Result<String, Refusal> {
    let AppRequest {
        op,
        args,
        from,
        key,
    } = request;
    remote_files(&Here, &op, args, &from, &key)
        .map_err(|refused| refusal(refused.code, &refused.message))
        .and_then(written)
}

fn written(answer: Value) -> Result<String, Refusal> {
    let answer = answer.to_string();
    if answer.len() > LARGEST_ANSWER {
        return Err(too_large());
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_is_too_large_is_refused_with_a_code() {
        let small = written(serde_json::json!({ "a": 1 }));
        assert_eq!(small, Ok(r#"{"a":1}"#.to_owned()));
        let large = written(Value::String("x".repeat(LARGEST_ANSWER)));
        assert_eq!(large.unwrap_err().code, "too_large");
    }

    #[test]
    fn a_request_for_a_window_is_left_to_it() {
        let asked = HostEvent::AppRequest {
            id: "app_1".into(),
            op: "agents.list".into(),
        };
        assert!(!route(&asked));
    }
}
