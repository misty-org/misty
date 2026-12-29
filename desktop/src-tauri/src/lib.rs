#![cfg_attr(test, allow(clippy::disallowed_methods, clippy::disallowed_types))]
// Buddy and the Browser are off on Linux, so what only they use is unused there.
#![cfg_attr(target_os = "linux", allow(dead_code))]
use misty_core::files::fs;
mod account;
mod agents;
mod app;
mod artifacts;
mod audio;
mod background;
mod browser;
#[cfg(any(target_os = "macos", windows))]
mod buddy;
mod config;
mod devices;
mod engines;
mod files;
mod host;
mod permissions;
mod settings;
pub(crate) use config::known_names;
mod project;
mod repository;
mod server_api;
mod sessions;
mod sources_app;
mod voice;

pub fn run() {
    app::lifecycle::init_launch_flags();
    let context = tauri::generate_context!();
    app::engine_config_host::install();
    misty_core::files::conf::apply_client_defaults();
    let profile = misty_core::files::paths::choose_profile(env!("CARGO_PKG_VERSION"));
    match misty_core::storage::misty_profiles::open_profile() {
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
    if let Some(home) = misty_core::files::paths::misty_home_dir() {
        app::crash_log::install(&home);
        misty_core::storage::keychain::move_out_of_dot_local(&home)
            .expect("could not move Misty's data out of ~/.misty/.local");
        let data = misty_core::storage::keychain::home_data_dir(&home);
        let _ = fs::create_dir_all(&data);
        let _ = misty_core::storage::keychain::configure_root(data);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();

    let profiles_root = misty_core::files::paths::misty_home_dir().map_or_else(
        || std::env::temp_dir().join("profiles"),
        |home| misty_core::storage::browser_profiles::open(&home),
    );
    let _ = fs::create_dir_all(&profiles_root);
    let cef_manager = std::sync::Arc::new(misty_cef::CefBrowserManager::new(profiles_root.clone()));
    misty_cef::CefBrowserManager::install_global(cef_manager.clone());
    misty_cef::CefBrowserManager::prepare_for_runtime();
    let launch_extensions = cef_manager.extensions.take_for_launch();

    let cef_log_severity = if std::env::var_os("MISTY_CEF_LOG").is_some() {
        misty_cef::cef::LogSeverity::DEFAULT
    } else {
        misty_cef::cef::LogSeverity::FATAL
    };
    let mut cef_builder = misty_cef::Cef::default()
        .root_cache_path(&profiles_root)
        .log_severity(cef_log_severity)
        .downgrade(misty_cef::DowngradePolicy::KeepProfile)
        .sandbox(misty_cef::SandboxPolicy::Required)
        .secret_storage(misty_cef::SecretStorage::Auto)
        .component_updates(true)
        .spell_checking(true);
    if !launch_extensions.is_empty() {
        let folders = launch_extensions
            .iter()
            .map(|path| path.to_string_lossy())
            .collect::<Vec<_>>()
            .join(",");
        cef_builder = cef_builder.command_line_arg("--load-extension", Some(folders));
    }
    let settings_root = profiles_root.clone();
    cef_builder = cef_builder.with_settings(move |settings| {
        let shell_cache = settings_root.join("shell");
        let _ = std::fs::create_dir_all(&shell_cache);
        settings.root_cache_path =
            misty_cef::cef::CefString::from(settings_root.to_string_lossy().as_ref());
        settings.cache_path =
            misty_cef::cef::CefString::from(shell_cache.to_string_lossy().as_ref());
        #[cfg(target_os = "macos")]
        {
            let dedicated = !cfg!(debug_assertions)
                && misty_cef::dedicated_keychain(&settings_root).unwrap_or(false);
            if dedicated {
                settings.keychain_service_name =
                    misty_cef::cef::CefString::from("Misty Browser Safe Storage");
                settings.keychain_account_name =
                    misty_cef::cef::CefString::from("Misty Browser");
            }
        }
    });

    let setup_manager = cef_manager.clone();
    let app = app::plugins::register(tauri::Builder::default().runtime(cef_builder))
        .on_page_load(|webview, payload| {
            use tauri::Manager;
            let window = webview.window();
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
                && webview.label() == window.label()
            {
                browser::close_window_pages(webview.app_handle(), window.label());
            }
        })
        .setup(move |app| {
            browser::cef_bridge::attach(app.handle(), setup_manager);
            app::setup::setup(app)
        })
        .invoke_handler(app::handlers::invoke_handler())
        .build(context)
        .expect("failed to build Misty Tauri app");
    app.run(app::lifecycle::run_event);
}

/// Windows CEF sandbox bootstrap entry point loaded by CEF's prebuilt `bootstrap.exe`
/// (staged as `misty-desktop.exe` beside `misty-desktop.dll`).
///
/// Matches `CEF_BOOTSTRAP_EXPORT int RunWinMain(HINSTANCE, LPTSTR, int, void*, cef_version_info_t*)`
/// from CEF's `include/cef_sandbox_win.h`.
#[cfg(windows)]
#[no_mangle]
pub unsafe extern "C" fn RunWinMain(
    _h_instance: *mut std::ffi::c_void,
    _lp_cmd_line: *mut std::ffi::c_void,
    _n_cmd_show: std::ffi::c_int,
    sandbox_info: *mut std::ffi::c_void,
    _version_info: *mut std::ffi::c_void,
) -> std::ffi::c_int {
    misty_cef::set_windows_sandbox_info(sandbox_info);
    if std::env::args().any(|arg| arg.starts_with("--type=")) {
        return misty_cef::run_cef_helper_process_with_hook(|| {}).max(0);
    }
    run();
    0
}

/// Console subsystem variant loaded by CEF's `bootstrapc.exe` for Windows dev/CLI testing.
#[cfg(windows)]
#[no_mangle]
pub unsafe extern "C" fn RunConsoleMain(
    _argc: std::ffi::c_int,
    _argv: *mut *mut std::ffi::c_char,
    sandbox_info: *mut std::ffi::c_void,
    _version_info: *mut std::ffi::c_void,
) -> std::ffi::c_int {
    misty_cef::set_windows_sandbox_info(sandbox_info);
    if std::env::args().any(|arg| arg.starts_with("--type=")) {
        return misty_cef::run_cef_helper_process_with_hook(|| {}).max(0);
    }
    run();
    0
}
