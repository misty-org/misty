use crate::app::runtime::MistyRuntime;
#[cfg(desktop)]
use crate::app::tray;
#[cfg(desktop)]
use crate::browser::agent_pages::agent_control::BrowserExecutionState;
#[cfg(desktop)]
use crate::browser::BrowserSessionState;
use crate::voice;
use tauri::Manager;

pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    ::files::configure(app.handle());
    crate::project::files::guard_projects();
    // An AppImage installs nothing, so Misty tells the system itself that it opens misty:// links.
    #[cfg(target_os = "linux")]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        if let Err(error) = app.deep_link().register_all() {
            eprintln!("misty:// links won't open Misty: {error}");
        }
    }
    #[cfg(any(target_os = "macos", windows))]
    crate::buddy::init(app.handle());
    #[cfg(target_os = "macos")]
    crate::app::macos_window_effects::mac_pip_observer::install(app.handle());
    #[cfg(target_os = "macos")]
    crate::app::macos_window_effects::mac_live_resize::install(app.handle());
    #[cfg(target_os = "macos")]
    crate::app::macos_window_effects::mac_traffic_lights::install();
    #[cfg(target_os = "macos")]
    {
        crate::browser::pages::macos::webkit_hooks::set_trusted_media_origins(own_page_origins(
            app.handle(),
        ));
        crate::browser::pages::macos::webkit_hooks::set_open_panel_app(app.handle().clone());
        crate::browser::pages::macos::webkit_hooks::install();
        crate::browser::pages::corner_scrollbars::install();
    }
    if let Err(error) = storage::misty_home::ensure_misty_home() {
        eprintln!("Could not prepare ~/.misty: {error}");
    }
    let runtime = MistyRuntime::new();
    #[cfg(desktop)]
    runtime.agents.restore_folder_grants();
    crate::engines::commands::allow_linked_folders(&runtime.environment.store());
    #[cfg(desktop)]
    crate::repository::restore(runtime.environment.store());
    #[cfg(desktop)]
    crate::sources_app::archives::apply_pending_restore(&runtime.environment.store());
    crate::files::versions::load_limit(&runtime.environment.store());
    crate::config::setup(app.handle());
    app.manage(crate::permissions::Backing(runtime.environment.store()));
    app.manage(runtime);
    crate::server_api::init(app.handle());
    {
        let retiring = app.handle().clone();
        std::thread::spawn(move || crate::files::agent_trash::retire(&retiring));
    }
    #[cfg(desktop)]
    crate::files::remember_app(app.handle());
    #[cfg(target_os = "macos")]
    crate::files::drive_events::install(app.handle());
    crate::engines::start(app);
    #[cfg(desktop)]
    crate::permissions::restore(app.handle());
    // After what the person allowed is back, since a copy it picks up again may need it, and after
    // the places it may read.
    #[cfg(desktop)]
    crate::sources_app::open();
    #[cfg(desktop)]
    crate::files::agent_ask::keep_elsewhere_with(
        crate::files::remote::there::for_agents::keep_there,
    );
    #[cfg(desktop)]
    crate::background::start(app.handle());
    #[cfg(desktop)]
    {
        let handle = app.handle().clone();
        crate::app::first_draw::after_first_draw(move || {
            crate::files::trash::attach(&handle);
            crate::files::grant::resume(&handle);
            crate::sources_app::start(&handle);
            crate::agents::file_grants::open_granted_folders(&handle);
        });
    }
    #[cfg(desktop)]
    app.manage(BrowserSessionState::default());
    app.manage(crate::agents::task_scopes::AgentWorkspaceState::default());
    app.manage(voice::ShareAudioState::default());
    #[cfg(desktop)]
    app.manage(BrowserExecutionState::default());
    #[cfg(desktop)]
    if let Err(error) = tray::setup(app) {
        let error = std::io::Error::other(error);
        eprintln!("Could not set up the tray: {error}");
        return Err(error.into());
    }
    #[cfg(target_os = "macos")]
    crate::app::app_menu::setup(app)?;
    #[cfg(desktop)]
    {
        crate::browser::app_windows::restore(app.handle())?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn own_page_origins(app: &tauri::AppHandle) -> Vec<String> {
    let own = "tauri://localhost".to_owned();
    #[cfg(debug_assertions)]
    if let Some(url) = &app.config().build.dev_url {
        return vec![own, url.origin().ascii_serialization()];
    }
    #[cfg(not(debug_assertions))]
    let _ = app;
    vec![own]
}
