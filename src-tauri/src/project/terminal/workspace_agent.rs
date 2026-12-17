// Explicit local launches only. Reopening a tab uses project_terminal_open's
// attach-only path, which cannot invoke this command or rerun the CLI.
use super::{
    engine_folders, host_error, person_window, remember_app, terminal_env, tracked, ModeOwner,
    Tracked, Utf8Stream, ELSEWHERE, GONE,
};
use protocol::{ClientMessage, Reply, TerminalAgent, TerminalAgentLaunch};
use std::path::{Path, PathBuf};
use tauri::Manager;

pub(super) async fn verify_folder<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    owner: &ModeOwner,
    folder: &Path,
) -> Result<(), String> {
    crate::project::workspace_folder(webview, &owner.0, folder.to_str().ok_or(ELSEWHERE)?).await?;
    if !owner.matches(webview.label()) {
        return Err(ELSEWHERE.into());
    }
    Ok(())
}

// Probe executable files only. Never start an agent to identify it, import a
// credential or ask a shell to interpret text. Use the same paths at launch.
fn installed_in(
    engine: TerminalAgent,
    mut find: impl FnMut(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if !engine.is_catalog() {
        return None;
    }
    if engine == TerminalAgent::Dsh {
        find("dsh")?;
    }
    engine.executables().iter().find_map(|name| find(name))
}

// Extra CLIs have no provider configuration. Where a structured engine
// already has a switch in Settings, its aliases must honor that switch too.
fn catalog_enabled(engine: TerminalAgent, config: &crate::config::channels::CliConfig) -> bool {
    use crate::config::channels::DISABLED_PROVIDER_ID;
    let key = match engine {
        TerminalAgent::ClaudeAgentTeams => "claude",
        TerminalAgent::Opencode2 => "opencode",
        _ => engine.id(),
    };
    engine.is_catalog()
        && config.section(key).and_then(|s| s.current.as_deref()) != Some(DISABLED_PROVIDER_ID)
}

fn catalog_binary(engine: TerminalAgent, search: &std::ffi::OsStr) -> Option<PathBuf> {
    installed_in(engine, |command| {
        // Absolute PATH entries only. In particular a checkout or cwd cannot
        // introduce a program via an empty path component.
        let path = which::which_in(command, Some(search), Path::new("")).ok()?;
        #[cfg(windows)]
        if path.extension()?.to_str()? != "exe" {
            return None;
        }
        crate::engines::support::settings::validate_bin_override(path.to_str()?).ok()?;
        Some(path)
    })
}

fn catalog_path() -> Result<std::ffi::OsString, String> {
    let path = crate::engines::resolve::search_path();
    std::env::join_paths(std::env::split_paths(&path).filter(|p| p.is_absolute()))
        .map_err(|_| "Couldn't read the local executable search path.".to_owned())
}

#[tauri::command]
pub async fn project_terminal_agent_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    mode_scope: String,
) -> Result<Vec<TerminalAgent>, String> {
    person_window(&webview)?;
    let owner = ModeOwner::checked(webview.label(), &mode_scope).await?;
    if owner.0 != account {
        return Err(ELSEWHERE.into());
    }
    let client = crate::host::current()?.client().await.map_err(host_error)?;
    if !client.supports_terminal_catalog() {
        return Ok(Vec::new());
    }
    let agents = tokio::task::spawn_blocking(|| {
        let config = crate::config::channels::read_config()?;
        let search = catalog_path()?;
        Ok::<Vec<_>, String>(
            TerminalAgent::CATALOG
                .iter()
                .copied()
                .filter(|&engine| {
                    catalog_enabled(engine, &config) && catalog_binary(engine, &search).is_some()
                })
                .collect(),
        )
    })
    .await
    .map_err(|_| "Couldn't check installed terminal agents.")??;
    if !owner.matches(webview.label()) {
        return Err(ELSEWHERE.into());
    }
    Ok(agents)
}

