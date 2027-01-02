//! Read-only discovery of local scheduled jobs so users can import them into Misty Automations
//! as local `Schedule -> Bot` or `Schedule -> Workflow` drafts:
//! - User `crontab -l`
//! - macOS `~/Library/LaunchAgents/*.plist` (or Linux `~/.config/systemd/user/*.timer`)
//! - `.github/workflows/*.yml` / `*.yaml` inside user-added Build repositories
//!
//! Security boundaries (`SECURITY.md`):
//! - Strictly read-only: never mutates crontab, LaunchAgents, systemd units, or repos.
//! - Rejects symlinks and protected directories (`check_root`).
//! - Strips `EnvironmentVariables` from plists and redacts secrets (`redact_secrets`) from every
//!   discovered command, name, or snippet before returning to the UI.

use std::path::{Path, PathBuf};
use std::process::Command;

use misty_agents::engine::redact::{clip, redact_secrets};
use misty_core::files::fs;
use serde::Serialize;
use tauri::State;

use crate::agents::shared_folders::{check_root, plain_path};
use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

const MAX_SCHEDULE_ITEMS: usize = 200;
const MAX_FILE_BYTES: u64 = 512 * 1024;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredLocalSchedule {
    pub id: String,
    pub source: String, // "crontab" | "launchd" | "systemd" | "github-actions"
    pub name: String,
    pub cron: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSchedulesDiscoverResponse {
    pub schedules: Vec<DiscoveredLocalSchedule>,
    pub warnings: Vec<String>,
}

fn expand_cron_macro(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "@hourly" => Some("0 * * * *"),
        "@daily" | "@midnight" => Some("0 0 * * *"),
        "@weekly" => Some("0 0 * * 0"),
        "@monthly" => Some("0 0 1 * *"),
        "@yearly" | "@annually" => Some("0 0 1 1 *"),
        _ => None,
    }
}

/// Parses `crontab -l` stdout into sanitized schedule entries, ignoring comments and env lines.
pub(crate) fn parse_crontab_text(text: &str) -> Vec<DiscoveredLocalSchedule> {
    let mut out = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Skip environment variable assignments (e.g., API_KEY=..., PATH=...) so secrets never leak.
        if let Some(first_tok) = line.split_whitespace().next() {
            if first_tok.contains('=') && !first_tok.starts_with('@') {
                continue;
            }
        }
        let (cron, cmd) = if line.starts_with('@') {
            let mut parts = line.splitn(2, char::is_whitespace);
            let macro_part = parts.next().unwrap_or("");
            let rest = parts.next().unwrap_or("").trim();
            let Some(expanded) = expand_cron_macro(macro_part) else {
                continue;
            };
            (expanded.to_owned(), rest.to_owned())
        } else {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() < 6 {
                continue;
            }
            (tokens[..5].join(" "), tokens[5..].join(" "))
        };
        if cmd.is_empty() {
            continue;
        }
        let redacted = clip(&redact_secrets(&cmd), 180);
        let name = redacted
            .split_whitespace()
            .next()
            .and_then(|tok| Path::new(tok).file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Cron job {}", idx + 1));
        out.push(DiscoveredLocalSchedule {
            id: format!("crontab:{}", idx + 1),
            source: "crontab".to_owned(),
            name: format!("Cron: {name}"),
            cron,
            summary: redacted,
            origin_path: None,
        });
    }
    out
}

fn extract_plist_tag(xml: &str, key: &str, tag: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let pos = xml.find(&needle)?;
    let after = &xml[pos + needle.len()..];
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = after.find(&open)? + open.len();
    let end = after[start..].find(&close)?;
    Some(after[start..start + end].trim().to_owned())
}

fn strip_plist_env_block(xml: &str) -> String {
    let needle = "<key>EnvironmentVariables</key>";
    let Some(start) = xml.find(needle) else {
        return xml.to_owned();
    };
    let rest = &xml[start..];
    let Some(end_dict) = rest.find("</dict>") else {
        return xml[..start].to_owned();
    };
    format!("{}{}", &xml[..start], &rest[end_dict + "</dict>".len()..])
}

