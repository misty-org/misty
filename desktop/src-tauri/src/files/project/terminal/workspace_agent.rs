// The agents installed on this computer that Misty can chat with, besides the standard engines, and the
// check that a workspace's folder is still its owner's. Nothing here starts an agent.
use super::{person_window, ModeOwner, ELSEWHERE};
use std::path::{Path, PathBuf};

/// Each agent's ID and the commands it installs, the first one found being used. The app asks
/// `hasChat` about the same IDs.
const AGENTS: &[(&str, &[&str])] = &[
    ("codebuddy", &["codebuddy", "cbc"]),
    ("opencode", &["opencode"]),
    ("opencode2", &["opencode2"]),
    ("crush", &["crush"]),
    ("minimax-code", &["mcode"]),
    ("ante", &["ante-acp"]),
    ("autohand", &["autohand"]),
    ("command-code", &["command-code"]),
    ("mistral-vibe", &["vibe-acp"]),
    ("qoder", &["qodercli"]),
    ("mimo-code", &["mimo"]),
    ("pi", &["pi"]),
    ("omp", &["omp"]),
    ("qoder-cn", &["qoderclicn", "qodercn"]),
    ("goose", &["goose"]),
    ("kilo", &["kilo"]),
    ("kiro", &["kiro-cli"]),
    ("aug", &["auggie"]),
    ("cline", &["cline"]),
    ("cursor", &["cursor-agent"]),
    ("droid", &["droid"]),
    ("kimi", &["kimi", "kimi-code"]),
    ("qwen-code", &["qwen"]),
    ("hermes", &["hermes"]),
    ("copilot", &["copilot"]),
    ("dsh", &["dsh-tui", "dst"]),
    ("devin", &["devin"]),
    ("fx", &["fx"]),
    ("muse", &["muse"]),
    ("amp", &["amp"]),
    ("reasonix", &["reasonix"]),
];

/// Chat agents backed by the OpenCode CLI when installed, each with its own API provider routing.
const OPENCODE_BACKED_AGENTS: &[&str] = &["openrouter", "huggingface"];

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
// credential or ask a shell to interpret text.
fn installed_in(
    id: &str,
    commands: &[&str],
    mut find: impl FnMut(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    if id == "dsh" {
        find("dsh")?;
    }
    commands.iter().find_map(|name| find(name))
}

// Where a structured engine already has a switch in Settings, its other versions honor it too.
fn enabled(id: &str, config: &crate::config::channels::CliConfig) -> bool {
    use crate::config::channels::DISABLED_PROVIDER_ID;
    let key = if id == "opencode2" { "opencode" } else { id };
    config.section(key).and_then(|s| s.current.as_deref()) != Some(DISABLED_PROVIDER_ID)
}

fn binary(id: &str, commands: &[&str], search: &std::ffi::OsStr) -> Option<PathBuf> {
    installed_in(id, commands, |command| {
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

fn search_path() -> Result<std::ffi::OsString, String> {
    let path = crate::engines::resolve::search_path();
    std::env::join_paths(std::env::split_paths(&path).filter(|p| p.is_absolute()))
        .map_err(|_| "Couldn't read the local executable search path.".to_owned())
}

#[tauri::command]
pub async fn project_terminal_agent_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    mode_scope: String,
) -> Result<Vec<&'static str>, String> {
    person_window(&webview)?;
    let owner = ModeOwner::checked(webview.label(), &mode_scope).await?;
    if owner.0 != account {
        return Err(ELSEWHERE.into());
    }
    let agents = tokio::task::spawn_blocking(|| {
        let config = crate::config::channels::read_config()?;
        let search = search_path()?;
        let mut found: Vec<&'static str> = AGENTS
            .iter()
            .filter(|(id, commands)| {
                enabled(id, &config) && binary(id, commands, &search).is_some()
            })
            .map(|(id, _)| *id)
            .collect();
        if found.contains(&"opencode") {
            for id in OPENCODE_BACKED_AGENTS {
                if enabled(id, &config) {
                    found.push(*id);
                }
            }
        }
        Ok::<Vec<_>, String>(found)
    })
    .await
    .map_err(|_| "Couldn't check installed agents.")??;
    if !owner.matches(webview.label()) {
        return Err(ELSEWHERE.into());
    }
    Ok(agents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_engine_also_disables_its_other_versions() {
        use crate::config::channels::{CliConfig, DISABLED_PROVIDER_ID};
        let mut config = CliConfig::default();
        for key in ["opencode", "kiro"] {
            config.section_mut(key).unwrap().current = Some(DISABLED_PROVIDER_ID.into());
        }
        for id in ["opencode", "opencode2", "kiro"] {
            assert!(!enabled(id, &config));
        }
        assert!(enabled("goose", &config));
    }

    #[test]
    fn aliases_keep_order_and_do_not_skip_companion_requirements() {
        let resolve = |id: &str, names: &[&str]| {
            let (_, commands) = AGENTS.iter().find(|(agent, _)| *agent == id).unwrap();
            installed_in(id, commands, |name| {
                names.contains(&name).then(|| PathBuf::from(name))
            })
        };
        assert_eq!(resolve("kimi", &["kimi-code", "kimi"]), Some("kimi".into()));
        assert_eq!(resolve("kimi", &["kimi-code"]), Some("kimi-code".into()));
        assert_eq!(resolve("dsh", &["dst"]), None);
        assert_eq!(resolve("dsh", &["dsh", "dst"]), Some("dst".into()));
    }

    #[test]
    fn ids_and_commands_are_unique_plain_names() {
        let mut ids = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        for (id, commands) in AGENTS {
            assert!(ids.insert(id), "{id}");
            for command in *commands {
                assert!(seen.insert(command), "{command}");
                assert!(command
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'));
            }
        }
    }
}
