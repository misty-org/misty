// T3 draft routes carry an opaque ID. The calling personal window is the
// authority for all four parts of the local identity, never the incoming URL.
use crate::{
    agents::run_control::windows::account_of_window,
    browser::{app_windows, profiles},
};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;
use storage::tabs::{local::LocalStore, Error};
use uuid::Uuid;

const CHANGED: &str = "DRAFT_SCOPE_CHANGED";
const UNAVAILABLE: &str = "DRAFT_STORAGE_UNAVAILABLE";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Owner {
    account: String,
    profile: String,
    space_id: String,
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Operation {
    List,
    Read {
        id: String,
    },
    Create {
        text: String,
    },
    Update {
        id: String,
        revision: String,
        text: String,
    },
    Discard {
        id: String,
        revision: String,
    },
}

fn checked_scope(
    owner: &Owner,
    scope: &str,
    account: &str,
    profile: &str,
    space: Option<&str>,
) -> Result<String, String> {
    let account_matches = if scope == app_windows::LOCAL_SCOPE {
        account == "local"
    } else {
        scope
            .rsplit_once('|')
            .is_some_and(|(_, user)| user == account)
    };
    if !account_matches
        || account.is_empty()
        || account != owner.account
        || profile != owner.profile
        || space != Some(&owner.space_id)
        || !app_windows::valid_key(&owner.space_id)
    {
        return Err(CHANGED.into());
    }
    let bytes = serde_json::to_vec(&(scope, account, profile, space)).map_err(|_| CHANGED)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub(super) fn verify(label: &str, owner: &Owner, epoch: u64) -> Result<String, String> {
    if profiles::account_epoch() != epoch {
        return Err(CHANGED.into());
    }
    let window = app_windows::window_state(label).ok_or(CHANGED)?;
    let account = account_of_window(label).ok_or(CHANGED)?;
    checked_scope(
        owner,
        &app_windows::current_scope(),
        &account,
        &window.profile,
        window.space.as_deref(),
    )
}

// An additional guard against saving common pasted credentials. No environment
// reads, vault lookups, provider probes or reflected text in error messages.
pub(super) fn sensitive(text: &str) -> bool {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?ix)
        (?:^|[^\w])(?:sk-(?:proj-)?|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|AKIA|ASIA)[a-z0-9_-]{12,}
        |(?:^|[^\w])(?:bearer|basic)\s+[\w.+/=-]{8,}
        |(?:password|passwd|client[_-]?secret|api[_-]?key|auth[_-]?token|access[_-]?token|refresh[_-]?token|authorization|session[_-]?cookie)["']?\s*[:=]\s*\S+
        |-----BEGIN[\w\s]*PRIVATE\sKEY-----
        |[a-z][a-z0-9+.-]*://[^/\s@]+:[^/\s@]+@
        |(?:^|[^\w])eyJ[\w-]{6,}\.[\w-]{6,}\.[\w-]{12,}
        "#).expect("constant credential patterns")
    });
    SECRET.is_match(text)
}
fn valid_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|value| value.get_version_num() == 4 && value.to_string() == id)
}
fn storage_error(error: Error) -> String {
    match error {
        Error::Sequence => "DRAFT_CONFLICT",
        Error::Identity => "DRAFT_MISSING",
        Error::TooLarge => "DRAFT_LIMIT",
        _ => UNAVAILABLE,
    }
    .into()
}
fn operate(store: &mut LocalStore, scope: &str, operation: Operation) -> Result<Value, String> {
    let check = |text: &str| -> Result<(), String> {
        if text.trim().is_empty() || text.len() > 64 * 1024 {
            return Err("DRAFT_LENGTH".into());
        }
        if sensitive(text) {
            return Err("DRAFT_SENSITIVE".into());
        }
        Ok(())
    };
    let value=match operation {
        Operation::List=>{
            let drafts=store.private_drafts(scope).map_err(storage_error)?;
            return Ok(Value::Array(drafts.into_iter().map(|draft|json!({
              "id":draft.id,"savedAt":draft.saved_at,
              "preview":draft.text.split_whitespace().take(15).collect::<Vec<_>>().join(" ").chars().take(90).collect::<String>(),
            })).collect()));
        }
        Operation::Read{id} if valid_id(&id)=>store.read_private_draft(scope,&id),
        Operation::Create{text}=>{check(&text)?;store.save_private_draft(scope,None,text)}
        Operation::Update{id,revision,text} if valid_id(&id)&&valid_id(&revision)=>{
            check(&text)?;
            store.save_private_draft(scope,Some((&id,&revision)),text)
        }
        Operation::Discard{id,revision} if valid_id(&id)&&valid_id(&revision)=>{
            store.discard_private_draft(scope,&id,&revision).map_err(storage_error)?;
            return Ok(Value::Null);
        }
        _=>return Err("DRAFT_MISSING".into()),
    }.map_err(storage_error)?;
    serde_json::to_value(value).map_err(|_| UNAVAILABLE.into())
}

