use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum APIError {
    #[error("{0}")]
    Message(String),
    #[error("HTTP request failed: {0}")]
    Http(String),
    #[error("Service unavailable: {0}")]
    Unavailable(String),
}

impl Serialize for APIError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<reqwest::Error> for APIError {
    fn from(value: reqwest::Error) -> Self {
        Self::Http(value.to_string())
    }
}

impl From<serde_json::Error> for APIError {
    fn from(value: serde_json::Error) -> Self {
        Self::Message(value.to_string())
    }
}

impl From<std::io::Error> for APIError {
    fn from(value: std::io::Error) -> Self {
        Self::Message(value.to_string())
    }
}

pub type APIResult<T> = Result<T, APIError>;

impl From<crate::settings::Error> for APIError {
    fn from(value: crate::settings::Error) -> Self {
        Self::Message(value.to_string())
    }
}
