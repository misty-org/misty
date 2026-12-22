#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]
#[cfg(desktop)]
use ::files::fs;
#[cfg(desktop)]
pub mod account;
#[cfg(desktop)]
pub mod agents;
#[cfg(desktop)]
mod app;
#[cfg(desktop)]
pub mod apps;
#[cfg(desktop)]
pub mod artifacts;
#[cfg(desktop)]
pub mod browser;
#[cfg(any(target_os = "macos", windows))]
pub mod computer_use;
#[cfg(desktop)]
pub mod devices;
#[cfg(any(target_os = "macos", windows))]
mod audio;
#[cfg(desktop)]
pub mod config;
#[cfg(desktop)]
pub mod context;
#[cfg(desktop)]
pub mod permissions;
#[cfg(desktop)]
pub mod plugins;
#[cfg(desktop)]
pub mod settings;
#[cfg(desktop)]
pub mod engines;
#[cfg(desktop)]
pub mod files;
#[cfg(desktop)]
mod host;
#[cfg(desktop)]
pub mod memory;
#[cfg(desktop)]
pub use config::known_names;
#[cfg(desktop)]
pub mod project;
#[cfg(desktop)]
pub mod project_repo;
#[cfg(desktop)]
mod repository;
#[cfg(desktop)]
pub(crate) mod sandbox;
#[cfg(desktop)]
pub mod sessions;
#[cfg(desktop)]
pub mod server_api;
#[cfg(desktop)]
mod voice;

#[cfg(any(mobile, test))]
#[cfg_attr(not(mobile), allow(dead_code))]
mod mobile;

#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    mobile::run();
}

#[cfg(desktop)]
pub fn run() {
    let context = tauri::generate_context!();
    app::engine_config_host::install();
    ::files::conf::apply_client_defaults();
    let profile = ::files::paths::choose_profile(env!("CARGO_PKG_VERSION"));
    match storage::misty_profiles::open_profile() {
        Ok(report) => {
            if let Some(source) = &report.started_from {
                eprintln!(
                    "Misty {}: started from {}",
                    profile.label(),
                    source.display()
                );
            }
            if !report.reorganized.is_empty() {
                eprintln!(
                    "Misty {}: moved {}",
                    profile.label(),
                    report.reorganized.join(", ")
                );
            }
            if !report.adopted.is_empty() {
                eprintln!(
                    "Misty {}: moved in {}",
                    profile.label(),
                    report.adopted.join(", ")
                );
            }
        }
        Err(error) => panic!("could not open Misty's {} folder: {error}", profile.label()),
    }
    if let Some(home) = ::files::paths::misty_home_dir() {
        app::crash_log::install(&home);
        storage::keychain::move_out_of_dot_local(&home)
            .expect("could not move Misty's data out of ~/.misty/.local");
        let data = storage::keychain::home_data_dir(&home);
        let _ = fs::create_dir_all(&data);
        let _ = storage::keychain::configure_root(data);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let app = app::plugins::register(tauri::Builder::default())
        .on_page_load(|webview, payload| {
            use tauri::Manager;
            let window = webview.window();
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
                && webview.label() == window.label()
                && !webview.label().starts_with("misty-browser-")
            {
                browser::close_window_pages(webview.app_handle(), window.label());
                plugins::close_window_frames(webview.app_handle(), window.label());
            }
        })
        .setup(app::setup::setup)
        .invoke_handler(app::handlers::invoke_handler())
        .build(context)
        .expect("failed to build Misty Tauri app");
    browser::cef_bridge::start(app.handle());
    app.run(app::lifecycle::run_event);
}
