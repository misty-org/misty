//! Where skills are imported from: a folder on this computer, npx or a repository.

use super::*;

pub(super) fn is_forbidden_local_root(canon: &Path) -> bool {
    if canon.parent().is_none() {
        return true;
    }
    if misty_core::files::secrets::closed_to_agents(canon) {
        return true;
    }
    if let Some(misty_root) = misty_core::files::paths::misty_root_dir() {
        let misty_canon = std::fs::canonicalize(&misty_root).unwrap_or(misty_root);
        let shared_skills = misty_canon.join("shared").join("skills");
        if canon.starts_with(&misty_canon) && !canon.starts_with(&shared_skills) {
            return true;
        }
    }
    let lower = canon.to_string_lossy().to_ascii_lowercase();
    for blocked in [
        "/system",
        "/etc",
        "/private/etc",
        "/proc",
        "/sys",
        "/library/keychains",
        "/var/db",
    ] {
        if lower == blocked || lower.starts_with(&format!("{blocked}/")) {
            return true;
        }
    }
    if let Some(home) = dirs::home_dir() {
        for rel in ["Library/Keychains", ".ssh", ".aws", ".gnupg"] {
            let restricted = home.join(rel);
            let restricted_canon = std::fs::canonicalize(&restricted).unwrap_or(restricted);
            if canon.starts_with(&restricted_canon) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn validate_local_skills_folder(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.starts_with('-') {
        return Err("Enter a valid local folder path.".into());
    }
    let expanded = if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        dirs::home_dir()
            .ok_or_else(|| "Misty could not locate your home folder.".to_owned())?
            .join(rest)
    } else if trimmed == "~" {
        return Err(
            "Choose a specific skills folder rather than your whole home directory.".into(),
        );
    } else {
        PathBuf::from(trimmed)
    };
    if !expanded.is_absolute() {
        return Err("Enter a full path to a folder on this computer.".into());
    }
    if expanded
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Folder paths cannot contain `..` segments.".into());
    }
    let meta = std::fs::symlink_metadata(&expanded)
        .map_err(|_| "That folder does not exist on this computer.".to_owned())?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err("Choose an existing local folder (not a symlink or file).".into());
    }
    let canon = std::fs::canonicalize(&expanded)
        .map_err(|_| "Could not resolve that folder path.".to_owned())?;
    if is_forbidden_local_root(&canon) {
        return Err(
            "Misty does not import skills from system, keychain, or private data folders.".into(),
        );
    }
    Ok(canon)
}

pub(crate) fn scan_skills_directory(root: &Path) -> Result<Vec<ScannedSkillFile>, String> {
    let mut out = Vec::new();
    let mut seen_slugs = HashSet::new();
    walk_skills_dir(root, root, 0, &mut seen_slugs, &mut out);
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(out)
}

pub(super) fn walk_skills_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    seen_slugs: &mut HashSet<String>,
    out: &mut Vec<ScannedSkillFile>,
) {
    if depth > MAX_LOCAL_SCAN_DEPTH || out.len() >= MAX_LOCAL_SKILLS {
        return;
    }
    // Check for SKILL.md directly inside `dir`.
    for candidate in ["SKILL.md", "skill.md"] {
        let file = dir.join(candidate);
        let Ok(meta) = std::fs::symlink_metadata(&file) else {
            continue;
        };
        if !meta.file_type().is_file() || meta.len() > MAX_FILE_BYTES as u64 {
            continue;
        }
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let Ok(content) = String::from_utf8(bytes.clone()) else {
            continue;
        };
        let folder_name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("skill");
        let (name, description) = parse_skill_frontmatter(&content, folder_name);
        let slug = slugify_skill_name(&name);
        if !seen_slugs.insert(slug.clone()) {
            return;
        }
        let relative_path = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let (blocked, findings) = scan_skill_markdown(&content);
        out.push(ScannedSkillFile {
            slug,
            name,
            description,
            relative_path,
            sha256: sha256_hex(&bytes),
            content,
            blocked,
            findings,
        });
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_LOCAL_SKILLS {
            break;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if matches!(name, ".git" | "node_modules" | "target" | ".venv" | "dist")
            || (name.starts_with('.')
                && !matches!(name, ".agents" | ".claude" | ".codex" | ".skills"))
        {
            continue;
        }
        walk_skills_dir(root, &path, depth + 1, seen_slugs, out);
    }
}

pub(super) fn valid_package_spec(spec: &str) -> bool {
    !spec.is_empty()
        && spec.len() <= 200
        && !spec.starts_with('-')
        && !spec.contains("..")
        && !spec.contains('\\')
        && !spec.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(
                    c,
                    ';' | '|' | '&' | '$' | '`' | '(' | ')' | '<' | '>' | '\'' | '"' | '*' | '?'
                )
        })
}

