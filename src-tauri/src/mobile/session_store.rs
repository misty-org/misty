use super::*;

pub(super) const KEYCHAIN_UNAVAILABLE: &str = "The keychain is unavailable";

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct CurrentUser {
    pub(super) id: String,
    pub(super) username: String,
    pub(super) email: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct NativeSession {
    pub(super) current_user: Option<CurrentUser>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct StoredTokens {
    pub(super) access: Option<String>,
    pub(super) refresh: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct PersistedState {
    #[serde(default)]
    pub(super) current_user: Option<CurrentUser>,
    #[serde(default)]
    pub(super) settings: HashMap<String, (u64, Value)>,
    #[serde(default)]
    pub(super) configured_url: Option<String>,
}

#[derive(Default, Deserialize)]
pub(super) struct PlaintextSecrets {
    #[serde(default)]
    pub(super) by_origin: HashMap<String, StoredTokens>,
    #[serde(default)]
    pub(super) recovery: HashMap<String, (u64, String)>,
    #[serde(default)]
    pub(super) vault: Option<String>,
}

impl PlaintextSecrets {
    pub(super) fn is_empty(&self) -> bool {
        self.by_origin.is_empty() && self.recovery.is_empty() && self.vault.is_none()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Secret {
    Tokens,
    Recovery,
    Vault,
}

impl Secret {
    pub(super) const ALL: [Secret; 3] = [Secret::Tokens, Secret::Recovery, Secret::Vault];

    pub(super) fn account(self) -> &'static str {
        match self {
            Secret::Tokens => "tokens",
            Secret::Recovery => "recovery",
            Secret::Vault => "vault",
        }
    }
}

#[derive(Default)]
pub(super) struct SessionStore {
    pub(super) state: PersistedState,
    pub(super) tokens: HashMap<String, StoredTokens>,
    pub(super) recovery: HashMap<String, (u64, String)>,
    pub(super) vault: Option<String>,
    pub(super) unreadable: HashSet<Secret>,
    pub(super) disk_path: Option<PathBuf>,
}

impl SessionStore {
    pub(super) fn origin_key(raw: &str) -> String {
        url::Url::parse(raw)
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_else(|_| raw.to_owned())
    }

    pub(super) fn load(&mut self) {
        let Some(path) = self.disk_path.clone() else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                eprintln!("misty: could not read the session file: {error}");
                self.read_secrets();
                return;
            }
        };
        let Some(text) = text else {
            for secret in Secret::ALL {
                if let Err(error) = secrets::delete(secret.account()) {
                    eprintln!("misty: {error}");
                }
            }
            self.save_settings();
            return;
        };
        if let Ok(persisted) = serde_json::from_str::<PersistedState>(&text) {
            self.state = persisted;
        }
        self.read_secrets();
        let plaintext = serde_json::from_str::<PlaintextSecrets>(&text).unwrap_or_default();
        if !plaintext.is_empty() {
            self.migrate(plaintext);
        }
    }

    pub(super) fn read_secrets(&mut self) {
        for secret in Secret::ALL {
            let text = match secrets::read(secret.account()) {
                Ok(text) => text,
                Err(error) => {
                    eprintln!("misty: {error}");
                    self.unreadable.insert(secret);
                    continue;
                }
            };
            let Some(text) = text else { continue };
            let parsed = match secret {
                Secret::Tokens => serde_json::from_str(&text).map(|v| self.tokens = v),
                Secret::Recovery => serde_json::from_str(&text).map(|v| self.recovery = v),
                Secret::Vault => {
                    self.vault = Some(text);
                    Ok(())
                }
            };
            if parsed.is_err() {
                self.unreadable.insert(secret);
            }
        }
    }

    pub(super) fn migrate(&mut self, plaintext: PlaintextSecrets) {
        let mut moved = Vec::new();
        if !plaintext.by_origin.is_empty() {
            for (origin, tokens) in plaintext.by_origin {
                self.tokens.entry(origin).or_insert(tokens);
            }
            moved.push(Secret::Tokens);
        }
        if !plaintext.recovery.is_empty() {
            for (slot, record) in plaintext.recovery {
                self.recovery.entry(slot).or_insert(record);
            }
            moved.push(Secret::Recovery);
        }
        if let Some(vault) = plaintext.vault {
            if self.vault.is_none() {
                self.vault = Some(vault);
            }
            moved.push(Secret::Vault);
        }
        let mut all_saved = true;
        for secret in moved {
            all_saved &= self.save_secret(secret);
        }
        if all_saved {
            self.save_settings();
        }
    }

    pub(super) fn save_settings(&self) {
        let Some(path) = &self.disk_path else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(text) = serde_json::to_string(&self.state) else {
            return;
        };
        let staging = path.with_extension("json.tmp");
        if std::fs::write(&staging, text).is_ok() {
            let _ = std::fs::rename(&staging, path);
        }
    }

    pub(super) fn readable(&self, secret: Secret) -> bool {
        !self.unreadable.contains(&secret)
    }

    pub(super) fn save_secret(&self, secret: Secret) -> bool {
        if secret != Secret::Tokens && !self.readable(secret) {
            return false;
        }
        let text = match secret {
            Secret::Tokens if self.tokens.is_empty() => None,
            Secret::Tokens => serde_json::to_string(&self.tokens).ok(),
            Secret::Recovery if self.recovery.is_empty() => None,
            Secret::Recovery => serde_json::to_string(&self.recovery).ok(),
            Secret::Vault => self.vault.clone(),
        };
        let result = match text {
            Some(text) => secrets::write(secret.account(), &text),
            None => secrets::delete(secret.account()),
        };
        match result {
            Ok(()) => true,
            Err(error) => {
                eprintln!("misty: {error}");
                false
            }
        }
    }
}
