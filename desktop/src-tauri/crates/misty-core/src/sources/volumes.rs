// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What is mounted on this computer now, each volume with a fingerprint that stays the same while it
//! is the same filesystem: the filesystem's own UUID where the system gives it (macOS's volume
//! UUID, Linux's by-uuid links, a Windows volume's serial), otherwise a hash of where it comes from, its kind and its size.
//! Nothing is written onto a drive to recognize it. A volume is the computer's own (`primary`), one
//! plugged in (`external`), a network share (SMB, NFS, AFP, WebDAV, SSHFS) or a system one
//! (`virtual`), which Files leaves out.
use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeKind {
    Primary,
    External,
    Network,
    Virtual,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub fingerprint: String,
    pub name: String,
    pub mount: PathBuf,
    pub from: String,
    pub fs_type: String,
    pub kind: VolumeKind,
    pub total: u64,
    pub free: u64,
    pub read_only: bool,
}

const NETWORK_TYPES: &[&str] = &[
    "smbfs",
    "nfs",
    "nfs4",
    "afpfs",
    "webdav",
    "cifs",
    "smb3",
    "smb2",
    "fuse.sshfs",
    "sshfs",
    "davfs",
    "fuse.davfs2",
    "9p",
];

pub fn is_network_type(fs_type: &str) -> bool {
    NETWORK_TYPES
        .iter()
        .any(|known| fs_type.eq_ignore_ascii_case(known))
}

fn fingerprint(parts: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update(&[0]);
    }
    hasher.finalize().to_hex()[..32].to_owned()
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn name_from(mount: &Path, from: &str) -> String {
    mount
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            if from.is_empty() {
                mount.display().to_string()
            } else {
                from.to_owned()
            }
        })
}

