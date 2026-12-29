use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Read,
    Write,
    Consequential,
    Destructive,
}

const DESTRUCTIVE: &[&str] = &[
    "DELETE", "DELETES", "REMOVE", "REMOVES", "TRASH", "PURGE", "ERASE", "DESTROY", "WIPE",
];
const CONSEQUENTIAL: &[&str] = &[
    "SEND",
    "SENDS",
    "REPLY",
    "FORWARD",
    "POST",
    "POSTS",
    "PUBLISH",
    "SHARE",
    "SHARING",
    "INVITE",
    "TWEET",
    "RETWEET",
    "BROADCAST",
    "SUBMIT",
    "TRANSFER",
    "PAY",
    "PAYMENT",
    "PURCHASE",
    "BUY",
    "ORDER",
    "CHARGE",
    "REFUND",
    "PERMISSION",
    "PERMISSIONS",
    "REVOKE",
    "GRANT",
    "MERGE",
    "DEPLOY",
    "CANCEL",
];
const SEND_NOUNS: &[&str] = &[
    "MESSAGE", "MESSAGES", "EMAIL", "EMAILS", "COMMENT", "COMMENTS", "DM", "SMS",
];
const MAKES: &[&str] = &["CREATE", "ADD", "NEW", "WRITE", "COMPOSE", "START"];
const STAYS_PRIVATE: &[&str] = &["DRAFT", "DRAFTS", "LABEL", "LABELS", "FOLDER", "FILTER"];
const READ: &[&str] = &[
    "GET", "LIST", "FETCH", "SEARCH", "FIND", "READ", "RETRIEVE", "QUERY", "LOOKUP", "VIEW",
    "COUNT", "CHECK",
];
pub fn classify(slug: &str, tags: &[String]) -> Kind {
    let tagged = |tag: &str| tags.iter().any(|item| item == tag);
    let upper = slug.to_uppercase();
    let parts: Vec<&str> = upper.split('_').collect();
    let names = |set: &[&str]| parts.iter().any(|part| set.contains(part));
    if tagged("destructiveHint") {
        return Kind::Destructive;
    }
    if tagged("readOnlyHint") {
        return Kind::Read;
    }
    if names(DESTRUCTIVE) {
        return Kind::Destructive;
    }
    if names(CONSEQUENTIAL) {
        return Kind::Consequential;
    }
    if !tagged("createHint") && !tagged("updateHint") && parts.len() > 1 && READ.contains(&parts[1])
    {
        return Kind::Read;
    }
    if names(SEND_NOUNS) && names(MAKES) && !names(STAYS_PRIVATE) {
        return Kind::Consequential;
    }
    Kind::Write
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Amount {
    pub max_amount_minor: i64,
    pub currency: String,
}

pub const ACTION_PAYMENT: &str = "payment";
