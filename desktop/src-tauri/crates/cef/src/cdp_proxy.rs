//! Misty's Rust Scoped Local CDP Proxy for `browser-use/browser-harness-js`.
//!
//! Binds strictly to `127.0.0.1:0`, requires a per-run cryptographic token,
//! filters `Target.getTargets` / `Target.attachToTarget` to only authorized tabs,
//! blocks `chrome://` & `SiteBlocks` / SSRF navigations, honors **Take Control**
//! pauses, and masks password field values before returning CDP responses.

use crate::bot_click_lock::{BotClickLock, BotInteractionKind, ClickLockDecision, ClickTarget};
use crate::bot_network_lock::{
    BotNetworkDecision, BotNetworkLockRegistry, BotRequestContext, BotResourceKind,
    RequestBodyState,
};
use crate::network_guard::{resolve_host_ips, BlockDecision, NetworkGuard};
use crate::profile::{BOT_PREFIX, OPEN_WEB_PREFIX};
use crate::tab::{TabRegistry, TabSnapshot};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;

/// An active scoped CDP grant bound to a specific agent run and set of authorized tab IDs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedCdpGrant {
    pub token: String,
    pub agent_id: String,
    pub run_id: String,
    pub allowed_tab_ids: HashSet<String>,
    pub ws_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CdpPolicyCheck {
    Allow,
    Deny { code: &'static str, message: String },
}

pub struct ScopedCdpProxy {
    tabs: Arc<TabRegistry>,
    network_guard: Arc<NetworkGuard>,
    bot_network_lock: Arc<BotNetworkLockRegistry>,
    bot_click_lock: Arc<BotClickLock>,
    grants: Arc<Mutex<HashMap<String, ScopedCdpGrant>>>,
    listen_addr: Mutex<Option<SocketAddr>>,
}

impl ScopedCdpProxy {
    pub fn new(tabs: Arc<TabRegistry>, network_guard: Arc<NetworkGuard>) -> Self {
        Self::with_bot_locks(
            tabs,
            network_guard,
            Arc::new(BotNetworkLockRegistry::default()),
            Arc::new(BotClickLock),
        )
    }

    pub fn with_bot_locks(
        tabs: Arc<TabRegistry>,
        network_guard: Arc<NetworkGuard>,
        bot_network_lock: Arc<BotNetworkLockRegistry>,
        bot_click_lock: Arc<BotClickLock>,
    ) -> Self {
        Self {
            tabs,
            network_guard,
            bot_network_lock,
            bot_click_lock,
            grants: Arc::new(Mutex::new(HashMap::new())),
            listen_addr: Mutex::new(None),
        }
    }

    /// Start the loopback-only WebSocket CDP proxy on `127.0.0.1:0` (idempotent).
    pub async fn start(&self) -> Result<SocketAddr, String> {
        if let Some(addr) = self.listen_addr.lock().ok().and_then(|g| *g) {
            return Ok(addr);
        }

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("failed to bind scoped CDP proxy on 127.0.0.1: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("failed to read scoped CDP proxy addr: {e}"))?;

        if let Ok(mut slot) = self.listen_addr.lock() {
            *slot = Some(addr);
        }

        let tabs = self.tabs.clone();
        let network_guard = self.network_guard.clone();
        let bot_network_lock = self.bot_network_lock.clone();
        let bot_click_lock = self.bot_click_lock.clone();
        let grants = self.grants.clone();

        tokio::spawn(async move {
            loop {
                let Ok((stream, _peer)) = listener.accept().await else {
                    break;
                };
                let tabs = tabs.clone();
                let network_guard = network_guard.clone();
                let bot_network_lock = bot_network_lock.clone();
                let bot_click_lock = bot_click_lock.clone();
                let grants = grants.clone();

                tokio::spawn(async move {
                    let _ = handle_ws_client(
                        stream,
                        tabs,
                        network_guard,
                        bot_network_lock,
                        bot_click_lock,
                        grants,
                    )
                    .await;
                });
            }
        });

        Ok(addr)
    }

    pub fn listen_addr(&self) -> Option<SocketAddr> {
        self.listen_addr.lock().ok().and_then(|g| *g)
    }

    /// Mint a per-run scoped CDP grant authorized ONLY for `allowed_tab_ids`.
    pub fn issue_grant(
        &self,
        agent_id: &str,
        run_id: &str,
        allowed_tab_ids: impl IntoIterator<Item = String>,
    ) -> Result<ScopedCdpGrant, String> {
        let addr = self
            .listen_addr()
            .ok_or_else(|| "Scoped CDP proxy is not started.".to_owned())?;
        let token = format!(
            "{}{}",
            uuid::Uuid::new_v4().simple(),
            uuid::Uuid::new_v4().simple()
        );
        let ws_url = format!("ws://{addr}/devtools/browser?token={token}");
        let grant = ScopedCdpGrant {
            token: token.clone(),
            agent_id: agent_id.to_owned(),
            run_id: run_id.to_owned(),
            allowed_tab_ids: allowed_tab_ids.into_iter().collect(),
            ws_url,
        };
        if let Ok(mut map) = self.grants.lock() {
            map.insert(token, grant.clone());
        }
        Ok(grant)
    }

    /// Add another tab ID to an active run's grant (e.g. when the agent opens a new tab).
    pub fn authorize_tab_for_token(&self, token: &str, tab_id: &str) -> Result<(), String> {
        let mut map = self
            .grants
            .lock()
            .map_err(|_| "CDP grants lock poisoned".to_owned())?;
        let grant = map
            .get_mut(token)
            .ok_or_else(|| "Unknown CDP grant token.".to_owned())?;
        grant.allowed_tab_ids.insert(tab_id.to_owned());
        Ok(())
    }

    pub fn revoke_grant(&self, token: &str) {
        if let Ok(mut map) = self.grants.lock() {
            map.remove(token);
        }
    }

    /// Evaluate a single CDP JSON-RPC command against Misty's security, Take Control,
    /// DNS-rebinding, Bot Network Lock, Bot Click Lock, and target-scoping policies.
    pub fn evaluate_command(
        &self,
        grant: &ScopedCdpGrant,
        method: &str,
        params: &Value,
        target_tab_id: Option<&str>,
    ) -> CdpPolicyCheck {
        self.evaluate_command_with_resolver(grant, method, params, target_tab_id, resolve_host_ips)
    }

    /// Evaluates a CDP JSON-RPC command with an injectable DNS resolver (used in tests
    /// to deterministically verify DNS-rebinding and Bot policy enforcement).
    pub fn evaluate_command_with_resolver<F>(
        &self,
        grant: &ScopedCdpGrant,
        method: &str,
        params: &Value,
        target_tab_id: Option<&str>,
        resolver: F,
    ) -> CdpPolicyCheck
    where
        F: Fn(&str, u16) -> Result<Vec<IpAddr>, String>,
    {
        evaluate_cdp_policy_with_resolver(
            &self.tabs,
            &self.network_guard,
            &self.bot_network_lock,
            &self.bot_click_lock,
            grant,
            method,
            params,
            target_tab_id,
            resolver,
        )
    }
}

async fn handle_ws_client(
    stream: tokio::net::TcpStream,
    tabs: Arc<TabRegistry>,
    network_guard: Arc<NetworkGuard>,
    bot_network_lock: Arc<BotNetworkLockRegistry>,
    bot_click_lock: Arc<BotClickLock>,
    grants: Arc<Mutex<HashMap<String, ScopedCdpGrant>>>,
) -> Result<(), String> {
    let authenticated_token: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let auth_slot = authenticated_token.clone();
    let grants_for_hdr = grants.clone();

    let ws_stream = tokio_tungstenite::accept_hdr_async(
        stream,
        #[allow(clippy::result_large_err)]
        move |req: &Request, response: Response| -> Result<Response, ErrorResponse> {
            let token = extract_token_from_request(req);
            let valid = token.as_ref().is_some_and(|t| {
                grants_for_hdr
                    .lock()
                    .map(|map| map.contains_key(t))
                    .unwrap_or(false)
            });
            if !valid {
                let mut err = ErrorResponse::new(Some("Unauthorized CDP session".to_owned()));
                *err.status_mut() = StatusCode::UNAUTHORIZED;
                return Err(err);
            }
            if let Ok(mut slot) = auth_slot.lock() {
                *slot = token;
            }
            Ok(response)
        },
    )
    .await
    .map_err(|e| format!("CDP WebSocket handshake rejected: {e}"))?;

    let token = authenticated_token
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "Missing authenticated CDP token".to_owned())?;

    let (mut write, mut read) = ws_stream.split();
    let mut attached_sessions: HashMap<String, String> = HashMap::new(); // sessionId -> tab_id

    while let Some(Ok(msg)) = read.next().await {
        let Message::Text(text) = msg else {
            continue;
        };
        let Ok(payload) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let id = payload.get("id").cloned().unwrap_or(Value::Null);
        let method = payload
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));
        let session_id = payload.get("sessionId").and_then(Value::as_str);

        let Some(grant) = grants.lock().ok().and_then(|m| m.get(&token).cloned()) else {
            let err = cdp_error(id, -32001, "cdp_grant_revoked: CDP session was revoked.");
            let _ = write.send(Message::Text(err.to_string().into())).await;
            break;
        };

        let target_tab_id = session_id.and_then(|sid| attached_sessions.get(sid).cloned());

        // Handle scoped Target.getTargets directly in the proxy so unauthorized tabs
        // (and chrome:// internal pages) are never exposed.
        if method == "Target.getTargets" {
            let target_infos: Vec<Value> = tabs
                .list()
                .into_iter()
                .filter(|t| grant.allowed_tab_ids.contains(&t.id))
                .filter(|t| !is_internal_chrome_url(&t.url))
                .map(|t| {
                    json!({
                        "targetId": t.target_id,
                        "type": "page",
                        "title": t.title,
                        "url": t.url,
                        "attached": attached_sessions.values().any(|id| id == &t.id),
                        "canAccessOpener": false,
                    })
                })
                .collect();
            let resp = json!({
                "id": id,
                "result": { "targetInfos": target_infos }
            });
            let _ = write.send(Message::Text(resp.to_string().into())).await;
            continue;
        }

        // Handle scoped Target.attachToTarget
        if method == "Target.attachToTarget" {
            let requested_target = params
                .get("targetId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let Some(tab) = tabs.get_by_target_id(requested_target) else {
                let err = cdp_error(id, -32002, "Target not found.");
                let _ = write.send(Message::Text(err.to_string().into())).await;
                continue;
            };
            if !grant.allowed_tab_ids.contains(&tab.id) || is_internal_chrome_url(&tab.url) {
                let err = cdp_error(
                    id,
                    -32003,
                    "cdp_target_forbidden: Agent is not authorized to attach to this tab.",
                );
                let _ = write.send(Message::Text(err.to_string().into())).await;
                continue;
            }
            let new_sid = format!("misty-cdp-{}", uuid::Uuid::new_v4().simple());
            attached_sessions.insert(new_sid.clone(), tab.id.clone());
            let resp = json!({
                "id": id,
                "result": { "sessionId": new_sid }
            });
            let _ = write.send(Message::Text(resp.to_string().into())).await;
            continue;
        }

        if method == "Target.detachFromTarget" {
            if let Some(sid) = params.get("sessionId").and_then(Value::as_str) {
                attached_sessions.remove(sid);
            }
            let resp = json!({ "id": id, "result": {} });
            let _ = write.send(Message::Text(resp.to_string().into())).await;
            continue;
        }

        match evaluate_cdp_policy_with_resolver(
            &tabs,
            &network_guard,
            &bot_network_lock,
            &bot_click_lock,
            &grant,
            method,
            &params,
            target_tab_id.as_deref(),
            resolve_host_ips,
        ) {
            CdpPolicyCheck::Deny { code, message } => {
                let err = cdp_error(id, -32004, &format!("{code}: {message}"));
                let _ = write.send(Message::Text(err.to_string().into())).await;
                continue;
            }
            CdpPolicyCheck::Allow => {}
        }

        let Some(tab_id) = target_tab_id else {
            let err = cdp_error(
                id,
                -32005,
                "cdp_no_session: Attach to an authorized tab with Target.attachToTarget first.",
            );
            let _ = write.send(Message::Text(err.to_string().into())).await;
            continue;
        };

        let response = match tabs.dispatch_cdp(&tab_id, &text) {
            Ok(mut raw_result) => {
                mask_password_values(&mut raw_result);
                json!({
                    "id": id,
                    "sessionId": session_id,
                    "result": raw_result,
                })
            }
            Err(error) => cdp_error(id, -32000, &error),
        };
        let _ = write.send(Message::Text(response.to_string().into())).await;
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn evaluate_cdp_policy_with_resolver<F>(
    tabs: &TabRegistry,
    network_guard: &NetworkGuard,
    bot_network_lock: &BotNetworkLockRegistry,
    bot_click_lock: &BotClickLock,
    grant: &ScopedCdpGrant,
    method: &str,
    params: &Value,
    target_tab_id: Option<&str>,
    resolver: F,
) -> CdpPolicyCheck
where
    F: Fn(&str, u16) -> Result<Vec<IpAddr>, String>,
{
    // Block browser-wide privileged CDP methods and file-picker bypasses.
    if matches!(
        method,
        "Browser.setDownloadBehavior"
            | "Browser.close"
            | "Storage.getCookies"
            | "Network.getAllCookies"
            | "Extensions.loadUnpacked"
            | "Extensions.removeStorageItems"
            | "DOM.setFileInputFiles"
            | "Page.setInterceptFileChooserDialog"
    ) {
        return CdpPolicyCheck::Deny {
            code: "cdp_method_forbidden",
            message: format!("CDP method `{method}` is restricted by Misty security policy."),
        };
    }

    // Enforce Take Control pause gate on any attached tab.
    let mut attached_tab: Option<TabSnapshot> = None;
    if let Some(tab_id) = target_tab_id {
        if !grant.allowed_tab_ids.contains(tab_id) {
            return CdpPolicyCheck::Deny {
                code: "cdp_target_forbidden",
                message: "Tab is not authorized for this agent run.".to_owned(),
            };
        }
        if let Some(tab) = tabs.get(tab_id) {
            if tab.human_in_control {
                return CdpPolicyCheck::Deny {
                    code: "cdp_human_in_control",
                    message:
                        "User currently has control of this tab. Wait until control is handed back."
                            .to_owned(),
                };
            }
            if is_internal_chrome_url(&tab.url) {
                return CdpPolicyCheck::Deny {
                    code: "cdp_internal_page_blocked",
                    message: "Agents cannot inspect or control internal Chrome pages.".to_owned(),
                };
            }
            attached_tab = Some(tab);
        }
    }

    let is_bot_tab = target_tab_id.is_some_and(|tab_id| {
        bot_network_lock.get_policy(tab_id).is_some()
            || attached_tab
                .as_ref()
                .is_some_and(|tab| is_bot_profile(&tab.profile_id))
    });

    // Enforce NetworkGuard (with live DNS-rebinding resolution) AND BotNetworkLock on
    // Page.navigate / Target.createTarget.
    if matches!(method, "Page.navigate" | "Target.createTarget") {
        if let Some(url) = params.get("url").and_then(Value::as_str) {
            if let BlockDecision::Block { reason, .. } =
                network_guard.check_url_with_resolver(url, true, &resolver)
            {
                return CdpPolicyCheck::Deny {
                    code: "cdp_navigation_blocked",
                    message: reason,
                };
            }
            if let Some(tab_id) = target_tab_id.filter(|_| is_bot_tab) {
                let Some(policy) = bot_network_lock.get_policy(tab_id) else {
                    return CdpPolicyCheck::Deny {
                        code: "cdp_bot_policy_missing",
                        message: "Bot tab has no active network lock policy (failing closed)."
                            .to_owned(),
                    };
                };
                let ctx = BotRequestContext {
                    url: url.to_owned(),
                    method: "GET".to_owned(),
                    is_navigation: true,
                    is_main_frame: true,
                    is_form_submission: false,
                    resource_kind: BotResourceKind::MainFrame,
                    body: RequestBodyState::Empty,
                    initiator_known: true,
                };
                if let BotNetworkDecision::Block { reason, .. } =
                    policy.evaluate_with_resolver(network_guard, &ctx, &resolver)
                {
                    return CdpPolicyCheck::Deny {
                        code: "cdp_bot_navigation_blocked",
                        message: reason,
                    };
                }
                if method == "Page.navigate" {
                    bot_network_lock.on_navigation(tab_id, url);
                }
            }
        }
    }

    // Enforce BotClickLock BEFORE execution for Bot page clicks, form submits, input,
    // and JS dispatch calls.
    if is_bot_tab {
        if let (Some(tab_id), Some(tab)) = (target_tab_id, attached_tab.as_ref()) {
            if let Some(deny) = evaluate_bot_click_lock_for_cdp(
                bot_network_lock,
                bot_click_lock,
                tab_id,
                &tab.url,
                method,
                params,
            ) {
                return deny;
            }
        }
    }

    CdpPolicyCheck::Allow
}

fn is_bot_profile(profile_id: &str) -> bool {
    profile_id.starts_with(BOT_PREFIX) || profile_id.starts_with(OPEN_WEB_PREFIX)
}

fn extract_explicit_click_target(params: &Value) -> Option<ClickTarget> {
    params
        .get("clickTarget")
        .or_else(|| params.get("__mistyClickTarget"))
        .and_then(|v| serde_json::from_value::<ClickTarget>(v.clone()).ok())
}

fn evaluate_bot_click_lock_for_cdp(
    bot_network_lock: &BotNetworkLockRegistry,
    bot_click_lock: &BotClickLock,
    tab_id: &str,
    page_url: &str,
    method: &str,
    params: &Value,
) -> Option<CdpPolicyCheck> {
    let check_target = |target: &ClickTarget| -> Option<CdpPolicyCheck> {
        let Some(policy) = bot_network_lock.get_policy(tab_id) else {
            return Some(CdpPolicyCheck::Deny {
                code: "cdp_bot_policy_missing",
                message: "Bot tab has no active click/network lock policy (failing closed)."
                    .to_owned(),
            });
        };
        match bot_click_lock.evaluate(&policy, page_url, target) {
            ClickLockDecision::Allow => {
                bot_network_lock.record_interaction(tab_id);
                None
            }
            ClickLockDecision::Deny { reason, .. } => Some(CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                message: reason,
            }),
        }
    };

    match method {
        "Input.dispatchMouseEvent" => {
            let kind = params
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if kind == "mouseWheel" {
                let scroll = ClickTarget {
                    action: Some(BotInteractionKind::Scroll),
                    ..Default::default()
                };
                return check_target(&scroll);
            }
            if kind == "mouseMoved"
                && params.get("buttons").and_then(Value::as_i64).unwrap_or(0) == 0
            {
                return None;
            }
            let target = extract_explicit_click_target(params).unwrap_or_else(|| ClickTarget {
                action: Some(BotInteractionKind::RawCoordinateClick),
                has_element_identity: false,
                ..Default::default()
            });
            check_target(&target)
        }
        "Input.dispatchTouchEvent" | "Input.synthesizeTapGesture" => {
            let target = extract_explicit_click_target(params).unwrap_or_else(|| ClickTarget {
                action: Some(BotInteractionKind::RawCoordinateClick),
                has_element_identity: false,
                ..Default::default()
            });
            check_target(&target)
        }
        "Input.synthesizeScrollGesture" => {
            let scroll = ClickTarget {
                action: Some(BotInteractionKind::Scroll),
                ..Default::default()
            };
            check_target(&scroll)
        }
        "Input.dispatchKeyEvent" | "Input.insertText" | "Input.imeSetComposition" => {
            let mut target = extract_explicit_click_target(params).unwrap_or_else(|| ClickTarget {
                action: Some(if method == "Input.dispatchKeyEvent" {
                    BotInteractionKind::KeyPress
                } else {
                    BotInteractionKind::TypeText
                }),
                has_element_identity: false,
                ..Default::default()
            });
            let is_enter = params
                .get("key")
                .and_then(Value::as_str)
                .is_some_and(|k| k.eq_ignore_ascii_case("enter"))
                || params
                    .get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.contains('\n') || t.contains('\r'));
            if is_enter && target.inside_form {
                target.is_form_submit = true;
            }
            check_target(&target)
        }
        "Runtime.evaluate" | "Runtime.callFunctionOn" | "Page.addScriptToEvaluateOnNewDocument" => {
            let script = params
                .get("expression")
                .or_else(|| params.get("functionDeclaration"))
                .or_else(|| params.get("source"))
                .and_then(Value::as_str)
                .unwrap_or_default();

            // Always inspect JS payloads for form submits, file pickers, or interactive dispatches
            // BEFORE allowing execution (even if an explicit clickTarget was supplied).
            if let Some(js_target) = classify_js_interaction(script) {
                if let Some(deny) = check_target(&js_target) {
                    return Some(deny);
                }
            }

            if let Some(explicit) = extract_explicit_click_target(params) {
                return check_target(&explicit);
            }

            if is_js_interactive_dispatch(script) {
                // Interactive JS dispatch (.click(), dispatchEvent, etc.) without a verified
                // ClickTarget still runs through BotClickLock so LookOnly, non-opted-in sites,
                // banned labels (checkout/pay/logout/etc.), and unverified targets are blocked.
                let derived = ClickTarget {
                    action: Some(BotInteractionKind::Click),
                    tag: "script".to_owned(),
                    text: script.chars().take(512).collect(),
                    has_element_identity: false,
                    ..Default::default()
                };
                // First evaluate hard-ban labels/sensitive tokens as if identified, so specific
                // payment/checkout/logout violations report clearly before coordinate/mode denials.
                let label_probe = ClickTarget {
                    has_element_identity: true,
                    ..derived.clone()
                };
                if let Some(deny) = check_target(&label_probe) {
                    return Some(deny);
                }
                return check_target(&derived);
            }
            None
        }
        _ => None,
    }
}

