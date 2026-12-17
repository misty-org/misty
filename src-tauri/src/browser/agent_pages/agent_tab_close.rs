use crate::browser::*;

#[tauri::command]
pub async fn browser_webview_sleep(
    app: AppHandle,
    state: State<'_, BrowserSessionState>,
    request: BrowserWebviewIdRequest,
) -> Result<Value, String> {
    let Some(webview) = app.get_webview(&webview_label(&request.id)?) else {
        return Ok(json!({ "closed": false }));
    };
    let url = webview.url().map(|url| url.to_string()).unwrap_or_default();
    let title = page_title(&webview).await;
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
    app: AppHandle,
    request: BrowserWebviewPictureRequest,
) -> Result<Value, String> {
    let width = request
        .width
        .filter(|width| width.is_finite())
        .map_or(PICTURE_WIDTH, |width| {
            width.clamp(PICTURE_WIDTH, LARGEST_PICTURE_WIDTH)
        });
    let webview = app
        .get_webview(&webview_label(&request.id)?)
        .ok_or_else(|| "Browser page is unavailable.".to_owned())?;
    #[cfg(target_os = "macos")]
    {
        let scale = webview
            .window()
            .scale_factor()
            .map_err(|error| error.to_string())?;
        let size = webview
            .size()
            .map_err(|error| error.to_string())?
            .to_logical::<f64>(scale);
        crate::browser::pages::macos::capture_webview_region_sized(
            webview,
            0.0,
            0.0,
            size.width,
            size.height,
            width,
        )
        .await
    }
    #[cfg(windows)]
    {
        let _ = width;
        crate::browser::pages::windows::capture::capture(webview).await
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (webview, width);
        Err("Pictures of pages are not available here yet.".into())
    }
}

#[derive(serde::Deserialize)]
pub struct BrowserWebviewEvalRequest {
    pub id: String,
    pub script: String,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[allow(dead_code)]
pub async fn browser_webview_eval(
    app: AppHandle,
    request: BrowserWebviewEvalRequest,
) -> Result<Value, String> {
    if request.script.len() > 128 * 1024 {
        return Err("Script exceeds maximum length.".into());
    }
    let webview = app
        .get_webview(&webview_label(&request.id)?)
        .ok_or_else(|| "Browser page is unavailable.".to_owned())?;
    let timeout = Duration::from_millis(request.timeout_ms.unwrap_or(5_000).clamp(250, 30_000));
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = Mutex::new(Some(sender));
    let wrapped = format!(
        "(() => {{ try {{ const __r = (function() {{ {} }})(); return JSON.stringify({{ ok: true, value: __r === undefined ? null : __r }}); }} catch (e) {{ return JSON.stringify({{ ok: false, error: String(e && e.message || e) }}); }} }})()",
        request.script
    );
    webview
        .eval_with_callback(wrapped, move |raw| {
            if let Some(tx) = sender.lock().ok().and_then(|mut slot| slot.take()) {
                let _ = tx.send(raw);
            }
        })
        .map_err(|error| error.to_string())?;
    let raw = tokio::time::timeout(timeout, receiver)
        .await
        .map_err(|_| "Page evaluation timed out.".to_owned())?
        .map_err(|_| "Page evaluation was cancelled.".to_owned())?;
    let parsed: Value = serde_json::from_str(&raw).unwrap_or_else(|_| Value::String(raw.clone()));
    if let Some(inner_str) = parsed.as_str() {
        if let Ok(inner) = serde_json::from_str::<Value>(inner_str) {
            if inner["ok"] == json!(true) {
                return Ok(inner.get("value").cloned().unwrap_or(Value::Null));
            }
            if inner["ok"] == json!(false) {
                return Err(inner["error"]
                    .as_str()
                    .unwrap_or("Evaluation failed.")
                    .to_owned());
            }
        }
    }
    if parsed["ok"] == json!(true) {
        return Ok(parsed.get("value").cloned().unwrap_or(Value::Null));
    }
    if parsed["ok"] == json!(false) {
        return Err(parsed["error"]
            .as_str()
            .unwrap_or("Evaluation failed.")
            .to_owned());
    }
    Ok(parsed)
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

#[tauri::command]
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
