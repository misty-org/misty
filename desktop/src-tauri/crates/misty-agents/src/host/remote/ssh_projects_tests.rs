use super::*;

fn folder(raw: &str) -> Option<SshFolder> {
    SshFolder::parse(Path::new(raw))
}

#[test]
fn an_address_names_one_server_and_one_whole_path() {
    let site = folder("ssh:my%3Abox:/srv/site").unwrap();
    assert_eq!(site.server, "my:box");
    assert_eq!(site.path, Path::new("/srv/site"));
    for wrong in [
        "/srv/site",
        "ssh:box",
        "ssh::/srv",
        "ssh:box:srv",
        "ssh:box:/srv/../etc",
        "ssh:box:ssh:other:/srv",
        "ssh:bo%zzx:/srv",
        "device:abc:/srv",
    ] {
        assert_eq!(folder(wrong), None, "{wrong}");
    }
    assert!(folder("ssh:my%3Abox:/srv/site/src").unwrap().inside(&site));
    assert!(!folder("ssh:box:/srv/site").unwrap().inside(&site));
}

#[test]
fn only_a_server_out_of_reach_is_worth_waiting_for() {
    let code = |error: &str| unreachable("box", error).0;
    assert_eq!(code("SSH couldn't reach that device"), "ssh_offline");
    assert_eq!(
        code("Misty's agents host isn't running on that device"),
        "host_not_ready"
    );
    assert_eq!(
        code("SSH couldn't sign in to that device: add your key"),
        "ssh_refused"
    );
    assert_eq!(plain("box", HostError::Gone).0, "ssh_offline");
    assert_eq!(plain("box", HostError::Timeout).0, "timeout");
    let refused = HostError::Refused {
        code: "folder_not_open".into(),
        message: "No.".into(),
    };
    assert_eq!(plain("box", refused).0, "ssh_folder_not_open");
}

#[test]
fn a_large_request_is_cut_between_characters() {
    let text = "é".repeat(REQUEST_PART);
    let parts: Vec<&str> = split(&text, REQUEST_PART).collect();
    assert!(parts.iter().all(|part| part.len() <= REQUEST_PART));
    assert_eq!(parts.concat(), text);
}

#[test]
fn a_terminal_is_shown_again_from_what_it_wrote() {
    let mut screen = Screen::new(80, 24);
    assert_eq!(screen.push(b"hello "), 0);
    assert_eq!(screen.push(b"there"), 6);
    assert_eq!(screen.redraw(), b"hello there");
    screen.push(&b"line\r\n".repeat(RING_BYTES / 6 + 10));
    assert!(screen.ring_start > 0);
    assert!(String::from_utf8_lossy(&screen.redraw()).contains("line"));
}

#[test]
fn a_server_that_cant_be_reached_keeps_nothing_open() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path().join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\necho 'ssh: connect to host box port 22: Connection refused' >&2\nexit 255\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let paths = SessionPaths::new(dir.path(), "rel", "a-0123456789abcdef").unwrap();
    let projects = SshProjects::new(paths, ssh, runtime.handle().clone(), Arc::default());
    let at = folder("ssh:box:/srv/site").unwrap();
    let asked = projects.call(&at, r#"{"op":"listDir"}"#.into());
    assert_eq!(asked.unwrap_err().0, "ssh_offline");
    let shell = projects.open_terminal("t", "me", Path::new("ssh:box:/srv/site"), &at, (80, 24));
    assert_eq!(shell.unwrap_err().0, "ssh_offline");
    assert!(!projects.has_terminal("t"));
}
