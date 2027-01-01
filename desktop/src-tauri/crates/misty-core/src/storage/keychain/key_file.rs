//! The master key's own file, for a system without a keychain Misty can use. It stays apart from the
//! database, in a folder and a file only their owner can open. One that others can reach is refused,
//! never repaired: its key may already be known.
use super::{decode, random_key, Key};
use std::{
    fs, io,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};
use zeroize::Zeroizing;

pub(super) fn load_or_create(folder: &Path) -> io::Result<Key> {
    let path = folder.join("master.key");
    at(folder, &path).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "Misty could not keep its master key in {}: {error}. \
                 Fix that, then restart Misty.",
                path.display()
            ),
        )
    })
}

/// The key that is already there.
#[cfg_attr(any(debug_assertions, test), allow(dead_code))]
pub(super) fn load(folder: &Path) -> io::Result<Key> {
    only_owner(&fs::symlink_metadata(folder)?, "its folder")?;
    read(&folder.join("master.key"))
}

fn at(folder: &Path, path: &Path) -> io::Result<Key> {
    match fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let metadata = fs::symlink_metadata(folder)?;
    if !metadata.is_dir() {
        return Err(io::Error::other("its folder isn't a real folder"));
    }
    only_owner(&metadata, "its folder")?;
    match read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => create(folder, path)?,
        read => return read,
    }
    // Another process may have created it first, so use what is there.
    read(path)
}

fn only_owner(metadata: &fs::Metadata, what: &str) -> io::Result<()> {
    // SAFETY: geteuid has no preconditions.
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{what} belongs to another user"),
        ));
    }
    if metadata.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{what} is open to other users"),
        ));
    }
    Ok(())
}

fn read(path: &Path) -> io::Result<Key> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("it isn't a regular file"));
    }
    only_owner(&metadata, "the file")?;
    let mut text = Zeroizing::new(String::new());
    file.read_to_string(&mut text)?;
    decode(&Zeroizing::new(
        hex::decode(text.trim()).map_err(io::Error::other)?,
    ))
}

/// Writes a whole key beside the path, then links it in, so nobody reads half of one and a key
/// that is already there is never replaced.
fn create(folder: &Path, path: &Path) -> io::Result<()> {
    let staged = folder.join(format!(".master.key.{}", std::process::id()));
    let _ = fs::remove_file(&staged);
    let linked = write(&staged).and_then(|()| match fs::hard_link(&staged, path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
        _ => Ok(()),
    });
    let _ = fs::remove_file(&staged);
    linked?;
    fs::File::open(folder)?.sync_all()
}

fn write(staged: &Path) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(staged)?;
    let text = Zeroizing::new(hex::encode(random_key()?.as_ref()));
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn refusal(folder: &Path) -> String {
        load_or_create(folder).unwrap_err().to_string()
    }

    #[test]
    fn the_key_is_made_once_and_only_its_owner_can_open_it() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("key");
        let first = load_or_create(&folder).unwrap();
        assert_eq!(*load_or_create(&folder).unwrap(), *first);
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&folder.join("master.key")), 0o600);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    }

    #[test]
    fn two_starts_at_once_agree_on_one_key() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("key");
        fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
        let path = folder.join("master.key");
        create(&folder, &path).unwrap();
        let first = read(&path).unwrap();
        create(&folder, &path).unwrap();
        assert_eq!(*read(&path).unwrap(), *first);
    }

    #[test]
    fn a_key_others_could_reach_is_refused_and_left_alone() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("key");
        load_or_create(&folder).unwrap();
        let path = folder.join("master.key");
        let set = |path: &Path, mode| {
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        };

        set(&path, 0o640);
        assert!(refusal(&folder).contains("the file is open to other users"));
        assert_eq!(mode(&path), 0o640);
        set(&path, 0o600);

        set(&folder, 0o755);
        assert!(refusal(&folder).contains("its folder is open to other users"));
        set(&folder, 0o700);

        let elsewhere = root.path().join("elsewhere");
        fs::rename(&path, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        load_or_create(&folder).unwrap_err();
    }

    #[test]
    fn a_damaged_key_is_an_error_and_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("key");
        load_or_create(&folder).unwrap();
        let path = folder.join("master.key");
        fs::write(&path, "abcd").unwrap();
        assert!(refusal(&folder).contains("not 32 bytes"));
        assert_eq!(fs::read_to_string(&path).unwrap(), "abcd");
    }
}
