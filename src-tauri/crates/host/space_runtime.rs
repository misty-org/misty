// Provider-specific capabilities of the background host. A binary on PATH
// alone is never evidence that the signed-in account can use it.
use super::{context, home_dir, resolve_engine_binary, ResolvedAgent};
use engine::engine::EngineKind;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

pub(super) async fn signed_in(engine: EngineKind, binary: &Path) -> bool {
    let Some(home) = home_dir() else { return false };
    if !binary.is_absolute() || !binary.is_file() {
        return false;
    }
    let args: &[&str] = match engine {
        EngineKind::Claude => &[
            "--safe-mode",
            "--setting-sources",
            "",
            "auth",
            "status",
            "--json",
        ],
        EngineKind::Codex => &["login", "status"],
        _ => return false,
    };
    let mut command = tokio::process::Command::new(binary);
    command
        .args(args)
        .env_clear()
        .envs(context::runtime_env())
        .current_dir(&home)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(8), command.output()).await
    else {
        return false;
    };
    output.status.success()
        && match engine {
            // Do not announce an unusable host and consume a queued request if
            // ambient settings already prevent running safely. Recheck the final
            // workspace (including any synced files) just before starting.
            EngineKind::Codex => home
                .canonicalize()
                .is_ok_and(|root| codex_args_at(&root, &root).is_ok()),
            EngineKind::Claude => serde_json::from_slice::<Value>(&output.stdout)
                .is_ok_and(|value| value["loggedIn"] == true),
            _ => false,
        }
}

pub(super) async fn ready_engines() -> Vec<&'static str> {
    let claude = resolve_engine_binary(EngineKind::Claude);
    let codex = resolve_engine_binary(EngineKind::Codex);
    let (claude_ready, codex_ready) = tokio::join!(
        signed_in(EngineKind::Claude, &claude),
        signed_in(EngineKind::Codex, &codex)
    );
    [
        (EngineKind::Claude, claude_ready),
        (EngineKind::Codex, codex_ready),
    ]
    .into_iter()
    .filter_map(|(kind, ready)| ready.then_some(kind.id()))
    .collect()
}

pub(super) fn arguments(
    agent: &ResolvedAgent,
    folder: &Path,
    protected: bool,
) -> Result<Vec<String>, String> {
    for option in [agent.model.as_deref(), agent.effort.as_deref()]
        .into_iter()
        .flatten()
    {
        if option.is_empty()
            || option.starts_with('-')
            || option.len() > 256
            || !option
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/[]".contains(&b))
        {
            return Err("Unsupported engine option".into());
        }
    }
    match agent.engine {
        EngineKind::Claude => Ok(claude_args(protected)),
        EngineKind::Codex if !protected => codex_args(folder),
        _ => Err("This engine cannot enforce the requested environment".into()),
    }
}

fn claude_args(protected: bool) -> Vec<String> {
    let mut args = vec![
        "--safe-mode",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--disable-slash-commands",
    ];
    if protected {
        // No execution permissions in a v1 document snapshot, including
        // interactive grants or secondary agents. No durable native transcript.
        args.extend(["--tools", "", "--no-session-persistence"]);
    } else {
        args.extend([
            "--tools",
            "Bash,Read,Glob,Grep,Edit,Write,AskUserQuestion,ExitPlanMode",
        ]);
    }
    let mut args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    if !protected && cfg!(target_os = "macos") {
        let settings = json!({
            "sandbox": {
                "enabled":true,"failIfUnavailable":true,
                "allowUnsandboxedCommands":false,"autoAllowBashIfSandboxed":false,
                "filesystem":{"allowWrite":[]}
            },
            "permissions":{"blockWritesOutsideWorkingDirectories":true}
        });
        args.extend(["--settings".to_owned(), settings.to_string()]);
    }
    args
}

fn codex_args(folder: &Path) -> Result<Vec<String>, String> {
    let home = home_dir()
        .and_then(|root| root.canonicalize().ok())
        .ok_or("Missing provider home")?;
    codex_args_at(folder, &home)
}

