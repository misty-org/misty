use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

pub const HOST_FOLDER: &str = "host";
pub const CLIENT_SOCKET: &str = "host.sock";
pub const API_SOCKET: &str = "host-api.sock";
pub const LOCK_FILE: &str = "host.lock";
pub const INFO_FILE: &str = "host.json";
pub const LOG_FILE: &str = "host.log";
pub const REMOTE_DIR: &str = "remote";
pub const RELEASE_CHANNEL: &str = "rel";

const MAX_SESSION_NAME_LEN: usize = 64;
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 100;

pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("session name cannot be empty".to_string());
    }
    if name.len() > MAX_SESSION_NAME_LEN {
        return Err(format!(
            "session name cannot be longer than {MAX_SESSION_NAME_LEN} bytes"
        ));
    }
    if name == "." || name == ".." {
        return Err("session name cannot be . or ..".to_string());
    }
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(
            "session name may only contain ASCII letters, numbers, '.', '_' and '-'".to_string(),
        );
    }
    Ok(())
}

pub fn session_name(origin: &str, account_id: &str) -> String {
    let digest = Sha256::digest(format!("{origin}\n{account_id}").as_bytes());
    let hex: String = digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("a-{hex}")
}

pub fn channel(release: bool, dev_kind: &str) -> String {
    if release {
        RELEASE_CHANNEL.to_owned()
    } else {
        format!("dev-{dev_kind}")
    }
}

pub fn default_misty_root() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()))
        .map(|home| PathBuf::from(home).join(".misty"))
}

/// Normalizes a `MISTY_DATA_ROOT` directory value into the `.misty` root folder:
/// if the path already ends with `.misty`, use it directly; otherwise append `.misty`.
pub fn misty_root_from_env_value(raw: &Path) -> PathBuf {
    if raw.file_name().is_some_and(|name| name == ".misty") {
        raw.to_path_buf()
    } else {
        raw.join(".misty")
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads Misty's own data_root.json pointer before any folder grant exists"
)]
fn read_data_root_pointer(default_root: &Path) -> Option<PathBuf> {
    let pointer = default_root.join("data_root.json");
    let raw = std::fs::read_to_string(&pointer).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let active = val["active_path"].as_str()?.trim();
    if active.is_empty() || active.contains('\0') || active.chars().any(char::is_control) {
        return None;
    }
    let candidate = PathBuf::from(active);
    if !candidate.is_absolute()
        || candidate
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    let canon = std::fs::canonicalize(&candidate).ok()?;
    if !canon.is_dir() {
        return None;
    }
    let default_canon =
        std::fs::canonicalize(default_root).unwrap_or_else(|_| default_root.to_path_buf());
    if canon == default_canon || canon.starts_with(&default_canon) {
        return None;
    }
    Some(canon)
}

pub fn misty_root() -> Option<PathBuf> {
    if let Some(env_root) = std::env::var_os("MISTY_DATA_ROOT") {
        let trimmed = env_root.to_string_lossy();
        let trimmed = trimmed.trim();
        if !trimmed.is_empty() {
            return Some(misty_root_from_env_value(Path::new(trimmed)));
        }
    }
    let default_root = default_misty_root()?;
    if let Some(active) = read_data_root_pointer(&default_root) {
        return Some(active);
    }
    Some(default_root)
}

pub fn host_root(misty_root: &Path, channel: &str) -> PathBuf {
    misty_root.join("shared").join(HOST_FOLDER).join(channel)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPaths {
    pub session: String,
    pub channel: String,
    pub dir: PathBuf,
    pub client_socket: PathBuf,
    pub api_socket: PathBuf,
    pub lock: PathBuf,
    pub info: PathBuf,
    pub log: PathBuf,
}

/// What a background program wrote about itself in its `host.json` when it started.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct RunningHost {
    pub pid: u32,
    pub version: String,
    pub protocol: u32,
    pub started_at_ms: u64,
}

