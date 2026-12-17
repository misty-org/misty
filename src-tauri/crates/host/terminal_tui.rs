// The actual Herdr client runs as a direct child of the PTY. Its server remembers
// a namespace per Misty owner and project, independent of the ephemeral client UUID.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "Only resolves the installed sibling and prepares the host's own private TUI storage"
)]

use protocol::{HostError, TuiOwner};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn namespace(owner: &TuiOwner, folder: &Path) -> Result<String, HostError> {
    // A hash is only a stable, short path component. Access is checked by the desktop.
    let key = serde_json::to_vec(&(owner, folder))
        .map_err(|_| HostError::Denied("Invalid terminal folder.".into()))?;
    let hash = Sha256::digest(key);
    Ok(hash[..16].iter().map(|b| format!("{b:02x}")).collect())
}

fn program_next_to(host: &Path) -> Result<PathBuf, HostError> {
    let missing = || {
        HostError::NotFound(
            "Misty's terminal interface is missing. Reinstall the desktop app.".into(),
        )
    };
    let name = if cfg!(windows) {
        "misty-tui.exe"
    } else {
        "misty-tui"
    };
    let program = host
        .parent()
        .filter(|dir| dir.is_absolute())
        .ok_or_else(missing)?
        .join(name);
    #[cfg(any(windows, test))]
    if !matches!(
        std::fs::symlink_metadata(host.with_file_name(protocol::login_item::TUI_UNAVAILABLE_FILE)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound
    ) {
        return Err(missing());
    }
    let metadata = std::fs::symlink_metadata(&program).map_err(|_| missing())?;
    // Tauri's build-time placeholder must never advertise a usable Herdr client.
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(missing());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(missing());
        }
    }
    Ok(program)
}

fn private_directory(path: &Path) -> Result<(), HostError> {
    let unavailable =
        || HostError::Failed("Misty couldn't open the private terminal folder.".into());
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    if let Err(error) = builder.create(path) {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(unavailable());
        }
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| unavailable())?;
    if !metadata.is_dir() || std::fs::canonicalize(path).map_err(|_| unavailable())? != path {
        return Err(unavailable());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid takes no pointers and only reads our effective user id.
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o077 != 0 {
            return Err(unavailable());
        }
    }
    Ok(())
}

#[cfg(unix)]
fn socket_directory(folder: &Path) -> Result<PathBuf, HostError> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    // The client adds "-client" to the API socket name. Keep long home paths
    // out of sockaddr_un while leaving every durable file in the same namespace.
    let dir = if folder.join("a-client.sock").as_os_str().len() > 100 {
        let tmp = std::fs::canonicalize("/tmp")
            .map_err(|_| HostError::Failed("No terminal socket directory.".into()))?;
        let hash = format!(
            "{:x}",
            Sha256::digest(folder.as_os_str().as_encoded_bytes())
        );
        let dir = tmp.join(format!("misty-tui-{}", &hash[..32]));
        private_directory(&dir)?;
        dir
    } else {
        folder.to_owned()
    };
    for name in ["a.sock", "a-client.sock"] {
        let path = dir.join(name);
        if path.as_os_str().len() > 100 {
            return Err(HostError::Failed(
                "The terminal socket path is too long.".into(),
            ));
        }
        match std::fs::symlink_metadata(path) {
            // SAFETY: geteuid takes no pointers and only reads our effective user id.
            Ok(m) if m.file_type().is_socket() && m.uid() == unsafe { libc::geteuid() } => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(HostError::Denied("The terminal socket is not safe.".into())),
        }
    }
    Ok(dir)
}

fn scratch_at(root: &Path, owner: &TuiOwner) -> Result<PathBuf, HostError> {
    let key = serde_json::to_vec(&(&owner.account, &owner.profile, &owner.space))
        .map_err(|_| HostError::Denied("Invalid terminal scope.".into()))?;
    let digest = format!("{:x}", Sha256::digest(key));
    let base = root.join("terminal-scratch");
    let directory = base.join(&digest[..32]);
    private_directory(&base)?;
    private_directory(&directory)?;
    Ok(directory)
}

pub(super) fn scratch(owner: &TuiOwner) -> Result<PathBuf, HostError> {
    let root = protocol::paths::misty_root()
        .filter(|path| path.is_absolute() && !path.is_symlink())
        .and_then(|path| path.canonicalize().ok())
        .ok_or_else(|| HostError::NotFound("Misty's storage is unavailable.".into()))?;
    scratch_at(&root, owner)
}

