// Desktop storage for the T3 workflow definition editor. Only ever handle text
// in the owning window's private directory. Saving a module does not load it.
use crate::{agents::run_control::windows::account_of_window, browser::app_windows};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager, Runtime, Webview};
use tauri_plugin_opener::OpenerExt;

const LIMIT: u64 = 512 * 1024;
const MAX_FILES: usize = 512;
const IO_ERROR: &str = "Could not access local workflow definitions.";
const CONFLICT: &str = "This workflow file has changed. Refresh it before saving.";
const WRONG_OWNER: &str = "Reopen Workflows in the original Space.";
static FILES: Mutex<()> = Mutex::new(());

#[derive(Clone, PartialEq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Owner {
    account: String,
    profile: String,
    space_id: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Request {
    List,
    Read {
        name: String,
    },
    Save {
        name: String,
        source: String,
        expected: Option<String>,
    },
    Delete {
        name: String,
        expected: String,
    },
    Reveal,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Definition {
    source: String,
    revision: String,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum Response {
    Names(Vec<String>),
    File(Option<Definition>),
}

fn owner(label: &str) -> Result<Owner, String> {
    let state = app_windows::window_state(label)
        .filter(|_| app_windows::is_person_window(label))
        .ok_or(WRONG_OWNER)?;
    let account = account_of_window(label)
        .filter(|s| !s.is_empty())
        .ok_or(WRONG_OWNER)?;
    let space_id = state.space.filter(|s| !s.is_empty()).ok_or(WRONG_OWNER)?;
    Ok(Owner {
        account,
        profile: state.profile,
        space_id,
    })
}

// Matches T3's single module names, with no device names or drive syntax.
fn valid_name(name: &str) -> bool {
    let Some((base, "ts" | "mts" | "js" | "mjs")) = name.rsplit_once('.') else {
        return false;
    };
    if base.is_empty()
        || name.len() > 128
        || base.starts_with(['.', '-'])
        || !base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return false;
    }
    let stem = base
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "NUL" | "CON" | "AUX" | "PRN")
        && !(stem.len() == 4
            && stem.ends_with(|c: char| c.is_ascii_digit())
            && (stem.starts_with("COM") || stem.starts_with("LPT")))
}

fn folder(root: &Path, scope: &Owner) -> Result<PathBuf, String> {
    let key = blake3::hash(&serde_json::to_vec(scope).map_err(|_| IO_ERROR)?);
    fs::create_dir_all(root).map_err(|_| IO_ERROR)?;
    let mut path = root.canonicalize().map_err(|_| IO_ERROR)?;
    for part in ["workflows", key.to_hex().as_str()] {
        path.push(part);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        if let Err(e) = builder.create(&path) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(IO_ERROR.into());
            }
        }
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir())
            || path.canonicalize().map_err(|_| IO_ERROR)? != path
        {
            return Err(IO_ERROR.into());
        }
    }
    Ok(path)
}

fn checked_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err("Use a single .ts, .mts, .js or .mjs file name.".into());
    }
    Ok(dir.join(name))
}

fn load(path: &Path) -> Result<Option<Definition>, String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= LIMIT => {}
        _ => return Err(IO_ERROR.into()),
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path).map_err(|_| IO_ERROR)?;
    let meta = file.metadata().map_err(|_| IO_ERROR)?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err(IO_ERROR.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(IO_ERROR.into());
        }
    }
    let mut source = String::new();
    file.take(LIMIT + 1)
        .read_to_string(&mut source)
        .map_err(|_| IO_ERROR)?;
    if source.len() as u64 > LIMIT || source.contains('\0') {
        return Err(IO_ERROR.into());
    }
    Ok(Some(definition(source)))
}

fn definition(source: String) -> Definition {
    let revision = blake3::hash(source.as_bytes()).to_hex().to_string();
    Definition { source, revision }
}

fn list(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for entry in fs::read_dir(dir).map_err(|_| IO_ERROR)? {
        let file = entry.map_err(|_| IO_ERROR)?;
        let Some(name) = file.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if valid_name(&name) && file.file_type().is_ok_and(|t| t.is_file()) {
            names.push(name);
            if names.len() > MAX_FILES {
                return Err("Too many workflow files in this Space.".into());
            }
        }
    }
    names.sort();
    Ok(names)
}

fn check_revision(path: &Path, expected: Option<&str>) -> Result<(), String> {
    let current = load(path)?;
    if current.as_ref().map(|v| v.revision.as_str()) != expected {
        return Err(CONFLICT.into());
    }
    Ok(())
}

fn operate(
    dir: &Path,
    request: Request,
    check: &impl Fn() -> Result<(), String>,
) -> Result<Response, String> {
    match request {
        Request::List => Ok(Response::Names(list(dir)?)),
        Request::Read { name } => Ok(Response::File(load(&checked_path(dir, &name)?)?)),
        Request::Save {
            name,
            source,
            expected,
        } => {
            let path = checked_path(dir, &name)?;
            if source.len() as u64 > LIMIT || source.contains('\0') || source.trim().is_empty() {
                return Err("Enter a text workflow of at most 512 KiB.".into());
            }
            if expected.is_none() && list(dir)?.len() >= MAX_FILES {
                return Err("Too many workflow files in this Space.".into());
            }
            let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| IO_ERROR)?;
            file.write_all(source.as_bytes())
                .and_then(|_| file.as_file().sync_all())
                .map_err(|_| IO_ERROR)?;
            check_revision(&path, expected.as_deref())?;
            check()?;
            if expected.is_none() {
                file.persist_noclobber(path).map_err(|_| CONFLICT)?;
            } else {
                file.persist(path).map_err(|_| IO_ERROR)?;
            }
            Ok(Response::File(Some(definition(source))))
        }
        Request::Delete { name, expected } => {
            let path = checked_path(dir, &name)?;
            check_revision(&path, Some(&expected))?;
            check()?;
            fs::remove_file(path).map_err(|_| IO_ERROR)?;
            Ok(Response::File(None))
        }
        Request::Reveal => Err(IO_ERROR.into()),
    }
}

#[tauri::command]
pub(crate) async fn agent_workflow_files<R: Runtime>(
    app: AppHandle<R>,
    webview: Webview<R>,
    scope: Owner,
    request: Request,
) -> Result<Response, String> {
    let label = webview.label().to_owned();
    if owner(&label)? != scope {
        return Err(WRONG_OWNER.into());
    }
    let root = app.path().app_data_dir().map_err(|_| IO_ERROR)?;
    let response = tokio::task::spawn_blocking(move || {
        let _guard = FILES.lock().map_err(|_| IO_ERROR)?;
        let check = || {
            if owner(&label)? == scope {
                Ok(())
            } else {
                Err(WRONG_OWNER.to_string())
            }
        };
        check()?;
        let dir = folder(&root, &scope)?;
        let result = if matches!(request, Request::Reveal) {
            check()?;
            app.opener().reveal_item_in_dir(dir).map_err(|_| IO_ERROR)?;
            Response::File(None)
        } else {
            operate(&dir, request, &check)?
        };
        check()?;
        Ok::<_, String>(result)
    })
    .await
    .map_err(|_| IO_ERROR)??;
    Ok(response)
}

#[cfg(test)]
#[path = "workflow_files_tests.rs"]
mod tests;
