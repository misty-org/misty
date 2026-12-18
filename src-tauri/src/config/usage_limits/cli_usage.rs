// Adapted from Orca src/main/rate-limits/providers/{antigravity,grok}
// (antigravity-usage-command, antigravity-usage-response, grok-cli-usage, grok-usage-result).
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
//
// Reads use each installed CLI's dedicated usage subcommand after a person confirms.
// When `grok usage --json` reports unsupported, Grok falls back to the local xAI billing
// session in `~/.grok/auth.json`. Last-good window percentages persist locally in `misty.db`
// without any account emails or tokens.
use super::store::GoodData;
use super::{
    clamp_f64, grok, net, system_now_ms, timestamp_ms, LimitWindow, ProviderLimits, KIND_OTHER,
    KIND_SESSION, KIND_WEEKLY, REFRESH_MIN_INTERVAL_MS, SESSION_WINDOW_SECONDS,
    WEEKLY_WINDOW_SECONDS,
};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Provider {
    Grok,
    Antigravity,
}

impl Provider {
    fn parse(id: &str) -> Result<Self, String> {
        match id {
            "grok" => Ok(Self::Grok),
            "agy" => Ok(Self::Antigravity),
            _ => Err("This CLI does not support usage checks.".into()),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Grok => "grok",
            Self::Antigravity => "agy",
        }
    }

    fn report(self, status: &str) -> ProviderLimits {
        ProviderLimits {
            id: self.id().into(),
            status: status.into(),
            plan: None,
            windows: Vec::new(),
            credits: None,
            using_overage: None,
            fetched_at: None,
            error: None,
            source: format!("{} usage", self.id()),
        }
    }

    fn report_error(self, status: &str, error: Option<String>) -> ProviderLimits {
        let mut row = self.report(status);
        row.error = error;
        row
    }
}

fn label(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    // No CLI diagnostic prose, e-mail addresses or control sequences in the renderer.
    (!text.is_empty()
        && text.chars().count() <= 64
        && !text.contains('@')
        && !text.chars().any(char::is_control))
    .then(|| text.into())
}

fn parse_grok(output: &str) -> Option<ProviderLimits> {
    let value: Value =
        serde_json::from_str(output.get(output.find('{')?..=output.rfind('}')?)?).ok()?;
    if value["status"] != "ok" {
        return None;
    }
    let used_percent = clamp_f64(value["usedPercent"].as_f64()?);
    let monthly = value["period"]
        .as_str()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("monthly"));
    let mut row = Provider::Grok.report("ok");
    row.plan = label(&value["plan"]);
    row.windows.push(LimitWindow {
        id: if monthly { "monthly" } else { "weekly" }.into(),
        label: Some(if monthly { "Monthly" } else { "Weekly" }.into()),
        kind: if monthly { KIND_OTHER } else { KIND_WEEKLY }.into(),
        used_percent,
        window_seconds: Some(if monthly {
            30 * 86400
        } else {
            WEEKLY_WINDOW_SECONDS
        }),
        resets_at: timestamp_ms(&value["resetsAt"]).filter(|ms| *ms > 0),
        status: None,
    });
    Some(row)
}

