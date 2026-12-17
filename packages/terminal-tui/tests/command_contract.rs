// Exercise the production executable. A cfg(test) build of the CLI has
// different behavior for managed sessions and isn't a substitute for this test.
use std::process::{Command, Output};

fn run(args: &[&str], name: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_misty-tui"));
    #[cfg(unix)]
    if let Some(name) = name {
        use std::os::unix::process::CommandExt;
        command.arg0(name);
    }
    #[cfg(not(unix))]
    assert!(name.is_none());
    let dir = tempfile::tempdir().unwrap();
    command
        .args(args)
        .current_dir(dir.path())
        .env_clear()
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .env("XDG_RUNTIME_DIR", dir.path())
        .env("HERDR_SOCKET_PATH", dir.path().join("unused.sock"))
        .output()
        .unwrap()
}

fn output(args: &[&str]) -> String {
    let result = run(args, None);
    assert!(result.status.success(), "{args:?}: {result:?}");
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn running_binary_reports_the_pinned_herdr_api() {
    let actual = output(&["api", "schema", "--json"]);
    let pinned = include_str!("../docs/next/api/herdr-api.schema.json");
    assert_eq!(actual.trim_end(), pinned.trim_end());
}

#[test]
fn every_completion_script_registers_the_desktop_command() {
    for (shell, marker) in [
        ("bash", "-o default misty-tui"),
        ("zsh", "#compdef misty-tui"),
        ("fish", "complete -c misty-tui "),
        ("elvish", "arg-completer[misty-tui]"),
        ("powershell", "-CommandName 'misty-tui'"),
    ] {
        let script = output(&["completion", shell]);
        assert!(script.contains(marker), "{shell} omitted {marker}");
    }
}

fn check_usage(alias: Option<&str>) {
    let name = alias.unwrap_or("misty-tui");
    let help = run(&["--help"], alias);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains(&format!("Usage: {name} [options]")));
    // Every input stops during parsing. No connected server or command
    // execution is required, even when checking a server command label.
    for (args, syntax) in [
        (&["terminal"][..], "terminal commands:"),
        (&["terminal", "attach"], "terminal attach <terminal_id>"),
        (
            &["terminal", "session", "observe"],
            "terminal session observe <target>",
        ),
        (
            &["terminal", "session", "control"],
            "terminal session control <target>",
        ),
        (&["session", "attach"], "session attach <name>"),
        (&["session", "list", "--invalid"], "session list [--json]"),
        (&["status", "client", "--invalid"], "status client [--json]"),
        (&["config", "check", "--json"], "config check"),
        (&["channel", "set"], "channel set <stable|preview>"),
        (
            &["server", "reload-config", "--invalid"],
            "server reload-config",
        ),
        (&["workspace"], "workspace commands:"),
        (&["agent"], "agent commands:"),
        (&["terminal", "title", "set"], "terminal title set"),
    ] {
        let result = run(args, alias);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(2), "{args:?}: {stderr}");
        assert!(
            stderr.contains(&format!("{name} {syntax}")),
            "{args:?}: {stderr}"
        );
    }
}

#[test]
fn packaged_usage_names_the_desktop_binary() {
    check_usage(None);
}

#[cfg(unix)]
#[test]
fn packaged_usage_preserves_the_explicit_herdr_alias() {
    check_usage(Some("herdr"));
}
