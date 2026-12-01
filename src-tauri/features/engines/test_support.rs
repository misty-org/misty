use std::path::PathBuf;

use super::slash::Context;

pub(crate) fn real_home() -> String {
    // SAFETY: getpwuid returns the calling user's static record, read before anything else.
    unsafe {
        let record = libc::getpwuid(libc::getuid());
        assert!(!record.is_null(), "the user's account record");
        std::ffi::CStr::from_ptr((*record).pw_dir)
            .to_string_lossy()
            .into_owned()
    }
}

pub(crate) fn use_real_home() {
    std::env::set_var("HOME", real_home());
}

pub(crate) struct Scratch {
    _dir: tempfile::TempDir,
    pub(crate) folder: PathBuf,
    pub(crate) db: database::store::Store,
}

impl Scratch {
    pub(crate) fn context(&self, engine: &str, session: Option<&str>, args: &str) -> Context {
        Context {
            engine: engine.into(),
            account: "live-test".into(),
            conversation: "live-test".into(),
            folder: Some(self.folder.clone()),
            session: session.map(str::to_string),
            args: args.into(),
            db: self.db.clone(),
        }
    }
}

pub(crate) fn scratch() -> Scratch {
    use_real_home();
    let dir = tempfile::tempdir().expect("a scratch folder");
    std::fs::create_dir_all(dir.path().join("project")).unwrap();
    let folder = dir.path().join("project").canonicalize().unwrap();
    let db = database::store::Store::at(dir.path().join("misty.db"));
    Scratch {
        _dir: dir,
        folder,
        db,
    }
}