impl SessionPaths {
    /// The background program that runs, or the last one when it ended without cleaning up.
    #[allow(
        clippy::disallowed_methods,
        reason = "the host's own file in its session folder, which no grant covers"
    )]
    pub fn running_host(&self) -> Option<RunningHost> {
        serde_json::from_slice(&std::fs::read(&self.info).ok()?).ok()
    }

    pub fn new(misty_root: &Path, channel: &str, session: &str) -> Result<Self, String> {
        validate_name(session)?;
        validate_name(channel).map_err(|error| error.replacen("session", "channel", 1))?;
        let dir = host_root(misty_root, channel).join(session);
        Ok(Self {
            session: session.to_owned(),
            channel: channel.to_owned(),
            client_socket: socket_path(&dir, channel, session, CLIENT_SOCKET),
            api_socket: socket_path(&dir, channel, session, API_SOCKET),
            lock: dir.join(LOCK_FILE),
            info: dir.join(INFO_FILE),
            log: dir.join(LOG_FILE),
            dir,
        })
    }

    pub fn locate(channel: &str, session: &str) -> Result<Self, String> {
        let root = misty_root().ok_or("no home folder to keep the host's files in")?;
        Self::new(&root, channel, session)
    }
}

#[cfg(unix)]
fn socket_path(dir: &Path, channel: &str, session: &str, file: &str) -> PathBuf {
    let path = dir.join(file);
    if path.as_os_str().len() <= MAX_SOCKET_PATH {
        return path;
    }
    let digest =
        Sha256::digest(format!("{}\n{channel}\n{session}\n{file}", dir.display()).as_bytes());
    let hex: String = digest[..4]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    private_temp_dir().join(format!("{SHORT_SOCKET_PREFIX}{hex}.sock"))
}

pub const SHORT_SOCKET_PREFIX: &str = "mh-";

#[cfg(target_os = "macos")]
fn private_temp_dir() -> PathBuf {
    let mut buffer = vec![0_u8; 1024];
    // SAFETY: confstr writes at most buffer.len() bytes, NUL included, into the live buffer.
    let needed = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    if needed > 0 && needed <= buffer.len() {
        buffer.truncate(needed - 1);
        use std::os::unix::ffi::OsStringExt;
        return PathBuf::from(std::ffi::OsString::from_vec(buffer));
    }
    std::env::temp_dir()
}

// The app and the host must agree on this folder, and a systemd service has fewer variables than
// a signed-in session, so it never depends on the environment.
#[cfg(all(unix, not(target_os = "macos")))]
#[allow(
    clippy::disallowed_methods,
    reason = "looks for this user's own runtime folder, which no grant covers"
)]
fn private_temp_dir() -> PathBuf {
    // SAFETY: geteuid has no preconditions.
    let own = unsafe { libc::geteuid() };
    let runtime = PathBuf::from(format!("/run/user/{own}"));
    if runtime.is_dir() {
        return runtime;
    }
    PathBuf::from(format!("/tmp/misty-{own}"))
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "this checks the host's own socket folder, which no grant covers"
)]
pub fn check_socket_folder(socket: &Path) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let parent = socket
        .parent()
        .ok_or_else(|| format!("{} has no folder", socket.display()))?;
    let metadata = std::fs::symlink_metadata(parent)
        .map_err(|error| format!("can't read {}: {error}", parent.display()))?;
    // SAFETY: geteuid has no preconditions.
    let own = unsafe { libc::geteuid() };
    if !metadata.is_dir() || metadata.uid() != own {
        return Err(format!(
            "{} isn't a folder of this user's",
            parent.display()
        ));
    }
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err(format!("{} is open to other users", parent.display()));
    }
    Ok(())
}