fn parse_agy(output: &str) -> Option<ProviderLimits> {
    let mut row = Provider::Antigravity.report("ok");
    let mut found = false;
    for value in output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
    {
        if value["num_turns"].as_u64().is_some_and(|turns| turns > 0)
            || value["denied_actions"]
                .as_array()
                .is_some_and(|arr| !arr.is_empty())
            || value["conversation_id"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
        {
            return None;
        }
        if found || value["status"] != "SUCCESS" || value["command"]["name"] != "usage" {
            continue;
        }
        let groups = value["command"]["data"]["groups"].as_array()?;
        found = true;
        for group in groups {
            let Some(group_name) = label(&group["name"]) else {
                continue;
            };
            let Some(buckets) = group["buckets"].as_array() else {
                continue;
            };
            let enabled: Vec<_> = buckets
                .iter()
                .filter(|bucket| bucket["disabled"] != true)
                .collect();
            for bucket in &enabled {
                let (Some(id), Some(remaining)) =
                    (label(&bucket["id"]), bucket["remaining_fraction"].as_f64())
                else {
                    continue;
                };
                if row.windows.len() >= 64 || row.windows.iter().any(|w| w.id == id) {
                    continue;
                }
                let (kind, window_seconds) = match bucket["window"].as_str() {
                    Some("weekly") => (KIND_WEEKLY, Some(WEEKLY_WINDOW_SECONDS)),
                    Some("5h") => (KIND_SESSION, Some(SESSION_WINDOW_SECONDS)),
                    _ => (KIND_OTHER, None),
                };
                let window = label(&bucket["name"]).or_else(|| label(&bucket["window"]));
                let name = match window {
                    Some(window) if enabled.len() > 1 => format!("{group_name} {window}"),
                    _ => group_name.clone(),
                };
                row.windows.push(LimitWindow {
                    id,
                    kind: kind.into(),
                    label: Some(name),
                    used_percent: clamp_f64(((1.0 - remaining) * 100.0).round()),
                    window_seconds,
                    resets_at: timestamp_ms(&bucket["reset_time"]).filter(|ms| *ms > 0),
                    status: None,
                });
            }
        }
        if row.windows.is_empty() && !groups.is_empty() {
            return None;
        }
    }
    if row.windows.is_empty() {
        row.status = "noQuota".into();
    }
    found.then_some(row)
}

fn grok_supports_usage(help: &str) -> bool {
    let mut in_commands = false;
    let mut saw_header = false;
    let mut fallback = false;
    for line in help.lines() {
        if line.trim().eq_ignore_ascii_case("commands:") {
            in_commands = true;
            saw_header = true;
        } else if !line.is_empty() && !line.starts_with([' ', '\t']) {
            in_commands = false;
        } else if line.split_whitespace().next() == Some("usage") {
            if in_commands {
                return true;
            }
            fallback = true;
        }
    }
    !saw_header && fallback
}

fn agy_supports_usage(version: &str) -> bool {
    let parts: Vec<_> = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<_, _>>()
        .unwrap_or_default();
    matches!(parts.as_slice(), [major, minor, patch] if (*major,*minor,*patch) >= (1,5,22))
}

const MAX_BYTES: u64 = 512 * 1024;
const MAX_STDERR_BYTES: u64 = 16 * 1024;

fn classify_failure(provider: Provider, stdout: &str, stderr: &str) -> &'static str {
    let lower = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    let offline = [
        "proxyconnect",
        "connection refused",
        "tcp connect",
        "failed to connect",
        "error sending request",
        "no such host",
        "network is unreachable",
        "timed out",
        "timeout",
        "dns",
        "offline",
        "proxy error",
    ];
    if offline.iter().any(|needle| lower.contains(needle)) {
        return "offline";
    }
    let unsupported = match provider {
        Provider::Grok => &[
            "can't show your plan's usage",
            "cannot show your plan's usage",
            "unknown command",
            "unknown subcommand",
            "unknown flag",
            "unrecognized",
        ][..],
        Provider::Antigravity => &[
            "unknown command",
            "unknown subcommand",
            "unknown flag",
            "unrecognized",
        ][..],
    };
    if unsupported.iter().any(|needle| lower.contains(needle)) {
        return "unsupported";
    }
    let signed_out = [
        "not signed in",
        "not logged in",
        "sign in",
        "logged out",
        "login required",
        "authentication required",
        "unauthenticated",
    ];
    if signed_out.iter().any(|needle| lower.contains(needle)) {
        return "signedOut";
    }
    "error"
}

