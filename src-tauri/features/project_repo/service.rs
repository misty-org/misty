use std::collections::BTreeMap;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::server_api::{segment, Server};

use super::group_sync::{key_for_writing, restart, sync, KeyMessage, KeyServer, KeyState, Me, Welcomes};
use super::keys::DeviceSigner;
use super::recovery::{seal_for_recovery, RecoveryKey};
use super::trust::{device_code, same_code, Certificate, RosterDevice, SIGNER_DEVICE, SIGNER_SELF};
use super::vault::Vault;

pub(crate) struct ServerKeys {
    server: Server,
}

fn decode(text: &str) -> Result<Vec<u8>, String> {
    STANDARD.decode(text).map_err(|_| "The server sent a damaged answer.".to_string())
}

fn block<T>(future: impl std::future::Future<Output = Result<T, crate::server_api::ServerError>>) -> Result<T, String> {
    tauri::async_runtime::block_on(future).map_err(String::from)
}

#[derive(Deserialize)]
struct WireRosterDevice {
    user_id: String,
    device_id: String,
    public_key: String,
    certificate: Option<String>,
    certificate_signature: Option<String>,
}

#[derive(Deserialize)]
struct WireKeyState {
    epoch: u64,
    min_epoch: u64,
    genesis: String,
    #[serde(default)]
    generation: u64,
    #[serde(default)]
    generation_epoch: u64,
    #[serde(default)]
    restarted_from: u64,
    #[serde(default)]
    restart_signature: Option<String>,
    roster: Vec<WireRosterDevice>,
    recovery_keys: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct WireMessage {
    id: i64,
    kind: String,
    epoch: u64,
    sender_user_id: String,
    sender_device_id: String,
    payload: String,
}

impl ServerKeys {
    fn path(project_id: &str, rest: &str) -> String {
        format!("/projects/{}/keys{rest}", segment(project_id))
    }
}

impl KeyServer for ServerKeys {
    fn state(&self, project_id: &str) -> Result<KeyState, String> {
        let wire: WireKeyState = block(self.server.json(Method::GET, &Self::path(project_id, ""), None))?;
        let roster = wire
            .roster
            .into_iter()
            .filter_map(|device| {
                let public_key: [u8; 32] = hex::decode(&device.public_key).ok()?.try_into().ok()?;
                Some(RosterDevice {
                    user_id: device.user_id,
                    device_id: device.device_id,
                    public_key,
                    certificate: decode(device.certificate.as_deref()?).ok()?,
                    signature: decode(device.certificate_signature.as_deref()?).ok()?,
                })
            })
            .collect();
        let recovery = wire
            .recovery_keys
            .into_iter()
            .filter_map(|(user, key)| Some((user, decode(&key).ok()?.try_into().ok()?)))
            .collect();
        let restart_signature = match wire.restart_signature.as_deref() {
            Some(signature) => decode(signature)?,
            None => Vec::new(),
        };
        Ok(KeyState {
            epoch: wire.epoch,
            min_epoch: wire.min_epoch,
            genesis: wire.genesis,
            generation: wire.generation,
            generation_epoch: wire.generation_epoch,
            restarted_from: wire.restarted_from,
            restart_signature,
            roster,
            recovery,
        })
    }

    fn genesis(&self, project_id: &str) -> Result<bool, String> {
        let answer: serde_json::Value = block(self.server.json(Method::POST, &Self::path(project_id, "/genesis"), None))?;
        Ok(answer["mine"].as_bool().unwrap_or(false))
    }

    fn restart(&self, project_id: &str, generation: u64, epoch: u64, history: Vec<u8>, signature: Vec<u8>) -> Result<u64, String> {
        let body = json!({ "generation": generation, "epoch": epoch, "history": STANDARD.encode(history), "signature": STANDARD.encode(signature) });
        let answer: serde_json::Value = tauri::async_runtime::block_on(self.server.json(Method::POST, &Self::path(project_id, "/restart"), Some(body)))
            .map_err(|error| match error.code.as_str() {
                "group_held" => "Another computer still holds this Project's keys and adds this one when it next opens the Project. If that computer is lost, remove it from your account first.".to_string(),
                _ => error.message,
            })?;
        Ok(answer["epoch"].as_u64().unwrap_or(epoch))
    }

    fn publish(&self, packages: Vec<Vec<u8>>) -> Result<(), String> {
        let body = json!({ "packages": packages.iter().map(|p| STANDARD.encode(p)).collect::<Vec<_>>() });
        block(self.server.send(Method::POST, "/me/devices/key-packages", Some(body)))
    }

