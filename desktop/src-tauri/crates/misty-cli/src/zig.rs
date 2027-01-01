use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::process::CommandSpec;

pub const FORMULA: &str = "zig@0.16";

const PREFIXES: &[&str] = &["/opt/homebrew/opt", "/usr/local/opt"];

pub fn find(configured: Option<OsString>, prefixes: &[&str]) -> Option<PathBuf> {
    if let Some(zig) = configured.filter(|zig| !zig.is_empty()) {
        return Some(PathBuf::from(zig));
    }
    prefixes
        .iter()
        .map(|prefix| Path::new(prefix).join(FORMULA).join("bin").join("zig"))
        .find(|zig| zig.is_file())
}

pub fn path() -> Option<PathBuf> {
    find(std::env::var_os("ZIG"), PREFIXES)
}

pub fn with_zig(spec: CommandSpec) -> CommandSpec {
    match path() {
        Some(zig) => spec.env("ZIG", zig),
        None => spec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configured_zig_wins() {
        assert_eq!(
            find(Some("/opt/zig".into()), &["/nowhere"]),
            Some(PathBuf::from("/opt/zig"))
        );
    }

    #[test]
    fn the_keg_only_formula_is_found_by_its_prefix() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join(FORMULA).join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("zig"), b"").unwrap();
        let prefix = root.path().to_str().unwrap();
        assert_eq!(find(None, &["/nowhere", prefix]), Some(bin.join("zig")));
        assert_eq!(find(Some(OsString::new()), &["/nowhere"]), None);
    }
}
