//! The files that come with a skill the person writes.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillCompanionFile {
    pub path: String,
    pub content: String,
}

pub(super) const MAX_COMPANION_FILES: usize = 32;
pub(super) const MAX_COMPANION_TOTAL_BYTES: usize = 1024 * 1024;
pub(super) const MAX_COMPANION_PATH_LEN: usize = 256;

pub(super) fn validate_companion_files(
    files: &[SkillCompanionFile],
) -> Result<Vec<(std::path::PathBuf, String)>, String> {
    if files.len() > MAX_COMPANION_FILES {
        return Err(format!(
            "A skill can include at most {MAX_COMPANION_FILES} companion files."
        ));
    }
    let mut seen = HashSet::new();
    let mut total_bytes = 0usize;
    let mut validated = Vec::with_capacity(files.len());
    for file in files {
        let trimmed = file.path.trim();
        if trimmed.is_empty()
            || trimmed.len() > MAX_COMPANION_PATH_LEN
            || trimmed.chars().any(char::is_control)
            || is_unsafe_path(trimmed)
            || is_binary_path(trimmed)
        {
            return Err(format!("Unsafe skill companion file path: {trimmed:?}."));
        }
        let rel = Path::new(trimmed);
        let mut normalized = std::path::PathBuf::new();
        for comp in rel.components() {
            match comp {
                std::path::Component::Normal(seg) => {
                    let seg_str = seg.to_string_lossy();
                    if seg_str.is_empty() || seg_str.starts_with('.') || seg_str.starts_with('-') {
                        return Err(format!("Unsafe skill companion file path: {trimmed:?}."));
                    }
                    normalized.push(seg);
                }
                _ => return Err(format!("Unsafe skill companion file path: {trimmed:?}.")),
            }
        }
        if normalized.as_os_str().is_empty() {
            return Err(format!("Unsafe skill companion file path: {trimmed:?}."));
        }
        let norm_key = normalized
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        if norm_key == "skill.md" {
            return Err("Companion files cannot overwrite SKILL.md.".into());
        }
        if !seen.insert(norm_key) {
            return Err(format!("Duplicate skill companion file path: {trimmed}."));
        }
        if file.content.contains('\0') || file.content.len() > MAX_FILE_BYTES {
            return Err(format!(
                "Skill companion file {trimmed} exceeds the 256 KB text limit."
            ));
        }
        total_bytes = total_bytes.saturating_add(file.content.len());
        if total_bytes > MAX_COMPANION_TOTAL_BYTES {
            return Err("Skill companion files exceed the 1 MiB combined size limit.".into());
        }
        let (blocked, findings) = skills_ops::scan_skill_markdown(&file.content);
        if blocked {
            return Err(format!(
                "Refused to save skill companion file {trimmed}: {}",
                findings.join(" ")
            ));
        }
        validated.push((normalized, file.content.clone()));
    }
    Ok(validated)
}

pub(super) fn write_companion_files_safely(
    skill_dir: &Path,
    files: &[(std::path::PathBuf, String)],
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    skills_ops::create_private_dir(skill_dir)
        .map_err(|e| format!("Could not prepare skill directory: {e}"))?;
    let dir_meta = misty_core::files::fs::symlink_metadata(skill_dir)
        .map_err(|e| format!("Could not verify skill directory: {e}"))?;
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Err("Refusing to write companion files into a symlinked skill directory.".into());
    }
    let canon_dir = misty_core::files::fs::canonicalize(skill_dir)
        .map_err(|e| format!("Could not resolve skill directory: {e}"))?;
    for (rel, content) in files {
        let mut cur = canon_dir.clone();
        for comp in rel.components() {
            cur.push(comp);
            if let Ok(md) = misty_core::files::fs::symlink_metadata(&cur) {
                if md.file_type().is_symlink() {
                    return Err(format!("Refusing to follow symlink at {}.", rel.display()));
                }
            }
        }
        if let Some(parent) = cur.parent() {
            skills_ops::create_private_dir(parent)
                .map_err(|e| format!("Could not create companion folder: {e}"))?;
            let canon_parent = misty_core::files::fs::canonicalize(parent)
                .map_err(|e| format!("Could not verify companion folder: {e}"))?;
            if !canon_parent.starts_with(&canon_dir) {
                return Err("Skill companion file escapes the skill directory.".into());
            }
        }
        skills_ops::write_atomic_private(&cur, content.as_bytes())?;
    }
    Ok(())
}
