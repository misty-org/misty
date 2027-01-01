//! Commands about this computer and the person's own chats on it. Misty's own program there carries them out. When
//! this is that program it does so itself, and a `misty` that was installed on its own finds it here.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = "misty-agents";

fn name() -> String {
    format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX)
}

/// Where the app keeps its program when it is installed as usual.
fn usual_places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    if let Some(home) = dirs::home_dir() {
        // The link Misty makes for its command.
        #[cfg(unix)]
        if let Ok(program) = std::fs::canonicalize(home.join(".local/bin/misty")) {
            if program.file_name().is_some_and(|name| name == PROGRAM) {
                places.push(program);
            }
        }
        if cfg!(target_os = "macos") {
            let inside = PathBuf::from("Applications/Misty.app/Contents/MacOS").join(PROGRAM);
            places.push(PathBuf::from("/").join(&inside));
            places.push(home.join(inside));
        }
    }
    if cfg!(windows) {
        if let Some(data) = dirs::data_local_dir() {
            places.push(data.join("Misty").join(name()));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        places.extend(
            std::env::split_paths(&path)
                .filter(|folder| folder.is_absolute())
                .map(|folder| folder.join(name())),
        );
    }
    // Whoever works on Misty has the one they built, in the checkout this was installed from.
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    places.extend(["debug", "release"].map(|kind| built.join(kind).join(name())));
    places
}

pub(crate) fn hand_on(words: &[OsString]) -> i32 {
    let Some(program) = usual_places().into_iter().find(|place| place.is_file()) else {
        eprintln!("misty: this needs the Misty app on this computer, and it isn't here.");
        return 1;
    };
    let mut command = Command::new(&program);
    command.arg(crate::myself::AS_MISTY).args(words);
    #[cfg(unix)]
    let failed = std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(not(unix))]
    let failed = match command.status() {
        Ok(status) => return status.code().unwrap_or(1),
        Err(error) => error,
    };
    eprintln!("misty: couldn't start {}: {failed}", program.display());
    1
}
