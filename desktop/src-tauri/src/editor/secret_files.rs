//! Whether a file of a project on this computer leads to a secret one. Its name alone is judged by the
//! `openrouter` crate, which the phone uses too.

use openrouter::secret_files::{in_secret_folder, is_sensitive_code_path};
use std::path::Path;

/// Whether a file in a project on this computer is really a secret one, reached through a link or
/// kept in a folder of secrets. A project on another computer isn't found here, so its files are
/// judged by name alone.
pub fn leads_to_secret(root: &Path, relative: &str) -> bool {
    let Ok(root) = ::files::fs::canonicalize(root) else {
        return false;
    };
    let real = match ::files::fs::canonicalize(root.join(relative)) {
        Ok(real) => real,
        // A link out of the project to a place Misty may not read.
        Err(error) => return error.kind() != std::io::ErrorKind::NotFound,
    };
    let full = real.to_string_lossy().to_lowercase();
    if in_secret_folder(&full.split(['/', '\\']).collect::<Vec<_>>()) {
        return true;
    }
    is_sensitive_code_path(&real.strip_prefix(root).unwrap_or(&real).to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_secret_file_counts_as_secret() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        std::fs::write(root.join(".env"), "KEY=1").unwrap();
        std::fs::write(root.join("notes.ts"), "").unwrap();
        std::os::unix::fs::symlink(root.join(".env"), root.join("settings.ts")).unwrap();
        std::os::unix::fs::symlink(root.join("notes.ts"), root.join("link.ts")).unwrap();
        assert!(leads_to_secret(&root, "settings.ts"));
        assert!(!leads_to_secret(&root, "link.ts"));
        assert!(!leads_to_secret(&root, "on-another-computer.ts"));
        assert!(!leads_to_secret(
            Path::new("/srv/on-another-computer"),
            "a.ts"
        ));

        std::fs::create_dir_all(root.join(".ssh")).unwrap();
        std::fs::write(root.join(".ssh/notes.md"), "").unwrap();
        assert!(leads_to_secret(&root.join(".ssh"), "notes.md"));

        // A project may itself be in a folder with a telling name.
        std::fs::create_dir_all(root.join("secrets/app")).unwrap();
        std::fs::write(root.join("secrets/app/config.json"), "").unwrap();
        assert!(!leads_to_secret(&root.join("secrets/app"), "config.json"));
    }
}
