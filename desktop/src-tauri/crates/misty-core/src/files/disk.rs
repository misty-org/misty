use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, RwLock, RwLockReadGuard,
    },
};

use super::{check, check_link, real_path, refused, secrets, Access, Reach, POLICY};

pub mod agent_rule;
pub mod checked;
mod extras;
pub mod gated;
pub mod place;
pub mod settle;
mod sys;
pub mod walk;

pub use crate::files::paths::normalize_asked;
pub use agent_rule::{in_agents_own, with_agent_rule, without_agent_shut, AgentRule};
pub use checked::{is_held, Attributes, CheckedDir, CheckedFile, DirItem, ItemKind};
pub use walk::{CopyOutcome, WalkFlow, WalkFor, WalkStep};

/// Whether the person let Files open this computer. Only `Gate::Files` reads it: projects, picks
/// and agents keep to the policy whatever it says.
static FILES_ALLOWED: AtomicBool = AtomicBool::new(false);

pub fn allow_files() {
    FILES_ALLOWED.store(true, Ordering::SeqCst);
}

pub fn revoke_files() {
    let _swaps = SWAPS
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    FILES_ALLOWED.store(false, Ordering::SeqCst);
}

static SWAPS: RwLock<()> = RwLock::new(());

/// Keeps the switch as it is until the guard goes, so turning Files off never stops a swap of two
/// items in the middle, with the old one out of its place.
pub fn during_swap() -> RwLockReadGuard<'static, ()> {
    SWAPS
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn files_allowed() -> bool {
    FILES_ALLOWED.load(Ordering::SeqCst)
}

/// Whether macOS gave Misty Full Disk Access, seen from whether a folder it always guards opens.
pub fn system_allows_whole_disk() -> bool {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().is_some_and(|home| {
            std::fs::read_dir(home.join("Library/Application Support/com.apple.TCC")).is_ok()
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

pub fn placeholder_flags(flags: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        flags & 0x4000_0000 != 0
    }
    #[cfg(windows)]
    {
        flags & (0x0040_0000 | 0x0004_0000 | 0x0000_1000) != 0
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = flags;
        false
    }
}

pub fn placeholder(meta: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        placeholder_flags(meta.st_flags())
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        placeholder_flags(meta.file_attributes())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = meta;
        false
    }
}

fn always_closed(real: &Path, access: Access) -> Option<&'static str> {
    closed_places().why(real, access)
}

fn folded(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

pub(crate) fn under(path: &Path, folder: &Path) -> bool {
    path.starts_with(folder)
        || (cfg!(target_os = "macos") && folded(path).starts_with(folded(folder)))
}

pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    a == b || (cfg!(target_os = "macos") && folded(a) == folded(b))
}

type PlacesKey = (Option<PathBuf>, Option<PathBuf>, PathBuf);

static CLOSED: RwLock<Option<Arc<ClosedPlaces>>> = RwLock::new(None);

fn closed_places() -> Arc<ClosedPlaces> {
    let key: PlacesKey = (
        super::paths::misty_root_dir(),
        dirs::home_dir(),
        std::env::temp_dir(),
    );
    if let Some(places) = CLOSED
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .filter(|places| places.key == key)
    {
        return places.clone();
    }
    let fresh = Arc::new(ClosedPlaces::resolve(key));
    *CLOSED
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(fresh.clone());
    fresh
}

struct ClosedPlaces {
    key: PlacesKey,
    misty_root: Option<PathBuf>,
    keychains: Vec<PathBuf>,
    temp: PathBuf,
}

impl ClosedPlaces {
    fn resolve(key: PlacesKey) -> Self {
        let misty_root = key
            .0
            .as_ref()
            .and_then(|root| real_path::resolve(root).ok());
        let temp = real_path::resolve(&key.2).unwrap_or_else(|_| key.2.clone());
        Self {
            misty_root,
            keychains: keychain_folders()
                .into_iter()
                .map(|folder| real_path::resolve(&folder).unwrap_or(folder))
                .collect(),
            temp,
            key,
        }
    }