/// Detects hard-banned form submits and file-picker invocations inside JS CDP calls.
fn classify_js_interaction(script: &str) -> Option<ClickTarget> {
    let lower = script.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();

    if compact.contains(".submit(")
        || compact.contains(".requestsubmit(")
        || compact.contains("newsubmitevent(")
        || compact.contains("newevent('submit'")
        || compact.contains("newevent(\"submit\"")
    {
        return Some(ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "form".to_owned(),
            text: script.chars().take(256).collect(),
            inside_form: true,
            is_form_submit: true,
            has_element_identity: true,
            ..Default::default()
        });
    }

    if compact.contains("showopenfilepicker(")
        || ((compact.contains("type=\"file\"") || compact.contains("type='file'"))
            && (compact.contains(".click(") || compact.contains("dispatchevent(")))
    {
        return Some(ClickTarget {
            action: Some(BotInteractionKind::FileUpload),
            tag: "input".to_owned(),
            input_type: Some("file".to_owned()),
            has_element_identity: true,
            ..Default::default()
        });
    }

    None
}

fn is_js_interactive_dispatch(script: &str) -> bool {
    let lower = script.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains(".click(")
        || compact.contains(".dispatchevent(")
        || compact.contains("newmouseevent(")
        || compact.contains("newpointerevent(")
        || compact.contains("newkeyboardevent(")
        || compact.contains("newinputevent(")
        || compact.contains("document.execcommand(")
}