    fn claim(&self, project_id: &str, user_id: &str, device_id: &str) -> Result<Vec<u8>, String> {
        let body = json!({ "user_id": user_id, "device_id": device_id });
        let answer: serde_json::Value = block(self.server.json(Method::POST, &Self::path(project_id, "/claim"), Some(body)))?;
        decode(answer["package"].as_str().unwrap_or(""))
    }

    fn commit(&self, project_id: &str, epoch: u64, commit: Vec<u8>, welcomes: Option<Welcomes>, history: Vec<u8>) -> Result<u64, String> {
        let welcomes = welcomes
            .map(|welcomes| {
                welcomes
                    .recipients
                    .into_iter()
                    .map(|(user, device)| json!({ "user_id": user, "device_id": device, "payload": STANDARD.encode(&welcomes.payload) }))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let body = json!({ "epoch": epoch, "commit": STANDARD.encode(commit), "welcomes": welcomes, "history": STANDARD.encode(history) });
        let answer: serde_json::Value = block(self.server.json(Method::POST, &Self::path(project_id, "/commits"), Some(body)))?;
        Ok(answer["epoch"].as_u64().unwrap_or(epoch + 1))
    }

    fn messages(&self, project_id: &str, since: i64) -> Result<Vec<KeyMessage>, String> {
        #[derive(Deserialize)]
        struct Page {
            messages: Vec<WireMessage>,
        }
        let page: Page = block(self.server.json(Method::GET, &Self::path(project_id, &format!("/messages?since={since}")), None))?;
        page.messages
            .into_iter()
            .map(|message| {
                Ok(KeyMessage {
                    id: message.id,
                    kind: message.kind,
                    epoch: message.epoch,
                    sender: format!("{}/{}", message.sender_user_id, message.sender_device_id),
                    payload: decode(&message.payload)?,
                })
            })
            .collect()
    }

    fn history(&self, project_id: &str, up_to: u64) -> Result<BTreeMap<u64, Vec<u8>>, String> {
        #[derive(Deserialize)]
        struct Page {
            history: BTreeMap<String, String>,
        }
        let page: Page = block(self.server.json(Method::GET, &Self::path(project_id, &format!("/history?up_to={up_to}")), None))?;
        page.history
            .into_iter()
            .map(|(epoch, sealed)| Ok((epoch.parse::<u64>().map_err(|_| "A damaged answer.".to_string())?, decode(&sealed)?)))
            .collect()
    }
}

struct Context {
    server: Server,
    account: String,
    device: String,
    seed: [u8; 32],
}

fn context() -> Result<Context, String> {
    let server = crate::server_api::active()?;
    let account = server.account().to_owned();
    let (device, _) = crate::server_api::device().ok_or("This computer has no device id yet.")?;
    let seed = crate::devices::key::load_or_create(&account, &device).map_err(|error| error.to_string())?;
    Ok(Context { server, account, device, seed })
}

fn store() -> Result<database::store::Store, String> {
    crate::server_api::store().ok_or_else(|| "Misty's data isn't open yet.".to_string())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

pub(super) fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

static WAKES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<i64>>> =
    std::sync::LazyLock::new(Default::default);

#[tauri::command]
pub fn project_wake_claim(webview: tauri::Webview, message_id: i64) -> Result<bool, String> {
    person_window(&webview)?;
    let mut claimed = WAKES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if claimed.len() > 4096 {
        claimed.clear();
    }
    Ok(claimed.insert(message_id))
}

#[derive(Serialize)]
pub struct KeySyncView {
    epoch: Option<u64>,
    waiting_for_welcome: bool,
    refused_devices: Vec<String>,
}

pub(crate) fn sync_project_keys(project_id: &str) -> Result<KeySyncView, String> {
    let ctx = context()?;
    confirm_if_first(&ctx)?;
    let vault = Vault::open(store()?, &ctx.account, &ctx.device)?;
    let signer = DeviceSigner::new(&ctx.account, &ctx.device, ctx.seed);
    let me = Me { user_id: &ctx.account, device_id: &ctx.device, signer: &signer };
    let mut state = vault.load(project_id)?;
    let mut pins = vault.pins()?;
    let keys = ServerKeys { server: ctx.server.clone() };
    let outcome = sync(&keys, &me, project_id, &mut state, &mut pins);
    if let Some(state) = &state {
        vault.save(project_id, state)?;
    }
    vault.save_pins(&pins)?;
    let outcome = outcome?;
    if let Some(state) = &state {
        seal_keys_for_recovery(&ctx.server, project_id, state);
    }
    Ok(KeySyncView {
        epoch: outcome.epoch,
        waiting_for_welcome: outcome.waiting_for_welcome,
        refused_devices: outcome.refused_devices.into_iter().map(|(user, device)| format!("{user}/{device}")).collect(),
    })
}

fn seal_keys_for_recovery(server: &Server, project_id: &str, state: &super::vault::GroupState) {
    let Ok(answer) = block(server.json::<serde_json::Value>(Method::GET, "/me/recovery-key", None)) else {
        return;
    };
    let Some(public) = answer["sealing_key"].as_str().and_then(|key| decode(key).ok()).and_then(|key| <[u8; 32]>::try_from(key).ok()) else {
        return;
    };
    let Some(newest) = key_for_writing(state) else { return };
    let Some(sealed) = seal_for_recovery(&public, project_id, &newest) else { return };
    let path = format!("/projects/{}/keys/sealed", segment(project_id));
    let _ = block(server.send(Method::PUT, &path, Some(json!({ "epoch": newest.epoch, "sealed": STANDARD.encode(sealed) }))));
}

pub(crate) fn project_key_ring(project_id: &str) -> Result<super::vault::EpochKeys, String> {
    let ctx = context()?;
    let vault = Vault::open(store()?, &ctx.account, &ctx.device)?;
    vault
        .load(project_id)?
        .map(|state| state.keys)
        .ok_or_else(|| "This computer isn't in the Project's key group yet.".to_string())
}

fn confirm_if_first(ctx: &Context) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Listed {
        id: String,
        #[serde(default)]
        confirmed: bool,
    }
    #[derive(Deserialize)]
    struct Devices {
        devices: Vec<Listed>,
    }
    let listed: Devices = block(ctx.server.json(Method::GET, "/me/devices", None))?;
    let unconfirmed = "This computer isn't confirmed for your account yet. Confirm it in Settings › Computers.";
    if listed.devices.iter().any(|device| device.id == ctx.device && device.confirmed) {
        return Ok(());
    }
    if listed.devices.iter().any(|device| device.confirmed) {
        return Err(unconfirmed.into());
    }
    let me = ed25519_dalek::SigningKey::from_bytes(&ctx.seed);
    let cert = Certificate {
        user_id: ctx.account.clone(),
        device_id: ctx.device.clone(),
        public_key: me.verifying_key().to_bytes(),
        signer_kind: SIGNER_SELF.into(),
        signer_id: String::new(),
        created_ms: now_ms(),
    };
    let raw = cert.bytes();
    use ed25519_dalek::Signer as _;
    let signature = me.sign(&raw).to_bytes().to_vec();
    confirm(&ctx.server, raw, signature).map_err(|_| unconfirmed.to_string())
}

fn confirm(server: &Server, certificate: Vec<u8>, signature: Vec<u8>) -> Result<(), String> {
    let body = json!({ "certificate": STANDARD.encode(certificate), "signature": STANDARD.encode(signature) });
    block(server.send(Method::POST, "/me/devices/confirm", Some(body)))
}

#[tauri::command]
pub async fn project_keys_sync(webview: tauri::Webview, project_id: String) -> Result<KeySyncView, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || sync_project_keys(&project_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn device_trust_confirm(webview: tauri::Webview, device_id: Option<String>, code: Option<String>) -> Result<(), String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = context()?;
        let me = ed25519_dalek::SigningKey::from_bytes(&ctx.seed);
        let (target, key, kind, signer_id) = match device_id {
            None => (ctx.device.clone(), me.verifying_key().to_bytes(), SIGNER_SELF, String::new()),
            Some(other) => {
                #[derive(Deserialize)]
                struct Listed {
                    id: String,
                    endpoint_id: String,
                }
                #[derive(Deserialize)]
                struct Devices {
                    devices: Vec<Listed>,
                }
                let listed: Devices = block(ctx.server.json(Method::GET, "/me/devices", None))?;
                let device = listed.devices.into_iter().find(|device| device.id == other).ok_or("That computer isn't on your account.")?;
                let key: [u8; 32] = hex::decode(&device.endpoint_id).ok().and_then(|key| key.try_into().ok()).ok_or("That computer has no key yet.")?;
                if !same_code(code.as_deref().unwrap_or(""), &device_code(&ctx.account, &other, &key)) {
                    return Err("That code doesn't match the one on the other computer.".into());
                }
                (other, key, SIGNER_DEVICE, ctx.device.clone())
            }
        };
        let cert = Certificate { user_id: ctx.account.clone(), device_id: target, public_key: key, signer_kind: kind.into(), signer_id, created_ms: now_ms() };
        let raw = cert.bytes();
        use ed25519_dalek::Signer as _;
        let signature = me.sign(&raw).to_bytes().to_vec();
        confirm(&ctx.server, raw, signature)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
pub struct DeviceTrustView {
    id: String,
    name: String,
    platform: String,
    confirmed: bool,
    current: bool,
    code: Option<String>,
}

#[tauri::command]
pub async fn device_trust_status(webview: tauri::Webview) -> Result<Vec<DeviceTrustView>, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = context()?;
        #[derive(Deserialize)]
        struct Listed {
            id: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            platform: String,
            #[serde(default)]
            confirmed: bool,
        }
        #[derive(Deserialize)]
        struct Devices {
            devices: Vec<Listed>,
        }
        let listed: Devices = block(ctx.server.json(Method::GET, "/me/devices", None))?;
        let mine = ed25519_dalek::SigningKey::from_bytes(&ctx.seed).verifying_key().to_bytes();
        Ok(listed
            .devices
            .into_iter()
            .map(|device| {
                let current = device.id == ctx.device;
                DeviceTrustView {
                    code: current.then(|| device_code(&ctx.account, &device.id, &mine)),
                    id: device.id,
                    name: device.name,
                    platform: device.platform,
                    confirmed: device.confirmed,
                    current,
                }
            })
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn recovery_key_create(webview: tauri::Webview) -> Result<String, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = context()?;
        let recovery = RecoveryKey::generate();
        let signing = recovery.signing_public();
        let sealing = recovery.sealing_public();
        let mut record = Vec::new();
        for part in [b"misty.recovery-key.v1".as_slice(), ctx.account.as_bytes(), &signing, &sealing] {
            record.extend_from_slice(&(part.len() as u32).to_be_bytes());
            record.extend_from_slice(part);
        }
        use ed25519_dalek::Signer as _;
        let signature = ed25519_dalek::SigningKey::from_bytes(&ctx.seed).sign(&record).to_bytes();
        let body = json!({ "signing_key": STANDARD.encode(signing), "sealing_key": STANDARD.encode(sealing), "signature": STANDARD.encode(signature) });
        block(ctx.server.send(Method::PUT, "/me/recovery-key", Some(body)))?;
        Ok(recovery.words().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn recovery_key_restore(webview: tauri::Webview, words: String) -> Result<usize, String> {
    person_window(&webview)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ctx = context()?;
        let recovery = RecoveryKey::from_words(&words).ok_or("Those words aren't a recovery key.")?;
        let me = ed25519_dalek::SigningKey::from_bytes(&ctx.seed).verifying_key().to_bytes();
        let (cert, signature) = recovery.confirm(&ctx.account, &ctx.device, me, now_ms());
        confirm(&ctx.server, cert, signature)?;
        #[derive(Deserialize)]
        struct Sealed {
            project_id: String,
            sealed: String,
        }
        #[derive(Deserialize)]
        struct Keys {
            keys: Vec<Sealed>,
        }
        let keys: Keys = block(ctx.server.json(Method::GET, "/me/sealed-project-keys", None))?;
        let vault = Vault::open(store()?, &ctx.account, &ctx.device)?;
        let mut restored = Vec::new();
        for item in keys.keys {
            let Some(key) = decode(&item.sealed).ok().and_then(|sealed| recovery.open(&item.project_id, &sealed)) else { continue };
            let mut state = vault.load(&item.project_id)?.unwrap_or_default();
            state.keys.insert(&key);
            vault.save(&item.project_id, &state)?;
            if !restored.contains(&item.project_id) {
                restored.push(item.project_id);
            }
        }
        let signer = DeviceSigner::new(&ctx.account, &ctx.device, ctx.seed);
        let me = Me { user_id: &ctx.account, device_id: &ctx.device, signer: &signer };
        let server = ServerKeys { server: ctx.server.clone() };
        let sign = |record: &[u8]| recovery.sign_restart(record);
        for project_id in &restored {
            let mut state = vault.load(project_id)?;
            if let Ok(true) = restart(&server, &me, project_id, &mut state, &sign) {
                if let Some(state) = &state {
                    vault.save(project_id, state)?;
                }
            }
            let _ = sync_project_keys(project_id);
        }
        Ok(restored.len())
    })
    .await
    .map_err(|error| error.to_string())?
}