    fn why(&self, real: &Path, access: Access) -> Option<&'static str> {
        if self.is_misty_data(real) && !agent_rule::is_own(real) {
            return Some("That folder holds Misty's own data.");
        }
        if self.keychains.iter().any(|folder| under(real, folder)) {
            return Some("Keychains can't be opened here.");
        }
        if access == Access::Write && is_system_folder(real, &self.temp) {
            return Some("System folders can't be changed.");
        }
        None
    }

    fn inside(&self, real: &Path) -> Option<&'static str> {
        let policy = POLICY
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let misty = self
            .misty_root
            .iter()
            .cloned()
            .chain(
                [Reach::MistyHome, Reach::AppFolders, Reach::WebsiteData]
                    .into_iter()
                    .flat_map(|reach| policy.roots_of(reach)),
            )
            .any(|folder| under(&folder, real));
        if misty {
            return Some("That folder holds Misty's own data.");
        }
        if self.keychains.iter().any(|folder| under(folder, real)) {
            return Some("That folder holds the device's keychains.");
        }
        None
    }

    fn is_misty_data(&self, real: &Path) -> bool {
        let policy = POLICY
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        [Reach::MistyHome, Reach::AppFolders, Reach::WebsiteData]
            .into_iter()
            .any(|reach| policy.reach_covers(reach, real))
            || self
                .misty_root
                .as_ref()
                .is_some_and(|root| under(real, root))
    }
}

#[cfg(test)]
fn is_misty_data(real: &Path) -> bool {
    closed_places().is_misty_data(real)
}

