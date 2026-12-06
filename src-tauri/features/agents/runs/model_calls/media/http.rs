use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::model_calls::error::{retryable_status, ModelError};

pub(super) fn invalid_json(status: u16) -> ModelError {
    ModelError::API {
        status,
        message: "Invalid JSON response".into(),
        retryable: retryable_status(status),
        retry_after_ms: None,
    }
}

pub(super) async fn read_json<T: DeserializeOwned>(
    response: reqwest::Response,
) -> Result<T, ModelError> {
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|_| invalid_json(status))?;
    serde_json::from_str(&text).map_err(|_| invalid_json(status))
}

pub(super) fn openai_error_message(body: &Value) -> Option<String> {
    Some(body.get("error")?.get("message")?.as_str()?.to_owned())
}