#[tauri::command]
pub async fn agent_local_drafts(
    webview: tauri::Webview,
    owner: Owner,
    operation: Operation,
) -> Result<Value, String> {
    local_records(webview, owner, operation, false).await
}

#[tauri::command]
pub async fn agent_bot_rooms(
    webview: tauri::Webview,
    owner: Owner,
    operation: Operation,
) -> Result<Value, String> {
    local_records(webview, owner, operation, true).await
}

// Private bot rooms have an independent encrypted namespace and quota. No
// prompt, reply or room name goes through synced records or a route.
fn bot_room_record(store: &mut LocalStore, scope: &str, operation: Operation) -> Result<Value, String> {
    let key = format!("bot-rooms:v1:{scope}");
    match &operation {
        Operation::List => {
            let mut list = Vec::new();
            for row in store.private_drafts(&key).map_err(storage_error)? {
                let room: Value = serde_json::from_str(&row.text).map_err(|_| UNAVAILABLE)?;
                list.push(json!({"id":row.id,"revision":row.revision,"savedAt":row.saved_at,
                    "name":room["name"],"botIds":room["botIds"]}));
            }
            return Ok(Value::Array(list));
        }
        Operation::Create{text} | Operation::Update{text,..} => {
            if text.len() > 64 * 1024 { return Err("DRAFT_LENGTH".into()); }
            let room: Value = serde_json::from_str(text).map_err(|_| UNAVAILABLE)?;
            if !room["name"].as_str().is_some_and(|name| !name.trim().is_empty() && name.chars().count()<=64)
                || !room["botIds"].as_array().is_some_and(|ids| (1..=8).contains(&ids.len()) && ids.iter().all(Value::is_string))
                || !room["turns"].is_array() {
                return Err(UNAVAILABLE.into());
            }
            fn contains_secret(value: &Value) -> bool {
                match value {
                    Value::Array(items) => items.iter().any(contains_secret),
                    Value::Object(object) => object.values().any(contains_secret),
                    Value::String(text) => sensitive(text),
                    _ => false,
                }
            }
            if contains_secret(&room) { return Err("DRAFT_SENSITIVE".into()); }
        }
        _ => {}
    }
    operate(store, &key, operation)
}

