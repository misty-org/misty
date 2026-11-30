//! The person's other computers: the realtime link that introduces this computer to them, their
//! list, adding one of their shared places here, and sending files to them.
use super::*;

pub(crate) fn me() -> String {
    LINK.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|link| link.name.clone())
        .unwrap_or_else(crate::server_api::device::computer_name)
}

struct Link {
    send: Arc<dyn crate::server_api::Link>,
    account: String,
    device: String,
    name: String,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

pub(crate) fn hello() {
    let link = LINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(link) = link.as_ref() else { return };
    if let Some(message) = peer::hello_message(&link.device, &link.name, std::env::consts::OS) {
        link.send.send(message);
    }
}

pub(crate) fn start_peers(
    account_id: &str,
    device: &str,
    name: &str,
    link: Arc<dyn crate::server_api::Link>,
) {
    *LINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Link {
        send: link,
        account: account_id.to_owned(),
        device: device.to_owned(),
        name: name.to_owned(),
    });
}

pub(crate) fn link_up() {
    hello();
}

pub(crate) fn heard(message: &Value) {
    let kind = message.get("type").and_then(Value::as_str);
    match kind {
        Some("hello") | Some("replay") => connect_peers(peer::relay_of(message)),
        Some("device.peers") => {
            if let Some(relay) = peer::relay_of(message) {
                connect_peers(Some(relay));
            }
            let mine = LINK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_ref()
                .map(|link| link.device.clone())
                .unwrap_or_default();
            peer::set_peers(peer::peers_of(message, &mine));
            changed();
        }
        _ => {}
    }
}

static CONNECTING: OnceLock<()> = OnceLock::new();

pub(crate) fn connect_peers(relay: Option<String>) {
    if CONNECTING.set(()).is_err() {
        return;
    }
    let link = LINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some((account, device)) = link
        .as_ref()
        .map(|link| (link.account.clone(), link.device.clone()))
    else {
        return;
    };
    drop(link);
    tauri::async_runtime::spawn(async move {
        let Ok(secret) = crate::devices::key::load_or_create(&account, &device) else {
            return;
        };
        if peer::start(secret, relay.as_deref()).await.is_ok() {
            hello();
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Computer {
    device: String,
    name: String,
    online: bool,
    sources: Vec<peer::SharedSource>,
}

#[tauri::command]
pub async fn computers_list(webview: tauri::Webview) -> Result<Vec<Computer>, String> {
    crate::project::person_window(&webview)?;
    let mut out = Vec::new();
    for found in peer::peers() {
        let sources = if found.online {
            peer::shared_sources(&found.device)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        out.push(Computer {
            device: found.device,
            name: found.name,
            online: found.online,
            sources,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn computers_add_source(
    webview: tauri::Webview,
    device: String,
    source: String,
    name: String,
) -> Result<Source, String> {
    crate::project::person_window(&webview)?;
    let device_name = peer::peers()
        .into_iter()
        .find(|found| found.device == device)
        .map(|found| found.name)
        .unwrap_or_default();
    let sources = sources()?;
    let added = sources
        .add(
            SourceKind::Computer,
            &name,
            Origin::Computer {
                device,
                device_name,
                source,
                root: String::new(),
            },
            false,
        )
        .map_err(text)?;
    sources::index::index_now(&added)?;
    changed();
    Ok(added)
}

#[tauri::command]
pub async fn files_send_to_computer(
    webview: tauri::Webview,
    path: String,
    device: String,
    source: String,
    folder: String,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let path = crate::files::asked_path(&path)?;
    peer::send_file(&device, &source, &folder, &path)
        .await
        .map_err(text)
}
