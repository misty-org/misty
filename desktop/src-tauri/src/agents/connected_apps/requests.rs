use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use super::AccountStore as Store;
use super::{grants::write_grant, policy::Amount};

const REQUEST_KIND: &str = "app_request";

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default()
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Request {
    pub id: String,
    pub run_id: String,
    pub kind: String,
    pub subject: String,
    pub arguments_hash: String,
    pub title: String,
    pub summary: String,
    pub state: String,
    pub expires_at: i64,
    pub created_at: i64,
    pub decided_at: Option<i64>,
    pub permission_mode: String,
    pub grant: Option<Remember>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Remember {
    pub action: String,
    pub scope_kind: String,
    pub scope_id: String,
    pub cap: Option<Amount>,
    pub label: String,
}

pub(super) fn storage(error: rusqlite::Error) -> String {
    format!("Misty couldn't read this device's app requests. {error}")
}

pub(super) fn save(
    account: &str,
    connection: &Connection,
    request: &Request,
) -> rusqlite::Result<()> {
    let document = serde_json::to_string(request).map_err(|_| rusqlite::Error::InvalidQuery)?;
    connection.execute(
        "INSERT INTO agent_chats (account, kind, id, document, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (account, kind, id)
         DO UPDATE SET document = excluded.document, updated_at = excluded.updated_at",
        params![account, REQUEST_KIND, request.id, document, now_ms()],
    )?;
    Ok(())
}

fn read_one(account: &str, connection: &Connection, id: &str) -> rusqlite::Result<Option<Request>> {
    let document: Option<String> = connection
        .query_row(
            "SELECT document FROM agent_chats WHERE account = ?1 AND kind = ?2 AND id = ?3",
            params![account, REQUEST_KIND, id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(document.and_then(|text| serde_json::from_str(&text).ok()))
}

fn expire(
    account: &str,
    connection: &Connection,
    request: &mut Request,
    now: i64,
) -> rusqlite::Result<()> {
    if matches!(request.state.as_str(), "pending" | "approved") && request.expires_at <= now {
        request.state = "expired".to_owned();
        save(account, connection, request)?;
    }
    Ok(())
}

pub fn get(store: &Store, id: &str) -> Result<Option<Request>, String> {
    let account = store.account();
    let mut connection = store.connect().map_err(storage)?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let mut request = read_one(account, &transaction, id).map_err(storage)?;
    if let Some(request) = request.as_mut() {
        expire(account, &transaction, request, now_ms()).map_err(storage)?;
    }
    transaction.commit().map_err(storage)?;
    Ok(request)
}

pub fn decide(store: &Store, id: &str, decision: &str) -> Result<Request, String> {
    let account = store.account();
    const STALE: &str = "That request has already been answered or has expired.";
    let mut connection = store.connect().map_err(storage)?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(storage)?;
    let now = now_ms();
    let mut request = read_one(account, &transaction, id)
        .map_err(storage)?
        .ok_or("That request does not exist.")?;
    expire(account, &transaction, &mut request, now).map_err(storage)?;
    if request.state != "pending" {
        transaction.commit().map_err(storage)?;
        return Err(STALE.to_owned());
    }
    let state = match decision {
        "continue" | "remember" if request.kind == "approve" => "approved",
        "deny" => "declined",
        _ => return Err(STALE.to_owned()),
    };
    if decision == "remember" {
        let grant = request.grant.clone().ok_or("This can't be remembered.")?;
        write_grant(account, &transaction, &grant, now).map_err(storage)?;
    }
    request.state = state.to_owned();
    request.decided_at = Some(now);
    save(account, &transaction, &request).map_err(storage)?;
    transaction.commit().map_err(storage)?;
    Ok(request)
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod tests;
