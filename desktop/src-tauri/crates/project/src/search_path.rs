//! Where programs are looked for, the same way Misty finds agent CLIs. An app opened from the Dock
//! has almost no `PATH`.

use std::ffi::OsString;
use std::path::PathBuf;

/// Every folder programs are looked for in, as a `PATH`.
pub(crate) fn search_path() -> OsString {
    let usual = engine::run_env::usual_path();
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    // Where `go install` and `pip install --user` put programs.
    let more = std::env::var_os("GOBIN")
        .map(PathBuf::from)
        .into_iter()
        .chain(
            home.map(PathBuf::from)
                .into_iter()
                .flat_map(|home| [home.join("go/bin"), home.join(".local/bin")]),
        );
    let folders: Vec<PathBuf> = std::env::split_paths(&usual).chain(more).collect();
    std::env::join_paths(folders).unwrap_or(usual)
}
