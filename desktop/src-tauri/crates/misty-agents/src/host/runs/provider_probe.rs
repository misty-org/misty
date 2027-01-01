//! Read-only local CLI install & auth probe for `misty-agents host`.
//!
//! Security invariants:
//! - Never reads, prints, stores, or transmits secret values, API keys, tokens, or cookies.
//! - Only checks binary presence in `PATH`, sanitized `--version`, non-interactive auth status
//!   commands (where supported), or existence-only checks of local auth files / env var names.
//! - Never triggers interactive login flows or remote sign-in.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::clock::now_ms_u64 as now_ms;
use misty_core::protocol::{AuthState, HostProviderStatus};

use crate::engine::EngineKind;

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const CACHE_TTL_MS: u64 = 30_000;

struct ProviderSpec {
    id: &'static str,
    binary: &'static str,
    status_args: Option<&'static [&'static str]>,
    auth_files: &'static [&'static str],
    env_vars: &'static [&'static str],
    login_hint: &'static str,
}

const SPECS: &[ProviderSpec] = &[
    ProviderSpec {
        id: "claude",
        binary: "claude",
        status_args: Some(&["auth", "status"]),
        auth_files: &[".claude/.credentials.json", ".claude.json"],
        env_vars: &["ANTHROPIC_API_KEY"],
        login_hint: "claude auth login",
    },
    ProviderSpec {
        id: "codex",
        binary: "codex",
        status_args: Some(&["login", "status"]),
        auth_files: &[".codex/auth.json"],
        env_vars: &["OPENAI_API_KEY"],
        login_hint: "codex login",
    },
    ProviderSpec {
        id: "grok",
        binary: "grok",
        status_args: None,
        auth_files: &[".grok/auth.json", ".config/grok/auth.json"],
        env_vars: &["XAI_API_KEY"],
        login_hint: "grok login",
    },
    ProviderSpec {
        id: "gemini",
        binary: "gemini",
        status_args: None,
        auth_files: &[".gemini/oauth_creds.json"],
        env_vars: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        login_hint: "gemini",
    },
    ProviderSpec {
        id: "agy",
        binary: "agy",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "agy",
    },
    ProviderSpec {
        id: "opencode",
        binary: "opencode",
        status_args: None,
        auth_files: &[".local/share/opencode/auth.json"],
        env_vars: &["OPENAI_API_KEY", "ANTHROPIC_API_KEY"],
        login_hint: "opencode auth login",
    },
    ProviderSpec {
        id: "cursor",
        binary: "cursor-agent",
        status_args: None,
        auth_files: &[],
        env_vars: &["CURSOR_API_KEY"],
        login_hint: "cursor-agent login",
    },
    ProviderSpec {
        id: "kiro",
        binary: "kiro-cli",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "kiro-cli login",
    },
    ProviderSpec {
        id: "pi",
        binary: "pi",
        status_args: None,
        // It takes many providers, so a missing key or file doesn't show it is signed out.
        auth_files: &[],
        env_vars: &[],
        login_hint: "pi",
    },
    ProviderSpec {
        id: "copilot",
        binary: "copilot",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "copilot login",
    },
    ProviderSpec {
        id: "fx",
        binary: "fx",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "fx login",
    },
    ProviderSpec {
        id: "droid",
        binary: "droid",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "droid",
    },
    ProviderSpec {
        id: "qwen-code",
        binary: "qwen",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "qwen",
    },
    ProviderSpec {
        id: "kimi",
        binary: "kimi",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "kimi login",
    },
    ProviderSpec {
        id: "goose",
        binary: "goose",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "goose configure",
    },
    ProviderSpec {
        id: "codebuddy",
        binary: "codebuddy",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "codebuddy",
    },
    ProviderSpec {
        id: "omp",
        binary: "omp",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "omp",
    },
    ProviderSpec {
        id: "cline",
        binary: "cline",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "cline auth",
    },
    ProviderSpec {
        id: "kilo",
        binary: "kilo",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "kilo auth login",
    },
    ProviderSpec {
        id: "devin",
        binary: "devin",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "devin auth login",
    },
    ProviderSpec {
        id: "hermes",
        binary: "hermes",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "hermes model",
    },
    ProviderSpec {
        id: "aug",
        binary: "auggie",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "auggie auth login",
    },
    ProviderSpec {
        id: "mimo-code",
        binary: "mimo",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "mimo auth login",
    },
    ProviderSpec {
        id: "dsh",
        binary: "dsh",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "dsh web",
    },
    ProviderSpec {
        id: "qoder-cn",
        binary: "qoderclicn",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "qoderclicn",
    },
    ProviderSpec {
        id: "opencode2",
        binary: "opencode2",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "opencode2 auth login",
    },
    ProviderSpec {
        id: "crush",
        binary: "crush",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "crush login",
    },
    ProviderSpec {
        id: "minimax-code",
        binary: "mcode",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "mcode login",
    },
    ProviderSpec {
        id: "ante",
        binary: "ante-acp",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "ante-acp --login",
    },
    ProviderSpec {
        id: "autohand",
        binary: "autohand",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "autohand --login",
    },
    ProviderSpec {
        id: "command-code",
        binary: "command-code",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "command-code login",
    },
    ProviderSpec {
        id: "mistral-vibe",
        binary: "vibe-acp",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "vibe-acp --setup",
    },
    ProviderSpec {
        id: "qoder",
        binary: "qodercli",
        status_args: None,
        auth_files: &[],
        env_vars: &[],
        login_hint: "qodercli login",
    },
    ProviderSpec {
        id: "muse",
        binary: "muse",
        status_args: None,
        auth_files: &[],
        env_vars: &["MUSE_API_KEY", "META_API_KEY"],
        login_hint: "muse login",
    },
    ProviderSpec {
        id: "amp",
        binary: "amp",
        status_args: None,
        auth_files: &[".local/share/amp/secrets.json"],
        env_vars: &["AMP_API_KEY"],
        login_hint: "amp login",
    },
    ProviderSpec {
        id: "reasonix",
        binary: "reasonix",
        status_args: None,
        auth_files: &[".reasonix/config.json"],
        env_vars: &["REASONIX_API_KEY", "DEEPSEEK_API_KEY"],
        login_hint: "reasonix setup",
    },
    ProviderSpec {
        id: "openrouter",
        binary: "opencode",
        status_args: None,
        auth_files: &[".local/share/opencode/auth.json"],
        env_vars: &["OPENROUTER_API_KEY"],
        login_hint: "Set OPENROUTER_API_KEY or configure OpenRouter in Settings",
    },
    ProviderSpec {
        id: "huggingface",
        binary: "opencode",
        status_args: None,
        auth_files: &[".cache/huggingface/token"],
        env_vars: &["HF_TOKEN"],
        login_hint: "Set HF_TOKEN or configure Hugging Face in Settings",
    },
];

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct ProviderProbeCache {
    entries: Mutex<(u64, Vec<HostProviderStatus>)>,
}

