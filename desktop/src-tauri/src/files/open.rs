use std::path::Path;

use misty_core::files::disk::{check_files, fs_files};
use misty_core::files::Access;
use serde::Serialize;
use tauri_plugin_opener::OpenerExt;

use super::listing::io_text;
use super::{asked_path, asked_paths, blocking, failed, files_gate as gated, person_window};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppChoice {
    pub name: String,
    pub path: String,
    pub is_default: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn app_name(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| super::display_name(path))
}

#[cfg(target_os = "macos")]
mod launch_services {
    use std::path::{Path, PathBuf};

    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};

    fn url(path: &Path) -> objc2::rc::Retained<NSURL> {
        NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
    }

    pub(super) fn default_app(path: &Path) -> Option<PathBuf> {
        objc2::rc::autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url(path))?;
            app.path().map(|path| PathBuf::from(path.to_string()))
        })
    }

    pub(super) fn apps(path: &Path) -> Vec<PathBuf> {
        objc2::rc::autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .URLsForApplicationsToOpenURL(&url(path))
                .iter()
                .filter_map(|app| app.path().map(|path| PathBuf::from(path.to_string())))
                .collect()
        })
    }
}

pub(crate) fn default_app_name(path: &Path) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        launch_services::default_app(path).map(|app| app_name(&app))
    }
    #[cfg(windows)]
    {
        let _ = path;
        None
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        desktop_apps::apps(path)
            .into_iter()
            .find(|(_, _, is_default)| *is_default)
            .map(|(name, _, _)| name)
    }
}

fn apps_for(path: &Path) -> Vec<AppChoice> {
    #[cfg(target_os = "macos")]
    {
        let default = launch_services::default_app(path);
        let mut seen: Vec<std::path::PathBuf> = Vec::new();
        let mut choices: Vec<AppChoice> = default
            .iter()
            .chain(launch_services::apps(path).iter())
            .filter(|app| {
                let fresh = !seen.contains(app);
                if fresh {
                    seen.push((*app).clone());
                }
                fresh
            })
            .map(|app| AppChoice {
                name: app_name(app),
                path: app.display().to_string(),
                is_default: default.as_ref() == Some(app),
            })
            .collect();
        let first = usize::from(default.is_some()).min(choices.len());
        choices[first..].sort_by_key(|app| app.name.to_lowercase());
        choices
    }
    #[cfg(windows)]
    {
        shell_handlers::apps(path)
            .into_iter()
            .map(|(name, id)| AppChoice {
                name,
                path: id,
                is_default: false,
            })
            .collect()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        desktop_apps::apps(path)
            .into_iter()
            .map(|(name, id, is_default)| AppChoice {
                name,
                path: id,
                is_default,
            })
            .collect()
    }
}

fn readable(path: &Path) -> Result<(), String> {
    check_files(path, Access::Read).map_err(|error| failed(path, io_text(&error)))
}

const RUNS: &[(&str, &str)] = &[
    ("app", "app"),
    ("command", "script"),
    ("terminal", "script"),
    ("tool", "script"),
    ("sh", "script"),
    ("bash", "script"),
    ("zsh", "script"),
    ("workflow", "workflow"),
    ("pkg", "installer"),
    ("mpkg", "installer"),
];

fn runs_by_name(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    RUNS.iter()
        .find(|(ending, _)| *ending == ext)
        .map(|(_, kind)| *kind)
}

#[cfg(unix)]
fn executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_meta: &std::fs::Metadata) -> bool {
    false
}

pub(crate) fn runs_something(path: &Path) -> Option<&'static str> {
    if let Some(kind) = runs_by_name(path) {
        return Some(kind);
    }
    let real = fs_files::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(kind) = runs_by_name(&real) {
        return Some(kind);
    }
    let meta = gated::stat(&real)
        .or_else(|_| fs_files::metadata(path))
        .ok()?;
    executable(&meta).then_some("executable")
}

