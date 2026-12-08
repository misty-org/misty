use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};

use tauri::Webview;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

use super::listing::io_text;
use super::{asked_path, blocking, failed, gated, person_window};

#[derive(Clone, Default)]
pub struct Pick {
    pub title: String,
    pub folders: bool,
    pub multiple: bool,
    pub accept: Vec<String>,
    pub start: Option<String>,
}

impl Pick {
    pub fn file(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            ..Self::default()
        }
    }

    pub fn folder(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            folders: true,
            ..Self::default()
        }
    }

    pub fn program(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            accept: if cfg!(target_os = "macos") {
                vec![".app".to_owned()]
            } else {
                Vec::new()
            },
            start: cfg!(target_os = "macos").then(|| "/Applications".to_owned()),
            ..Self::default()
        }
    }

    pub fn many(mut self) -> Self {
        self.multiple = true;
        self
    }

    pub fn start(mut self, folder: Option<PathBuf>) -> Self {
        self.start = folder.map(|folder| folder.to_string_lossy().into_owned());
        self
    }

    pub fn accept(mut self, extensions: &[&str]) -> Self {
        self.accept = extensions.iter().map(|ext| format!(".{ext}")).collect();
        self
    }
}

const KINDS: &[(&str, &[&str])] = &[
    (
        "image/*",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff",
            "svg",
        ],
    ),
    ("video/*", &["mp4", "mov", "m4v", "webm", "mkv", "avi"]),
    (
        "audio/*",
        &["mp3", "m4a", "wav", "aac", "flac", "ogg", "opus", "aiff"],
    ),
    ("text/*", &["txt", "md", "csv", "tsv", "html", "css", "xml"]),
    ("image/png", &["png"]),
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/gif", &["gif"]),
    ("image/webp", &["webp"]),
    ("image/avif", &["avif"]),
    ("image/heic", &["heic"]),
    ("image/svg+xml", &["svg"]),
    ("application/pdf", &["pdf"]),
    ("application/json", &["json"]),
    ("application/zip", &["zip"]),
    ("text/plain", &["txt"]),
    ("text/markdown", &["md", "markdown"]),
    ("text/csv", &["csv"]),
    ("text/html", &["html", "htm"]),
];

fn extensions(accept: &[String]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    for kind in accept {
        let kind = kind.trim().to_ascii_lowercase();
        if kind.is_empty() {
            continue;
        }
        if let Some(extension) = kind.strip_prefix('.') {
            found.push(extension.to_owned());
            continue;
        }
        let (_, known) = KINDS.iter().find(|(mime, _)| *mime == kind)?;
        found.extend(known.iter().map(|extension| (*extension).to_owned()));
    }
    found.sort();
    found.dedup();
    (!found.is_empty()).then_some(found)
}

fn paths_of(picked: Vec<FilePath>) -> Vec<PathBuf> {
    picked
        .into_iter()
        .filter_map(|path| path.into_path().ok())
        .collect()
}

pub async fn pick(webview: &Webview, pick: Pick) -> Result<Vec<PathBuf>, String> {
    person_window(webview)?;
    let window = webview.window();
    let mut dialog = webview.dialog().file().set_parent(&window);
    if !pick.title.is_empty() {
        dialog = dialog.set_title(&pick.title);
    }
    if let Some(start) = pick.start.as_deref().filter(|start| !start.is_empty()) {
        dialog = dialog.set_directory(start);
    }
    if !pick.folders {
        if let Some(extensions) = extensions(&pick.accept) {
            let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
            dialog = dialog.add_filter("Files", &extensions);
        }
    }
    let (send, receive) = oneshot::channel::<Vec<PathBuf>>();
    match (pick.folders, pick.multiple) {
        (true, true) => dialog.pick_folders(move |picked| {
            let _ = send.send(paths_of(picked.unwrap_or_default()));
        }),
        (true, false) => dialog.pick_folder(move |picked| {
            let _ = send.send(paths_of(picked.into_iter().collect()));
        }),
        (false, true) => dialog.pick_files(move |picked| {
            let _ = send.send(paths_of(picked.unwrap_or_default()));
        }),
        (false, false) => dialog.pick_file(move |picked| {
            let _ = send.send(paths_of(picked.into_iter().collect()));
        }),
    }
    Ok(receive.await.unwrap_or_default())
}