async fn run(
    program: &Path,
    args: &[&str],
    seconds: u64,
    strip_proxy: bool,
) -> Result<(String, String, bool), &'static str> {
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .current_dir(dirs::home_dir().ok_or("error")?)
        .envs(crate::config::support::child_env())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("NO_COLOR", "1");
    if strip_proxy {
        net::strip_proxy_env(&mut command);
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    tokio::time::timeout(Duration::from_secs(seconds), async move {
        let mut child = command.spawn().map_err(|_| "error")?;
        let mut stdout = child.stdout.take().ok_or("error")?.take(MAX_BYTES + 1);
        let mut stderr = child.stderr.take().ok_or("error")?.take(MAX_STDERR_BYTES);
        let mut output = String::new();
        let mut err_bytes = Vec::new();
        let (out_res, err_res) = tokio::join!(
            stdout.read_to_string(&mut output),
            stderr.read_to_end(&mut err_bytes),
        );
        out_res.map_err(|_| "error")?;
        let _ = err_res;
        if output.len() > MAX_BYTES as usize {
            return Err("error");
        }
        let ok = child.wait().await.map_err(|_| "error")?.success();
        let err_text = String::from_utf8_lossy(&err_bytes).into_owned();
        Ok((output, err_text, ok))
    })
    .await
    .map_err(|_| "offline")?
}

async fn run_with_proxy_policy(
    provider: Provider,
    program: &Path,
    args: &[&str],
    seconds: u64,
) -> Result<(String, String), ProviderLimits> {
    let explicit = net::active_explicit_proxy();
    let attempt = run(program, args, seconds, false).await;
    match attempt {
        Ok((out, err, true)) => Ok((out, err)),
        Ok((out, err, false)) => {
            let combined = format!("{out}\n{err}");
            if net::is_proxy_auth_error(&combined) {
                return Err(provider.report_error("error", Some(net::PROXY_AUTH_MESSAGE.into())));
            }
            let status = classify_failure(provider, &out, &err);
            if status == "offline" {
                if let Some(host) = explicit {
                    return Err(provider.report_error(
                        "offline",
                        Some(net::explicit_proxy_offline_message(&host)),
                    ));
                }
                if net::has_inherited_proxy() {
                    if let Ok((out2, err2, ok2)) = run(program, args, seconds, true).await {
                        if ok2 {
                            return Ok((out2, err2));
                        }
                        let status2 = classify_failure(provider, &out2, &err2);
                        return Err(provider.report(status2));
                    }
                }
            }
            Err(provider.report(status))
        }
        Err(status) => {
            if status == "offline" {
                if let Some(host) = explicit {
                    return Err(provider.report_error(
                        "offline",
                        Some(net::explicit_proxy_offline_message(&host)),
                    ));
                }
            }
            Err(provider.report(status))
        }
    }
}

async fn grok_billing_fallback() -> ProviderLimits {
    let now = system_now_ms();
    match grok::read_auth(now) {
        grok::GrokAuthRead::Ok(session) => {
            if !grok::is_fresh(&session, now) {
                return Provider::Grok.report_error(
                    "signedOut",
                    Some("Grok sign-in expired. Run grok to refresh your session.".into()),
                );
            }
            grok::fetch_billing(&session).await
        }
        grok::GrokAuthRead::CursorIssued => Provider::Grok.report_error(
            "unsupported",
            Some("Grok usage is not available for Grok Build sign-ins yet.".into()),
        ),
        grok::GrokAuthRead::Missing => Provider::Grok.report_error(
            "signedOut",
            Some("Not signed in to Grok. Run grok to sign in.".into()),
        ),
        grok::GrokAuthRead::Error(msg) => Provider::Grok.report_error("error", Some(msg)),
    }
}

async fn read(provider: Provider) -> ProviderLimits {
    let Some(program) = crate::config::support::find_program(provider.id()) else {
        return provider.report("notInstalled");
    };
    if !program.is_absolute() {
        return provider.report("notInstalled");
    }
    #[cfg(windows)]
    if !program
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return provider.report("unsupported");
    }
    let mut row = match provider {
        Provider::Grok => {
            let cli_row = match run_with_proxy_policy(provider, &program, &["--help"], 5).await {
                Err(err_row) => err_row,
                Ok((help, _)) if !grok_supports_usage(&help) => provider.report("unsupported"),
                Ok(_) => match run_with_proxy_policy(provider, &program, &["usage", "--json"], 8).await {
                    Err(err_row) => err_row,
                    Ok((out, err)) => match parse_grok(&out) {
                        Some(parsed) => parsed,
                        None => provider.report(classify_failure(provider, &out, &err)),
                    },
                },
            };
            if cli_row.status == "unsupported" {
                return grok_billing_fallback().await;
            }
            cli_row
        }
        Provider::Antigravity => {
            let (ver, _) = match run_with_proxy_policy(provider, &program, &["--version"], 5).await
            {
                Ok(pair) => pair,
                Err(err_row) => return err_row,
            };
            if !agy_supports_usage(&ver) {
                return provider.report("unsupported");
            }
            let (out, err) = match run_with_proxy_policy(
                provider,
                &program,
                &["usage", "--output-format", "json"],
                30,
            )
            .await
            {
                Ok(pair) => pair,
                Err(err_row) => return err_row,
            };
            match parse_agy(&out) {
                Some(parsed) => parsed,
                None => return provider.report(classify_failure(provider, &out, &err)),
            }
        }
    };
    if row.status == "ok" || row.status == "noQuota" {
        row.fetched_at = Some(system_now_ms());
    }
    row
}