fn ask_first(path: &Path, confirmed: Option<bool>) -> Result<(), String> {
    if confirmed == Some(true) {
        return Ok(());
    }
    match runs_something(path) {
        Some(kind) => Err(format!("needs-confirm:{kind}")),
        None => Ok(()),
    }
}

#[tauri::command]
pub async fn files_open(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    paths: Vec<String>,
    confirmed: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    let paths = asked_paths(&paths)?;
    blocking(move || {
        for path in &paths {
            readable(path)?;
            ask_first(path, confirmed)?;
        }
        for path in &paths {
            app.opener()
                .open_path(path.display().to_string(), None::<&str>)
                .map_err(|error| failed(path, error))?;
            super::starred::note_recent_path(&app, path);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn files_apps_for(
    webview: tauri::Webview,
    path: String,
) -> Result<Vec<AppChoice>, String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || {
        readable(&path)?;
        Ok(apps_for(&path))
    })
    .await
}

#[tauri::command]
pub async fn files_open_with(
    handle: tauri::AppHandle,
    webview: tauri::Webview,
    path: String,
    app: String,
    confirmed: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || {
        readable(&path)?;
        ask_first(&path, confirmed)?;
        if !apps_for(&path).iter().any(|choice| choice.path == app) {
            return Err(failed(&path, "That app can't open it."));
        }
        open_with(&path, &app)?;
        super::starred::note_recent_path(&handle, &path);
        Ok(())
    })
    .await
}

#[cfg(target_os = "macos")]
fn open_with(path: &Path, app: &str) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg("-a")
        .arg(app)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .status()
        .map_err(|error| failed(path, error))?;
    if status.success() {
        Ok(())
    } else {
        Err(failed(
            path,
            format!("{} couldn't open it.", app_name(Path::new(app))),
        ))
    }
}

