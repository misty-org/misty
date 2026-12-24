//! AI in code: asks OpenRouter straight from this phone with the person's own key.
//!
//! The key is typed once and kept in the phone's keychain. The app can replace or remove it, and ask
//! whether there is one, but it never gets it back. Misty's server has no part in this.

use crate::{keychain, transport};
use serde::Deserialize;
use serde_json::{json, Value};
use zeroize::Zeroizing;

/// One entry with every account's own key, so nobody signed in here can use or see that another has one.
const KEYS: &str = "openrouter";

#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "camelCase")]
pub enum CodeAi {
    HasKey,
    SetKey { key: String },
    RemoveKey,
    Spending,
    Models,
    Complete { question: openrouter::Question },
}

/// The accounts, each with its key.
type Keys = Zeroizing<Vec<(String, String)>>;

/// Earlier versions kept one key as it is. It belongs to the account that first looks for it.
fn every(account: &str) -> Result<Keys, String> {
    let Some(text) = keychain::read(KEYS)?.map(Zeroizing::new) else {
        return Ok(Keys::default());
    };
    if let Ok(keys) = serde_json::from_str(&text) {
        return Ok(Zeroizing::new(keys));
    }
    let keys = Zeroizing::new(vec![(account.to_owned(), text.to_string())]);
    keep(&keys)?;
    Ok(keys)
}

fn keep(keys: &Keys) -> Result<(), String> {
    if keys.is_empty() {
        return keychain::delete(KEYS);
    }
    let text =
        Zeroizing::new(serde_json::to_string::<Vec<_>>(keys).map_err(|error| error.to_string())?);
    keychain::write(KEYS, &text)
}

fn kept(account: &str) -> Result<Option<Zeroizing<String>>, String> {
    Ok(every(account)?
        .iter()
        .find(|(whose, _)| whose == account)
        .map(|(_, key)| Zeroizing::new(key.clone())))
}

fn needed(account: &str) -> Result<Zeroizing<String>, String> {
    kept(account)?
        .ok_or_else(|| "Add an OpenRouter API key in Settings → AI in code first.".to_owned())
}

/// The key outlives an app that was deleted, so a new install forgets it.
pub fn forget() {
    let _ = keychain::delete(KEYS);
}

async fn answer(account: &str, ask: CodeAi) -> Result<Value, String> {
    transport::prepare_tls();
    let told = match ask {
        CodeAi::HasKey => json!(kept(account)?.is_some()),
        CodeAi::SetKey { key } => {
            let key = Zeroizing::new(key);
            let checked = openrouter::checked_key(&key)?;
            let mut keys = every(account)?;
            keys.retain(|(whose, _)| whose != account);
            keys.push((account.to_owned(), checked.to_owned()));
            keep(&keys)?;
            json!(true)
        }
        CodeAi::RemoveKey => {
            let mut keys = every(account)?;
            keys.retain(|(whose, _)| whose != account);
            keep(&keys)?;
            json!(false)
        }
        CodeAi::Spending => json!(openrouter::spending(openrouter::API, &needed(account)?).await?),
        CodeAi::Models => json!(openrouter::models(openrouter::API, &needed(account)?).await?),
        CodeAi::Complete { question } => {
            // Refused before the key is even read.
            openrouter::check(&question)?;
            json!(openrouter::complete(openrouter::API, &needed(account)?, &question).await?)
        }
    };
    Ok(told)
}

/// Giving up on the request drops this, which closes the connection to OpenRouter.
pub async fn told(account: &str, ask: CodeAi) -> Value {
    match answer(account, ask).await {
        Ok(result) => json!({ "result": result }),
        Err(detail) => json!({ "error": "refused", "detail": detail }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_key_is_kept_and_never_told() {
        assert_eq!(
            told("ana", CodeAi::HasKey).await,
            json!({ "result": false })
        );
        let set = told(
            "ana",
            CodeAi::SetKey {
                key: " typed-here ".into(),
            },
        )
        .await;
        assert_eq!(set, json!({ "result": true }));
        assert_eq!(kept("ana").unwrap().unwrap().as_str(), "typed-here");
        assert_eq!(told("ana", CodeAi::HasKey).await, json!({ "result": true }));
        assert_eq!(
            told("theo", CodeAi::HasKey).await,
            json!({ "result": false })
        );
        assert!(told("theo", CodeAi::Models).await["detail"]
            .as_str()
            .unwrap()
            .starts_with("Add an OpenRouter"));
        let secret: CodeAi = serde_json::from_value(json!({
            "ask": "complete",
            "question": { "feature": "inlineEdit", "model": "a/b", "filePath": "app/.env", "systemPrompt": "", "userPrompt": "" },
        }))
        .unwrap();
        assert_eq!(told("ana", secret).await["detail"], openrouter::SECRET_FILE);
        assert_eq!(
            told("ana", CodeAi::RemoveKey).await,
            json!({ "result": false })
        );
        assert!(kept("ana").unwrap().is_none());

        // A key from before accounts had their own goes to whoever looks for it first.
        keychain::write(KEYS, "typed-long-ago").unwrap();
        assert_eq!(kept("theo").unwrap().unwrap().as_str(), "typed-long-ago");
        assert!(kept("ana").unwrap().is_none());
        forget();
    }
}
