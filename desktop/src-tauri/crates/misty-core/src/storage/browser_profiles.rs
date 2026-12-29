use crate::files::fs;
use std::path::{Path, PathBuf};

const FOLDER: &str = "profiles";
const BEFORE: &str = "browser-profiles";

pub fn open(home: &Path) -> PathBuf {
    let now = home.join(FOLDER);
    let before = home.join(BEFORE);
    remove_webkit_links(&now);
    if !fs::is_dir(&before) {
        return now;
    }
    let _ = fs::remove_file(now.join(".DS_Store"));
    let _ = fs::remove_dir(&now);
    if fs::symlink_metadata(&now).is_ok() {
        eprintln!(
            "Browser profiles stay in {}: {} is in use",
            before.display(),
            now.display()
        );
        return before;
    }
    if let Err(error) = fs::rename(&before, &now) {
        eprintln!("Could not move the browser profiles: {error}");
        return before;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&now, fs::Permissions::from_mode(0o700));
    }
    now
}

fn remove_webkit_links(profiles: &Path) {
    let Ok(entries) = fs::read_dir(profiles) else {
        return;
    };
    for entry in entries.flatten() {
        let link = entry.path().join("webview");
        if fs::symlink_metadata(&link).is_ok_and(|meta| meta.file_type().is_symlink()) {
            let _ = fs::remove_file(&link);
            let _ = fs::remove_dir(entry.path());
        }
    }
}

#[cfg(all(test, unix))]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn profiles_take_the_place_of_the_old_webkit_links() {
        let base = tempfile::tempdir().unwrap();
        let home = base.path().join("home");
        let webkit = base.path().join("webkit");
        std::fs::create_dir_all(&webkit).unwrap();
        std::fs::write(webkit.join("cookies"), "kept").unwrap();
        std::fs::create_dir_all(home.join("profiles/default")).unwrap();
        std::os::unix::fs::symlink(&webkit, home.join("profiles/default/webview")).unwrap();
        std::fs::create_dir_all(home.join("browser-profiles/person")).unwrap();
        std::fs::write(home.join("browser-profiles/person/Cookies"), "signed in").unwrap();

        let opened = open(&home);

        assert_eq!(opened, home.join("profiles"));
        assert_eq!(
            std::fs::read_to_string(opened.join("person/Cookies")).unwrap(),
            "signed in"
        );
        assert!(!home.join("browser-profiles").exists());
        assert!(webkit.join("cookies").is_file());
        assert_eq!(open(&home), opened);
    }

    #[test]
    fn profiles_stay_put_when_the_new_folder_holds_something() {
        let base = tempfile::tempdir().unwrap();
        let home = base.path();
        std::fs::create_dir_all(home.join("profiles/person")).unwrap();
        std::fs::write(home.join("profiles/person/Cookies"), "newer").unwrap();
        std::fs::create_dir_all(home.join("browser-profiles/person")).unwrap();

        assert_eq!(open(home), home.join("browser-profiles"));
        assert!(home.join("profiles/person/Cookies").is_file());
    }
}