fn configure(
    root: &Path,
    namespace: &str,
    env: &mut Vec<(String, String)>,
) -> Result<PathBuf, HostError> {
    let base = root.join("tui");
    let folder = base.join(namespace);
    private_directory(&base)?;
    private_directory(&folder)?;
    #[cfg(unix)]
    let sockets = socket_directory(&folder)?;
    #[cfg(not(unix))]
    let sockets = folder.clone();
    // Keep the login shell for Herdr panes. Discard inherited endpoint overrides,
    // Misty host credentials, shell injection variables and unrelated secrets.
    env.retain(|(key, _)| {
        matches!(
            key.as_str(),
            "PATH"
                | "SHELL"
                | "LANG"
                | "LC_ALL"
                | "LC_CTYPE"
                | "USER"
                | "LOGNAME"
                | "HOME"
                | "TERM"
                | "COLORTERM"
                | "TERM_PROGRAM"
                | "TMPDIR"
        )
    });
    env.push(("HERDR_SESSION".into(), format!("misty-{namespace}")));
    // Named-session commands must resolve the same short desktop socket even
    // when Herdr replaces HERDR_SESSION or clears HERDR_SOCKET_PATH.
    env.push(("HERDR_MANAGED_SESSION".into(), format!("misty-{namespace}")));
    for (key, leaf, is_dir) in [
        ("HERDR_CONFIG_PATH", "config.toml", false),
        ("HERDR_SOCKET_PATH", "a.sock", false),
        ("XDG_CONFIG_HOME", "config", true),
        ("XDG_STATE_HOME", "state", true),
        ("XDG_CACHE_HOME", "cache", true),
        ("XDG_DATA_HOME", "data", true),
        ("XDG_RUNTIME_DIR", "run", true),
    ] {
        let path = if key == "HERDR_SOCKET_PATH" {
            sockets.join(leaf)
        } else {
            folder.join(leaf)
        };
        if is_dir {
            private_directory(&path)?;
        } else {
            match std::fs::symlink_metadata(&path) {
                Ok(m) if !m.is_symlink() && (key != "HERDR_CONFIG_PATH" || m.is_file()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(HostError::Denied("The terminal path is not safe.".into())),
            }
        }
        let value = path
            .to_str()
            .ok_or_else(|| HostError::Failed("Invalid TUI storage path.".into()))?;
        if key == "HERDR_SOCKET_PATH" {
            env.push(("HERDR_MANAGED_SOCKET_PATH".into(), value.to_owned()));
        }
        env.push((key.into(), value.to_owned()));
    }
    Ok(folder)
}

pub(super) fn program() -> Result<PathBuf, HostError> {
    let host = std::env::current_exe()
        .map_err(|_| HostError::NotFound("Misty's host was not found.".into()))?;
    program_next_to(&host)
}

// Reconstruct just this fixed capability after the normal environment
// filters, exclusively for the bundled local client. Never forward a value.
#[cfg(unix)]
pub(super) fn desktop_keyboard(
    id: &str,
    requested: &[(String, String)],
    env: &mut Vec<(String, String)>,
) {
    use protocol::{TUI_KEYBOARD_ENV, TUI_KEYBOARD_V1};
    let mut hints = requested
        .iter()
        .filter(|(key, _)| key == TUI_KEYBOARD_ENV)
        .map(|(_, value)| value.as_str());
    if protocol::valid_tui_id(id) && hints.next() == Some(TUI_KEYBOARD_V1) && hints.next().is_none()
    {
        env.push((TUI_KEYBOARD_ENV.into(), TUI_KEYBOARD_V1.into()));
    }
}

pub(super) fn prepare(
    owner: &TuiOwner,
    folder: &Path,
    env: &mut Vec<(String, String)>,
    writable: &mut Vec<PathBuf>,
) -> Result<PathBuf, HostError> {
    let program = program()?;
    let root = protocol::paths::misty_root()
        .and_then(|path| std::fs::canonicalize(path).ok())
        .ok_or_else(|| HostError::NotFound("Misty's storage is unavailable.".into()))?;
    let key = namespace(owner, folder)?;
    let storage = configure(&root, &key, env)?;
    #[cfg(unix)]
    if let Some((_, socket)) = env.iter().find(|(key, _)| key == "HERDR_SOCKET_PATH") {
        if let Some(dir) = Path::new(socket).parent().filter(|dir| *dir != storage) {
            writable.push(dir.to_path_buf());
        }
    }
    writable.push(storage);
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn desktop_keyboard_is_a_single_known_local_tui_capability_only() {
        use protocol::{TUI_KEYBOARD_ENV, TUI_KEYBOARD_V1};
        let local = "tui-fef09c57-afdc-4dd1-b7eb-f24901d85902";
        let hint = (TUI_KEYBOARD_ENV.to_owned(), TUI_KEYBOARD_V1.to_owned());
        let given = vec![hint.clone()];
        let mut env = super::super::terminal_env(&given, Path::new("/fixture"));
        // An ordinary shell, including scratch, never inherits this.
        assert!(!env.iter().any(|(name, _)| name == TUI_KEYBOARD_ENV));
        for id in [
            "mode-terminal-scratch-fef09c57-afdc-4dd1-b7eb-f24901d85902",
            "paired-tui-fef09c57-afdc-4dd1-b7eb-f24901d85902",
            "tui-malformed",
        ] {
            desktop_keyboard(id, &given, &mut env);
        }
        desktop_keyboard(local, &[], &mut env);
        desktop_keyboard(local, &[hint.clone(), hint.clone()], &mut env);
        desktop_keyboard(
            local,
            &[(TUI_KEYBOARD_ENV.into(), "kitty-v1\x1b[c".into())],
            &mut env,
        );
        assert!(!env.iter().any(|(name, _)| name == TUI_KEYBOARD_ENV));
        desktop_keyboard(local, &given, &mut env);
        assert_eq!(env.last(), Some(&hint));
    }

    fn owner() -> TuiOwner {
        TuiOwner {
            account: "account".into(),
            profile: "profile".into(),
            window_id: "window".into(),
            space: Some("space".into()),
        }
    }

    #[test]
    fn session_identity_is_stable_and_distinguishes_the_owner_project_and_personal_space() {
        let key = |owner: &TuiOwner, project: &str| namespace(owner, Path::new(project)).unwrap();
        let original = key(&owner(), "/work");
        assert_eq!(original, key(&owner(), "/work"));
        assert_ne!(original, key(&owner(), "/other"));
        for different in [
            TuiOwner {
                account: "other".into(),
                ..owner()
            },
            TuiOwner {
                profile: "other".into(),
                ..owner()
            },
            TuiOwner {
                window_id: "other".into(),
                ..owner()
            },
            TuiOwner {
                space: None,
                ..owner()
            },
            TuiOwner {
                space: Some("other".into()),
                ..owner()
            },
        ] {
            assert_ne!(original, key(&different, "/work"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn scratch_is_scoped_to_account_profile_and_space_and_rejects_symlink_roots() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let project = scratch_at(&root, &owner()).unwrap();
        assert_eq!(
            project,
            scratch_at(
                &root,
                &TuiOwner {
                    window_id: "other".into(),
                    ..owner()
                }
            )
            .unwrap()
        );
        for different in [
            TuiOwner {
                account: "other".into(),
                ..owner()
            },
            TuiOwner {
                profile: "other".into(),
                ..owner()
            },
            TuiOwner {
                space: None,
                ..owner()
            },
            TuiOwner {
                space: Some("other".into()),
                ..owner()
            },
        ] {
            assert_ne!(project, scratch_at(&root, &different).unwrap());
        }
        std::fs::remove_dir(&project).unwrap();
        symlink(&root, &project).unwrap();
        assert!(scratch_at(&root, &owner()).is_err());
        let nested = root.join("other");
        std::fs::create_dir(&nested).unwrap();
        symlink(&root, nested.join("terminal-scratch")).unwrap();
        assert!(scratch_at(&nested, &owner()).is_err());
    }

    #[test]
    fn an_empty_bundle_placeholder_is_not_a_terminal() {
        let tmp = tempfile::tempdir().unwrap();
        let host = tmp.path().join("misty-agents");
        let bin = tmp
            .path()
            .join(format!("misty-tui{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&bin, []).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert!(program_next_to(&host).is_err());
        std::fs::write(&bin, b"tui").unwrap();
        assert_eq!(program_next_to(&host).unwrap(), bin);
        let marker = host.with_file_name(protocol::login_item::TUI_UNAVAILABLE_FILE);
        std::fs::write(&marker, []).unwrap();
        assert!(program_next_to(&host).is_err());
        std::fs::remove_file(marker).unwrap();
        assert_eq!(program_next_to(&host).unwrap(), bin);
    }

    #[cfg(unix)]
    #[test]
    fn the_installed_sibling_must_be_executable_and_cannot_be_a_symlink() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        let host = tmp.path().join("misty-agents");
        let bin = tmp.path().join("misty-tui");
        assert!(program_next_to(&host).is_err());
        symlink("/bin/sh", &bin).unwrap();
        assert!(program_next_to(&host).is_err());
        std::fs::remove_file(&bin).unwrap();
        std::fs::write(&bin, b"test").unwrap();
        assert!(program_next_to(&host).is_err());
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(program_next_to(&host).unwrap(), bin);
    }

    #[cfg(unix)]
    #[test]
    fn private_directories_and_environment_do_not_inherit_other_servers_or_tokens() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir_in("/tmp").unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mut env = vec![
            ("HERDR_SOCKET_PATH".into(), "/other".into()),
            ("HERDR_MANAGED_SOCKET_PATH".into(), "/other".into()),
            ("HERDR_MANAGED_SESSION".into(), "/other".into()),
            ("MISTY_TOKEN".into(), "private".into()),
            ("LD_PRELOAD".into(), "other".into()),
            ("SHELL".into(), "/bin/zsh".into()),
        ];
        let ns = namespace(&owner(), Path::new("/work")).unwrap();
        let dir = configure(&root, &ns, &mut env).unwrap();
        assert!(env.contains(&("HERDR_SESSION".into(), format!("misty-{ns}"))));
        assert!(env.contains(&("HERDR_MANAGED_SESSION".into(), format!("misty-{ns}"))));
        assert!(env.contains(&("SHELL".into(), "/bin/zsh".into())));
        assert!(env.iter().all(|(key, value)| !key.starts_with("MISTY")
            && !key.starts_with("LD_")
            && value != "/other"));
        assert!(env
            .iter()
            .filter(|(key, _)| key.ends_with("PATH") || key.starts_with("XDG_"))
            .all(|(_, v)| Path::new(v).starts_with(&dir)));
        assert_eq!(configure(&root, &ns, &mut env).unwrap(), dir);
        for leaf in ["a.sock", "a-client.sock", "config.toml"] {
            symlink("/tmp", dir.join(leaf)).unwrap();
            assert!(configure(&root, &ns, &mut env).is_err());
            std::fs::remove_file(dir.join(leaf)).unwrap();
        }
        std::fs::write(dir.join("a-client.sock"), "not a socket").unwrap();
        assert!(configure(&root, &ns, &mut env).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn long_homes_use_private_short_reconnectable_sockets_and_keep_state_at_home() {
        use std::os::unix::{fs::MetadataExt, net::UnixListener};
        let tmp = tempfile::tempdir_in("/tmp").unwrap();
        let root = tmp.path().canonicalize().unwrap().join("x".repeat(100));
        std::fs::create_dir(&root).unwrap();
        let ns = namespace(&owner(), Path::new("/work")).unwrap();
        let mut env = vec![];
        let dir = configure(&root, &ns, &mut env).unwrap();
        assert!(dir.starts_with(&root));
        let sockets = socket_directory(&dir).unwrap();
        assert!(!sockets.starts_with(&dir));
        assert_eq!(std::fs::metadata(&sockets).unwrap().mode() & 0o777, 0o700);
        for (name, path) in &env {
            if name == "HERDR_SOCKET_PATH" || name == "HERDR_MANAGED_SOCKET_PATH" {
                assert_eq!(Path::new(path), sockets.join("a.sock"));
            } else if name.starts_with("XDG_") || name == "HERDR_CONFIG_PATH" {
                assert!(Path::new(path).starts_with(&dir));
            }
        }
        let endpoint = sockets.join("a-client.sock");
        let listener = UnixListener::bind(&endpoint).unwrap();
        assert_eq!(configure(&root, &ns, &mut env).unwrap(), dir);
        assert_eq!(socket_directory(&dir).unwrap(), sockets);
        drop(listener);
        std::fs::remove_file(endpoint).unwrap();
        std::fs::remove_dir(sockets).unwrap();
    }
}

#[cfg(all(test, unix))]
include!("terminal_tui_test.rs");

#[cfg(all(test, unix))]
include!("terminal_scratch_test.rs");
