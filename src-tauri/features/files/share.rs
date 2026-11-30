//! Sharing files through the system's own share sheet, with the files themselves: macOS's sharing
//! picker opened where the person right-clicked, Windows' Share window through the data transfer
//! manager. Only files Files may read are handed over.
use tauri::{Runtime, Webview};

#[tauri::command]
pub async fn files_share<R: Runtime>(
    webview: Webview<R>,
    paths: Vec<String>,
    x: f64,
    y: f64,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let label = webview.label().to_owned();
        if !crate::browser::app_windows::is_person_window(&label) {
            return Err("Only Misty's own windows share files.".into());
        }
        let paths: Vec<String> = super::asked_paths(&paths)?
            .into_iter()
            .filter(|path| super::gated::stat(path).is_ok())
            .map(|path| path.display().to_string())
            .collect();
        if paths.is_empty() {
            return Err("There's nothing here to share.".into());
        }
        webview
            .with_webview(move |platform| unsafe {
                show(platform.ns_window().cast(), &paths, x, y)
            })
            .map_err(|error| error.to_string())
    }
    #[cfg(windows)]
    {
        let _ = (x, y);
        let label = webview.label().to_owned();
        if !crate::browser::app_windows::is_person_window(&label) {
            return Err("Only Misty's own windows share files.".into());
        }
        let paths: Vec<String> = super::asked_paths(&paths)?
            .into_iter()
            .filter(|path| super::gated::stat(path).is_ok())
            .map(|path| path.display().to_string())
            .collect();
        if paths.is_empty() {
            return Err("There's nothing here to share.".into());
        }
        let hwnd = webview
            .window()
            .hwnd()
            .map_err(|error| error.to_string())?
            .0 as isize;
        let (sent, shown) = tokio::sync::oneshot::channel();
        webview
            .run_on_main_thread(move || {
                let _ = sent.send(windows_share::show(hwnd, paths));
            })
            .map_err(|error| error.to_string())?;
        shown.await.map_err(|_| "Sharing stopped.".to_string())?
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (webview, paths, x, y);
        Err("Sharing from Files comes to this system later.".into())
    }
}

#[cfg(windows)]
mod windows_share {
    use std::sync::Mutex;

    use windows::core::{Interface, HSTRING};
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::{IStorageItem, StorageFile};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows_collections::IIterable;

    static HANDLERS: Mutex<Vec<(isize, i64)>> = Mutex::new(Vec::new());

    pub(super) fn files(paths: &[String]) -> Result<Vec<IStorageItem>, String> {
        paths
            .iter()
            .map(|path| {
                StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_str()))
                    .and_then(|asked| asked.join())
                    .and_then(|file| file.cast::<IStorageItem>())
                    .map_err(|error| error.to_string())
            })
            .collect()
    }

    pub(super) fn show(hwnd: isize, paths: Vec<String>) -> Result<(), String> {
        let failed = |error: windows::core::Error| error.to_string();
        let window = HWND(hwnd as *mut core::ffi::c_void);
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()
            .map_err(failed)?;
        // SAFETY: the window handle is this webview's own, alive on the main thread it runs on.
        let manager: DataTransferManager =
            unsafe { interop.GetForWindow(window) }.map_err(failed)?;
        let mut handlers = HANDLERS.lock().map_err(|_| "Busy.".to_string())?;
        if let Some(at) = handlers.iter().position(|(owner, _)| *owner == hwnd) {
            let (_, token) = handlers.remove(at);
            let _ = manager.RemoveDataRequested(token);
        }
        let token = manager
            .DataRequested(&TypedEventHandler::<
                DataTransferManager,
                DataRequestedEventArgs,
            >::new(move |_, args| {
                let args = args.ok()?;
                let data = args.Request()?.Data()?;
                data.Properties()?
                    .SetTitle(&HSTRING::from("Files from Misty"))?;
                let Ok(items) = files(&paths) else {
                    return Ok(());
                };
                let shared: IIterable<IStorageItem> =
                    IIterable::from(items.into_iter().map(Some).collect::<Vec<_>>());
                data.SetStorageItemsReadOnly(&shared)?;
                Ok(())
            }))
            .map_err(failed)?;
        handlers.push((hwnd, token));
        drop(handlers);
        // SAFETY: as above.
        unsafe { interop.ShowShareUIForWindow(window) }.map_err(failed)
    }
}

#[cfg(target_os = "macos")]
unsafe fn show(ns_window: *mut objc2_app_kit::NSWindow, paths: &[String], x: f64, y: f64) {
    use objc2::{rc::Retained, runtime::AnyObject, AllocAnyThread};
    use objc2_app_kit::NSSharingServicePicker;
    use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
    let Some(window) = ns_window.as_ref() else {
        return;
    };
    let Some(view) = window.contentView() else {
        return;
    };
    let urls: Vec<Retained<AnyObject>> = paths
        .iter()
        .map(|path| {
            Retained::into_super(Retained::into_super(NSURL::fileURLWithPath(
                &NSString::from_str(path),
            )))
        })
        .collect();
    let items = NSArray::from_retained_slice(&urls);
    let picker = NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items);
    let height = view.frame().size.height;
    let at = NSRect::new(NSPoint::new(x, height - y), NSSize::new(1.0, 1.0));
    picker.showRelativeToRect_ofView_preferredEdge(at, &view, NSRectEdge::MinY);
    std::mem::forget(picker);
}
