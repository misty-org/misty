// A linked Workbench can start a local CLI as the PTY process itself. Nothing
// is sent through the shell, recorded in a shell history or replayed on restore.
use super::{OpenRequest, Terminals};
use protocol::{HostError, TerminalAgentLaunch, TerminalInfo};
use std::sync::Arc;

#[allow(
    clippy::disallowed_methods,
    reason = "verify the installed CLI and interpreter directories before starting the sandbox"
)]
fn checked(mut launch: TerminalAgentLaunch) -> Result<TerminalAgentLaunch, HostError> {
    let denied = || HostError::Denied("Select an installed agent and a linked workspace.".into());
    if !protocol::valid_agent_terminal_id(&launch.id)
        || launch.window.is_empty()
        || !launch.folder.is_absolute()
        || !launch.program.is_absolute()
        || !launch.program.is_file()
        || launch.program.starts_with(&launch.folder)
        || std::fs::canonicalize(&launch.program)
            .map_err(|_| denied())?
            .starts_with(&launch.folder)
    {
        return Err(denied());
    }
    let name = launch
        .program
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(denied)?;
    #[cfg(windows)]
    let name = name.strip_suffix(".exe").ok_or_else(denied)?;
    if !launch.engine.executables().contains(&name)
        || (launch.engine.is_catalog() && !launch.engine_folders.is_empty())
    {
        return Err(HostError::Denied(
            "This agent needs its standard CLI executable to run in a workspace terminal.".into(),
        ));
    }
    // Filter the desktop's search path as scripts may use /usr/bin/env to
    // resolve a runtime. Do not pick up executables from the checkout.
    let trusted_path = launch
        .env
        .iter()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| value)
        .ok_or_else(denied)?;
    let dirs = std::env::split_paths(trusted_path)
        .filter(|path| path.is_absolute() && !path.starts_with(&launch.folder))
        .filter(|path| {
            std::fs::canonicalize(path).is_ok_and(|dir| !dir.starts_with(&launch.folder))
        });
    let path = std::env::join_paths(dirs)
        .map_err(|_| denied())?
        .into_string()
        .map_err(|_| denied())?;
    if path.is_empty() {
        return Err(denied());
    }
    launch.env.retain(|(name, _)| name != "PATH");
    launch.env.push(("PATH".into(), path));
    Ok(launch)
}

pub(super) fn flags(engine: protocol::TerminalAgent) -> &'static [&'static str] {
    match engine {
        protocol::TerminalAgent::Gemini => &["--approval-mode", "default"],
        protocol::TerminalAgent::Opencode2 => &["--standalone"],
        protocol::TerminalAgent::ClaudeAgentTeams => &["--teammate-mode", "in-process"],
        protocol::TerminalAgent::Kiro => &["chat", "--tui"],
        protocol::TerminalAgent::Rovo => &["rovodev", "run"],
        protocol::TerminalAgent::Hermes => &["--tui"],
        protocol::TerminalAgent::Dsh => &["."],
        // Leave workspace trust to the person in the CLI.
        _ => &[],
    }
}

impl Terminals {
    pub(crate) fn open_workspace_agent(
        self: &Arc<Self>,
        client: u64,
        launch: TerminalAgentLaunch,
    ) -> Result<TerminalInfo, HostError> {
        let launch = checked(launch)?;
        self.open_pty(
            client,
            OpenRequest {
                id: launch.id,
                account: launch.account,
                window: launch.window,
                folder: launch.folder,
                lent: Vec::new(),
                engine_folders: launch.engine_folders,
                env: launch.env,
                cols: launch.cols.clamp(2, 500),
                rows: launch.rows.clamp(2, 250),
            },
            None,
            Some((launch.program, launch.engine)),
            None,
        )
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "files in a private temporary fixture, never executed"
)]
mod tests {
    use super::*;
    #[test]
    fn gemini_interactive_uses_supervision_without_an_acp_pipe() {
        assert_eq!(
            flags(protocol::TerminalAgent::Gemini),
            ["--approval-mode", "default"]
        );
        assert!(flags(protocol::TerminalAgent::Codex).is_empty());
    }

    #[test]
    fn catalog_flags_never_auto_trust_a_checkout() {
        use protocol::TerminalAgent::*;
        assert_eq!(flags(ClaudeAgentTeams), ["--teammate-mode", "in-process"]);
        assert_eq!(flags(Kiro), ["chat", "--tui"]);
        assert_eq!(flags(Rovo), ["rovodev", "run"]);
        assert_eq!(flags(Dsh), ["."]);
        for engine in protocol::TerminalAgent::CATALOG {
            assert!(!flags(*engine).iter().any(|arg| arg.contains("trust")));
        }
    }

