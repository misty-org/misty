use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
    pub uncertain: bool,
}

pub(super) fn rejected(code: &str, message: impl Into<String>) -> Failure {
    Failure {
        code: code.to_owned(),
        message: message.into(),
        uncertain: false,
    }
}