fn executable(engine: TerminalAgent) -> Result<PathBuf, String> {
    use crate::engines::{engine_bin, support::settings};
    if engine.is_catalog() {
        if !catalog_enabled(engine, &crate::config::channels::read_config()?) {
            return Err("This agent is turned off in Settings.".into());
        }
        return catalog_binary(engine, &catalog_path()?)
            .ok_or_else(|| "Install this terminal agent’s CLI before starting it.".into());
    }
    crate::config::engine_channels::ensure_enabled(engine.id())?;
    let current = settings::read_settings()?;
    let path = engine_bin(&current, engine.id());
    settings::validate_bin_override(&path)
        .map_err(|_| "Install this agent's CLI before starting it in the workspace.".to_owned())?;
    Ok(PathBuf::from(path))
}

#[tauri::command]
pub async fn project_terminal_agent_open<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    id: String,
    folder: String,
    mode_scope: String,
    engine: TerminalAgent,
) -> Result<(), String> {
    person_window(&webview)?;
    if !protocol::valid_agent_terminal_id(&id) || tracked().contains_key(&id) || folder.is_empty() {
        return Err("Start a new agent in a linked workspace.".into());
    }
    let window = webview.label().to_string();
    let owner = ModeOwner::checked(&window, &mode_scope).await?;
    if owner.0 != account {
        return Err(ELSEWHERE.into());
    }
    let folder = crate::project::workspace_folder(&webview, &account, &folder).await?;
    let (program, env) = tokio::task::spawn_blocking(move || {
        executable(engine).map(|program| (program, terminal_env()))
    })
    .await
    .map_err(|_| "Couldn't locate the installed agent.")??;
    if engine == TerminalAgent::Gemini {
        crate::engines::gemini::preflight(program.to_str().ok_or(ELSEWHERE)?, &folder).await?;
    }
    // Resolving installed programs can take time. Recheck both the window
    // scope and its live account grant at the point of use.
    verify_folder(&webview, &owner, &folder).await?;
    remember_app(webview.app_handle());
    let opened = crate::host::current()?
        .request(ClientMessage::TerminalAgentOpen(TerminalAgentLaunch {
            id: id.clone(),
            account: Some(owner.0.clone()),
            window: window.clone(),
            folder: folder.clone(),
            engine,
            program,
            engine_folders: if engine.is_catalog() {
                vec![]
            } else {
                engine_folders()
            },
            env,
            cols: 100,
            rows: 30,
        }))
        .await
        .map_err(host_error)?;
    let Reply::Terminal(info) = opened else {
        return Err(GONE.into());
    };
    if !info.created
        || !info.running
        || info.id != id
        || info.window != window
        || info.folder != folder
    {
        return Err(GONE.into());
    }
    tracked().insert(
        id,
        Tracked {
            window,
            account,
            folder,
            mode: Some(owner),
            expected: 0,
            text: Utf8Stream::default(),
            catching_up: false,
            tui_detached: false,
        },
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_engines_also_disable_terminal_variants() {
        use crate::config::channels::{CliConfig, DISABLED_PROVIDER_ID};
        let mut config = CliConfig::default();
        for key in ["claude", "opencode", "kiro"] {
            config.section_mut(key).unwrap().current = Some(DISABLED_PROVIDER_ID.into());
        }
        for engine in [
            TerminalAgent::ClaudeAgentTeams,
            TerminalAgent::Opencode,
            TerminalAgent::Opencode2,
            TerminalAgent::Kiro,
        ] {
            assert!(!catalog_enabled(engine, &config));
        }
        assert!(catalog_enabled(TerminalAgent::Aider, &config));
    }

    #[test]
    fn catalog_aliases_keep_order_and_do_not_skip_companion_requirements() {
        let resolve = |agent, names: &[&str]| {
            installed_in(agent, |name| {
                names.contains(&name).then(|| PathBuf::from(name))
            })
        };
        assert_eq!(
            resolve(TerminalAgent::Kimi, &["kimi-code", "kimi"]),
            Some("kimi".into())
        );
        assert_eq!(
            resolve(TerminalAgent::Kimi, &["kimi-code"]),
            Some("kimi-code".into())
        );
        assert_eq!(resolve(TerminalAgent::Dsh, &["dst"]), None);
        assert_eq!(
            resolve(TerminalAgent::Dsh, &["dsh", "dst"]),
            Some("dst".into())
        );
        assert_eq!(resolve(TerminalAgent::Codex, &["codex"]), None);
    }
}
