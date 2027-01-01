pub(crate) use misty_agents::starts::skills_secrets::*;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use zeroize::Zeroizing;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedSkillEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub scope: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
}

fn updated_at(path: &Path) -> Option<u64> {
    let modified = misty_core::files::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?;
    Some(
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as u64,
    )
}

// Preserve the local CLI's actual invocation syntax and project precedence.
// Only the Skills view needs manifest paths. The composer catalog stays path-free.
fn engine_skills(engine: &str, home: &Path, project: Option<&Path>) -> Vec<SharedSkillEntry> {
    super::catalog::catalog_for(engine, home, project)
        .skills
        .into_iter()
        .map(|item| SharedSkillEntry {
            id: format!("{engine}:{}:{}", item.source, item.name),
            name: item.name,
            description: item.description,
            scope: item.source.to_owned(),
            path: item
                .path
                .as_deref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            insert: Some(item.insert),
            updated_at: item.path.as_deref().and_then(updated_at),
        })
        .collect()
}

fn parse_skill_md(path: &Path, scope: &str) -> Option<SharedSkillEntry> {
    let raw = misty_core::files::fs::read_to_string(path).ok()?;
    let mut name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("skill")
        .to_owned();
    let mut description = String::new();
    if let Some(rest) = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
    {
        if let Some(end) = rest.find("\n---") {
            for line in rest[..end].lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'');
                    if key == "name" && !val.is_empty() {
                        name = val.to_owned();
                    } else if key == "description" && !val.is_empty() {
                        description = val.to_owned();
                    }
                }
            }
        }
    }
    let id = format!("{scope}:{name}");
    Some(SharedSkillEntry {
        id,
        name,
        description,
        scope: scope.to_owned(),
        path: path.to_string_lossy().into_owned(),
        insert: None,
        updated_at: updated_at(path),
    })
}

fn scan_skills_root(root: &Path, scope: &str, out: &mut Vec<SharedSkillEntry>) {
    let Ok(entries) = misty_core::files::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let skill_md = entry.path().join("SKILL.md");
        if misty_core::files::fs::is_file(&skill_md) {
            if let Some(parsed) = parse_skill_md(&skill_md, scope) {
                out.push(parsed);
            }
        }
    }
}

#[tauri::command]
pub async fn skills_discover<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    folder: Option<String>,
    engine: Option<String>,
) -> Result<Vec<SharedSkillEntry>, String> {
    super::commands::person_window(&webview)?;
    if engine.as_deref().is_some_and(|id| !super::is_engine(id)) {
        return Err("That engine has no adapter.".into());
    }
    let account = crate::agents::run_control::windows::account_of_window(webview.label());
    let db = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let project = folder
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from);
        if let Some(dir) = project.as_deref() {
            let account = account.as_deref().ok_or("This window has no account.")?;
            if !dir.is_absolute()
                || dir
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir))
                || !super::store::is_linked(&db, account, dir)?
            {
                return Err("Choose a folder already linked to this profile.".into());
            }
            let real = misty_core::files::fs::canonicalize(dir)
                .map_err(|_| "Cannot open that linked folder.")?;
            if !super::store::is_linked(&db, account, &real)?
                || !misty_core::files::fs::is_dir(&real)
            {
                return Err("Choose a folder already linked to this profile.".into());
            }
        }
        if let Some(engine) = engine {
            let home = dirs::home_dir().ok_or("Misty can't find your home folder.")?;
            return Ok(engine_skills(&engine, &home, project.as_deref()));
        }
        let mut out = Vec::new();
        if let Some(home) = dirs::home_dir() {
            scan_skills_root(&home.join(".agents").join("skills"), "user", &mut out);
            scan_skills_root(&home.join(".claude").join("skills"), "user", &mut out);
        }
        if let Some(root) = project {
            scan_skills_root(&root.join(".agents").join("skills"), "project", &mut out);
            scan_skills_root(&root.join(".claude").join("skills"), "project", &mut out);
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    })
    .await
    .map_err(|err| err.to_string())?
}

// The CLI's selected account owns the chosen vault. Only the check command accepts a new
// reference from the settings UI.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceCheck {
    Ready,
    Invalid,
    Unavailable,
    Unreadable,
    Timeout,
}

