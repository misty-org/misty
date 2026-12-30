use crate::browser::*;

#[tauri::command]
pub async fn browser_webview_sleep(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewIdRequest,
) -> Result<Value, String> {
    let Ok(page) = AgentPage::open(&app, &request.id) else {
        return Ok(json!({ "closed": false }));
    };
    let url = page.url().map(|url| url.to_string()).unwrap_or_default();
    let title = page.title();
    crate::browser::chat_pages::fell_asleep(&request.id, &url, &title);
    close_browser_webview(app.clone(), state, request)?;
    Ok(json!({ "closed": true, "url": url, "title": title }))
}

#[tauri::command]
pub async fn browser_webview_await_load(
    app: AppHandle,
    request: BrowserWebviewIdRequest,
) -> Result<bool, String> {
    Ok(super::page_agent::first_load(&app, &request.id).await)
}

#[derive(serde::Deserialize)]
pub struct BrowserWebviewPictureRequest {
    id: String,
    #[serde(default)]
    width: Option<f64>,
}

const PICTURE_WIDTH: f64 = 480.0;
const LARGEST_PICTURE_WIDTH: f64 = 1280.0;

#[tauri::command]
pub async fn browser_webview_picture(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewPictureRequest,
) -> Result<Value, String> {
    let width = request
        .width
        .filter(|width| width.is_finite())
        .map_or(PICTURE_WIDTH, |width| {
            width.clamp(PICTURE_WIDTH, LARGEST_PICTURE_WIDTH)
        });
    let page = AgentPage::open(&app, &request.id)?;
    if request.id.starts_with("page-") {
        let owner = caller.label().to_owned();
        if !app_windows::is_person_window(&owner) {
            return Err("This page can't be captured.".into());
        }
        let Some(profile) = app_windows::profile_for_owner(&owner) else {
            return Err("This page can't be captured.".into());
        };
        let allowed = {
            let state = app.state::<BrowserSessionState>();
            let Ok(sessions) = state.sessions.lock() else {
                return Err("This page can't be captured.".into());
            };
            sessions.get(&request.id).is_some_and(|session| {
                session.profile.as_deref() == Some(profile.as_str())
                    && session.store_id.is_some()
                    && !agent_controls_page(session)
            })
        };
        if !allowed {
            return Err("Private tabs can't be captured for chat.".into());
        }
        let mut url = page.url()?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("This page can't be captured.".into());
        }
        url.set_fragment(None);
        let _ = url.set_username("");
        let _ = url.set_password(None);
        if crate::browser::bot_pages::sign_in::asks(&page, &url).await? {
            return Err("Sign-in and password pages can't be captured for chat.".into());
        }
        let picture = page.picture(Some(width)).await?;
        let mut after_url = page.url()?;
        after_url.set_fragment(None);
        let _ = after_url.set_username("");
        let _ = after_url.set_password(None);
        if after_url != url || crate::browser::bot_pages::sign_in::asks(&page, &after_url).await? {
            return Err("Sign-in and password pages can't be captured for chat.".into());
        }
        return Ok(json!({ "dataUrl": picture }));
    }
    let picture = page.picture(Some(width)).await?;
    Ok(json!({ "dataUrl": picture }))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningPortInfo {
    pub port: u16,
    pub host: String,
    pub pid: u32,
    pub process: String,
    pub url: String,
}

pub async fn browser_listening_ports() -> Result<Vec<ListeningPortInfo>, String> {
    tokio::task::spawn_blocking(scan_listening_ports)
        .await
        .map_err(|err| err.to_string())?
}

fn scan_listening_ports() -> Result<Vec<ListeningPortInfo>, String> {
    use std::collections::BTreeMap;
    let mut by_port: BTreeMap<u16, ListeningPortInfo> = BTreeMap::new();

    #[cfg(not(windows))]
    {
        if let Ok(output) = std::process::Command::new("lsof")
            .args(["-iTCP", "-sTCP:LISTEN", "-P", "-n"])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() < 9 {
                        continue;
                    }
                    let process = cols[0].to_owned();
                    let pid = cols[1].parse::<u32>().unwrap_or(0);
                    let addr = cols[cols.len() - 2];
                    let addr_clean = if addr == "(LISTEN)" && cols.len() >= 10 {
                        cols[cols.len() - 3]
                    } else {
                        addr
                    };
                    if let Some((host_raw, port_str)) = addr_clean.rsplit_once(':') {
                        if let Ok(port) = port_str.parse::<u16>() {
                            if port < 1024 {
                                continue;
                            }
                            let host = match host_raw {
                                "*" | "0.0.0.0" | "[::]" | "[::1]" | "127.0.0.1" => {
                                    "localhost".to_owned()
                                }
                                other => other.trim_matches(['[', ']']).to_owned(),
                            };
                            by_port.entry(port).or_insert_with(|| ListeningPortInfo {
                                port,
                                url: format!("http://{host}:{port}"),
                                host,
                                pid,
                                process,
                            });
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        if let Ok(output) = std::process::Command::new("netstat")
            .args(["-ano", "-p", "TCP"])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() < 5 || !cols[3].eq_ignore_ascii_case("LISTENING") {
                        continue;
                    }
                    let pid = cols[4].parse::<u32>().unwrap_or(0);
                    if let Some((host_raw, port_str)) = cols[1].rsplit_once(':') {
                        if let Ok(port) = port_str.parse::<u16>() {
                            if port < 1024 {
                                continue;
                            }
                            let host = match host_raw {
                                "0.0.0.0" | "[::]" | "[::1]" | "127.0.0.1" => {
                                    "localhost".to_owned()
                                }
                                other => other.trim_matches(['[', ']']).to_owned(),
                            };
                            by_port.entry(port).or_insert_with(|| ListeningPortInfo {
                                port,
                                url: format!("http://{host}:{port}"),
                                host,
                                pid,
                                process: format!("pid:{pid}"),
                            });
                        }
                    }
                }
            }
        }
    }

    Ok(by_port.into_values().collect())
}
