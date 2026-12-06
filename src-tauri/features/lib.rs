#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]
use file_access::fs;
pub mod account;
pub mod agent_catalog;
pub mod agents;
mod app;
pub mod apps;
pub mod artifacts;
pub mod background;
#[cfg(desktop)]
pub mod browser;
#[cfg(any(target_os = "macos", windows))]
pub mod computer_use;
pub mod devices;
pub use engine_config;
pub mod engines;
pub mod files;
pub use engine_config::known_names;
#[cfg(desktop)]
pub mod pets;
pub mod project;
pub mod project_repo;
pub mod registry;
pub mod server_api;
pub mod sources_app;
mod voice;

pub fn run() {
    let context = tauri::generate_context!();
    app::engine_config_host::install();
    file_access::conf::apply_client_defaults();
    let profile = file_access::paths::choose_profile(env!("CARGO_PKG_VERSION"));
    match database::misty_profiles::open_profile() {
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
    if let Some(home) = file_access::paths::misty_home_dir() {
        app::crash_log::install(&home);
        misty_credential_store::move_out_of_dot_local(&home)
            .expect("could not move Misty's data out of ~/.misty/.local");
        let data = misty_credential_store::home_data_dir(&home);
        let _ = fs::create_dir_all(&data);
        let _ = misty_credential_store::configure_root(data);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    app::plugins::register(tauri::Builder::default())
        .on_page_load(|webview, payload| {
            use tauri::Manager;
            let window = webview.window();
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
                && webview.label() == window.label()
                && !webview.label().starts_with("misty-browser-")
            {
                browser::close_window_pages(webview.app_handle(), window.label());
            }
        })
        .setup(app::setup::setup)
        .invoke_handler(app::handlers::invoke_handler())
        .build(context)
        .expect("failed to build Misty Tauri app")
        .run(app::lifecycle::run_event);
}