async fn check_read(mut command: tokio::process::Command, header: bool) -> ReferenceCheck {
    use ReferenceCheck::*;
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
    else {
        return Unavailable;
    };
    let Some(output) = child.stdout.take() else {
        return Unreadable;
    };
    let mut bytes = Zeroizing::new(Vec::new());
    let max_size = 64 * 1024;
    if output
        .take(max_size + 1)
        .read_to_end(&mut bytes)
        .await
        .is_err()
        || bytes.len() > max_size as usize
    {
        return Unreadable;
    }
    if !matches!(child.wait().await, Ok(status) if status.success()) {
        return Unreadable;
    }
    match std::str::from_utf8(&bytes) {
        Ok(text)
            if !text.trim().is_empty()
                && !text.contains('\0')
                && !(header && text.chars().any(char::is_control)) =>
        {
            Ready
        }
        _ => Unreadable,
    }
}

// Use a distinct wire shape for an explicit account. Older hosts only accept
// a string, so they cannot silently check the default account instead.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum CheckTarget {
    Active(String),
    Named { account: String, reference: String },
}

impl CheckTarget {
    fn args(&self) -> Option<Vec<String>> {
        let reference = match self {
            Self::Active(reference) | Self::Named { reference, .. } => reference,
        };
        if !checked_reference(reference) {
            return None;
        }
        let mut args = op_args(reference).map(str::to_owned).to_vec();
        if let Self::Named { account, .. } = self {
            if account.len() > 253
                || !account
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                || !account
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return None;
            }
            args.insert(2, format!("--account={account}"));
        }
        Some(args)
    }
}

// Never return a value, an account identifier, a reference or CLI diagnostics.
#[tauri::command]
pub async fn onepassword_check(
    webview: tauri::Webview,
    reference: CheckTarget,
    header: bool,
) -> Result<ReferenceCheck, String> {
    super::commands::person_window(&webview)?;
    Ok(check_reference(&reference, header).await)
}