/// The UUID of the volume mounted at `mount`, which stays with a drive whatever port it is in.
#[cfg(target_os = "macos")]
fn uuid(mount: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    #[repr(C, packed(4))]
    struct Answer {
        length: u32,
        uuid: [u8; 16],
    }
    let path = std::ffi::CString::new(mount.as_os_str().as_bytes()).ok()?;
    // SAFETY: attrlist is a plain C struct, for which all zeroes is an empty request.
    let mut wanted: libc::attrlist = unsafe { std::mem::zeroed() };
    wanted.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    wanted.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    let mut answer = Answer {
        length: 0,
        uuid: [0; 16],
    };
    // SAFETY: `path` ends in NUL, `wanted` is filled in, and `answer` is as long as is said.
    let failed = unsafe {
        libc::getattrlist(
            path.as_ptr(),
            (&raw mut wanted).cast(),
            (&raw mut answer).cast(),
            std::mem::size_of::<Answer>(),
            0,
        )
    } != 0;
    let (length, uuid) = (answer.length, answer.uuid);
    (!failed && length as usize == std::mem::size_of::<Answer>() && uuid != [0; 16])
        .then(|| uuid.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(target_os = "macos")]
pub fn list() -> Vec<Volume> {
    use std::ffi::CStr;
    let mut stats: *mut libc::statfs = std::ptr::null_mut();
    // SAFETY: getmntinfo fills `stats` with a buffer it owns and returns how many entries it holds.
    let count = unsafe { libc::getmntinfo(&mut stats, libc::MNT_NOWAIT) };
    if count <= 0 || stats.is_null() {
        return Vec::new();
    }
    // SAFETY: getmntinfo returned `count` valid entries starting at `stats`.
    let entries = unsafe { std::slice::from_raw_parts(stats, count as usize) };
    let text = |raw: &[libc::c_char]| {
        // SAFETY: the statfs name fields are NUL-terminated C strings inside their arrays.
        unsafe { CStr::from_ptr(raw.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    };
    let mut volumes = Vec::new();
    for entry in entries {
        let mount = PathBuf::from(text(&entry.f_mntonname));
        let from = text(&entry.f_mntfromname);
        let fs_type = text(&entry.f_fstypename);
        let flags = entry.f_flags as i64;
        let local = flags & libc::MNT_LOCAL as i64 != 0;
        let network = !local || is_network_type(&fs_type);
        let browsable = flags & libc::MNT_DONTBROWSE as i64 == 0;
        let kind = if mount == Path::new("/") {
            VolumeKind::Primary
        } else if network {
            VolumeKind::Network
        } else if mount.parent() == Some(Path::new("/Volumes")) && browsable {
            VolumeKind::External
        } else {
            VolumeKind::Virtual
        };
        let block = entry.f_bsize as u64;
        let total = entry.f_blocks * block;
        let free = entry.f_bavail * block;
        let fingerprint = if network {
            fingerprint(&["net", &from])
        } else {
            // Asked only of drives: a share that stopped answering would hold this up.
            match uuid(&mount) {
                Some(uuid) => fingerprint(&["uuid", &uuid]),
                None => fingerprint(&["vol", &fs_type, &from, &total.to_string()]),
            }
        };
        volumes.push(Volume {
            fingerprint,
            name: if mount == Path::new("/") {
                "Macintosh HD".to_owned()
            } else {
                name_from(&mount, &from)
            },
            mount,
            from,
            fs_type,
            kind,
            total,
            free,
            read_only: flags & libc::MNT_RDONLY as i64 != 0,
        });
    }
    volumes
}

#[cfg(target_os = "linux")]
fn uuids() -> std::collections::HashMap<PathBuf, String> {
    let mut found = std::collections::HashMap::new();
    let Ok(entries) = crate::files::fs::read_dir("/dev/disk/by-uuid") else {
        return found;
    };
    for entry in entries.flatten() {
        if let Ok(device) = crate::files::fs::canonicalize(entry.path()) {
            found.insert(device, entry.file_name().to_string_lossy().into_owned());
        }
    }
    found
}

#[cfg(target_os = "linux")]
pub fn list() -> Vec<Volume> {
    const SKIPPED: &[&str] = &[
        "proc",
        "sysfs",
        "tmpfs",
        "devtmpfs",
        "devpts",
        "cgroup",
        "cgroup2",
        "securityfs",
        "pstore",
        "bpf",
        "tracefs",
        "debugfs",
        "mqueue",
        "hugetlbfs",
        "configfs",
        "fusectl",
        "overlay",
        "squashfs",
        "autofs",
        "binfmt_misc",
        "nsfs",
        "ramfs",
        "efivarfs",
        "rpc_pipefs",
        "fuse.portal",
        "fuse.gvfsd-fuse",
    ];
    let Ok(mounts) = crate::files::fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let uuids = uuids();
    let user = std::env::var("USER").unwrap_or_default();
    let mut volumes = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let (Some(from), Some(mount), Some(fs_type)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if SKIPPED.contains(&fs_type) {
            continue;
        }
        let mount = PathBuf::from(mount.replace("\\040", " "));
        let network = is_network_type(fs_type);
        let options = fields.next().unwrap_or("");
        let kind = if mount == Path::new("/") {
            VolumeKind::Primary
        } else if network {
            VolumeKind::Network
        } else if mount.starts_with("/media")
            || mount.starts_with("/mnt")
            || (!user.is_empty() && mount.starts_with(Path::new("/run/media").join(&user)))
        {
            VolumeKind::External
        } else {
            VolumeKind::Virtual
        };
        let Ok(path) = std::ffi::CString::new(mount.to_string_lossy().as_bytes()) else {
            continue;
        };
        // SAFETY: `stat` is a plain C struct and `path` is a NUL-terminated string.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: statvfs writes into `stat` and reads `path`.
        let (total, free) = if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } == 0 {
            let block = stat.f_frsize as u64;
            (stat.f_blocks as u64 * block, stat.f_bavail as u64 * block)
        } else {
            (0, 0)
        };
        let device = crate::files::fs::canonicalize(from).ok();
        let fingerprint = match device.and_then(|device| uuids.get(&device).cloned()) {
            Some(uuid) => fingerprint(&["uuid", &uuid]),
            None if network => fingerprint(&["net", from]),
            None => fingerprint(&["vol", fs_type, from, &total.to_string()]),
        };
        volumes.push(Volume {
            fingerprint,
            name: if mount == Path::new("/") {
                "Computer".to_owned()
            } else {
                name_from(&mount, from)
            },
            mount,
            from: from.to_owned(),
            fs_type: fs_type.to_owned(),
            kind,
            total,
            free,
            read_only: options.split(',').any(|option| option == "ro"),
        });
    }
    volumes
}

#[cfg(windows)]
pub fn list() -> Vec<Volume> {
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    // SAFETY: GetLogicalDrives takes no arguments and returns a bitmask.
    let mask = unsafe { GetLogicalDrives() };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mut volumes = Vec::new();
    for letter in 0..26u32 {
        if mask & (1 << letter) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + letter as u8) as char);
        let root_wide = wide(&root);
        // SAFETY: root_wide is a NUL-terminated wide string.
        let drive_type = unsafe { GetDriveTypeW(root_wide.as_ptr()) };
        if !matches!(drive_type, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_REMOTE) {
            continue;
        }
        let mut label = [0u16; 261];
        let mut fs_name = [0u16; 261];
        let mut serial = 0u32;
        let mut flags = 0u32;
        // SAFETY: every buffer is valid for its stated length.
        let known = unsafe {
            GetVolumeInformationW(
                root_wide.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                &mut serial,
                std::ptr::null_mut(),
                &mut flags,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            )
        } != 0;
        let text = |buffer: &[u16]| {
            let end = buffer
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..end])
        };
        let mut free = 0u64;
        let mut total = 0u64;
        // SAFETY: the out pointers are valid u64s.
        unsafe {
            GetDiskFreeSpaceExW(
                root_wide.as_ptr(),
                &mut free,
                &mut total,
                std::ptr::null_mut(),
            );
        }
        let label = if known { text(&label) } else { String::new() };
        let fs_type = if known { text(&fs_name) } else { String::new() };
        let network = drive_type == DRIVE_REMOTE;
        let letters = root.trim_end_matches('\\').to_owned();
        let kind = if root.starts_with(&system) {
            VolumeKind::Primary
        } else if network {
            VolumeKind::Network
        } else {
            VolumeKind::External
        };
        volumes.push(Volume {
            fingerprint: if known && serial != 0 {
                fingerprint(&["serial", &format!("{serial:08x}")])
            } else {
                fingerprint(&["vol", &root, &total.to_string()])
            },
            name: if label.is_empty() {
                format!("Local Disk ({letters})")
            } else {
                format!("{label} ({letters})")
            },
            mount: PathBuf::from(&root),
            from: root,
            fs_type,
            kind,
            total,
            free,
            read_only: flags & 0x0008_0000 != 0,
        });
    }
    volumes
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn list() -> Vec<Volume> {
    Vec::new()
}

