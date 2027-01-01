// Keep each connection local to the person, profile and Space that authorized it.
// Windows in the same scope share one credential, never a global provider fallback.
use super::StoredTrackerAuth;
use serde::Deserialize;
use std::sync::Mutex;
use zeroize::Zeroizing;

#[cfg(not(test))]
use misty_core::storage::keychain;

#[cfg(test)]
mod keychain {
    use std::{
        collections::HashMap,
        io,
        sync::{LazyLock, Mutex},
    };
    static MOCK: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    pub fn load(_: &str, key: &str) -> io::Result<Option<String>> {
        Ok(MOCK.lock().unwrap().get(key).cloned())
    }
    pub fn store(_: &str, key: &str, value: &str) -> io::Result<()> {
        MOCK.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    pub fn delete(_: &str, key: &str) -> io::Result<()> {
        MOCK.lock().unwrap().remove(key);
        Ok(())
    }
}

static ACCESS: Mutex<()> = Mutex::new(());
const SERVICE: &str = "com.mistysys.desktop.issue-trackers.v1";
const STORAGE: &str = "Couldn't access the secure tracker connection.";
const OWNER: &str = "The account, profile or Space changed. Reopen the tracker.";
pub(super) const STALE: &str = "The tracker connection changed. Refresh and try again.";

#[derive(Clone, PartialEq, Eq, Deserialize)]
struct Scope(String, String, String, Option<String>);

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Owner {
    label: String,
    scope: Scope,
}

impl Owner {
    pub fn checked<R: tauri::Runtime>(
        webview: &tauri::Webview<R>,
        scope: &str,
    ) -> Result<Self, String> {
        crate::project::person_window(webview)?;
        let owner = Self {
            label: webview.label().into(),
            scope: serde_json::from_str(scope).map_err(|_| OWNER)?,
        };
        owner.check()?;
        Ok(owner)
    }

    pub fn check(&self) -> Result<(), String> {
        let Scope(account, profile, window, space) = &self.scope;
        if account.is_empty()
            || profile.is_empty()
            || window.is_empty()
            || crate::agents::run_control::windows::account_of_window(&self.label).as_ref()
                != Some(account)
            || !crate::browser::app_windows::window_state(&self.label).is_some_and(|s| {
                let current = s
                    .space
                    .as_deref()
                    .filter(|key| !matches!(*key, "none" | "personal"));
                s.profile == *profile && s.window_id == *window && current == space.as_deref()
            })
        {
            return Err(OWNER.into());
        }
        Ok(())
    }

    // Serialize the check and write so two pending connects cannot overwrite each other.
    async fn access<T: Send + 'static>(
        &self,
        provider: &str,
        op: impl FnOnce(&str, Option<StoredTrackerAuth>) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        if !matches!(provider, "linear" | "jira") {
            return Err("Unsupported issue tracker.".into());
        }
        let Scope(account, profile, _, space) = &self.scope;
        let key =
            serde_json::to_string(&(account, profile, space, provider)).map_err(|_| STORAGE)?;
        let owner = self.clone();
        let provider = provider.to_owned();
        tokio::task::spawn_blocking(move || {
            let _guard = ACCESS.lock().map_err(|_| STORAGE)?;
            owner.check()?;
            let auth = keychain::load(SERVICE, &key)
                .map_err(|_| STORAGE)?
                .map(Zeroizing::new)
                .map(|raw| serde_json::from_str::<StoredTrackerAuth>(&raw))
                .transpose()
                .map_err(|_| STORAGE)?;
            if auth
                .as_ref()
                .is_some_and(|auth| auth.provider != provider || auth.connection_id.is_empty())
            {
                return Err(STORAGE.into());
            }
            owner.check()?;
            op(&key, auth)
        })
        .await
        .map_err(|_| STORAGE)?
    }
    pub async fn read(&self, provider: &str) -> Result<Option<StoredTrackerAuth>, String> {
        self.access(provider, |_, auth| Ok(auth)).await
    }
    pub async fn require(&self, provider: &str, id: &str) -> Result<StoredTrackerAuth, String> {
        self.read(provider)
            .await?
            .filter(|a| a.connection_id == id)
            .ok_or_else(|| STALE.into())
    }
    pub async fn connect(&self, auth: StoredTrackerAuth) -> Result<(), String> {
        let provider = auth.provider.clone();
        self.access(&provider, move |key, current| {
            if current.is_some() {
                return Err(STALE.into());
            }
            let raw = Zeroizing::new(serde_json::to_string(&auth).map_err(|_| STORAGE)?);
            keychain::store(SERVICE, key, &raw).map_err(|_| STORAGE.into())
        })
        .await
    }
    pub async fn disconnect(&self, provider: &str, id: Option<String>) -> Result<(), String> {
        self.access(provider, move |key, current| {
            if !current.is_some_and(|c| Some(c.connection_id) == id) {
                return Err(STALE.into());
            }
            keychain::delete(SERVICE, key).map_err(|_| STORAGE.into())
        })
        .await
    }
}
