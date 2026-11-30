use std::path::{Path, PathBuf};

use serde::Serialize;

use super::entry::FileEntry;
use super::{blocking, person_window};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    pub name: String,
    pub path: String,
    pub removable: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Places {
    pub home: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desktop: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub documents: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub downloads: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applications: Option<String>,
    pub drives: Vec<Drive>,
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct FreeSpace {
    #[ts(type = "number")]
    pub free: u64,
    #[ts(type = "number")]
    pub total: u64,
}

fn text(path: PathBuf) -> String {
    path.display().to_string()
}

fn listed_mount(mount: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        mount.parent() == Some(Path::new("/Volumes"))
    }
    #[cfg(windows)]
    {
        mount.parent().is_none()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let user = std::env::var("USER").unwrap_or_default();
        mount.starts_with("/media")
            || (!user.is_empty() && mount.starts_with(Path::new("/run/media").join(user)))
    }
}

fn drive_name(mount: &Path, label: &str) -> String {
    #[cfg(windows)]
    {
        let letter = mount.display().to_string();
        let letter = letter.trim_end_matches('\\');
        if label.is_empty() {
            format!("Local Disk ({letter})")
        } else {
            format!("{label} ({letter})")
        }
    }
    #[cfg(not(windows))]
    {
        mount
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| label.to_owned())
    }
}

fn drives() -> Vec<Drive> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let mut drives: Vec<Drive> = disks
        .list()
        .iter()
        .filter(|disk| listed_mount(disk.mount_point()))
        .map(|disk| Drive {
            name: drive_name(disk.mount_point(), &disk.name().to_string_lossy()),
            path: disk.mount_point().display().to_string(),
            removable: disk.is_removable(),
        })
        .collect();
    drives.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    drives.dedup_by(|a, b| a.path == b.path);
    drives
}

#[tauri::command]
pub async fn files_places(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<Places, String> {
    person_window(&webview)?;
    blocking(move || {
        super::trash::attach(&app);
        let home = dirs::home_dir().ok_or("This computer has no home folder for you.")?;
        let applications = cfg!(target_os = "macos").then(|| "/Applications".to_owned());
        Ok(Places {
            home: text(home),
            desktop: dirs::desktop_dir().map(text),
            documents: dirs::document_dir().map(text),
            downloads: dirs::download_dir().map(text),
            applications,
            drives: drives(),
        })
    })
    .await
}

#[cfg(unix)]
pub(crate) fn free_space(path: &Path) -> std::io::Result<FreeSpace> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let name = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("The path holds a NUL byte."))?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `name` is NUL-terminated and outlives the call; `stat` is written on success.
    if unsafe { libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: statvfs returned 0, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    #[allow(clippy::useless_conversion)]
    let block = u64::from(stat.f_frsize);
    #[allow(clippy::useless_conversion)]
    let (free, total) = (u64::from(stat.f_bavail), u64::from(stat.f_blocks));
    Ok(FreeSpace {
        free: free.saturating_mul(block),
        total: total.saturating_mul(block),
    })
}

#[cfg(windows)]
pub(crate) fn free_space(path: &Path) -> std::io::Result<FreeSpace> {
    let text = path.display().to_string().to_lowercase();
    let text = text.trim_start_matches(r"\\?\");
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|disk| text.starts_with(&disk.mount_point().display().to_string().to_lowercase()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| FreeSpace {
            free: disk.available_space(),
            total: disk.total_space(),
        })
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
}

const COLLECTION_MOST: usize = 2000;

fn is_video(name: &str) -> bool {
    matches!(
        name.rsplit_once('.')
            .map(|(_, ext)| ext.to_lowercase())
            .as_deref(),
        Some("mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi")
    )
}

fn is_screenshot(name: &str) -> bool {
    let lower = name.to_lowercase();
    (lower.starts_with("screenshot")
        || lower.starts_with("screen shot")
        || lower.starts_with("screen recording"))
        && matches!(
            lower.rsplit_once('.').map(|(_, ext)| ext),
            Some("png" | "jpg" | "jpeg" | "heic" | "mov" | "mp4")
        )
}

fn gathered(folders: Vec<PathBuf>, keep: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        let _ = file_access::disk::walk::walk(
            &folder,
            file_access::Access::Read,
            file_access::disk::walk::WalkFor::Person,
            &mut |step| {
                if step.depth > 3 || found.len() >= COLLECTION_MOST {
                    return Ok(file_access::disk::WalkFlow::SkipDir);
                }
                let name = step.item.name.to_string_lossy();
                if name.starts_with('.') {
                    return Ok(if step.item.kind == file_access::disk::ItemKind::Dir {
                        file_access::disk::WalkFlow::SkipDir
                    } else {
                        file_access::disk::WalkFlow::Continue
                    });
                }
                if step.item.kind == file_access::disk::ItemKind::File && keep(&name) {
                    found.push(folder.join(step.relative));
                }
                Ok(file_access::disk::WalkFlow::Continue)
            },
        );
    }
    found
}