pub(super) async fn check_reference(reference: &CheckTarget, header: bool) -> ReferenceCheck {
    let Some(args) = reference.args() else {
        return ReferenceCheck::Invalid;
    };
    let mut command = tokio::process::Command::new("op");
    command.args(args);
    tokio::time::timeout(Duration::from_secs(45), check_read(command, header))
        .await
        .unwrap_or(ReferenceCheck::Timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onepassword_references_use_the_t3_grammar_and_keep_values_out_of_failures() {
        let good = "op://Private Vault/Service/Section 1/Token?attribute=otp";
        assert!(checked_reference(good));
        assert_eq!(
            op_args(good),
            ["--cache=false", "read", "--no-newline", good]
        );
        for invalid in [
            "op://Private/Service",
            "op://Private/Service\n/Token",
            "op://Private/Item/Field }} {{ op://Private/B/c",
            "op://Private/../Token",
            "--account=x",
            &format!("op://Private/Service/{}", "x".repeat(1024)),
        ] {
            assert!(!checked_reference(invalid));
        }
        for prefix in ["", "Bearer "] {
            let input = format!("{prefix}{good}");
            let (value, warnings) = resolve_op_string_with(&input, |value| {
                assert_eq!(value, good);
                Ok("ok".to_owned())
            });
            assert_eq!(value, format!("{prefix}ok"));
            assert!(warnings.is_empty());
            let (value, warnings) =
                resolve_op_string_with(&input, |_| Err("private detail".into()));
            assert_eq!(value, input);
            assert_eq!(warnings, [OP_FAILURE]);
        }
    }

    #[test]
    fn onepassword_named_check_passes_one_account_argument_and_keeps_active_default() {
        let reference = "op://Private/Docs/key";
        let target = |account: &str| CheckTarget::Named {
            account: account.into(),
            reference: reference.into(),
        };
        let legacy: CheckTarget = serde_json::from_value(serde_json::json!(reference)).unwrap();
        assert_eq!(legacy.args().unwrap(), op_args(reference));
        let signed_in: CheckTarget = serde_json::from_value(
            serde_json::json!({"account":"dev.1password.com","reference":reference}),
        )
        .unwrap();
        assert_eq!(
            signed_in.args().unwrap(),
            [
                "--cache=false",
                "read",
                "--account=dev.1password.com",
                "--no-newline",
                reference
            ]
        );
        assert!(target(&"a".repeat(253)).args().is_some());
        for invalid in [
            "",
            "-h",
            "team one",
            "dev\n",
            "_dev",
            "one;two",
            "a@b",
            &"a".repeat(254),
        ] {
            assert!(target(invalid).args().is_none());
        }
        assert!(serde_json::from_value::<CheckTarget>(
            serde_json::json!({"account":"dev","reference":reference,"value":"never"})
        )
        .is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn onepassword_status_never_returns_process_output() {
        for (text, header, status) in [
            ("private detail", true, ReferenceCheck::Ready),
            ("", false, ReferenceCheck::Unreadable),
            ("line\nbreak", true, ReferenceCheck::Unreadable),
        ] {
            let mut command = tokio::process::Command::new("/usr/bin/printf");
            command.args(["%s", text]);
            let result = check_read(command, header).await;
            assert_eq!(result, status);
            assert!(!serde_json::to_string(&result).unwrap().contains("private"));
        }
        let result = check_read(tokio::process::Command::new("/usr/bin/false"), false).await;
        assert_eq!(result, ReferenceCheck::Unreadable);
    }

    #[test]
    fn skills_manager_preserves_provider_spelling_and_paths() {
        let data = tempfile::tempdir().unwrap();
        let home = data.path();
        for relative in [
            ".claude/skills/review",
            ".grok/skills/triage",
            ".gemini/config/skills/analysis",
            "workspace/.agents/skills/review",
            ".agents/skills/review",
            ".codex/plugins/cache/pkg/1.0/skills/audit",
        ] {
            let dir = home.join(relative);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("SKILL.md"), "---\ndescription: Check work\n---\n").unwrap();
        }
        let codex = engine_skills("codex", home, None);
        let review = codex.iter().find(|entry| entry.name == "review").unwrap();
        assert_eq!(review.insert.as_deref(), Some("$review "));
        assert!(Path::new(&review.path).ends_with(".agents/skills/review/SKILL.md"));
        assert!(review.updated_at.is_some());
        assert!(codex
            .iter()
            .any(|skill| skill.scope == "plugin"
                && Path::new(&skill.path).ends_with("audit/SKILL.md")));
        let grok = engine_skills("grok", home, None);
        assert!(grok
            .iter()
            .any(|entry| entry.insert.as_deref() == Some("/triage ")));
        let agy = engine_skills("agy", home, None);
        assert!(agy
            .iter()
            .any(|entry| entry.insert.as_deref() == Some("/analysis ")));
        let workspace = engine_skills("codex", home, Some(&home.join("workspace")));
        assert!(workspace
            .iter()
            .any(|entry| entry.scope == "project" && entry.name == "review"));
        let claude = engine_skills("claude", home, None);
        assert_eq!(
            claude
                .iter()
                .find(|entry| entry.name == "review")
                .unwrap()
                .insert
                .as_deref(),
            Some("/review ")
        );
    }

    #[test]
    fn onepassword_references_in_mcp_env_and_headers_resolve_safely() {
        let mut server = serde_json::json!({
            "command": "npx",
            "env": {
                "API_KEY": "op://Dev/Linear/api-key",
                "PLAIN": "unchanged"
            },
            "headers": {
                "Authorization": "Bearer op://Dev/GitHub/token",
                "X-Broken": "op://Dev/Missing/secret"
            }
        });
        let warnings = resolve_server_secrets_with(&mut server, &mut |reference| match reference {
            "op://Dev/Linear/api-key" => Ok("lin_secret_123".to_owned()),
            "op://Dev/GitHub/token" => Ok("ghp_secret_456".to_owned()),
            other => Err(format!("not signed in for {other}")),
        });
        assert_eq!(server["env"]["API_KEY"], "lin_secret_123");
        assert_eq!(server["env"]["PLAIN"], "unchanged");
        assert_eq!(server["headers"]["Authorization"], "Bearer ghp_secret_456");
        assert_eq!(server["headers"]["X-Broken"], "op://Dev/Missing/secret");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("headers.X-Broken"));
    }
}