/// Parses an XML macOS LaunchAgent `.plist` into a sanitized schedule if it has a timer/calendar interval.
pub(crate) fn parse_launchagent_plist(xml: &str, path: &Path) -> Option<DiscoveredLocalSchedule> {
    let safe_xml = strip_plist_env_block(xml);
    let label = extract_plist_tag(&safe_xml, "Label", "string")?;
    if label.starts_with("com.misty.") {
        return None;
    }
    let cron = if let Some(sec_str) = extract_plist_tag(&safe_xml, "StartInterval", "integer") {
        let secs: u64 = sec_str.parse().ok()?;
        let mins = (secs / 60).max(1);
        if mins < 60 {
            format!("*/{mins} * * * *")
        } else {
            let hours = (mins / 60).clamp(1, 23);
            format!("0 */{hours} * * *")
        }
    } else if safe_xml.contains("<key>StartCalendarInterval</key>") {
        let minute =
            extract_plist_tag(&safe_xml, "Minute", "integer").unwrap_or_else(|| "0".into());
        let hour = extract_plist_tag(&safe_xml, "Hour", "integer").unwrap_or_else(|| "*".into());
        let day = extract_plist_tag(&safe_xml, "Day", "integer").unwrap_or_else(|| "*".into());
        let weekday =
            extract_plist_tag(&safe_xml, "Weekday", "integer").unwrap_or_else(|| "*".into());
        format!("{minute} {hour} {day} * {weekday}")
    } else {
        return None;
    };
    let program = extract_plist_tag(&safe_xml, "Program", "string")
        .or_else(|| extract_plist_tag(&safe_xml, "ProgramArguments", "string"))
        .unwrap_or_else(|| label.clone());
    Some(DiscoveredLocalSchedule {
        id: format!("launchd:{label}"),
        source: "launchd".to_owned(),
        name: clip(&redact_secrets(&label), 80),
        cron,
        summary: clip(&redact_secrets(&program), 180),
        origin_path: Some(path.to_string_lossy().into_owned()),
    })
}

/// Parses a Linux systemd user `.timer` unit file into a schedule draft candidate.
pub(crate) fn parse_systemd_timer(text: &str, path: &Path) -> Option<DiscoveredLocalSchedule> {
    let mut description = None;
    let mut on_calendar = None;
    let mut unit = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("Description=") {
            description = Some(v.trim().to_owned());
        } else if let Some(v) = trimmed.strip_prefix("OnCalendar=") {
            on_calendar = Some(v.trim().to_owned());
        } else if let Some(v) = trimmed.strip_prefix("Unit=") {
            unit = Some(v.trim().to_owned());
        }
    }
    let cal = on_calendar?;
    let cron = match cal.to_ascii_lowercase().as_str() {
        "hourly" => "0 * * * *".to_owned(),
        "daily" => "0 0 * * *".to_owned(),
        "weekly" => "0 0 * * 0".to_owned(),
        "monthly" => "0 0 1 * *".to_owned(),
        _ => "0 9 * * *".to_owned(),
    };
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "timer".to_owned());
    let name = description.unwrap_or_else(|| stem.clone());
    let summary = format!(
        "systemd timer ({cal}){}",
        unit.map(|u| format!(" -> {u}")).unwrap_or_default()
    );
    Some(DiscoveredLocalSchedule {
        id: format!("systemd:{stem}"),
        source: "systemd".to_owned(),
        name: clip(&redact_secrets(&name), 80),
        cron,
        summary: clip(&redact_secrets(&summary), 180),
        origin_path: Some(path.to_string_lossy().into_owned()),
    })
}