pub(crate) fn collection(kind: &str) -> Result<Vec<FileEntry>, String> {
    let paths: Vec<PathBuf> = if cfg!(target_os = "macos") {
        let query = match kind {
            "screenshots" => "kMDItemIsScreenCapture == 1",
            "videos" => "kMDItemContentTypeTree == \"public.movie\"",
            _ => return Err("Misty has no such list.".into()),
        };
        tauri::async_runtime::block_on(super::tags::spotlight(
            query.to_owned(),
            std::time::Duration::from_secs(5),
        ))
    } else {
        let mut folders = Vec::new();
        match kind {
            "screenshots" => {
                folders.extend(dirs::picture_dir().map(|dir| dir.join("Screenshots")));
                folders.extend(dirs::video_dir().map(|dir| dir.join("Captures")));
                folders.extend(dirs::desktop_dir());
                gathered(folders, &is_screenshot)
            }
            "videos" => {
                folders.extend(dirs::video_dir());
                folders.extend(dirs::desktop_dir());
                folders.extend(dirs::download_dir());
                gathered(folders, &is_video)
            }
            _ => return Err("Misty has no such list.".into()),
        }
    };
    let mut entries: Vec<FileEntry> = paths
        .iter()
        .filter(|path| file_access::disk::check_disk(path, file_access::Access::Read).is_ok())
        .filter_map(|path| super::entry::entry_for(path).ok())
        .take(COLLECTION_MOST)
        .collect();
    entries.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    Ok(entries)
}

#[tauri::command]
pub async fn files_eject(webview: tauri::Webview, path: String) -> Result<(), String> {
    person_window(&webview)?;
    let path = super::asked_path(&path)?;
    blocking(move || {
        #[cfg(windows)]
        return eject_windows(&path);
        #[cfg(not(any(windows, target_os = "macos")))]
        return Err("Eject it from the system's own menu for now.".into());
        #[cfg(target_os = "macos")]
        eject_macos(&path)
    })
    .await
}

#[cfg(target_os = "macos")]
fn eject_macos(path: &Path) -> Result<(), String> {
    {
        let shown = path.display().to_string();
        let ejected = std::process::Command::new("/usr/sbin/diskutil")
            .arg("eject")
            .arg(&shown)
            .output()
            .map_err(|error| error.to_string())?;
        if ejected.status.success() {
            return Ok(());
        }
        let unmounted = std::process::Command::new("/usr/sbin/diskutil")
            .arg("unmount")
            .arg(&shown)
            .output()
            .map_err(|error| error.to_string())?;
        if unmounted.status.success() {
            return Ok(());
        }
        Err(format!(
            "{} couldn't be ejected. Something may still be using it.",
            super::display_name(path)
        ))
    }
}

#[cfg(windows)]
fn eject_windows(path: &Path) -> Result<(), String> {
    let text = path.display().to_string();
    let letter = text
        .chars()
        .next()
        .filter(|letter| letter.is_ascii_alphabetic() && text.get(1..2) == Some(":"))
        .ok_or("Only a drive with a letter can be ejected.")?
        .to_ascii_uppercase();
    let root = std::env::var("SystemRoot")
        .ok()
        .filter(|root| !root.trim().is_empty())
        .unwrap_or_else(|| "C:\\Windows".to_string());
    let shell = std::path::PathBuf::from(root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    let script = format!(
        "$d=(New-Object -ComObject Shell.Application).Namespace(17).ParseName('{letter}:'); if ($d) {{ $d.InvokeVerb('Eject'); Start-Sleep -Milliseconds 1500; if (Test-Path '{letter}:\\') {{ exit 2 }} }} else {{ exit 1 }}"
    );
    let mut command = std::process::Command::new(shell);
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    crate::engine_config::support::hide_console(&mut command);
    let ran = command.output().map_err(|error| error.to_string())?;
    if ran.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} couldn't be ejected. Something may still be using it.",
            super::display_name(path)
        ))
    }
}

#[derive(Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Speed {
    pub write_mbps: f64,
    pub read_mbps: f64,
}

const SPEED_BYTES: u64 = 256 * 1024 * 1024;
const SPEED_CHUNK: usize = 8 * 1024 * 1024;

pub(crate) fn speed_test(path: &Path, op: &mut super::progress::Op) -> Result<Speed, String> {
    use std::io::{Read, Write};
    let stop = op.stop();
    let dir = file_access::disk::CheckedDir::open(path, file_access::Access::Write)
        .map_err(|error| super::failed(path, error))?;
    let name = std::ffi::OsString::from(format!(".misty-speed-{}", uuid::Uuid::new_v4().simple()));
    let chunk: Vec<u8> = (0..SPEED_CHUNK).map(|index| (index % 251) as u8).collect();
    let measured = (|| -> std::io::Result<Speed> {
        let started = std::time::Instant::now();
        let mut file = dir.create_file(&name)?;
        let mut written = 0u64;
        while written < SPEED_BYTES {
            if stop.stopped() {
                return Err(std::io::Error::other("The speed test was stopped."));
            }
            file.write_all(&chunk)?;
            written += chunk.len() as u64;
        }
        file.sync_all()?;
        let wrote = started.elapsed().as_secs_f64().max(0.001);
        drop(file);
        let mut file = dir.open_file(&name)?;
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            // SAFETY: the file is open; F_NOCACHE takes an int flag.
            unsafe { libc::fcntl(file.as_raw_fd(), libc::F_NOCACHE, 1) };
        }
        let started = std::time::Instant::now();
        let mut buffer = vec![0u8; SPEED_CHUNK];
        let mut read = 0u64;
        loop {
            if stop.stopped() {
                return Err(std::io::Error::other("The speed test was stopped."));
            }
            let got = file.read(&mut buffer)?;
            if got == 0 {
                break;
            }
            read += got as u64;
        }
        let took = started.elapsed().as_secs_f64().max(0.001);
        let megabytes = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
        Ok(Speed {
            write_mbps: megabytes(written) / wrote,
            read_mbps: megabytes(read) / took,
        })
    })();
    let _ = dir.remove_file(&name);
    measured.map_err(|error| super::failed(path, error))
}