#[cfg(unix)]
pub fn check_socket_peer(fd: std::os::fd::RawFd) -> Result<(), String> {
    let uid = peer_uid(fd)
        .map_err(|error| format!("can't tell who listens on the host's socket: {error}"))?;
    // SAFETY: geteuid has no preconditions.
    if uid != unsafe { libc::geteuid() } {
        return Err("another user listens on the host's socket".into());
    }
    Ok(())
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn peer_uid(fd: std::os::fd::RawFd) -> std::io::Result<libc::uid_t> {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    // SAFETY: getpeereid only writes the two ids for the live descriptor.
    if unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(uid)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn peer_uid(fd: std::os::fd::RawFd) -> std::io::Result<libc::uid_t> {
    // SAFETY: an all-zero ucred is valid.
    let mut peer: libc::ucred = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt writes at most `length` bytes into the live struct.
    let failed = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut peer as *mut libc::ucred).cast(),
            &mut length,
        )
    };
    if failed != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(peer.uid)
}

#[cfg(not(unix))]
fn socket_path(dir: &Path, _channel: &str, _session: &str, file: &str) -> PathBuf {
    dir.join(file)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
mod tests {
    use super::*;

    #[test]
    fn session_names_are_stable_short_and_valid() {
        let name = session_name("https://misty.example", "acct-1");
        assert_eq!(name, session_name("https://misty.example", "acct-1"));
        assert_ne!(name, session_name("https://misty.example", "acct-2"));
        assert_ne!(name, session_name("https://other.example", "acct-1"));
        assert_eq!(name.len(), 18);
        assert!(name.starts_with("a-"));
        validate_name(&name).unwrap();
    }

    #[test]
    fn channels_keep_dev_and_release_apart() {
        assert_eq!(channel(true, "x"), "rel");
        assert_eq!(channel(false, "default"), "dev-default");
    }

    #[test]
    fn names_with_path_parts_are_refused() {
        assert!(validate_name("../a").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("..").is_err());
        assert!(validate_name("").is_err());
        assert!(validate_name(&"a".repeat(65)).is_err());
        assert!(SessionPaths::new(Path::new("/r"), "rel", "../x").is_err());
        assert!(SessionPaths::new(Path::new("/r"), "a/b", "x").is_err());
    }

    #[test]
    fn session_paths_sit_in_the_shared_host_folder() {
        let paths =
            SessionPaths::new(Path::new("/Users/me/.misty"), "rel", "a-0123456789abcdef").unwrap();
        assert_eq!(
            paths.dir,
            Path::new("/Users/me/.misty/shared/host/rel/a-0123456789abcdef")
        );
        assert_eq!(paths.client_socket, paths.dir.join("host.sock"));
        assert_eq!(paths.api_socket, paths.dir.join("host-api.sock"));
        assert_eq!(paths.lock, paths.dir.join("host.lock"));
    }

    #[cfg(unix)]
    #[test]
    fn long_homes_move_the_sockets_to_a_short_private_place() {
        let root = PathBuf::from(format!("/{}", "x".repeat(120)));
        let paths = SessionPaths::new(&root, "rel", "a-0123456789abcdef").unwrap();
        if cfg!(target_os = "macos") {
            assert!(!paths.client_socket.starts_with("/tmp"));
        }
        assert_ne!(paths.client_socket.parent(), Some(Path::new("/tmp")));
        assert!(paths.client_socket.as_os_str().len() <= MAX_SOCKET_PATH);
        assert_ne!(paths.client_socket, paths.api_socket);
        assert_ne!(
            paths.client_socket,
            SessionPaths::new(&root, "rel", "a-0123456789abcdee")
                .unwrap()
                .client_socket
        );
        assert!(paths.lock.starts_with(&root));
        let elsewhere = PathBuf::from(format!("/{}", "y".repeat(120)));
        assert_ne!(
            paths.client_socket,
            SessionPaths::new(&elsewhere, "rel", "a-0123456789abcdef")
                .unwrap()
                .client_socket
        );
        check_socket_folder(&paths.client_socket).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_socket_folder_others_may_open_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let open = temp.path().join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(check_socket_folder(&open.join("host.sock")).is_err());
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o700)).unwrap();
        check_socket_folder(&open.join("host.sock")).unwrap();
    }
}