fn keychain_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        folders.push(PathBuf::from("/Library/Keychains"));
        folders.push(PathBuf::from("/System/Library/Keychains"));
        folders.push(PathBuf::from("/Network/Library/Keychains"));
        if let Some(home) = dirs::home_dir() {
            folders.push(home.join("Library").join("Keychains"));
        }
    }
    #[cfg(windows)]
    for (variable, inside) in [
        ("APPDATA", ["Microsoft", "Credentials"]),
        ("APPDATA", ["Microsoft", "Protect"]),
        ("LOCALAPPDATA", ["Microsoft", "Credentials"]),
        ("LOCALAPPDATA", ["Microsoft", "Vault"]),
    ] {
        if let Some(base) = std::env::var_os(variable) {
            folders.push(PathBuf::from(base).join(inside[0]).join(inside[1]));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(home) = dirs::home_dir() {
        folders.push(home.join(".local").join("share").join("keyrings"));
    }
    folders
}

fn is_system_folder(real: &Path, temp: &Path) -> bool {
    if under(real, temp) {
        return false;
    }
    #[cfg(unix)]
    {
        let system = [
            "/System", "/Library", "/usr", "/bin", "/sbin", "/private", "/etc", "/var", "/dev",
            "/cores", "/boot", "/lib", "/lib64", "/proc", "/sys", "/root", "/snap",
        ];
        if real == Path::new("/") {
            return true;
        }
        if system.iter().any(|folder| under(real, Path::new(folder))) {
            return true;
        }
    }
    #[cfg(windows)]
    {
        let lower = real.to_string_lossy().to_lowercase();
        let lower = lower.trim_start_matches(r"\\?\");
        let system = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .iter()
        .filter_map(|name| std::env::var_os(name))
        .map(|folder| folder.to_string_lossy().to_lowercase());
        for folder in system {
            if lower == folder || lower.starts_with(&format!("{folder}\\")) {
                return true;
            }
        }
        if real.parent().is_none() {
            return true;
        }
    }
    false
}

fn closed(_path: &Path, why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

pub fn check_disk(path: &Path, access: Access) -> io::Result<()> {
    let real = real_path::resolve(path)?;
    gate(path, &real, access, false)
}

pub fn check_disk_link(path: &Path, access: Access) -> io::Result<()> {
    let real = real_path::resolve_parent(path)?;
    gate(path, &real, access, true)
}

/// Why a folder can't leave its place whole: it holds something that is closed whoever asks, such as
/// the keychains or Misty's own data.
pub fn holds_closed(path: &Path) -> Option<&'static str> {
    let real = real_path::resolve_parent(path).ok()?;
    closed_places().inside(&real)
}

/// As `check_disk`, for the person's Files windows.
pub fn check_files(path: &Path, access: Access) -> io::Result<()> {
    checked::Gate::Files.admit(path, &real_path::resolve(path)?, access)
}

/// As `check_disk_link`, for the person's Files windows.
pub fn check_files_link(path: &Path, access: Access) -> io::Result<()> {
    checked::Gate::Files.admit(path, &real_path::resolve_parent(path)?, access)
}

fn gate(path: &Path, real: &Path, access: Access, link: bool) -> io::Result<()> {
    if let Some(why) = always_closed(real, access) {
        return Err(closed(path, why));
    }
    let normal = if link {
        check_link(path, access)
    } else {
        check(path, access)
    };
    normal.map_err(|_| refused(path, access))
}

/// One folder as the person's Files windows see it, for asking about many names at once.
pub struct DiskFolder {
    real: PathBuf,
    closed: Arc<ClosedPlaces>,
}

impl DiskFolder {
    pub fn open(dir: &Path) -> io::Result<Self> {
        Ok(Self {
            real: real_path::resolve(dir)?,
            closed: closed_places(),
        })
    }

    pub fn allows(&self, name: &str, access: Access) -> bool {
        let real = self.real.join(name);
        if self.closed.why(&real, access).is_some() {
            return false;
        }
        files_allowed() || checked::policy_allows(&real, access)
    }
}

pub fn check_agent(path: &Path, access: Access) -> io::Result<()> {
    let real = real_path::resolve_parent(path)?;
    if let Some(why) = always_closed(&real, access) {
        return Err(closed(path, why));
    }
    let followed = real_path::resolve(path)?;
    if let Some(why) = always_closed(&followed, access) {
        return Err(closed(path, why));
    }
    if secrets::closed_to_agents(&real) || secrets::closed_to_agents(&followed) {
        return Err(closed(path, "Agents can't open secrets or keys."));
    }
    if access == Access::Write {
        owned_by_person(&real)?;
    }
    Ok(())
}

/// Whether an agent working on this thread may open a real path. As when it is opened, but nothing is.
pub fn may_agent_open(real: &Path, access: Access) -> io::Result<()> {
    checked::Gate::Agent.admit(real, real, access)
}

/// Whether an agent's path is a folder, or None when nothing is there. Nothing is opened, so this
/// may be asked before the person has let the agent reach it.
pub fn agent_finds_folder(path: &Path) -> io::Result<Option<bool>> {
    check_agent(path, Access::Read)?;
    match std::fs::metadata(real_path::resolve(path)?) {
        Ok(meta) => Ok(Some(meta.is_dir())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a folder is the top of a drive.
pub fn is_drive_root(real: &Path) -> bool {
    let Some(parent) = real.parent() else {
        return true;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let drive = |path: &Path| std::fs::metadata(path).map(|meta| meta.dev()).ok();
        parent == Path::new("/Volumes")
            || matches!((drive(real), drive(parent)), (Some(own), Some(above)) if own != above)
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
        false
    }
}

fn owned_by_person(real: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: getuid has no preconditions and can't fail.
        let me = unsafe { libc::getuid() };
        let mine = |path: &Path| match std::fs::symlink_metadata(path) {
            Ok(meta) => Some(meta.uid() == me),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => Some(false),
        };
        if mine(real) == Some(false) {
            return Err(closed(
                real,
                "That item belongs to another user of this device.",
            ));
        }
        let folder = real.parent().unwrap_or(real);
        if mine(folder).is_none() {
            return Err(closed(real, "The folder it goes in isn't there."));
        }
        if mine(folder) != Some(true) {
            return Err(closed(
                real,
                "That folder belongs to another user of this device.",
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = real;
    Ok(())
}

pub fn owned_by_you(path: &Path) -> bool {
    real_path::resolve_parent(path).is_ok_and(|real| owned_by_person(&real).is_ok())
}

pub fn agent_trash_folder() -> Option<PathBuf> {
    super::paths::misty_root_dir().map(|root| root.join("agent-trash"))
}

fn directly_in_agent_trash(held: &Path) -> io::Result<()> {
    let folder = agent_trash_folder()
        .and_then(|folder| real_path::resolve(&folder).ok())
        .ok_or_else(|| closed(held, "Misty couldn't find its data folder."))?;
    let real = real_path::resolve_parent(held)?;
    (real.parent() == Some(folder.as_path()) && real.file_name().is_some())
        .then_some(())
        .ok_or_else(|| closed(held, "That item isn't in Misty's old agent trash."))
}

pub fn rename_out_of_agent_trash(held: &Path, to: &Path) -> io::Result<()> {
    directly_in_agent_trash(held)?;
    check_disk_link(to, Access::Write)?;
    let (held_dir, held_name) = CheckedDir::open_parent(held, Access::Write, checked::Gate::App)?;
    let (to_dir, to_name) = CheckedDir::open_parent(to, Access::Write, checked::Gate::Person)?;
    place::rename_new(&held_dir, &held_name, &to_dir, &to_name)
}

/// The file system by path, each call checked first by the gate it is named for.
macro_rules! gated_fs {
    ($name:ident, $check:ident, $check_link:ident, $who:ident) => {
        pub mod $name {
            use std::{
                fs, io,
                path::{Path, PathBuf},
            };

            use super::{$check as check_disk, $check_link as check_disk_link};
            use crate::files::{fs_handles::File, Access};

            pub use std::fs::{Metadata, Permissions, ReadDir};

            pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::read(path)
            }

            pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::read_to_string(path)
            }

            pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) -> io::Result<()> {
                check_disk(path.as_ref(), Access::Write)?;
                fs::write(path, contents)
            }

            pub fn open(path: impl AsRef<Path>) -> io::Result<File> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::File::open(path).map(File::from_std)
            }

            pub fn create_new(path: impl AsRef<Path>) -> io::Result<File> {
                check_disk_link(path.as_ref(), Access::Write)?;
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map(File::from_std)
            }

            pub fn create(path: impl AsRef<Path>) -> io::Result<File> {
                check_disk(path.as_ref(), Access::Write)?;
                fs::File::create(path).map(File::from_std)
            }

            pub fn create_dir(path: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(path.as_ref(), Access::Write)?;
                fs::create_dir(path)
            }

            pub fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
                check_disk(path.as_ref(), Access::Write)?;
                fs::create_dir_all(path)
            }

            pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(path.as_ref(), Access::Write)?;
                fs::remove_file(path)
            }

            pub fn remove_dir(path: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(path.as_ref(), Access::Write)?;
                fs::remove_dir(path)
            }

            fn absolute(path: &Path) -> io::Result<PathBuf> {
                if path.is_absolute() {
                    Ok(path.to_path_buf())
                } else {
                    Ok(std::env::current_dir()?.join(path))
                }
            }

            pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
                super::walk::remove_tree_checked(
                    &absolute(path.as_ref())?,
                    super::walk::WalkFor::$who,
                    &mut |_| true,
                )
            }

            pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(from.as_ref(), Access::Write)?;
                check_disk_link(to.as_ref(), Access::Write)?;
                fs::rename(from, to)
            }

            pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<u64> {
                check_disk(from.as_ref(), Access::Read)?;
                check_disk_link(to.as_ref(), Access::Write)?;
                fs::copy(from, to)
            }

            pub fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::metadata(path)
            }

            pub fn symlink_metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
                check_disk_link(path.as_ref(), Access::Read)?;
                fs::symlink_metadata(path)
            }

            pub fn read_link(path: impl AsRef<Path>) -> io::Result<PathBuf> {
                check_disk_link(path.as_ref(), Access::Read)?;
                fs::read_link(path)
            }

            pub fn read_dir(path: impl AsRef<Path>) -> io::Result<ReadDir> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::read_dir(path)
            }

            pub fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
                check_disk(path.as_ref(), Access::Read)?;
                fs::canonicalize(path)
            }

            pub fn set_permissions(
                path: impl AsRef<Path>,
                permissions: Permissions,
            ) -> io::Result<()> {
                check_disk(path.as_ref(), Access::Write)?;
                fs::set_permissions(path, permissions)
            }

            #[cfg(unix)]
            pub fn symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(link.as_ref(), Access::Write)?;
                std::os::unix::fs::symlink(target, link)
            }

            #[cfg(windows)]
            pub fn symlink(target: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
                check_disk_link(link.as_ref(), Access::Write)?;
                if fs::metadata(target.as_ref()).is_ok_and(|meta| meta.is_dir()) {
                    std::os::windows::fs::symlink_dir(target, link)
                } else {
                    std::os::windows::fs::symlink_file(target, link)
                }
            }

            pub fn copy_tree(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
                let (from, to) = (absolute(from.as_ref())?, absolute(to.as_ref())?);
                let (Some(folder), Some(name)) = (to.parent(), to.file_name()) else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "A whole drive can't be used here.",
                    ));
                };
                super::walk::copy_tree_checked(
                    &from,
                    folder,
                    name,
                    super::walk::WalkFor::$who,
                    &mut |_, _| true,
                )
                .map(drop)
            }

            pub fn exists(path: impl AsRef<Path>) -> bool {
                symlink_metadata(path).is_ok()
            }

            pub fn is_dir(path: impl AsRef<Path>) -> bool {
                metadata(path).is_ok_and(|meta| meta.is_dir())
            }

            pub fn is_file(path: impl AsRef<Path>) -> bool {
                metadata(path).is_ok_and(|meta| meta.is_file())
            }
        }
    };
}