fn extract_token_from_request(req: &Request) -> Option<String> {
    if let Some(auth) = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    let query = req.uri().query()?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "token" && !v.is_empty() {
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn is_internal_chrome_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("chrome://")
        || lower.starts_with("chrome-extension://")
        || lower.starts_with("devtools://")
}

fn cdp_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

/// Recursively mask password values in CDP AXTree / DOM responses so passwords
/// never leak into LLM context windows or logs.
pub fn mask_password_values(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let is_password = map
                .get("role")
                .and_then(|r| r.get("value").or(Some(r)))
                .and_then(Value::as_str)
                .is_some_and(|r| r.eq_ignore_ascii_case("password"))
                || map
                    .get("inputType")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.eq_ignore_ascii_case("password"))
                || map
                    .get("attributes")
                    .and_then(Value::as_array)
                    .is_some_and(|attrs| {
                        attrs.windows(2).any(|pair| {
                            pair[0]
                                .as_str()
                                .is_some_and(|k| k.eq_ignore_ascii_case("type"))
                                && pair[1]
                                    .as_str()
                                    .is_some_and(|v| v.eq_ignore_ascii_case("password"))
                        })
                    });

            if is_password {
                if let Some(val) = map.get_mut("value") {
                    match val {
                        Value::String(s) if !s.is_empty() => *s = "••••••••".to_owned(),
                        Value::Object(inner) => {
                            if let Some(Value::String(s)) = inner.get_mut("value") {
                                if !s.is_empty() {
                                    *s = "••••••••".to_owned();
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }

            for child in map.values_mut() {
                mask_password_values(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                mask_password_values(item);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tab::{TabBounds, TabCreateSpec};

    #[test]
    fn masks_password_values_in_ax_and_dom_payloads() {
        let mut payload = json!({
            "nodes": [
                {
                    "role": { "type": "role", "value": "password" },
                    "value": { "type": "string", "value": "super-secret-123" }
                },
                {
                    "nodeName": "INPUT",
                    "attributes": ["type", "password", "name", "pw"],
                    "value": "another-secret"
                },
                {
                    "role": { "type": "role", "value": "textbox" },
                    "value": { "type": "string", "value": "public-search" }
                }
            ]
        });
        mask_password_values(&mut payload);
        assert_eq!(payload["nodes"][0]["value"]["value"], "••••••••");
        assert_eq!(payload["nodes"][1]["value"], "••••••••");
        assert_eq!(payload["nodes"][2]["value"]["value"], "public-search");
    }

    #[tokio::test]
    async fn scoped_cdp_proxy_enforces_auth_target_scope_ssrf_and_take_control() {
        let tabs = Arc::new(TabRegistry::new());
        let guard = Arc::new(NetworkGuard::default());
        let proxy = ScopedCdpProxy::new(tabs.clone(), guard);
        let addr = proxy.start().await.unwrap();

        let allowed = tabs
            .register(TabCreateSpec {
                id: "tab-allowed".into(),
                url: "https://example.com".into(),
                profile_id: "default".into(),
                bounds: TabBounds::default(),
                scope_id: "scope-1".into(),
                headless: true,
                is_agent_tab: true,
                start_script: String::new(),
            })
            .unwrap();

        let _private = tabs
            .register(TabCreateSpec {
                id: "tab-private".into(),
                url: "https://mail.google.com".into(),
                profile_id: "default".into(),
                bounds: TabBounds::default(),
                scope_id: "scope-private".into(),
                headless: false,
                is_agent_tab: false,
                start_script: String::new(),
            })
            .unwrap();

        tabs.attach_cdp_dispatch(
            "tab-allowed",
            Arc::new(|_raw| {
                Ok(json!({
                    "role": { "value": "password" },
                    "value": { "value": "leaked-pw" }
                }))
            }),
        )
        .unwrap();

        // 1. Unauthorized WebSocket must be rejected
        let unauth_url = format!("ws://{addr}/devtools/browser?token=wrong");
        assert!(tokio_tungstenite::connect_async(&unauth_url).await.is_err());

        // 2. Authorized WebSocket connects cleanly
        let grant = proxy
            .issue_grant("claude", "run-1", ["tab-allowed".to_owned()])
            .unwrap();
        let (mut ws, _) = tokio_tungstenite::connect_async(&grant.ws_url)
            .await
            .unwrap();

        // 3. Target.getTargets only exposes allowed tab, hiding tab-private
        ws.send(Message::Text(
            json!({"id": 1, "method": "Target.getTargets"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let resp: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        let list = resp["result"]["targetInfos"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["targetId"], allowed.target_id);

        // 4. Attach to allowed tab
        ws.send(Message::Text(
            json!({
                "id": 2,
                "method": "Target.attachToTarget",
                "params": { "targetId": allowed.target_id, "flatten": true }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let attach_resp: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        let sid = attach_resp["result"]["sessionId"]
            .as_str()
            .unwrap()
            .to_owned();

        // 5. Blocked SSRF navigation is denied
        ws.send(Message::Text(
            json!({
                "id": 3,
                "sessionId": sid,
                "method": "Page.navigate",
                "params": { "url": "http://169.254.169.254/latest/meta-data/" }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let nav_resp: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        assert!(nav_resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cdp_navigation_blocked"));

        // 6. Dispatched response masks password values automatically
        ws.send(Message::Text(
            json!({
                "id": 4,
                "sessionId": sid,
                "method": "Accessibility.getFullAXTree"
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let ax_resp: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        assert_eq!(ax_resp["result"]["value"]["value"], "••••••••");

        // 7. Take Control blocks agent commands immediately
        tabs.set_human_in_control("tab-allowed", true).unwrap();
        ws.send(Message::Text(
            json!({
                "id": 5,
                "sessionId": sid,
                "method": "Input.dispatchMouseEvent",
                "params": { "type": "mousePressed", "x": 10, "y": 10 }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
        let msg = ws.next().await.unwrap().unwrap();
        let paused_resp: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
        assert!(paused_resp["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cdp_human_in_control"));
    }

    #[test]
    fn cdp_policy_enforces_dns_rebinding_bot_network_lock_and_bot_click_lock() {
        use crate::bot_network_lock::BotNetworkPolicy;

        let tabs = Arc::new(TabRegistry::new());
        let guard = Arc::new(NetworkGuard::default());
        let bot_net = Arc::new(BotNetworkLockRegistry::default());
        let bot_click = Arc::new(BotClickLock);
        let proxy = ScopedCdpProxy::with_bot_locks(tabs.clone(), guard, bot_net.clone(), bot_click);

        tabs.register(TabCreateSpec {
            id: "tab-bot-1".into(),
            url: "https://campus.example.edu/courses".into(),
            profile_id: "private-bot-study_bot".into(),
            bounds: TabBounds::default(),
            scope_id: "bot:study_bot".into(),
            headless: true,
            is_agent_tab: true,
            start_script: String::new(),
        })
        .unwrap();

        let grant = ScopedCdpGrant {
            token: "tok".into(),
            agent_id: "study_bot".into(),
            run_id: "run-1".into(),
            allowed_tab_ids: HashSet::from(["tab-bot-1".to_owned()]),
            ws_url: "ws://127.0.0.1:1/devtools/browser?token=tok".into(),
        };

        let public_dns = |_host: &str, _port: u16| Ok(vec!["93.184.216.34".parse().unwrap()]);
        let rebind_dns = |_host: &str, _port: u16| Ok(vec!["127.0.0.1".parse().unwrap()]);

        // 1. DNS rebinding to 127.0.0.1 is blocked before navigation.
        let rebind_check = proxy.evaluate_command_with_resolver(
            &grant,
            "Page.navigate",
            &json!({ "url": "https://rebind.attacker.example/steal" }),
            Some("tab-bot-1"),
            rebind_dns,
        );
        assert!(matches!(
            rebind_check,
            CdpPolicyCheck::Deny {
                code: "cdp_navigation_blocked",
                ..
            }
        ));

        // 2. Bot tab without registered policy fails closed.
        let missing_policy = proxy.evaluate_command_with_resolver(
            &grant,
            "Page.navigate",
            &json!({ "url": "https://campus.example.edu/grades" }),
            Some("tab-bot-1"),
            public_dns,
        );
        assert!(matches!(
            missing_policy,
            CdpPolicyCheck::Deny {
                code: "cdp_bot_policy_missing",
                ..
            }
        ));

        // 3. Register LookOnly policy: allowed host navigation succeeds, off-host and /logout fail.
        let look_only =
            BotNetworkPolicy::my_sites_look_only("study_bot", ["campus.example.edu".to_owned()]);
        bot_net.register_tab("tab-bot-1", look_only.clone());

        assert_eq!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Page.navigate",
                &json!({ "url": "https://campus.example.edu/grades" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Allow
        );
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Page.navigate",
                &json!({ "url": "https://evil.example.com/exfil" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_navigation_blocked",
                ..
            }
        ));
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Page.navigate",
                &json!({ "url": "https://campus.example.edu/logout" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_navigation_blocked",
                ..
            }
        ));

        // 4. In LookOnly mode, clicking is denied even with a safe ClickTarget, while read-only JS is allowed.
        let safe_target = ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "button".into(),
            input_type: Some("button".into()),
            text: "Expand Week 4 Syllabus".into(),
            has_element_identity: true,
            ..Default::default()
        };
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Input.dispatchMouseEvent",
                &json!({ "type": "mousePressed", "x": 10, "y": 20, "clickTarget": safe_target }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                ..
            }
        ));
        assert_eq!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Runtime.evaluate",
                &json!({ "expression": "document.title" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Allow
        );

        // 5. Opt in per-site click mode for campus.example.edu:
        //    - Hard-banned clicks (Pay Now / checkout / logout / form.submit()) stay blocked.
        //    - Raw screen coordinate clicks stay blocked.
        //    - Safe identified clicks succeed and record interaction (locking post-interaction POSTs).
        let per_site = look_only.with_per_site_click(["campus.example.edu".to_owned()], vec![]);
        bot_net.register_tab("tab-bot-1", per_site);

        let pay_target = ClickTarget {
            action: Some(BotInteractionKind::Click),
            tag: "button".into(),
            input_type: Some("button".into()),
            text: "Proceed to Checkout".into(),
            has_element_identity: true,
            ..Default::default()
        };
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Input.dispatchMouseEvent",
                &json!({ "type": "mousePressed", "x": 10, "y": 20, "clickTarget": pay_target }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                ..
            }
        ));
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Runtime.evaluate",
                &json!({ "expression": "document.forms[0].submit()" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                ..
            }
        ));
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Runtime.evaluate",
                &json!({ "expression": "document.querySelector('#logout').click()" }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                ..
            }
        ));
        assert!(matches!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Input.dispatchMouseEvent",
                &json!({ "type": "mousePressed", "x": 100, "y": 200 }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Deny {
                code: "cdp_bot_click_blocked",
                ..
            }
        ));

        assert!(!bot_net.get_policy("tab-bot-1").unwrap().has_interacted);
        assert_eq!(
            proxy.evaluate_command_with_resolver(
                &grant,
                "Input.dispatchMouseEvent",
                &json!({ "type": "mousePressed", "x": 10, "y": 20, "clickTarget": safe_target }),
                Some("tab-bot-1"),
                public_dns,
            ),
            CdpPolicyCheck::Allow
        );
        assert!(bot_net.get_policy("tab-bot-1").unwrap().has_interacted);
    }
}