pub(crate) fn is_ready(agent: &HostProviderStatus) -> bool {
    agent.installed && !matches!(agent.auth_state, AuthState::SignedOut | AuthState::Expired)
}

impl Default for ProviderProbeCache {
    fn default() -> Self {
        Self {
            entries: Mutex::new((0, Vec::new())),
        }
    }
}

impl ProviderProbeCache {
    pub fn probe(&self, host_label: &str, refresh: bool) -> Vec<HostProviderStatus> {
        let now = now_ms();
        if !refresh {
            let guard = lock(&self.entries);
            if !guard.1.is_empty() && now.saturating_sub(guard.0) < CACHE_TTL_MS {
                return guard.1.clone();
            }
        }
        let fresh = probe_all(host_label, now);
        let mut guard = lock(&self.entries);
        *guard = (now, fresh.clone());
        fresh
    }

    /// One agent, for a start. The others aren't asked, and neither is this one when it was signed in a moment ago: its
    /// own program says so if it no longer is.
    pub(crate) fn one(&self, host_label: &str, id: &str) -> Option<HostProviderStatus> {
        let now = now_ms();
        let (at, known) = {
            let entries = lock(&self.entries);
            let known = entries.1.iter().find(|status| status.id == id).cloned();
            (entries.0, known)
        };
        if now.saturating_sub(at) < CACHE_TTL_MS {
            return known;
        }
        let spec = SPECS.iter().find(|spec| spec.id == id)?;
        if let Some(known) = known.filter(|status| status.auth_state == AuthState::SignedIn) {
            if find_in_path(spec.binary).is_some() {
                return Some(known);
            }
        }
        Some(probe_one(
            spec,
            host_label,
            home_dir().as_deref(),
            now,
            false,
        ))
    }

