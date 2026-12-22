
pub(crate) mod session_history;


use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedSessionMessage {
    pub role: String,
    pub text: String,
}

