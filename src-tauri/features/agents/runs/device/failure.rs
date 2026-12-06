use std::fmt;

use serde_json::{json, Value};

use crate::model_calls::ModelError;

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceCallFailure {
    pub status: u16,
    pub body: Value,
}

#[derive(Debug)]
pub enum CallError {
    Call {
        status: u16,
        code: &'static str,
        message: String,
    },
    Model(ModelError),
    TimedOut,
    Unreadable(&'static str),
}

impl CallError {
    pub(crate) fn call(status: u16, code: &'static str, message: &str) -> Self {
        Self::Call {
            status,
            code,
            message: message.to_owned(),
        }
    }

    pub(crate) fn invalid() -> Self {
        Self::call(400, "invalid_model_call", "Invalid model call")
    }
}

impl From<ModelError> for CallError {
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Call { code, message, .. } => write!(formatter, "{code}: {message}"),
            Self::Model(error) => write!(formatter, "{error}"),
            Self::TimedOut => formatter.write_str("The operation timed out."),
            Self::Unreadable(what) => formatter.write_str(what),
        }
    }
}

pub fn model_call_failure(error: &CallError) -> DeviceCallFailure {
    let (upstream, setup) = match error {
        CallError::Call {
            status,
            code,
            message,
        } => {
            return DeviceCallFailure {
                status: *status,
                body: json!({ "code": code, "message": message }),
            };
        }
        CallError::Model(ModelError::Setup { code, detail }) => (0, Some((*code, detail.as_str()))),
        CallError::Model(ModelError::API { status, .. }) if (400..600).contains(status) => {
            (*status, None)
        }
        _ => (0, None),
    };
    if let Some((code, detail)) = setup {
        let status = if code == "model_key_needed" { 409 } else { 400 };
        return DeviceCallFailure {
            status,
            body: json!({ "code": code, "message": detail }),
        };
    }
    DeviceCallFailure {
        status: 502,
        body: json!({
            "code": "model_call_failed",
            "message": "The model provider could not complete the request.",
            "upstream_status": upstream,
        }),
    }
}

pub(super) fn answered(
    path: &str,
    result: Result<Value, CallError>,
) -> Result<Value, DeviceCallFailure> {
    result.map_err(|error| {
        let failure = model_call_failure(&error);
        if failure.status >= 500 {
            super::super::logger::process_log(&format!(
                "device call /v1/device/{path} failed {error}"
            ));
        }
        failure
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_failures_keep_only_a_status() {
        let failure = model_call_failure(&CallError::Model(ModelError::API {
            status: 401,
            message: "secret echoed by provider".into(),
            retryable: false,
            retry_after_ms: None,
        }));
        assert_eq!(
            failure,
            DeviceCallFailure {
                status: 502,
                body: json!({ "code": "model_call_failed", "message": "The model provider could not complete the request.", "upstream_status": 401 }),
            }
        );
    }

    #[test]
    fn a_status_that_is_not_a_failure_reads_as_none() {
        let failure = model_call_failure(&CallError::Model(ModelError::API {
            status: 200,
            message: "in the stream".into(),
            retryable: false,
            retry_after_ms: None,
        }));
        assert_eq!(failure.body["upstream_status"], 0);
        assert_eq!(model_call_failure(&CallError::TimedOut).status, 502);
    }

    #[test]
    fn setup_failures_say_what_to_do() {
        let needed = ModelError::Setup {
            code: "model_key_needed",
            detail: "Add a model key in Settings → Models.".into(),
        };
        assert_eq!(
            model_call_failure(&CallError::Model(needed)),
            DeviceCallFailure {
                status: 409,
                body: json!({ "code": "model_key_needed", "message": "Add a model key in Settings → Models." })
            }
        );
        let other = ModelError::Setup {
            code: "model_unsupported",
            detail: "No.".into(),
        };
        assert_eq!(model_call_failure(&CallError::Model(other)).status, 400);
    }

    #[test]
    fn refused_calls_keep_their_status_and_code() {
        assert_eq!(
            model_call_failure(&CallError::call(
                422,
                "embedding_dimensions",
                "The embedding model must give 8-number vectors."
            )),
            DeviceCallFailure {
                status: 422,
                body: json!({ "code": "embedding_dimensions", "message": "The embedding model must give 8-number vectors." })
            }
        );
    }
}