    /// The agent that was asked for, when it is installed here and not signed out. Without a name, the first such one
    /// that `fits`.
    pub(crate) fn ready(
        &self,
        host_label: &str,
        wanted: &str,
        fits: impl Fn(EngineKind) -> bool,
    ) -> Option<EngineKind> {
        if wanted.is_empty() {
            let agents = self.probe(host_label, false);
            return EngineKind::ALL.into_iter().find(|kind| {
                fits(*kind)
                    && agents
                        .iter()
                        .any(|agent| agent.id == kind.id() && is_ready(agent))
            });
        }
        EngineKind::ALL
            .into_iter()
            .find(|kind| kind.id() == wanted && fits(*kind))
            .filter(|kind| {
                self.one(host_label, kind.id())
                    .is_some_and(|agent| is_ready(&agent))
            })
    }

    #[cfg(test)]
    pub fn set_test_statuses(&self, statuses: Vec<HostProviderStatus>) {
        let mut guard = lock(&self.entries);
        *guard = (now_ms(), statuses);
    }
}

pub(crate) fn find_in_path(binary: &str) -> Option<PathBuf> {
    for dir in std::env::split_paths(&crate::engine::run_env::usual_path()) {
        // First on Windows: npm puts a shell script with the bare name next to the .cmd file.
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            let candidate = dir.join(format!("{binary}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let candidate = dir.join(binary);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

fn run_with_timeout(program: &Path, args: &[&str], timeout: Duration) -> Option<(i32, String)> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    crate::host::runs::processes::hide_console(&mut command);
    let mut child = command.spawn().ok()?;

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child.wait_with_output().ok()?;
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                if text.trim().is_empty() {
                    text = String::from_utf8_lossy(&out.stderr).into_owned();
                }
                return Some((status.code().unwrap_or(-1), text));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }
}

/// What an agent's program prints about itself, such as its models.
pub(crate) fn ask_cli(program: &Path, args: &[&str]) -> Option<String> {
    let (code, text) = run_with_timeout(program, args, Duration::from_secs(8))?;
    (code == 0).then_some(text)
}

fn sanitize_version(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|line| !line.is_empty())?;
    let trimmed: String = line.chars().filter(|c| !c.is_control()).take(64).collect();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Pure classifier for CLI status output. Never returns the raw text.
pub fn classify_auth_output(exit_code: i32, output: &str) -> AuthState {
    let lower = output.to_ascii_lowercase();
    if lower.contains("expired")
        || lower.contains("re-authenticate")
        || lower.contains("token invalid")
    {
        return AuthState::Expired;
    }
    if lower.contains("not logged in")
        || lower.contains("logged out")
        || lower.contains("signed out")
        || lower.contains("unauthenticated")
        || lower.contains("\"logged_in\":false")
        || lower.contains("\"logged_in\": false")
        || lower.contains("\"loggedin\":false")
        || lower.contains("\"loggedin\": false")
    {
        return AuthState::SignedOut;
    }
    if exit_code == 0
        && (lower.contains("logged in")
            || lower.contains("signed in")
            || lower.contains("authenticated")
            || lower.contains("\"logged_in\":true")
            || lower.contains("\"logged_in\": true")
            || lower.contains("\"loggedin\":true")
            || lower.contains("\"loggedin\": true"))
    {
        return AuthState::SignedIn;
    }
    if exit_code == 0 {
        AuthState::SignedIn
    } else {
        AuthState::Unknown
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn has_local_auth_indicator(spec: &ProviderSpec, home: Option<&Path>) -> bool {
    // Check env var name *presence* only — never inspect or return values.
    if spec
        .env_vars
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|val| !val.is_empty()))
    {
        return true;
    }
    // Check auth file *existence* only — never read contents.
    if let Some(home) = home {
        if spec.auth_files.iter().any(|rel| home.join(rel).is_file()) {
            return true;
        }
    }
    false
}

fn probe_one(
    spec: &ProviderSpec,
    host_label: &str,
    home: Option<&Path>,
    now: u64,
    with_version: bool,
) -> HostProviderStatus {
    let Some(binary_path) = find_in_path(spec.binary) else {
        return HostProviderStatus {
            id: spec.id.to_owned(),
            installed: false,
            version: None,
            auth_state: AuthState::SignedOut,
            checked_at_ms: now,
            setup_hint: Some(format!("Install `{}` on {host_label}", spec.binary)),
        };
    };

    let version = with_version
        .then(|| run_with_timeout(&binary_path, &["--version"], PROBE_TIMEOUT))
        .flatten()
        .filter(|(code, _)| *code == 0)
        .and_then(|(_, text)| sanitize_version(&text));

    let auth_state = if let Some(status_args) = spec.status_args {
        match run_with_timeout(&binary_path, status_args, PROBE_TIMEOUT) {
            Some((code, text)) => {
                let classified = classify_auth_output(code, &text);
                if classified == AuthState::Unknown && has_local_auth_indicator(spec, home) {
                    AuthState::SignedIn
                } else {
                    classified
                }
            }
            None => {
                if has_local_auth_indicator(spec, home) {
                    AuthState::SignedIn
                } else {
                    AuthState::Unknown
                }
            }
        }
    } else if has_local_auth_indicator(spec, home) {
        AuthState::SignedIn
    } else if !spec.auth_files.is_empty() || !spec.env_vars.is_empty() {
        AuthState::SignedOut
    } else {
        AuthState::Unknown
    };

    let setup_hint = match auth_state {
        AuthState::SignedOut | AuthState::Expired => {
            Some(format!("Run `{}` on {host_label}", spec.login_hint))
        }
        AuthState::SignedIn | AuthState::Unknown => None,
    };

    HostProviderStatus {
        id: spec.id.to_owned(),
        installed: true,
        version,
        auth_state,
        checked_at_ms: now,
        setup_hint,
    }
}

/// Asks all of them at once, so the slowest one is all there is to wait for.
pub fn probe_all(host_label: &str, now: u64) -> Vec<HostProviderStatus> {
    let home = home_dir();
    let home = home.as_deref();
    std::thread::scope(|scope| {
        let asked: Vec<_> = SPECS
            .iter()
            .map(|spec| scope.spawn(move || probe_one(spec, host_label, home, now, true)))
            .collect();
        asked
            .into_iter()
            .filter_map(|one| one.join().ok())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_auth_states_without_leaking_text() {
        assert_eq!(
            classify_auth_output(0, "{\"loggedIn\": true}"),
            AuthState::SignedIn
        );
        assert_eq!(
            classify_auth_output(0, "Logged in using ChatGPT"),
            AuthState::SignedIn
        );
        assert_eq!(
            classify_auth_output(1, "Not logged in"),
            AuthState::SignedOut
        );
        assert_eq!(
            classify_auth_output(0, "{\"logged_in\": false}"),
            AuthState::SignedOut
        );
        assert_eq!(
            classify_auth_output(1, "Session expired; please re-authenticate"),
            AuthState::Expired
        );
        assert_eq!(classify_auth_output(2, "unknown flag"), AuthState::Unknown);
    }

    #[test]
    fn sanitizes_version_strings() {
        assert_eq!(
            sanitize_version("claude 1.2.3\nmore info"),
            Some("claude 1.2.3".into())
        );
        assert_eq!(sanitize_version("   \n\t "), None);
    }
}