// Usage belongs to the CLI on this device. Don't persist extra account metadata
// or reuse a foreground reading in another Misty profile.
type Owner = (String, String);
type Cache = HashMap<(Owner, Provider), (i64, ProviderLimits)>;
static CACHE: LazyLock<parking_lot::Mutex<Cache>> = LazyLock::new(Default::default);
static RUNNING: Mutex<()> = Mutex::const_new(());

fn owner(window: &str) -> Option<Owner> {
    let profile = crate::browser::app_windows::window_state(window)?.profile;
    let account = crate::agents::run_control::windows::account_of_window(window)?;
    (!account.is_empty() && !profile.is_empty()).then_some((account, profile))
}

pub(super) fn cached(window: &str) -> Vec<ProviderLimits> {
    let Some(owner) = owner(window) else {
        return Vec::new();
    };
    let cache = CACHE.lock();
    [Provider::Antigravity, Provider::Grok]
        .into_iter()
        .map(|provider| {
            if let Some((_, row)) = cache.get(&(owner.clone(), provider)) {
                return row.clone();
            }
            if let Some(good) = super::load_cli_good(provider.id()) {
                let status = if good.windows.is_empty() {
                    "noQuota"
                } else {
                    "ok"
                };
                return ProviderLimits {
                    id: provider.id().into(),
                    status: status.into(),
                    plan: good.plan,
                    windows: good.windows,
                    credits: good.credits,
                    using_overage: good.using_overage,
                    fetched_at: Some(good.fetched_at),
                    error: None,
                    source: format!("{} usage", provider.id()),
                };
            }
            provider.report("noData")
        })
        .collect()
}

#[tauri::command]
pub async fn engine_check_cli_usage<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    provider: String,
    confirmed: bool,
) -> Result<ProviderLimits, String> {
    crate::project::person_window(&webview)?;
    let provider = Provider::parse(&provider)?;
    if !confirmed {
        return Err("Confirm the usage check first.".into());
    }
    let window = webview.label();
    let key = (
        owner(window).ok_or("This window has no account.")?,
        provider,
    );
    let _guard = RUNNING
        .try_lock()
        .map_err(|_| "A usage check is already running.")?;
    let now = system_now_ms();
    if let Some((checked, row)) = CACHE.lock().get(&key) {
        if now >= *checked && now - *checked < REFRESH_MIN_INTERVAL_MS {
            return Ok(row.clone());
        }
    }
    let row = read(provider).await;
    if owner(window).as_ref() != Some(&key.0) {
        return Err("The active profile changed.".into());
    }
    if row.status == "ok" || row.status == "noQuota" {
        super::save_cli_good(
            provider.id(),
            &GoodData {
                plan: row.plan.clone(),
                windows: row.windows.clone(),
                credits: row.credits.clone(),
                using_overage: row.using_overage,
                fetched_at: row.fetched_at.unwrap_or_else(system_now_ms),
            },
        );
    }
    let mut cache = CACHE.lock();
    if cache.len() >= 64 {
        if let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, (checked, _))| *checked)
            .map(|(key, _)| key.clone())
        {
            cache.remove(&oldest);
        }
    }
    cache.insert(key, (system_now_ms(), row.clone()));
    Ok(row)
}

#[cfg(test)]
#[path = "cli_usage_tests.rs"]
mod tests;