    // Exercise the renderer-independent boundary with harmless executable
    // fixtures. No vendor binary, sign-in, provider service or shell input.
    #[cfg(target_os = "macos")]
    #[test]
    fn catalog_launches_fixed_argv_through_a_real_local_pty() {
        use protocol::TerminalAgent::*;
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};
        let root = tempfile::tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let bin = home.join("bin");
        let folder = home.join("linked");
        std::fs::create_dir(&bin).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let mut terminals = Terminals::new(Arc::default());
        Arc::get_mut(&mut terminals).unwrap().home = home;
        for (index, (engine, command, expected)) in [
            (ClaudeAgentTeams, "claude", "1:0:--teammate-mode in-process"),
            (Kiro, "kiro-cli", "none:0:chat --tui"),
            (Codebuddy, "cbc", "none:0:"),
            (CommandCode, "command-code", "none:0:"),
            (Muse, "muse", "none:0:"),
        ]
        .into_iter()
        .enumerate()
        {
            let program = bin.join(command);
            std::fs::write(&program, r#"#!/bin/sh
[ -t 0 ] && [ -t 1 ] || exit 1
printf '%s:%s:%s\n' "${CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS-none}" "$GIT_TERMINAL_PROMPT" "$*" > result
"#).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
            let launch = TerminalAgentLaunch {
                id: format!("mode-terminal-agent-d347b9da-651a-40d8-9adf-58ff119413d{index}"),
                account: None,
                window: "test".into(),
                engine,
                program,
                engine_folders: vec![],
                folder: folder.clone(),
                env: vec![("PATH".into(), "/usr/bin:/bin".into())],
                cols: 80,
                rows: 24,
            };
            let result = folder.join("result");
            let started = terminals.open_workspace_agent(1, launch).unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            let data = loop {
                if let Ok(data) = std::fs::read_to_string(&result) {
                    if data.ends_with('\n') {
                        break data;
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "missing PTY marker for {command}, fixture output {:?}",
                    terminals.read_text(&started.id, 6)
                );
                std::thread::sleep(Duration::from_millis(10));
            };
            terminals.close(&started.id);
            assert_eq!(data.trim_end(), expected);
            std::fs::remove_file(result).unwrap();
        }
    }

    #[test]
    fn only_an_installed_cli_outside_the_linked_checkout_can_start() {
        let fixture = tempfile::tempdir().unwrap();
        let base = fixture.path().canonicalize().unwrap();
        let folder = base.join("branch");
        let bin = base.join("bin");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&bin).unwrap();
        let name = if cfg!(windows) { "codex.exe" } else { "codex" };
        std::fs::write(bin.join(name), b"fixture").unwrap();
        std::fs::write(folder.join(name), b"untrusted").unwrap();
        let path = std::env::join_paths([std::path::Path::new("."), &folder, &bin])
            .unwrap()
            .into_string()
            .unwrap();
        let mut launch = TerminalAgentLaunch {
            id: "mode-terminal-agent-d347b9da-651a-40d8-9adf-58ff119413dd".into(),
            account: None,
            window: "main".into(),
            engine: protocol::TerminalAgent::Codex,
            program: bin.join(name),
            engine_folders: Vec::new(),
            folder: folder.clone(),
            env: vec![("PATH".into(), path)],
            cols: 80,
            rows: 30,
        };
        assert!(protocol::private_terminal_id(&launch.id));
        assert_eq!(
            checked(launch.clone()).unwrap().env[0].1,
            bin.to_string_lossy()
        );
        let alias = if cfg!(windows) { "cbc.exe" } else { "cbc" };
        std::fs::write(bin.join(alias), b"fixture").unwrap();
        let mut extra = launch.clone();
        extra.engine = protocol::TerminalAgent::Codebuddy;
        assert!(checked(extra.clone()).is_err());
        extra.program = bin.join(alias);
        assert!(checked(extra.clone()).is_ok());
        extra.engine_folders.push(bin.clone());
        assert!(checked(extra).is_err());
        for fake in [
            "tui-other",
            "mode-terminal-other",
            "mode-terminal-scratch-other",
            "bridge-other",
        ] {
            let mut bad = launch.clone();
            bad.id = fake.into();
            assert!(checked(bad).is_err());
        }
        launch.engine = protocol::TerminalAgent::Claude;
        assert!(checked(launch.clone()).is_err());
        launch.engine = protocol::TerminalAgent::Codex;
        launch.program = folder.join(name);
        assert!(checked(launch).is_err());
    }
}