pub async fn pick_one(webview: &Webview, pick: Pick) -> Result<Option<PathBuf>, String> {
    Ok(self::pick(webview, pick).await?.into_iter().next())
}

pub(crate) const MAX_PICKED: u64 = 100 * 1024 * 1024;

pub(crate) fn read_picked(path: &Path) -> Result<Vec<u8>, String> {
    let file = gated::open_read(path).map_err(|error| failed(path, io_text(&error)))?;
    let meta = file
        .metadata()
        .map_err(|error| failed(path, io_text(&error)))?;
    if meta.len() > MAX_PICKED {
        return Err(failed(path, "it's larger than 100 MB"));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_PICKED + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| failed(path, io_text(&error)))?;
    if bytes.len() as u64 > MAX_PICKED {
        return Err(failed(path, "it's larger than 100 MB"));
    }
    Ok(bytes)
}

static PICKED: LazyLock<Mutex<HashMap<String, HashSet<PathBuf>>>> = LazyLock::new(Mutex::default);

fn picked() -> std::sync::MutexGuard<'static, HashMap<String, HashSet<PathBuf>>> {
    PICKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub async fn files_pick(
    webview: Webview,
    title: Option<String>,
    folders: Option<bool>,
    multiple: Option<bool>,
    accept: Option<Vec<String>>,
    start: Option<String>,
) -> Result<Vec<String>, String> {
    let folders = folders.unwrap_or(false);
    let paths = pick(
        &webview,
        Pick {
            title: title.unwrap_or_default(),
            folders,
            multiple: multiple.unwrap_or(false),
            accept: accept.unwrap_or_default(),
            start,
        },
    )
    .await?;
    if !folders {
        picked()
            .entry(webview.label().to_owned())
            .or_default()
            .extend(paths.iter().cloned());
    }
    Ok(paths
        .into_iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect())
}

#[tauri::command]
pub async fn files_pick_read(
    webview: Webview,
    path: String,
) -> Result<tauri::ipc::Response, String> {
    person_window(&webview)?;
    let asked = PathBuf::from(&path);
    let allowed = picked()
        .get_mut(webview.label())
        .is_some_and(|paths| paths.remove(&asked));
    if !allowed {
        return Err("That file wasn't picked here.".to_owned());
    }
    let path = asked_path(&path)?;
    blocking(move || read_picked(&path))
        .await
        .map(tauri::ipc::Response::new)
}

#[tauri::command]
pub async fn files_read_bytes<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    path: String,
) -> Result<tauri::ipc::Response, String> {
    person_window(&webview)?;
    let path = asked_path(&path)?;
    blocking(move || read_picked(&path))
        .await
        .map(tauri::ipc::Response::new)
}

#[cfg(test)]
mod tests {
    use tauri::{test::MockRuntime, Manager};

    use super::*;

    fn scratch() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::Builder::new()
            .prefix("misty-pick-")
            .tempdir()
            .unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        (dir, root)
    }

    #[test]
    fn a_picked_file_is_read_whole_unless_it_is_too_large() {
        let (_dir, root) = scratch();
        std::fs::write(root.join("a.txt"), b"abc").unwrap();
        assert_eq!(read_picked(&root.join("a.txt")).unwrap(), b"abc");
        std::fs::File::create(root.join("huge.bin"))
            .unwrap()
            .set_len(MAX_PICKED + 1)
            .unwrap();
        assert!(read_picked(&root.join("huge.bin"))
            .unwrap_err()
            .ends_with("it's larger than 100 MB"));
        assert!(read_picked(&root.join("missing.bin")).is_err());
    }

    #[tokio::test]
    async fn only_a_profile_window_reads_a_picked_file() {
        let (_dir, root) = scratch();
        std::fs::write(root.join("a.txt"), b"abc").unwrap();
        let app = tauri::test::mock_app();
        for label in ["window-5", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        let person: tauri::Webview<MockRuntime> = app.get_webview("window-5").unwrap();
        let other: tauri::Webview<MockRuntime> = app.get_webview("settings").unwrap();
        let path = root.join("a.txt").display().to_string();
        assert!(files_read_bytes(person.clone(), path.clone()).await.is_ok());
        assert!(files_read_bytes(other, path).await.is_err());
        assert!(files_read_bytes(person, "relative.txt".into())
            .await
            .is_err());
    }
}
