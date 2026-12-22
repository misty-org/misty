// Two real user shells with no project. The subprocess owns a disposable
// home and needs neither a desktop session nor the terminal executable.
#[test]
#[ignore = "needs a local PTY"]
fn scratch_shells_keep_their_space_across_a_viewer_handoff() {
    use super::{Clients, OpenRequest, Terminals};
    use std::process::Command;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let Some(home) = std::env::var_os("MISTY_SCRATCH_TEST_HOME") else {
        let temp = tempfile::Builder::new()
            .prefix("mst-")
            .tempdir_in("/tmp")
            .unwrap();
        let home = temp.path().canonicalize().unwrap();
        std::fs::create_dir(home.join(".misty")).unwrap();
        let result = Command::new(std::env::current_exe().unwrap())
            .env_clear()
            .env("MISTY_SCRATCH_TEST_HOME", &home)
            .env("HOME", &home)
            .env("TMPDIR", &home)
            .env("MISTY_DATA_ROOT", &home)
            .env("SHELL", "/bin/sh")
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&home)
            .args([
                "--ignored",
                "--exact",
                "terminals::scratch::scratch_shells_keep_their_space_across_a_viewer_handoff",
            ])
            .status()
            .unwrap();
        assert!(result.success());
        return;
    };
    let home = PathBuf::from(home);
    assert_eq!(std::env::current_dir().unwrap(), home);
    assert_eq!(std::env::var_os("HOME").unwrap(), home);
    assert!(home
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("mst-"));

    struct Shells(Arc<Terminals>);
    impl Drop for Shells {
        fn drop(&mut self) {
            self.0.close_all();
        }
    }
    let shells = Shells(Terminals::new(Arc::new(Clients::default())));
    let terminals = &shells.0;
    let wait = |file: &Path| {
        let timeout = Instant::now() + Duration::from_secs(5);
        loop {
            if let Ok(data) = std::fs::read_to_string(file) {
                if data.ends_with('\n') {
                    return data;
                }
            }
            assert!(Instant::now() < timeout, "no completed marker at {file:?}");
            std::thread::sleep(Duration::from_millis(30));
        }
    };
    let open = |id: &str, space: &str| {
        let owner = ScratchOwner {
            account: "scratch-local".into(),
            profile: "test-profile".into(),
            window_id: "test-window".into(),
            space: Some(space.into()),
        };
        let folder = folder(&owner).unwrap();
        assert!(folder.starts_with(home.join(".misty/terminal-scratch")));
        let request = || OpenRequest {
            id: id.into(),
            account: None,
            window: "window-test".into(),
            folder: PathBuf::new(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: vec![
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ],
            cols: 95,
            rows: 25,
        };
        let mut with_grant = request();
        with_grant.engine_folders.push(home.clone());
        assert!(terminals.open_scratch(7, with_grant, owner.clone()).is_err());
        assert!(terminals.open(7, request()).is_err());
        let opened = terminals.open_scratch(7, request(), owner).unwrap();
        assert!(opened.created && opened.running && opened.folder.as_os_str().is_empty());
        assert!(opened.cwd.is_none() && terminals.list().is_empty());
        terminals.attach(7, id, None).unwrap();
        let input = format!("v={space}; test \"$PWD\" = \"$HOME\" && test \"$TMPDIR\" = \"$PWD\" && printf '%s:%s\\n' \"$$\" \"$v\" > state\r");
        terminals.write(id, input.into_bytes()).unwrap();
        let proof = wait(&folder.join("state"));
        assert!(proof.ends_with(&format!(":{space}\n")));
        (folder, proof)
    };
    let first = "mode-terminal-scratch-28a8768a-171e-425a-8990-85f600e2b043";
    let second = "mode-terminal-scratch-f0279729-4c86-4d72-a72d-2e0f9701a652";
    let (alpha, proof) = open(first, "alpha");
    terminals.detach(7, first);
    let (beta, _) = open(second, "beta");
    assert_ne!(alpha, beta);
    #[cfg(target_os = "macos")]
    {
        let other = alpha.file_name().unwrap().to_str().unwrap();
        let probe = format!(
            "if ! cat ../{other}/state && ! touch ../{other}/leak; then echo safe > checked; fi\r"
        );
        terminals.write(second, probe.into_bytes()).unwrap();
        assert_eq!(wait(&beta.join("checked")), "safe\n");
        assert!(!alpha.join("leak").exists());
    }
    terminals.client_gone(7);
    assert!(!terminals.subscribed(7, first) && !terminals.subscribed(7, second));
    let reattached = terminals.attach(8, first, None).unwrap();
    assert!(!reattached.created && reattached.running && !terminals.subscribed(8, second));
    terminals.resize(first, 110, 34).unwrap();
    terminals
        .write(
            first,
            b"printf '%s:%s\\n' \"$$\" \"$v\" > resumed\r".to_vec(),
        )
        .unwrap();
    assert_eq!(wait(&alpha.join("resumed")), proof);
    assert!(!beta.join("resumed").exists());
}