pub fn shown() -> Vec<Volume> {
    list()
        .into_iter()
        .filter(|volume| volume.kind != VolumeKind::Virtual)
        .collect()
}

pub fn volume_of(path: &Path) -> Option<Volume> {
    list()
        .into_iter()
        .filter(|volume| path.starts_with(&volume.mount))
        .max_by_key(|volume| volume.mount.components().count())
}

/// Whether a place on this computer is there now: its folder, on the volume it was added from. An
/// unplugged drive can leave an empty folder at its mount point, on the computer's own disk, which
/// must not be taken for the drive.
pub fn still_there(source: &crate::sources::Source) -> bool {
    let crate::sources::Origin::Local { path, volume } = &source.origin else {
        return false;
    };
    let same = volume
        .as_ref()
        .is_none_or(|wanted| volume_of(path).is_some_and(|volume| &volume.fingerprint == wanted));
    same && crate::files::disk::fs_files::metadata(path).is_ok_and(|meta| meta.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_filesystems_are_known_by_type() {
        assert!(is_network_type("smbfs"));
        assert!(is_network_type("NFS4"));
        assert!(is_network_type("fuse.sshfs"));
        assert!(!is_network_type("apfs"));
    }

    #[test]
    fn this_computer_has_its_own_volume() {
        let found = list();
        assert!(
            found
                .iter()
                .any(|volume| volume.kind == VolumeKind::Primary),
            "{found:?}"
        );
        let again = list();
        let primary = |all: &[Volume]| {
            all.iter()
                .find(|volume| volume.kind == VolumeKind::Primary)
                .map(|volume| volume.fingerprint.clone())
        };
        assert_eq!(primary(&found), primary(&again));
    }

    #[test]
    fn a_fingerprint_is_stable_and_short() {
        assert_eq!(fingerprint(&["a", "b"]), fingerprint(&["a", "b"]));
        assert_ne!(fingerprint(&["a", "b"]), fingerprint(&["ab", ""]));
        assert_eq!(fingerprint(&["a"]).len(), 32);
    }
}
