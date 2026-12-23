#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use super::*;

#[test]
fn targets_are_hosts_ssh_can_reach_and_never_options() {
    for fine in [
        "studio",
        "me@studio.local",
        "ssh://me@studio:2222",
        "me@[fe80::1%en0]",
        "10.0.0.4",
    ] {
        assert!(validate_target(fine).is_ok(), "{fine} should pass");
    }
    for refused in [
        "",
        "-oProxyCommand=touch /tmp/x",
        "ssh://-oProxyCommand=x",
        "me@studio rm -rf",
        "a;b",
        "a@b@c",
        "host\n",
        &"a".repeat(300),
    ] {
        assert!(validate_target(refused).is_err(), "{refused:?} should fail");
    }
}

#[test]
fn ssh_runs_without_prompts_on_a_known_host_and_shares_one_connection() {
    let control = Path::new("/home/me/.misty/shared/host/rel/a-1/ssh-%C");
    let args = ssh_args("me@studio", Some(control), "the command");
    let joined = args.join(" ");
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "NumberOfPasswordPrompts=0",
        "ServerAliveInterval=15",
        "ControlMaster=auto",
        "ControlPersist=60",
        "ControlPath=/home/me/.misty/shared/host/rel/a-1/ssh-%C",
    ] {
        assert!(joined.contains(option), "missing {option}");
    }
    let end = &args[args.len() - 3..];
    assert_eq!(end, ["--", "me@studio", "the command"]);
    assert!(!ssh_args("studio", None, "x")
        .join(" ")
        .contains("ControlMaster"));
}

#[test]
fn ssh_identity_args_pin_key_and_disable_forwarding() {
    let args = ssh_args_with_identity(
        "ssh://misty@127.0.0.1:49222",
        "bridge",
        Path::new("/tmp/key"),
        Some(Path::new("/tmp/kh")),
    );
    let joined = args.join(" ");
    for option in [
        "IdentitiesOnly=yes",
        "ForwardAgent=no",
        "ControlMaster=no",
        "StrictHostKeyChecking=yes",
        "-i /tmp/key",
        "UserKnownHostsFile=/tmp/kh",
        "GlobalKnownHostsFile=/dev/null",
    ] {
        assert!(joined.contains(option), "missing {option} in {joined}");
    }
    assert_eq!(
        &args[args.len() - 3..],
        ["--", "ssh://misty@127.0.0.1:49222", "bridge"]
    );
}

#[test]
fn the_bridge_runs_the_other_computers_own_host_of_this_account() {
    let command = bridge_command("rel", "a-0123456789abcdef").unwrap();
    assert_eq!(
        command,
        "sh -c 'exec \"${MISTY_DATA_ROOT:-$HOME}/.misty/shared/host/rel/a-0123456789abcdef/remote/misty-agents\" host bridge --session a-0123456789abcdef --channel rel'"
    );
    assert!(bridge_command("rel", "a'; rm -rf ~").is_err());
    assert!(bridge_command("../x", "a-1").is_err());
}

#[test]
fn remotes_are_kept_privately_in_the_hosts_folder() {
    let root = tempfile::tempdir().unwrap();
    let paths = SessionPaths::new(root.path(), "rel", "a-0123456789abcdef").unwrap();
    let remotes = Remotes::at(&paths);
    assert!(remotes.list().unwrap().is_empty());
    remotes
        .add(Remote {
            name: " Studio ".into(),
            target: "me@studio".into(),
            forward_agent: false,
            session: None,
        })
        .unwrap();
    remotes
        .add(Remote {
            name: "Studio".into(),
            target: "me@studio.local".into(),
            forward_agent: true,
            session: Some("work".into()),
        })
        .unwrap();
    remotes
        .add(Remote {
            name: "Laptop".into(),
            target: "laptop".into(),
            forward_agent: false,
            session: None,
        })
        .unwrap();
    let kept = remotes.list().unwrap();
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].target, "me@studio.local");
    assert!(kept[0].forward_agent);
    assert_eq!(kept[0].session.as_deref(), Some("work"));
    assert!(remotes
        .add(Remote {
            name: "Bad".into(),
            target: "-oProxyCommand=x".into(),
            forward_agent: false,
            session: None,
        })
        .is_err());
    assert!(remotes.remove("Laptop").unwrap());
    assert!(!remotes.remove("Laptop").unwrap());
    assert_eq!(remotes.list().unwrap().len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(paths.dir.join(REMOTES_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn sshs_own_errors_become_plain_words() {
    assert!(explain("me@studio: Permission denied (publickey).")
        .unwrap()
        .contains("ssh-add"));
    assert!(explain("Host key verification failed.")
        .unwrap()
        .contains("key"));
    assert!(explain(
        "sh: 1: exec: /home/me/.misty/shared/host/rel/a-1/remote/misty-agents: not found"
    )
    .unwrap()
    .contains("isn't set up"));
    assert_eq!(explain("something else"), None);
}

#[cfg(unix)]
#[test]
fn the_control_socket_sits_in_a_short_private_place() {
    let control = control_path();
    assert!(control.starts_with("/tmp"));
    assert!(control.as_os_str().len() - 2 + 40 + 17 <= 104);
}

#[test]
fn ssh_command_validates_target_and_supports_bridge_or_shell() {
    let plain = ssh_command("me@studio", None).unwrap();
    assert!(plain.starts_with("ssh "));
    assert!(plain.ends_with("-- me@studio"));

    let bridged = ssh_command("me@studio", Some(("rel", "a-1"))).unwrap();
    assert!(bridged.contains("-t -- me@studio"));
    assert!(bridged.contains("misty-agents"));
    assert!(bridged.contains("host bridge --session a-1 --channel rel"));

    assert!(ssh_command("-oProxyCommand=x", None).is_err());

    let forwarded = ssh_command_with_options("me@studio", None, true).unwrap();
    assert!(forwarded.contains("-A"));
    assert!(forwarded.contains("ForwardAgent=yes"));

    let args = ssh_args_with_options("me@studio", None, "echo hi", true);
    assert!(args.iter().any(|a| a == "-A"));
    assert!(args.iter().any(|a| a == "ForwardAgent=yes"));

    let boot = bootstrap_command("rel", "a-1").unwrap();
    assert!(boot.contains("misty-agents"));
    assert!(boot.contains("--session a-1 --channel rel"));
}