gated_fs!(fs_disk, check_disk, check_disk_link, Person);
gated_fs!(fs_files, check_files, check_files_link, Files);

/// Tests that turn Files' access on or off take turns, since the switch is one for the process.
#[cfg(test)]
pub(crate) fn files_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(all(test, target_os = "macos"))]
mod drive_tests;
#[cfg(test)]
mod gate_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn home() -> PathBuf {
        dirs::home_dir().expect("a home folder")
    }

    #[test]
    fn misty_data_is_closed() {
        let root = super::super::paths::misty_root_dir().expect("misty root");
        let _ = fs::create_dir_all(root.join("rel"));
        let real = |path: &Path| real_path::resolve(path).unwrap();
        assert!(is_misty_data(&real(&root.join("rel"))));
        assert!(is_misty_data(&real(&root.join("misty.conf"))));
    }

    #[test]
    fn system_folders_are_closed_for_writing_only() {
        #[cfg(unix)]
        {
            assert_eq!(
                always_closed(Path::new("/usr/bin/true"), Access::Write),
                Some("System folders can't be changed.")
            );
            assert_eq!(
                always_closed(Path::new("/usr/bin/true"), Access::Read),
                None
            );
            assert!(always_closed(Path::new("/"), Access::Write).is_some());
        }
        let temp = real_path::resolve(&std::env::temp_dir()).unwrap();
        assert_eq!(always_closed(&temp.join("misty-x"), Access::Write), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keychains_are_closed_even_for_reading() {
        let keychain = home()
            .join("Library")
            .join("Keychains")
            .join("login.keychain-db");
        assert!(always_closed(&keychain, Access::Read).is_some());
        assert!(always_closed(
            Path::new("/Library/Keychains/System.keychain"),
            Access::Read
        )
        .is_some());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn closed_places_are_closed_however_they_are_spelled() {
        let _turn = files_turn();
        allow_files();
        let misty = super::super::paths::misty_root_dir().expect("misty root");
        let keychains = home().join("Library/Keychains");
        for folder in [&misty, &keychains] {
            fs::create_dir_all(folder).unwrap();
        }
        let mut closed = keychain_folders();
        closed.push(misty.join("misty.conf"));
        closed.push(keychains.join("login.keychain-db"));
        for file in &closed[closed.len() - 2..] {
            fs::write(file, b"closed").unwrap();
        }
        let (mut opened, mut asked) = (Vec::new(), 0);
        for folder in closed {
            // The tests' own home is in the temporary folder, whose own name is a link.
            let real = fs::canonicalize(&folder).unwrap_or(folder);
            for before in ["", "/System/Volumes/Data", "/.nofollow", "/.resolve/1"] {
                let spelled = PathBuf::from(format!("{before}{}", real.display()));
                if fs::symlink_metadata(&spelled).is_err() {
                    continue;
                }
                asked += 1;
                if check_files(&spelled, Access::Read).is_ok()
                    || check_files_link(&spelled, Access::Read).is_ok()
                {
                    opened.push(spelled);
                }
            }
        }
        revoke_files();
        assert!(asked >= 12 && opened.is_empty(), "{asked} {opened:?}");
    }

    #[test]
    fn a_folder_that_holds_a_closed_one_says_so() {
        let keychains = keychain_folders();
        for folder in &keychains {
            if let Some(library) = folder.parent().filter(|up| up.parent().is_some()) {
                assert!(holds_closed(library).is_some(), "{}", library.display());
            }
        }
        let scratch = tempfile::tempdir().unwrap();
        assert_eq!(holds_closed(scratch.path()), None);
    }

    #[test]
    fn the_disk_stays_closed_to_windows_outside_the_policy() {
        #[cfg(unix)]
        let outside = PathBuf::from("/misty-outside-test/photo.jpg");
        #[cfg(windows)]
        let outside = PathBuf::from(r"C:\misty-outside-test\photo.jpg");
        assert!(check_disk(&outside, Access::Read).is_err());
    }

    #[test]
    fn agents_never_reach_secrets_or_misty_data() {
        let ssh = home().join(".ssh").join("id_ed25519");
        assert!(check_agent(&ssh, Access::Read).is_err());
        let env = home().join("project").join(".env");
        assert!(check_agent(&env, Access::Read).is_err());
        let root = super::super::paths::misty_root_dir().expect("misty root");
        assert!(check_agent(&root.join("misty.conf"), Access::Read).is_err());
        assert!(check_disk(&root.join("misty.conf"), Access::Read).is_err());
        #[cfg(unix)]
        assert!(check_agent(Path::new("/usr/bin/true"), Access::Write).is_err());
    }

    #[test]
    fn a_chat_reaches_its_own_folder_and_no_other_misty_data() {
        let root = real_path::resolve(&super::super::paths::misty_root_dir().unwrap()).unwrap();
        let chats = root.join("dev").join("misty-disk-test").join("chats");
        let rule = AgentRule {
            own: vec![chats.join("a")],
            shut: None,
        };
        let mine = chats.join("a").join("notes.txt");
        assert!(check_agent(&mine, Access::Read).is_err());
        with_agent_rule(rule, || {
            assert!(check_agent(&mine, Access::Read).is_ok());
            assert!(check_agent(&chats.join("a").join(".env"), Access::Read).is_err());
            assert!(check_agent(&chats.join("b").join("notes.txt"), Access::Read).is_err());
            assert!(check_agent(&root.join("misty.conf"), Access::Read).is_err());
        });
        assert!(check_agent(&mine, Access::Read).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn agents_change_only_what_the_person_owns() {
        let temp = real_path::resolve(&std::env::temp_dir()).unwrap();
        let mine = temp.join(format!("misty-disk-owned-{}", std::process::id()));
        let _ = fs::create_dir_all(&mine);
        assert!(check_agent(&mine.join("notes.txt"), Access::Write).is_ok());
        assert!(owned_by_person(Path::new("/new-file")).is_err());
        let _ = fs::remove_dir_all(&mine);
    }
}