fn codex_args_at(folder: &Path, home: &Path) -> Result<Vec<String>, String> {
    // Do not let a synced project reconfigure Codex or start an MCP server.
    if folder
        .ancestors()
        .any(|path| path.join(".codex/config.toml").try_exists().unwrap_or(true) && path != home)
    {
        return Err("The working folder contains a Codex configuration".into());
    }
    let mut overrides: Vec<String> = [
        "features.apps=false",
        "features.plugins=false",
        "features.hooks=false",
        "features.memories=false",
        "features.remote_plugin=false",
        "features.shell_snapshot=false",
        "features.shell_snapshot_v2=false",
        "features.skill_mcp_dependency_install=false",
        "features.multi_agent=false",
        "features.multi_agent_v2=false",
        "features.computer_use=false",
        "features.browser_use=false",
        "features.remote_control=false",
        "features.in_app_local_automation=false",
        "features.standalone_web_search=false",
        "notify=[]",
        "allow_login_shell=false",
        "project_root_markers=[]",
        "web_search=\"disabled\"",
        "shell_environment_policy.inherit=\"none\"",
        "project_doc_max_bytes=0",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let workspace = toml::Value::String(folder.to_string_lossy().into_owned());
    overrides.push(format!("projects.{workspace}.trust_level=\"untrusted\""));
    let file = home.join(".codex/config.toml");
    if file
        .try_exists()
        .map_err(|_| "Cannot verify Codex settings")?
    {
        let metadata = file
            .metadata()
            .map_err(|_| "Cannot verify Codex settings")?;
        if !metadata.is_file() || metadata.len() > 1024 * 1024 {
            return Err("Cannot verify Codex settings".into());
        }
        let content = std::fs::read_to_string(file).map_err(|_| "Cannot verify Codex settings")?;
        let config =
            toml::from_str::<toml::Table>(&content).map_err(|_| "Invalid Codex settings")?;
        restrict_codex_config(&config, &mut overrides)?;
        if let Some(profile) = config.get("profile") {
            let settings = config
                .get("profiles")
                .and_then(|profiles| profiles.get(profile.as_str()?))
                .and_then(toml::Value::as_table)
                .ok_or("Cannot verify the active Codex profile")?;
            restrict_codex_config(settings, &mut overrides)?;
        }
    }
    Ok(overrides
        .into_iter()
        .flat_map(|item| ["-c".to_owned(), item])
        .collect())
}

fn restrict_codex_config(config: &toml::Table, overrides: &mut Vec<String>) -> Result<(), String> {
    // inherit=none doesn't clear explicitly set shell values. A user-supplied
    // instructions file can also carry context from a different destination.
    if config
        .get("shell_environment_policy")
        .and_then(|policy| policy.get("set"))
        .is_some_and(|values| values.as_table().is_none_or(|values| !values.is_empty()))
        || [
            "model_instructions_file",
            "experimental_instructions_file",
            "developer_instructions",
            "base_instructions",
        ]
        .iter()
        .any(|key| config.contains_key(*key))
    {
        return Err(
            "This Codex profile adds shell values or instructions outside the thread".into(),
        );
    }
    if let Some(servers) = config.get("mcp_servers") {
        for key in servers.as_table().ok_or("Invalid Codex connectors")?.keys() {
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            {
                return Err("Cannot restrict a configured Codex connector".into());
            }
            overrides.push(format!("mcp_servers.{key}.enabled=false"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codex_disables_connectors_notifications_and_login_shells_in_a_synced_workspace() {
        let fixture = tempfile::tempdir().unwrap();
        let home = fixture.path().canonicalize().unwrap();
        let folder = home.join("project");
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let config = home.join(".codex/config.toml");
        std::fs::write(
            &config,
            r#"
profile="custom"
notify=["custom-process"]
[mcp_servers.notes]
command="someprocess"
[profiles.custom.mcp_servers.another]
command="anotherprocess"
"#,
        )
        .unwrap();
        let args = codex_args_at(&folder, &home).unwrap();
        for expected in [
            "notify=[]",
            "allow_login_shell=false",
            "features.hooks=false",
            "mcp_servers.notes.enabled=false",
            "mcp_servers.another.enabled=false",
            "features.skill_mcp_dependency_install=false",
        ] {
            assert!(args.windows(2).any(|pair| pair == ["-c", expected]));
        }
        assert!(args
            .iter()
            .any(|arg| arg.ends_with("trust_level=\"untrusted\"")));
        for unsafe_settings in [
            "profile='unresolved'",
            "model_instructions_file='private.md'",
            "[shell_environment_policy.set]\nOTHER_TOKEN='fixture'",
            "[mcp_servers.'not.a.key']",
            "profile='custom'\n[profiles.custom.shell_environment_policy.set]\nOTHER_TOKEN='fixture'",
        ]{
            std::fs::write(&config,unsafe_settings).unwrap();
            assert!(codex_args_at(&folder,&home).is_err());
        }
        std::fs::write(&config, "").unwrap();
        std::fs::create_dir_all(folder.join(".codex")).unwrap();
        std::fs::write(folder.join(".codex/config.toml"), "").unwrap();
        assert!(codex_args_at(&folder, &home).is_err());
    }

    #[test]
    fn restricted_snapshot_disables_tools_persistence_and_unverified_engines() {
        let mut agent = ResolvedAgent {
            engine: EngineKind::Claude,
            model: None,
            effort: None,
            instructions: None,
        };
        let folder = Path::new("test");
        let args = arguments(&agent, folder, true).unwrap();
        assert!(args.windows(2).any(|w| w == ["--tools", ""]));
        for flag in [
            "--safe-mode",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
        ] {
            assert!(args.iter().any(|v| v == flag));
        }
        agent.model = Some("--dangerously-skip-permissions".into());
        assert!(arguments(&agent, folder, true).is_err());
        agent.model = None;
        agent.engine = EngineKind::Codex;
        assert!(arguments(&agent, folder, true).is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn signed_out_cli_does_not_advertise_readiness_even_when_installed() {
        let dir = tempfile::tempdir().unwrap();
        let binary = super::super::tests::write_script(
            dir.path(),
            "claude",
            "#!/bin/sh\necho '{\"loggedIn\":false}'\n",
        );
        assert!(!signed_in(EngineKind::Claude, &binary).await);
        let binary = super::super::tests::write_script(dir.path(), "codex", "#!/bin/sh\nexit 1\n");
        assert!(!signed_in(EngineKind::Codex, &binary).await);
    }
}
