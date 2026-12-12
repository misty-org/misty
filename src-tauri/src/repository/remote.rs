const MOST_URL: usize = 2048;
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "a thread's base names the branch it started from")
)]
const MOST_BRANCH: usize = 255;
const MOST_HOST: usize = 253;

struct Remote {
    host: String,
    path: String,
}

fn plain(text: &str, most: usize) -> bool {
    !text.is_empty()
        && text.len() <= most
        && !text.starts_with('-')
        && !text.contains("::")
        && !text
            .chars()
            .any(|c| c <= ' ' || c == '\u{7f}' || c == '\\' || c == '%')
}

fn host_fine(host: &str) -> bool {
    let mut chars = host.chars();
    host.len() <= MOST_HOST
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

fn user_fine(user: &str) -> bool {
    !user.is_empty()
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-'))
}

fn path_of(path: &str) -> Option<String> {
    let path = path.trim_matches('/');
    (!path.is_empty() && !path.starts_with('-')).then(|| path.to_owned())
}

fn parse_url(scheme: &str, rest: &str) -> Option<Remote> {
    if rest.contains(['?', '#']) {
        return None;
    }
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host_port = match authority.rsplit_once('@') {
        Some((user, host_port)) => {
            if scheme != "ssh" || !user_fine(user) {
                return None;
            }
            host_port
        }
        None => authority,
    };
    let host = match host_port.split_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            host
        }
        None => host_port,
    };
    if !host_fine(host) {
        return None;
    }
    Some(Remote {
        host: host.to_ascii_lowercase(),
        path: path_of(path)?,
    })
}

fn parse_scp(raw: &str) -> Option<Remote> {
    let (left, right) = raw.split_once(':')?;
    if left.contains('/') || right.starts_with(':') {
        return None;
    }
    let host = match left.split_once('@') {
        Some((user, host)) if user_fine(user) => host,
        Some(_) => return None,
        None => left,
    };
    if host.len() < 2 || !host_fine(host) {
        return None;
    }
    let path = right.trim_matches('/');
    let path = path.strip_prefix("~/").unwrap_or(path);
    Some(Remote {
        host: host.to_ascii_lowercase(),
        path: path_of(path)?,
    })
}

fn parse(raw: &str) -> Option<Remote> {
    if !plain(raw, MOST_URL) {
        return None;
    }
    match raw.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_ascii_lowercase();
            matches!(scheme.as_str(), "https" | "ssh")
                .then(|| parse_url(&scheme, rest))
                .flatten()
        }
        None => parse_scp(raw),
    }
}

pub(crate) fn checked_url(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    parse(raw)
        .map(|_| raw.to_owned())
        .ok_or_else(|| "That isn't a repository address Misty can use.".to_string())
}

pub(crate) fn remote_key(raw: &str) -> Option<String> {
    let remote = parse(raw.trim())?;
    let path = remote.path.trim_end_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    Some(format!("{}/{path}", remote.host))
}

pub(crate) fn host_of(raw: &str) -> Option<String> {
    parse(raw.trim()).map(|remote| remote.host)
}

pub(crate) fn repository_name(raw: &str) -> Option<String> {
    let key = remote_key(raw)?;
    let name = key.rsplit('/').next()?;
    let fine = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    fine.then(|| name.to_owned())
}

pub(crate) fn checked_commit(commit: &str) -> Result<&str, String> {
    let fine = matches!(commit.len(), 40 | 64)
        && commit
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    fine.then_some(commit)
        .ok_or_else(|| "That isn't a commit Misty can start a thread from.".to_string())
}

#[cfg_attr(
    not(test),
    allow(dead_code, reason = "a thread's base names the branch it started from")
)]
pub(crate) fn checked_branch(branch: &str) -> Result<&str, String> {
    let fine = plain(branch, MOST_BRANCH)
        && !branch.contains(['~', '^', ':', '?', '*', '['])
        && !branch.contains("..")
        && !branch.contains("@{")
        && !branch.contains("//")
        && !branch.starts_with('/')
        && !branch.ends_with('/')
        && !branch.ends_with('.')
        && !branch.ends_with(".lock")
        && branch != "@"
        && branch.split('/').all(|part| !part.starts_with('.'));
    fine.then_some(branch)
        .ok_or_else(|| "That isn't a branch name Git takes.".to_string())
}
