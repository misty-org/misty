// Orca shared/source-control/checks/logs/{check-job-log-tail-slice,
// check-job-log-excerpt}.ts and main/github/client/check/check-job-log-download.ts.
// MIT, Copyright (c) 2026 Lovecast Inc., see NOTICE.
use super::{augmented_cli_path, Duration, Path, Serialize, Source, Stdio};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
use tokio::io::AsyncReadExt;

const DOWNLOAD_MAX: u64 = 64 * 1024 * 1024;
const LIMIT: usize = 16 * 1024;
const EARLIER: &str = "… earlier errors …";
static ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)##\[error\]|::error\b|\berror:|FAILED|exit code|ENOENT|EACCES|panic:|AssertionError",
    )
    .unwrap()
});
static ANSI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b\r\n]*(?:\x07|\x1b\\)?|[\p{Cf}\x00-\x08\x0b-\x1f\x7f-\x9f]").unwrap()
});
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:[\w-]*(?:token|password|secret|api[_-]?key|authorization|cookie)["']?\s*[:=]\s*[^\r\n]+|(?:gh[pousr]_|github_pat_|glpat-|sk-)[a-z0-9_-]{12,}|https?://[^/\s@]+@|https?://[^\s?]+\?[^\s]+)"#).unwrap()
});

#[derive(Serialize, Debug)]
pub(super) struct Excerpt {
    pub text: String,
    pub truncated: bool,
}

fn tail(text: &str, bytes: usize) -> &str {
    let mut start = text.len().saturating_sub(bytes);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

pub(super) fn excerpt(text: &str) -> Option<Excerpt> {
    // Keep bounded line references even when every byte is a newline.
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut recent = Vec::new();
    let mut earlier = BTreeMap::new();
    let mut previous = None;
    let mut preceding = None;
    let mut following = 0;
    let mut count = 0usize;
    for (index, line) in normalized.trim_end_matches('\n').rsplit('\n').enumerate() {
        count += 1;
        if index < 200 {
            recent.push(line);
        }
        if index < 100 {
            continue;
        }
        let marker = ERROR.is_match(line);
        if marker {
            for (key, value) in [previous, preceding].into_iter().flatten() {
                if earlier.len() < 30 {
                    earlier.insert(key, value);
                }
            }
            following = 3;
        }
        if following > 0 && earlier.len() < 30 {
            earlier.insert(index, line);
            following -= 1;
        }
        if earlier.len() == 30 && index >= 199 {
            break;
        }
        preceding = previous;
        previous = Some((index, line));
    }
    let mut clipped = count > recent.len();
    let mut raw = String::new();
    if !earlier.is_empty() {
        clipped = true;
        recent.truncate(100);
        for line in earlier.values().rev() {
            raw.push_str(tail(line, LIMIT));
            raw.push('\n');
        }
        raw.push_str(EARLIER);
        raw.push('\n');
    }
    // Strip ANSI, bidirectional controls and common credentials before IPC.
    // Never send raw provider errors, CLI stderr or a complete download.
    let clean = |value: &str| {
        SECRET
            .replace_all(&ANSI.replace_all(value, ""), "[redacted]")
            .into_owned()
    };
    let prefix = clean(&raw);
    let prefix = tail(&prefix, LIMIT);
    let mut output = String::new();
    for line in recent.iter().rev() {
        if line.len() > LIMIT {
            clipped = true;
        }
        output.push_str(tail(line, LIMIT));
        output.push('\n');
    }
    let clean = clean(&output);
    let body = clean.trim_end();
    let last = tail(body, LIMIT - prefix.len());
    let text = format!("{prefix}{last}");
    if text.trim().is_empty() {
        return None;
    }
    Some(Excerpt {
        text,
        truncated: clipped || last.len() != body.len(),
    })
}

pub(super) async fn fetch(ci: &Source, cwd: &Path, id: u64) -> Option<Excerpt> {
    let (program, host) = ci.provider();
    let path = ci.job_path(id, false);
    let mut process = tokio::process::Command::new(program)
        .args(["api", "--hostname", host, &path])
        .current_dir(cwd)
        .env("PATH", augmented_cli_path())
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GH_REPO")
        .env_remove("GITLAB_REPO")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let bytes = tokio::time::timeout(Duration::from_secs(20), async {
        let mut data = Vec::new();
        process
            .stdout
            .take()?
            .take(DOWNLOAD_MAX + 1)
            .read_to_end(&mut data)
            .await
            .ok()?;
        if data.len() as u64 > DOWNLOAD_MAX || !process.wait().await.ok()?.success() {
            return None;
        }
        Some(data)
    })
    .await
    .ok()??;
    tokio::task::spawn_blocking(move || excerpt(&String::from_utf8_lossy(&bytes)))
        .await
        .ok()?
}
