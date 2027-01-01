use std::{fs, path::Path};

use anyhow::{bail, Context, Result};

pub const TYPES: &[&str] = &[
    "feat", "fix", "refactor", "perf", "docs", "test", "build", "ci", "chore", "style", "revert",
];

const LEFT_TO_GIT: &[&str] = &["Merge ", "Revert \"", "fixup! ", "squash! ", "amend! "];

pub fn check_file(path: &Path) -> Result<()> {
    let message = fs::read_to_string(path)
        .with_context(|| format!("could not read the commit message at {}", path.display()))?;
    let Some(subject) = subject_of(&message) else {
        bail!("The commit message is empty.");
    };
    if let Err(problem) = check(subject) {
        bail!(
            "The commit's subject doesn't follow Conventional Commits: {problem}.\n\
             Write it as type(scope): what changed, for example \
             \"fix(calls): decode the call's room name\".\n\
             Types: {}.",
            TYPES.join(", ")
        );
    }
    Ok(())
}

pub fn subject_of(message: &str) -> Option<&str> {
    message
        .lines()
        .take_while(|line| !line.starts_with("# ------------------------ >8"))
        .find(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(str::trim_end)
}

pub fn check(subject: &str) -> Result<(), String> {
    if LEFT_TO_GIT.iter().any(|start| subject.starts_with(start)) {
        return Ok(());
    }
    let Some((head, description)) = subject.split_once(": ") else {
        return Err("it needs a type and scope, then \": \"".into());
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let Some((kind, scope)) = head.split_once('(') else {
        return Err("it needs a scope in parentheses after the type".into());
    };
    let Some(scope) = scope.strip_suffix(')') else {
        return Err("its scope needs a closing parenthesis".into());
    };
    if !TYPES.contains(&kind) {
        return Err(format!("\"{kind}\" isn't one of the types"));
    }
    let scope_ok = !scope.is_empty()
        && scope
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_/.".contains(c));
    if !scope_ok {
        return Err(format!(
            "the scope \"{scope}\" should be lowercase letters, digits, - _ / or ."
        ));
    }
    if description.trim().is_empty() || description.starts_with(' ') {
        return Err("it needs a description after \": \"".into());
    }
    if description.ends_with('.') {
        return Err("its description shouldn't end with a period".into());
    }
    Ok(())
}
