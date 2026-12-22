//! Headless CEF Chrome-Runtime server for remote `Bots` (`misty-agents host`)
//! and automated `browser-harness-js` runs.
//!
//! Launches CEF in windowless mode, starts Misty's authenticated loopback
//! Scoped CDP Proxy, registers an initial tab, and prints a JSON connection
//! descriptor (`wsUrl`, `token`, `tabId`, `targetId`) to stdout.

use misty_cef::tab::{TabBounds, TabCreateSpec};
use misty_cef::{CefBrowserManager, CefRuntimeConfig};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::main]
async fn main() {
    #[cfg(not(target_os = "macos"))]
    if let Some(code) = misty_cef::run_subprocess_if_helper() {
        std::process::exit(code);
    }

    let mut profiles_root = std::env::temp_dir().join("misty-cef-headless-profiles");
    let mut initial_url = "about:blank".to_owned();
    let mut profile_id = "default".to_owned();
    let mut agent_id = "remote-bot".to_owned();
    let mut once = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--profiles-root" => {
                if let Some(val) = args.next() {
                    profiles_root = PathBuf::from(val);
                }
            }
            "--url" => {
                if let Some(val) = args.next() {
                    initial_url = val;
                }
            }
            "--profile" => {
                if let Some(val) = args.next() {
                    profile_id = val;
                }
            }
            "--agent-id" => {
                if let Some(val) = args.next() {
                    agent_id = val;
                }
            }
            "--once" => {
                once = true;
            }
            _ => {}
        }
    }

    let config = CefRuntimeConfig::headless(profiles_root);
    let manager = Arc::new(CefBrowserManager::new(config));
    let cef_initialized = manager.initialize_cef().unwrap_or(false);

    if let Err(err) = manager.profiles.ensure_profile(&profile_id, None, false) {
        eprintln!("misty-cef-headless: {err}");
        std::process::exit(1);
    }

    let addr = match manager.cdp_proxy.start().await {
        Ok(addr) => addr,
        Err(err) => {
            eprintln!("misty-cef-headless: failed to start Scoped CDP proxy: {err}");
            std::process::exit(1);
        }
    };

    let tab_id = format!("headless-{}", uuid::Uuid::new_v4().simple());
    let tab = match manager.tabs.register(TabCreateSpec {
        id: tab_id.clone(),
        url: initial_url,
        profile_id,
        bounds: TabBounds {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 800.0,
        },
        scope_id: format!("remote-{tab_id}"),
        headless: true,
        is_agent_tab: true,
        start_script: String::new(),
    }) {
        Ok(tab) => tab,
        Err(err) => {
            eprintln!("misty-cef-headless: {err}");
            std::process::exit(1);
        }
    };

    let run_id = format!("run-{}", uuid::Uuid::new_v4().simple());
    let grant = match manager
        .cdp_proxy
        .issue_grant(&agent_id, &run_id, [tab.id.clone()])
    {
        Ok(g) => g,
        Err(err) => {
            eprintln!("misty-cef-headless: {err}");
            std::process::exit(1);
        }
    };

    println!(
        "{}",
        json!({
            "cefInitialized": cef_initialized,
            "proxyAddr": addr.to_string(),
            "wsUrl": grant.ws_url,
            "token": grant.token,
            "tabId": tab.id,
            "targetId": tab.target_id,
        })
    );

    if once {
        manager.shutdown();
        return;
    }

    let _ = tokio::signal::ctrl_c().await;
    manager.shutdown();
}