/// Extracts scheduled `on.schedule[].cron` entries from a `.github/workflows/*.yml` file.
pub(crate) fn parse_github_actions_schedules(
    yaml: &str,
    path: &Path,
) -> Vec<DiscoveredLocalSchedule> {
    let mut workflow_name: Option<String> = None;
    let mut crons: Vec<String> = Vec::new();
    for line in yaml.lines() {
        let trimmed = line.trim();
        if workflow_name.is_none() && trimmed.starts_with("name:") {
            let val = trimmed
                .trim_start_matches("name:")
                .trim()
                .trim_matches(['"', '\'']);
            if !val.is_empty() {
                workflow_name = Some(val.to_owned());
            }
        }
        if let Some(rest) = trimmed
            .strip_prefix("- cron:")
            .or_else(|| trimmed.strip_prefix("cron:"))
        {
            let expr = rest
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(['"', '\'']);
            if expr.split_whitespace().count() == 5 {
                crons.push(expr.to_owned());
            }
        }
    }
    let file_label = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workflow.yml".to_owned());
    let base_name = workflow_name.unwrap_or_else(|| file_label.clone());
    crons
        .into_iter()
        .enumerate()
        .map(|(idx, cron)| DiscoveredLocalSchedule {
            id: format!("gha:{}:{idx}", path.to_string_lossy()),
            source: "github-actions".to_owned(),
            name: clip(&redact_secrets(&base_name), 80),
            cron,
            summary: format!("GitHub Actions schedule in {file_label}"),
            origin_path: Some(path.to_string_lossy().into_owned()),
        })
        .collect()
}