#[cfg(windows)]
fn open_with(path: &Path, app: &str) -> Result<(), String> {
    shell_handlers::open(path, app).map_err(|error| failed(path, error))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn open_with(path: &Path, app: &str) -> Result<(), String> {
    desktop_apps::open(path, app).map_err(|error| failed(path, error))
}

/// The apps a Linux desktop lists for a kind of file, each known by the name of its desktop entry.
#[cfg(not(any(target_os = "macos", windows)))]
mod desktop_apps {
    use std::path::Path;

    use gio::prelude::*;

    fn listed(path: &Path) -> Vec<(gio::AppInfo, bool)> {
        let (kind, _) = gio::content_type_guess(Some(path), &[]);
        let default = gio::AppInfo::default_for_type(&kind, false);
        let is_default =
            |app: &gio::AppInfo| default.as_ref().is_some_and(|default| default.equal(app));
        let mut apps: Vec<_> = gio::AppInfo::all_for_type(&kind)
            .into_iter()
            .map(|app| {
                let first = is_default(&app);
                (app, first)
            })
            .collect();
        apps.sort_by_key(|(app, first)| (!first, app.name().to_lowercase()));
        apps
    }

    pub(super) fn apps(path: &Path) -> Vec<(String, String, bool)> {
        listed(path)
            .into_iter()
            .filter_map(|(app, first)| Some((app.name().into(), app.id()?.into(), first)))
            .collect()
    }

    pub(super) fn open(path: &Path, id: &str) -> Result<(), String> {
        let (app, _) = listed(path)
            .into_iter()
            .find(|(app, _)| app.id().as_deref() == Some(id))
            .ok_or("That app can't open it.")?;
        app.launch(&[gio::File::for_path(path)], None::<&gio::AppLaunchContext>)
            .map_err(|error| error.to_string())
    }
}

#[cfg(windows)]
mod shell_handlers {
    use std::path::Path;

    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        BHID_DataObject, IAssocHandler, IShellItem, SHAssocEnumHandlers,
        SHCreateItemFromParsingName, ASSOC_FILTER_RECOMMENDED,
    };

    struct Com(bool);

    impl Com {
        fn start() -> Self {
            // SAFETY: a blocking worker thread; the matching CoUninitialize runs on drop.
            Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: matches the successful CoInitializeEx in `start`.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn take(text: windows::core::Result<PWSTR>) -> Option<String> {
        let text = text.ok()?;
        // SAFETY: the Shell hands back a NUL-terminated string from CoTaskMemAlloc.
        let owned = unsafe { text.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(text.0 as *const core::ffi::c_void)) };
        owned
    }

    fn handlers(path: &Path) -> Vec<IAssocHandler> {
        let Some(extension) = path.extension() else {
            return Vec::new();
        };
        let extension = HSTRING::from(format!(".{}", extension.to_string_lossy()));
        // SAFETY: a valid, NUL-terminated extension.
        let Ok(list) = (unsafe { SHAssocEnumHandlers(&extension, ASSOC_FILTER_RECOMMENDED) })
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        while found.len() < 64 {
            let mut slot = [None];
            let mut fetched = 0u32;
            // SAFETY: one slot, and a count to write how many were filled.
            let next = unsafe { list.Next(&mut slot, Some(&mut fetched)) };
            if next.is_err() || fetched == 0 {
                break;
            }
            if let Some(handler) = slot[0].take() {
                found.push(handler);
            }
        }
        found
    }

    pub(super) fn apps(path: &Path) -> Vec<(String, String)> {
        let _com = Com::start();
        handlers(path)
            .iter()
            .filter_map(|handler| {
                // SAFETY: a live handler from the enumeration above.
                let name = take(unsafe { handler.GetUIName() })?;
                let id = take(unsafe { handler.GetName() })?;
                Some((name, id))
            })
            .collect()
    }

    pub(super) fn open(path: &Path, id: &str) -> Result<(), String> {
        let _com = Com::start();
        let handler = handlers(path)
            .into_iter()
            // SAFETY: a live handler from the enumeration.
            .find(|handler| take(unsafe { handler.GetName() }).as_deref() == Some(id))
            .ok_or("That app can't open it.")?;
        let parsed = HSTRING::from(path.to_string_lossy().as_ref());
        // SAFETY: a valid path string; no bind context.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&parsed, None) }
            .map_err(|error| error.message())?;
        // SAFETY: a live item; BHID_DataObject asks for its data object.
        let data: IDataObject = unsafe { item.BindToHandler(None, &BHID_DataObject) }
            .map_err(|error| error.message())?;
        // SAFETY: a live handler and data object.
        unsafe { handler.Invoke(&data) }.map_err(|error| error.message())
    }
}

#[tauri::command]
pub async fn files_reveal(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || {
        readable(&path)?;
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|error| failed(&path, error))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_what_runs_asks_first() {
        let root = tempfile::tempdir().expect("temp folder");
        let script = root.path().join("setup.command");
        let notes = root.path().join("notes.txt");
        let tool = root.path().join("tool");
        for file in [&script, &notes, &tool] {
            misty_core::files::fs::write(file, b"x").expect("write");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            misty_core::files::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755))
                .expect("mode");
            assert_eq!(
                ask_first(&tool, None),
                Err("needs-confirm:executable".to_owned())
            );
        }
        assert_eq!(
            ask_first(&script, None),
            Err("needs-confirm:script".to_owned())
        );
        assert_eq!(
            ask_first(&script, Some(false)),
            Err("needs-confirm:script".to_owned())
        );
        assert_eq!(ask_first(&script, Some(true)), Ok(()));
        assert_eq!(ask_first(&notes, None), Ok(()));
        assert_eq!(
            runs_by_name(Path::new("/Applications/Safari.app")),
            Some("app")
        );
        assert_eq!(runs_by_name(Path::new("/a/Install.PKG")), Some("installer"));
    }
}