pub(super) fn valid_skill_filter(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Parses an `npx skills` command, package spec, `skills.sh` URL, or `owner/repo` string
/// with strict character validation so nothing is ever interpolated into a shell.
pub(crate) fn parse_npx_source(raw: &str) -> Result<ParsedNpxSource, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(
            "Enter an npx skills command (for example, npx skills add owner/repo), a package name, or a GitHub URL."
                .into(),
        );
    }
    if trimmed.contains([';', '|', '&', '$', '`', '\n', '\r', '\0']) {
        return Err("That skill source contains unsupported shell characters.".into());
    }

    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut idx = 0usize;
    if tokens.get(idx).is_some_and(|t| *t == "npx") {
        idx += 1;
        while tokens
            .get(idx)
            .is_some_and(|t| matches!(*t, "-y" | "--yes"))
        {
            idx += 1;
        }
        if tokens
            .get(idx)
            .is_some_and(|t| *t == "skills" || t.starts_with("skills@"))
        {
            idx += 1;
        }
        if tokens
            .get(idx)
            .is_some_and(|t| matches!(*t, "add" | "install" | "i"))
        {
            idx += 1;
        }
    }

    let mut spec: Option<String> = None;
    let mut skill_filter: Option<String> = None;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if tok == "--skill" || tok == "-s" {
            let val = tokens
                .get(idx + 1)
                .ok_or_else(|| "Missing skill name after --skill.".to_owned())?;
            if !valid_skill_filter(val) {
                return Err("That --skill filter contains unsupported characters.".into());
            }
            skill_filter = Some((*val).to_owned());
            idx += 2;
            continue;
        }
        if let Some(val) = tok.strip_prefix("--skill=") {
            if !valid_skill_filter(val) {
                return Err("That --skill filter contains unsupported characters.".into());
            }
            skill_filter = Some(val.to_owned());
            idx += 1;
            continue;
        }
        if matches!(tok, "-y" | "--yes" | "-g" | "--global") {
            idx += 1;
            continue;
        }
        if tok == "-a" || tok == "--agent" {
            // Skip optional agent flag from pasted npx commands (Misty manages target engines itself).
            idx += 2;
            continue;
        }
        if tok.starts_with('-') {
            return Err(format!("Unsupported flag `{tok}` in skill source."));
        }
        if spec.is_none() {
            spec = Some(tok.to_owned());
            idx += 1;
        } else {
            return Err("Provide a single skill package or repository source.".into());
        }
    }

    let spec = spec.ok_or_else(|| {
        "Include a skill package or repository (for example, npx skills add owner/repo).".to_owned()
    })?;
    if !valid_package_spec(&spec) {
        return Err("That skill package or URL contains unsupported characters.".into());
    }

    // Handle https://skills.sh/<owner>/<repo>(/<skill>) cleanly.
    let mut github_url: Option<String> = None;
    if let Ok(parsed) = url::Url::parse(&spec) {
        if parsed.scheme() != "https"
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err("Only HTTPS URLs are supported for skill sources.".into());
        }
        let host = parsed.host_str().map(str::to_ascii_lowercase);
        let segs: Vec<&str> = parsed
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        if host.as_deref() == Some("github.com") {
            let (_, _, canonical) = parse_github_repo_url(&spec)?;
            github_url = Some(canonical);
        } else if host.as_deref() == Some("skills.sh") && segs.len() >= 2 {
            let candidate = format!("https://github.com/{}/{}", segs[0], segs[1]);
            if let Ok((_, _, canonical)) = parse_github_repo_url(&candidate) {
                github_url = Some(canonical);
                if skill_filter.is_none() && segs.len() >= 3 && valid_skill_filter(segs[2]) {
                    skill_filter = Some(segs[2].to_owned());
                }
            }
        }
    } else if !spec.starts_with('@') && spec.split('/').count() == 2 {
        if let Ok((_, _, canonical)) = parse_github_repo_url(&spec) {
            github_url = Some(canonical);
        }
    }

    let normalized_display = match &skill_filter {
        Some(filter) => format!("npx skills add {spec} --skill {filter}"),
        None => format!("npx skills add {spec}"),
    };

    Ok(ParsedNpxSource {
        spec,
        skill_filter,
        github_url,
        normalized_display,
    })
}