async fn local_records(
    webview: tauri::Webview, owner: Owner, operation: Operation, rooms: bool,
) -> Result<Value, String> {
    crate::project::person_window(&webview)?;
    let epoch = profiles::account_epoch();
    let label = webview.label().to_owned();
    let _lease = profiles::browser_lifecycle().read().await;
    let scope = verify(&label, &owner, epoch)?;
    tokio::task::spawn_blocking(move || {
        let local = profiles::local_store().map_err(|_| UNAVAILABLE)?;
        let mut store = local.lock().map_err(|_| UNAVAILABLE)?;
        if scope != verify(&label, &owner, epoch)? {
            return Err(CHANGED.into());
        }
        let result = if rooms {
            bot_room_record(&mut store, &scope, operation)?
        } else {
            operate(&mut store, &scope, operation)?
        };
        if scope != verify(&label, &owner, epoch)? {
            return Err(CHANGED.into());
        }
        Ok(result)
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use storage::tabs::local::LocalKey;

    #[test]
    fn rejects_mismatched_identity_and_protects_across_hosts() {
        let owner = Owner {
            account: "a".into(),
            profile: "p".into(),
            space_id: "s".into(),
        };
        let matches =
            |s: &str, a: &str, p: &str, w: Option<&str>| checked_scope(&owner, s, a, p, w);
        let key = matches("https://one|a", "a", "p", Some("s")).unwrap();
        assert_ne!(key, matches("https://two|a", "a", "p", Some("s")).unwrap());
        assert!(matches("https://one|b", "a", "p", Some("s")).is_err());
        assert!(matches("https://one|a", "b", "p", Some("s")).is_err());
        assert!(matches("https://one|a", "a", "q", Some("s")).is_err());
        assert!(matches("https://one|a", "a", "p", Some("other")).is_err());
        assert!(matches("https://one|a", "a", "p", None).is_err());
        assert!(matches("local", "a", "p", Some("s")).is_err());
    }

    #[test]
    fn room_records_are_private_revision_checked_and_separate_from_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = LocalStore::open(&dir.path().join("local.db"), &LocalKey::generate()).unwrap();
        let text = json!({"name":"Review", "botIds":["a","b"],"turns":[{"prompt":"local only"}]}).to_string();
        let saved = bot_room_record(&mut store,"a",Operation::Create{text:text.clone()}).unwrap();
        let id = saved["id"].as_str().unwrap().to_string();
        assert!(operate(&mut store,"a",Operation::Read{id:id.clone()}).is_err());
        assert!(bot_room_record(&mut store,"b",Operation::Read{id:id.clone()}).is_err());
        let list = bot_room_record(&mut store,"a",Operation::List).unwrap();
        assert_eq!(list[0]["name"],"Review");
        assert!(!list.to_string().contains("local only"));
        assert_eq!(bot_room_record(&mut store,"a",Operation::Update{id,revision:Uuid::new_v4().to_string(),text:text.clone()}).unwrap_err(),"DRAFT_CONFLICT");
        assert_eq!(bot_room_record(&mut store,"a",Operation::Create{text:text.replace("local only","api_key = EXAMPLE")}).unwrap_err(),"DRAFT_SENSITIVE");
    }

    #[test]
    fn common_pasted_credentials_are_refused_without_echo() {
        let dir = tempfile::tempdir().unwrap();
        let mut store =
            LocalStore::open(&dir.path().join("local.db"), &LocalKey::generate()).unwrap();
        for sample in [
            "Authorization: Bearer exampleVALUE",
            "api_key = EXAMPLE",
            "https://example:example@example.org",
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            "ghp_0000000000000000000000",
        ] {
            let result = operate(
                &mut store,
                "owner",
                Operation::Create {
                    text: sample.into(),
                },
            );
            assert_eq!(result.unwrap_err(), "DRAFT_SENSITIVE");
        }
        assert!(store.private_drafts("owner").unwrap().is_empty());
        let saved = operate(
            &mut store,
            "owner",
            Operation::Create {
                text: "Explain private key migration".into(),
            },
        )
        .unwrap();
        let id = saved["id"].as_str().unwrap();
        assert!(valid_id(id));
        assert_eq!(
            operate(&mut store, "owner", Operation::Read { id: id.into() }).unwrap(),
            saved
        );
        assert_eq!(
            operate(&mut store, "other", Operation::Read { id: id.into() }).unwrap_err(),
            "DRAFT_MISSING"
        );
    }
}