fn discover_local_schedules_blocking(
    protected: &[PathBuf],
    repo_paths: &[String],
) -> LocalSchedulesDiscoverResponse {
    let mut schedules = Vec::new();
    let mut warnings = Vec::new();
    let home = dirs::home_dir();

    // 1. User crontab (read-only)
    #[cfg(unix)]
    if let Ok(output) = Command::new("crontab")
        .arg("-l")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
    {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            schedules.extend(parse_crontab_text(&stdout));
        }
    }

    // 2. macOS LaunchAgents or Linux systemd user timers (read-only, rejecting symlinks)
    if let Some(home_dir) = home.as_deref() {
        #[cfg(target_os = "macos")]
        {
            let agents_dir = home_dir.join("Library").join("LaunchAgents");
            if let Ok(entries) = fs::read_dir(&agents_dir) {
                for entry in entries.flatten().take(120) {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("plist") {
                        continue;
                    }
                    let Ok(sym) = fs::symlink_metadata(&path) else {
                        continue;
                    };
                    if sym.file_type().is_symlink() || !sym.is_file() || sym.len() > MAX_FILE_BYTES
                    {
                        continue;
                    }
                    if let Ok(xml) = fs::read_to_string(&path) {
                        if let Some(item) = parse_launchagent_plist(&xml, &path) {
                            schedules.push(item);
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            let timers_dir = home_dir.join(".config").join("systemd").join("user");
            if let Ok(entries) = fs::read_dir(&timers_dir) {
                for entry in entries.flatten().take(120) {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("timer") {
                        continue;
                    }
                    let Ok(sym) = fs::symlink_metadata(&path) else {
                        continue;
                    };
                    if sym.file_type().is_symlink() || !sym.is_file() || sym.len() > MAX_FILE_BYTES
                    {
                        continue;
                    }
                    if let Ok(text) = fs::read_to_string(&path) {
                        if let Some(item) = parse_systemd_timer(&text, &path) {
                            schedules.push(item);
                        }
                    }
                }
            }
        }
    }

    // 3. `.github/workflows/*.yml` in added Build repos (validated & symlink-safe)
    for raw_repo in repo_paths.iter().take(50) {
        let trimmed = raw_repo.trim();
        if trimmed.is_empty() {
            continue;
        }
        let candidate = Path::new(trimmed);
        let Ok(sym) = fs::symlink_metadata(candidate) else {
            continue;
        };
        if sym.file_type().is_symlink() {
            continue;
        }
        let Ok(chosen) = misty_core::files::looks::chosen_folder(candidate) else {
            continue;
        };
        if !chosen.is_folder {
            continue;
        }
        let real_repo = plain_path(&chosen.real);
        if check_root(&real_repo, protected, home.as_deref()).is_err() {
            warnings.push("Skipped a protected repository path.".into());
            continue;
        }
        let workflows_dir = real_repo.join(".github").join("workflows");
        let Ok(dir_sym) = fs::symlink_metadata(&workflows_dir) else {
            continue;
        };
        if dir_sym.file_type().is_symlink() || !dir_sym.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&workflows_dir) {
            for entry in entries.flatten().take(40) {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext != "yml" && ext != "yaml" {
                    continue;
                }
                let Ok(file_sym) = fs::symlink_metadata(&path) else {
                    continue;
                };
                if file_sym.file_type().is_symlink()
                    || !file_sym.is_file()
                    || file_sym.len() > MAX_FILE_BYTES
                {
                    continue;
                }
                if let Ok(yaml) = fs::read_to_string(&path) {
                    schedules.extend(parse_github_actions_schedules(&yaml, &path));
                }
            }
        }
    }

    schedules.truncate(MAX_SCHEDULE_ITEMS);
    LocalSchedulesDiscoverResponse {
        schedules,
        warnings,
    }
}

/// Read-only inspection of user crontab, LaunchAgents / systemd timers, and `.github/workflows`
/// schedule definitions in added Build repos.
#[tauri::command]
pub async fn automation_local_schedules_discover(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    repo_paths: Option<Vec<String>>,
) -> Result<LocalSchedulesDiscoverResponse, String> {
    person_window(&webview)?;
    let protected = vec![state.environment.misty_dir()];
    let repos = repo_paths.unwrap_or_default();
    crate::files::blocking(move || Ok(discover_local_schedules_blocking(&protected, &repos))).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_crontab_and_strips_env_and_secrets() {
        let raw = r#"
# comment
OPENAI_API_KEY=sk-ant-api03-secret1234567890123456789012345
0 9 * * 1-5 /usr/local/bin/backup.sh --token ghp_1234567890abcdef1234567890abcdef1234
@daily /usr/bin/echo hello
"#;
        let items = parse_crontab_text(raw);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].cron, "0 9 * * 1-5");
        assert!(!items[0].summary.contains("ghp_1234567890"));
        assert_eq!(items[1].cron, "0 0 * * *");
    }

    #[test]
    fn parses_launchagent_plist_and_strips_environment_variables() {
        let xml = r#"
<plist><dict>
  <key>Label</key><string>com.example.sync</string>
  <key>Program</key><string>/usr/local/bin/sync</string>
  <key>StartInterval</key><integer>900</integer>
  <key>EnvironmentVariables</key><dict><key>SECRET_TOKEN</key><string>super-secret-value</string></dict>
</dict></plist>
"#;
        let item = parse_launchagent_plist(xml, Path::new("/tmp/com.example.sync.plist")).unwrap();
        assert_eq!(item.cron, "*/15 * * * *");
        assert!(!item.summary.contains("super-secret-value"));
    }

    #[test]
    fn parses_systemd_timer_and_github_actions_schedules() {
        let timer = "[Unit]\nDescription=Nightly cleanup\n[Timer]\nOnCalendar=daily\nUnit=cleanup.service\n";
        let t = parse_systemd_timer(timer, Path::new("/tmp/cleanup.timer")).unwrap();
        assert_eq!(t.cron, "0 0 * * *");
        assert_eq!(t.name, "Nightly cleanup");

        let gha = "name: Nightly Audit\non:\n  schedule:\n    - cron: '30 2 * * *'\n";
        let g = parse_github_actions_schedules(gha, Path::new("/repo/.github/workflows/audit.yml"));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "Nightly Audit");
        assert_eq!(g[0].cron, "30 2 * * *");
    }
}