pub(super) fn find_npx_program() -> PathBuf {
    let search_path = crate::engines::resolve::cli_search_path();
    if !search_path.is_empty() {
        if let Ok(found) = which::which_in("npx", Some(search_path), ".") {
            return found;
        }
    }
    which::which("npx").unwrap_or_else(|_| PathBuf::from("npx"))
}

/// Runs `npx --yes skills add <spec> --yes` inside an isolated temporary directory using a fixed
/// argument array (never `sh -c`), then scans the staged skill folders for `SKILL.md`.
pub(crate) async fn fetch_npx_skills(
    parsed: &ParsedNpxSource,
) -> Result<Vec<ScannedSkillFile>, String> {
    let temp = tempfile::tempdir()
        .map_err(|e| format!("Could not create staging directory for npx skills: {e}"))?;
    let npx_bin = find_npx_program();
    let mut args: Vec<String> = vec![
        "--yes".into(),
        "skills".into(),
        "add".into(),
        parsed.spec.clone(),
        "--yes".into(),
    ];
    if let Some(filter) = &parsed.skill_filter {
        args.push("--skill".into());
        args.push(filter.clone());
    }

    let mut cmd = tokio::process::Command::new(&npx_bin);
    cmd.args(&args)
        .current_dir(temp.path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("CI", "1")
        .env("DISABLE_TELEMETRY", "1")
        .env("NPM_CONFIG_UPDATE_NOTIFIER", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let search_path = crate::engines::resolve::cli_search_path();
    if !search_path.is_empty() {
        cmd.env("PATH", search_path);
    }
    #[cfg(windows)]
    crate::engines::hide_console(&mut cmd);

    let output = tokio::time::timeout(NPX_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "Timed out running `npx skills` (90 seconds).".to_owned())?
        .map_err(|e| format!("Could not run `npx`: {e}"))?;

    let mut found = scan_skills_directory(temp.path())?;
    if let Some(filter) = &parsed.skill_filter {
        let wanted = slugify_skill_name(filter);
        let narrowed: Vec<ScannedSkillFile> = found
            .iter()
            .filter(|s| {
                s.slug == wanted
                    || s.name.eq_ignore_ascii_case(filter)
                    || s.relative_path.to_ascii_lowercase().contains(&wanted)
            })
            .cloned()
            .collect();
        if !narrowed.is_empty() {
            found = narrowed;
        }
    }

    if !found.is_empty() {
        return Ok(found);
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("npx skills exited with an error");
        return Err(format!("`npx skills` failed: {}", line.trim()));
    }
    Err("No SKILL.md files were produced by `npx skills`.".into())
}

pub(crate) fn skills_from_github_repo(
    repo: &FetchedGitHubRepo,
    skill_filter: Option<&str>,
) -> Vec<ScannedSkillFile> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let wanted = skill_filter.map(slugify_skill_name);
    for file in &repo.files {
        if file.is_binary {
            continue;
        }
        if !file.path.to_ascii_lowercase().ends_with("skill.md") {
            continue;
        }
        let Some(content) = file.content.as_deref() else {
            continue;
        };
        let parent_name = Path::new(&file.path)
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(&repo.repo);
        let (name, description) = parse_skill_frontmatter(content, parent_name);
        let slug = slugify_skill_name(&name);
        if let Some(wanted) = wanted.as_deref() {
            if slug != wanted
                && !name.eq_ignore_ascii_case(skill_filter.unwrap_or_default())
                && !file.path.to_ascii_lowercase().contains(wanted)
            {
                continue;
            }
        }
        if !seen.insert(slug.clone()) {
            continue;
        }
        let (blocked, findings) = scan_skill_markdown(content);
        out.push(ScannedSkillFile {
            slug,
            name,
            description,
            relative_path: file.path.clone(),
            sha256: file
                .sha256
                .clone()
                .unwrap_or_else(|| sha256_hex(content.as_bytes())),
            content: content.to_owned(),
            blocked,
            findings,
        });
    }
    out.sort_by(|a, b| a.slug.cmp(&b.slug));
    out
}
