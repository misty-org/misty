#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use jobs::{Jobs, Kinds, Outcome};
use russh::{
    keys,
    server::{Auth, ChannelOpenHandle, Msg, Server as _, VerifiedPublicKey},
    Channel, ChannelId,
};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, Status, StatusCode,
    Version,
};
use sources::{
    bytes::ByteProvider,
    cloud::{self, CloudProvider, ListJob},
    sftp, Origin, SourceKind, Sources,
};

/// Which key each side has. A key is made from its number whenever a test needs it, so no private
/// key is written down here.
const SERVER: u8 = 1;
const CLIENT: u8 = 2;
const OTHER: u8 = 3;

fn key(of: u8) -> keys::PrivateKey {
    keys::ssh_key::private::Ed25519Keypair::from_seed(&[of; 32]).into()
}

fn public(of: u8) -> String {
    key(of).public_key().to_openssh().unwrap()
}

fn write_key(path: &Path, key: &keys::PrivateKey) {
    let text = key.to_openssh(keys::ssh_key::LineEnding::LF).unwrap();
    std::fs::write(path, text.as_bytes()).unwrap();
}

/// A key that only opens with a passphrase.
fn locked(key: &keys::PrivateKey) -> keys::PrivateKey {
    let kdf = keys::ssh_key::Kdf::Bcrypt {
        salt: vec![9; 16],
        rounds: 4,
    };
    key.encrypt_with(keys::ssh_key::Cipher::Aes256Ctr, kdf, 7, PASSWORD)
        .unwrap()
}

const PASSWORD: &str = "fake pass for a test";
/// How often a password reached the server.
static PASSWORDS: AtomicUsize = AtomicUsize::new(0);

struct FakeServer {
    client: keys::PublicKey,
}

impl russh::server::Server for FakeServer {
    type Handler = Session;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Session {
        Session {
            client: self.client.clone(),
            channels: HashMap::new(),
        }
    }
}

struct Session {
    client: keys::PublicKey,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl russh::server::Handler for Session {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(
            if user == "misty" && key.public_key.key_data() == self.client.key_data() {
                Auth::Accept
            } else {
                Auth::reject()
            },
        )
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        PASSWORDS.fetch_add(1, Ordering::SeqCst);
        Ok(if user == "misty" && password == PASSWORD {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut russh::server::Session,
    ) -> Result<(), Self::Error> {
        match self.channels.remove(&id) {
            Some(channel) if name == "sftp" => {
                session.channel_success(id)?;
                russh_sftp::server::run(channel.into_stream(), Disk::default()).await;
            }
            _ => session.channel_failure(id)?,
        }
        Ok(())
    }
}

enum Open {
    File(std::fs::File, PathBuf),
    Dir(Option<Vec<File>>),
}

#[derive(Default)]
struct Disk {
    next: u32,
    open: HashMap<String, Open>,
}

fn status(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

fn failed(error: std::io::Error) -> StatusCode {
    match error.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

impl Disk {
    fn hold(&mut self, open: Open) -> SftpHandle {
        self.next += 1;
        let key = self.next.to_string();
        self.open.insert(key.clone(), open);
        SftpHandle::from(key)
    }

    fn key(handle: &SftpHandle) -> String {
        String::from_utf8_lossy(handle.as_bytes()).into_owned()
    }
}

impl russh_sftp::server::Handler for Disk {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
        Ok(Version::new())
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, StatusCode> {
        let home = PathBuf::from(std::env::var("MISTY_FAKE_SFTP_HOME").unwrap());
        let path = home.join(path.trim_start_matches("./"));
        let real = std::fs::canonicalize(&path).map_err(failed)?;
        Ok(Name {
            id,
            files: vec![File::dummy(real.to_string_lossy())],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        let meta = std::fs::metadata(path).map_err(failed)?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, StatusCode> {
        let meta = std::fs::symlink_metadata(path).map_err(failed)?;
        Ok(Attrs {
            id,
            attrs: FileAttributes::from(&meta),
        })
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, StatusCode> {
        match self.open.get(&Self::key(&handle)) {
            Some(Open::File(_, path)) => self.stat(id, path.to_string_lossy().into_owned()).await,
            _ => Err(StatusCode::Failure),
        }
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, StatusCode> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&path).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let meta = std::fs::symlink_metadata(entry.path()).map_err(failed)?;
            files.push(File::new(
                entry.file_name().to_string_lossy(),
                FileAttributes::from(&meta),
            ));
        }
        Ok(Handle {
            id,
            handle: self.hold(Open::Dir(Some(files))),
        })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
        match self.open.get_mut(&Self::key(&handle)) {
            Some(Open::Dir(files)) => match files.take() {
                Some(files) => Ok(Name { id, files }),
                None => Err(StatusCode::Eof),
            },
            _ => Err(StatusCode::Failure),
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusCode> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        if flags.contains(OpenFlags::WRITE) {
            options.write(true);
        }
        if flags.contains(OpenFlags::CREATE) && flags.contains(OpenFlags::EXCLUDE) {
            options.create_new(true);
        } else if flags.contains(OpenFlags::CREATE) {
            options.create(true);
        }
        let file = options.open(&filename).map_err(failed)?;
        Ok(Handle {
            id,
            handle: self.hold(Open::File(file, PathBuf::from(filename))),
        })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, StatusCode> {
        let Some(Open::File(file, _)) = self.open.get_mut(&Self::key(&handle)) else {
            return Err(StatusCode::Failure);
        };
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        let mut data = vec![0u8; len as usize];
        let read = file.read(&mut data).map_err(failed)?;
        if read == 0 {
            return Err(StatusCode::Eof);
        }
        data.truncate(read);
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, StatusCode> {
        let Some(Open::File(file, _)) = self.open.get_mut(&Self::key(&handle)) else {
            return Err(StatusCode::Failure);
        };
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        file.write_all(&data).map_err(failed)?;
        Ok(status(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
        self.open.remove(&Self::key(&handle));
        Ok(status(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _: FileAttributes,
    ) -> Result<Status, StatusCode> {
        std::fs::create_dir(path).map_err(failed)?;
        Ok(status(id))
    }

    async fn rename(&mut self, id: u32, from: String, to: String) -> Result<Status, StatusCode> {
        if Path::new(&to).exists() {
            return Err(StatusCode::Failure);
        }
        // One that can't be moved.
        if from.contains("stuck") {
            return Err(StatusCode::PermissionDenied);
        }
        std::fs::rename(from, to).map_err(failed)?;
        Ok(status(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        std::fs::remove_dir(path).map_err(failed)?;
        Ok(status(id))
    }

    async fn remove(&mut self, id: u32, path: String) -> Result<Status, StatusCode> {
        std::fs::remove_file(path).map_err(failed)?;
        Ok(status(id))
    }
}

async fn serve() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = Arc::new(russh::server::Config {
        auth_rejection_time: Duration::from_millis(1),
        auth_rejection_time_initial: Some(Duration::from_millis(0)),
        keys: vec![key(SERVER)],
        ..Default::default()
    });
    let mut server = FakeServer {
        client: key(CLIENT).public_key().clone(),
    };
    tokio::spawn(async move {
        let _ = server.run_on_socket(config, &listener).await;
    });
    port
}

fn options(port: u16, key: &Path, user: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("endpoint".to_owned(), format!("sftp://127.0.0.1:{port}")),
        ("user".to_owned(), user.to_owned()),
        ("key".to_owned(), key.to_string_lossy().into_owned()),
    ])
}

fn with_password(port: u16, password: &str) -> CloudProvider {
    let mut options = options(port, Path::new(""), "misty");
    options.remove("key");
    let secrets = BTreeMap::from([("password".to_owned(), password.to_owned())]);
    CloudProvider::from_parts("sftp", "", &options, &secrets).unwrap()
}

/// What a move and a replacement must never lose, as the other storages' tests ask of them.
async fn moves_lose_nothing(provider: &CloudProvider, served: &Path) {
    let at = |path: &str| served.join("Moves").join(path);
    let put = |path: &str, bytes: &str| {
        std::fs::create_dir_all(at(path).parent().unwrap()).unwrap();
        std::fs::write(at(path), bytes).unwrap();
    };
    let read = |path: &str| std::fs::read_to_string(at(path)).unwrap_or_default();

    put("Work/plan.txt", "mine");
    put("Old/plan.txt", "theirs");
    for moved in [
        provider
            .carry("Moves/Work/plan.txt", "Moves/Old/plan.txt")
            .await,
        provider
            .carry_on("Moves/Work/plan.txt", "Moves/Old/plan.txt")
            .await,
    ] {
        assert!(matches!(moved, Err(sources::SourceError::Taken(_))));
    }
    assert_eq!(
        (read("Work/plan.txt"), read("Old/plan.txt")),
        ("mine".into(), "theirs".into())
    );
    put("stuck/a.txt", "a");
    assert!(provider.carry("Moves/stuck", "Moves/New/a").await.is_err());
    assert_eq!(read("stuck/a.txt"), "a");
    assert!(!at("New/a").exists());

    // The new item can't take the name, so the old one has it again.
    put("Work/new-stuck.txt", "new");
    let was = provider.stat("Moves/Work/plan.txt").await.unwrap();
    let mut swap = provider.swap_of("Moves/Work/plan.txt", "Moves/Work/new-stuck.txt", &was);
    let done = provider.swap(&mut swap, None, &mut |_| Ok(())).await;
    assert!(done.is_err());
    assert_eq!(
        (read("Work/plan.txt"), read("Work/new-stuck.txt")),
        ("mine".into(), "new".into())
    );

    let none = sources::sums::Summed::of([None]).finish();
    assert!(provider
        .confirm("Moves/Work/plan.txt", 4, &none)
        .await
        .is_ok());
    assert!(provider
        .confirm("Moves/Work/plan.txt", 5, &none)
        .await
        .is_err());

    // Originals go only while they are what was copied, and never through a link.
    put("trip/a.txt", "a");
    put("trip/b.txt", "b");
    let mut copied = Vec::new();
    for path in ["Moves/trip", "Moves/trip/a.txt"] {
        copied.push(provider.stat(path).await.unwrap());
    }
    assert!(provider.remove_copied(&copied).await.is_err());
    copied.push(provider.stat("Moves/trip/b.txt").await.unwrap());
    let link = at("trip/link");
    std::os::unix::fs::symlink(at("Old"), &link).unwrap();
    assert_eq!(provider.links("Moves/trip").await.unwrap(), ["link"]);
    assert!(provider.remove_copied(&copied).await.is_err());
    std::fs::remove_file(&link).unwrap();
    assert_eq!(
        (read("trip/a.txt"), read("trip/b.txt")),
        ("a".into(), "b".into())
    );
    provider.remove_copied(&copied).await.unwrap();
    assert!(!at("trip").exists());
    assert_eq!(read("Old/plan.txt"), "theirs");
    std::fs::remove_dir_all(served.join("Moves")).unwrap();
}

fn known_line(port: u16, public: &str) -> String {
    let mut parts = public.split_whitespace();
    format!(
        "[127.0.0.1]:{port} {} {}\n",
        parts.next().unwrap(),
        parts.next().unwrap()
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn sftp_reaches_only_a_known_server_and_reads_and_writes_its_folder() {
    let root = tempfile::Builder::new()
        .prefix("misty-sftp-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(root.path()).unwrap();
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    let served = root.join("served");
    std::fs::create_dir_all(served.join("Docs/deep")).unwrap();
    std::fs::write(served.join("Docs/notes.txt"), b"hello over sftp").unwrap();
    std::fs::write(served.join("Docs/deep/inside.md"), b"deep").unwrap();
    std::fs::write(served.join("top.bin"), vec![7u8; 1000]).unwrap();
    std::env::set_var("MISTY_FAKE_SFTP_HOME", &served);
    let client_key = root.join("id_misty");
    write_key(&client_key, &key(CLIENT));
    let locked_key = root.join("id_locked");
    write_key(&locked_key, &locked(&key(CLIENT)));
    let known = root.join("known_hosts");
    sftp::set_known_hosts(known.clone());

    let port = serve().await;
    let endpoint = format!("misty@127.0.0.1:{port}");
    let none = BTreeMap::new();

    let seen = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(seen.port, port);
    assert_eq!(seen.algorithm, "ssh-ed25519");
    assert!(seen.fingerprint.starts_with("SHA256:"));
    assert!(public(SERVER).starts_with(&seen.key));
    assert_eq!(serde_json::to_value(&seen).unwrap()["standing"], "unknown");
    let provider =
        CloudProvider::from_parts("sftp", "", &options(port, &client_key, "misty"), &none).unwrap();
    let refused = provider.check().await.unwrap_err().to_string();
    assert!(
        refused.contains("doesn't know this server's key"),
        "{refused}"
    );
    // A server that isn't known never gets to see a password.
    let trusting = with_password(port, PASSWORD);
    assert!(trusting.check().await.is_err());
    assert_eq!(PASSWORDS.load(Ordering::SeqCst), 0);
    assert!(!known.exists());

    std::fs::write(&known, known_line(port, &public(OTHER))).unwrap();
    let changed = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(
        serde_json::to_value(&changed).unwrap()["standing"],
        "changed"
    );
    let refused = provider.check().await.unwrap_err().to_string();
    assert!(
        refused.contains("isn't the one this computer knows"),
        "{refused}"
    );
    assert!(sftp::trust("127.0.0.1", port, &seen.key).is_err());
    // A key of another kind than the one known is a changed key too, not a new server.
    let other = "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=";
    std::fs::write(&known, known_line(port, other)).unwrap();
    let other_kind = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(
        serde_json::to_value(&other_kind).unwrap()["standing"],
        "changed"
    );
    // A list that can't be opened isn't an empty one.
    std::fs::set_permissions(&known, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unread = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(
        serde_json::to_value(&unread).unwrap()["standing"],
        "changed"
    );
    assert!(sftp::trust("127.0.0.1", port, &seen.key).is_err());
    std::fs::set_permissions(&known, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::remove_file(&known).unwrap();

    assert!(sftp::trust("127.0.0.1", port, "not a key").is_err());
    // Only the key the server itself showed can be accepted.
    assert!(sftp::trust("127.0.0.1", port, &public(OTHER)).is_err());
    assert!(sftp::trust("127.0.0.2", port, &seen.key).is_err());
    sftp::trust("127.0.0.1", port, &seen.key).unwrap();
    assert!(std::fs::read_to_string(&known)
        .unwrap()
        .contains("ssh-ed25519"));
    sftp::trust("127.0.0.1", port, &seen.key).unwrap();
    let trusted = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(serde_json::to_value(&trusted).unwrap()["standing"], "known");
    assert!(!home.join(".ssh").exists());

    trusting.check().await.unwrap();
    let wrong = with_password(port, "another").check().await;
    let refused = wrong.unwrap_err().to_string();
    assert!(
        refused.contains("didn't accept this user and password"),
        "{refused}"
    );
    // With a key named, no password goes out.
    let before = PASSWORDS.load(Ordering::SeqCst);

    let stranger =
        CloudProvider::from_parts("sftp", "", &options(port, &client_key, "intruder"), &none)
            .unwrap();
    let refused = stranger.check().await.unwrap_err().to_string();
    assert!(
        refused.contains("didn't accept this user and key"),
        "{refused}"
    );
    let missing_key = CloudProvider::from_parts(
        "sftp",
        "",
        &options(port, &root.join("nope"), "misty"),
        &none,
    )
    .unwrap();
    assert!(missing_key
        .check()
        .await
        .unwrap_err()
        .to_string()
        .contains("no key file"));
    let locked =
        CloudProvider::from_parts("sftp", "", &options(port, &locked_key, "misty"), &none).unwrap();
    assert!(locked
        .check()
        .await
        .unwrap_err()
        .to_string()
        .contains("passphrase"));
    assert!(CloudProvider::from_parts("sftp", "", &BTreeMap::new(), &none).is_err());
    assert!(CloudProvider::from_parts(
        "sftp",
        "",
        &BTreeMap::from([("endpoint".to_owned(), "127.0.0.1".to_owned())]),
        &none
    )
    .is_err());

    provider.check().await.unwrap();
    assert_eq!(PASSWORDS.load(Ordering::SeqCst), before);
    let mut names: Vec<(String, bool)> = provider
        .list("")
        .await
        .unwrap()
        .into_iter()
        .map(|item| (item.path, item.folder))
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![("Docs".into(), true), ("top.bin".into(), false)]
    );
    let stat = provider.stat("Docs/notes.txt").await.unwrap();
    assert_eq!((stat.name.as_str(), stat.size), ("notes.txt", 15));
    assert!(stat.modified > 0);
    assert_eq!(
        provider.read_range("Docs/notes.txt", 6, 4).await.unwrap(),
        b"over"
    );
    assert!(provider
        .read_range("Docs/notes.txt", 100, 4)
        .await
        .unwrap()
        .is_empty());
    assert!(provider
        .stat("absent.txt")
        .await
        .unwrap_err()
        .to_string()
        .contains("isn't there"));
    assert!(provider.taken("Docs").await.unwrap());
    assert!(!provider.taken("absent").await.unwrap());
    let mut walked: Vec<String> = provider
        .walk()
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    walked.sort();
    assert_eq!(
        walked,
        vec![
            "Docs",
            "Docs/deep",
            "Docs/deep/inside.md",
            "Docs/notes.txt",
            "top.bin"
        ]
    );

    // A folder closed to this account is left out, and the rest is still found.
    std::fs::create_dir(served.join("Shut")).unwrap();
    std::fs::write(served.join("Shut/in.txt"), b"in").unwrap();
    std::fs::set_permissions(served.join("Shut"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let around = provider.walk().await;
    std::fs::set_permissions(served.join("Shut"), std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::remove_dir_all(served.join("Shut")).unwrap();
    assert_eq!(around.unwrap().len(), 6);

    let made = provider.create("Docs", "new.txt", false).await.unwrap();
    assert_eq!((made.path.as_str(), made.size), ("Docs/new.txt", 0));
    assert!(provider.create("Docs", "new.txt", false).await.is_err());
    assert!(provider.create("Docs", "a/b", false).await.is_err());
    assert!(provider.create("", ".trash", true).await.is_err());
    let folder = provider.create("", "Made", true).await.unwrap();
    assert!(folder.folder && served.join("Made").is_dir());
    provider.make_folder("Made/one/two").await.unwrap();
    assert!(served.join("Made/one/two").is_dir());
    assert!(provider.make_folder("top.bin/inner").await.is_err());
    provider.make_folder("/").await.unwrap();

    let mut upload = provider.upload("Up/load.txt", 12).await.unwrap();
    upload.put(b"first ".to_vec()).await.unwrap();
    upload.put(b"second".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert_eq!(
        std::fs::read(served.join("Up/load.txt")).unwrap(),
        b"first second"
    );
    assert!(provider.upload("Up/load.txt", 12).await.is_err());
    let mut dropped = provider.upload("Up/dropped.txt", 9).await.unwrap();
    dropped.put(b"half".to_vec()).await.unwrap();
    assert!(!served.join("Up/dropped.txt").exists());
    dropped.abandon().await;
    let mut short = provider.upload("Up/dropped.txt", 9).await.unwrap();
    short.put(b"half".to_vec()).await.unwrap();
    assert!(short.finish().await.is_err());
    let mut late = provider.upload("Up/late.txt", 4).await.unwrap();
    late.put(b"mine".to_vec()).await.unwrap();
    std::fs::write(served.join("Up/late.txt"), b"theirs").unwrap();
    assert!(late.finish().await.is_err());
    assert_eq!(
        std::fs::read(served.join("Up/late.txt")).unwrap(),
        b"theirs"
    );
    let mut left: Vec<_> = std::fs::read_dir(served.join("Up"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["late.txt", "load.txt"]);

    assert_eq!(
        provider.rename("Up/load.txt", "load.txt").await.unwrap(),
        "Up/load.txt"
    );
    assert_eq!(
        provider.rename("Up/load.txt", "renamed.txt").await.unwrap(),
        "Up/renamed.txt"
    );
    assert!(provider.rename("Up/renamed.txt", "../x").await.is_err());
    assert!(provider.rename("", "x").await.is_err());
    std::fs::write(served.join("Up/taken.txt"), b"t").unwrap();
    assert!(provider
        .rename("Up/renamed.txt", "taken.txt")
        .await
        .is_err());
    assert!(!provider.keeps_trash());
    provider.delete("Up/renamed.txt").await.unwrap();
    assert!(!served.join("Up/renamed.txt").exists());
    assert!(provider.delete("Up/renamed.txt").await.is_err());
    assert!(provider.delete("").await.is_err());
    std::fs::create_dir_all(served.join("Old/deep/er")).unwrap();
    std::fs::write(served.join("Old/deep/a.txt"), b"a").unwrap();
    std::os::unix::fs::symlink(served.join("Docs"), served.join("Old/link")).unwrap();
    provider.delete("Old").await.unwrap();
    assert!(!served.join("Old").exists());
    assert!(served.join("Docs/notes.txt").exists());

    std::fs::write(served.join("Up/plan.txt"), b"old").unwrap();
    let was = provider.stat("Up/plan.txt").await.unwrap();
    let (part, mut upload) = provider.upload_beside("Up/plan.txt", 5).await.unwrap();
    upload.put(b"newer".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    provider.replace("Up/plan.txt", &part, &was).await.unwrap();
    assert_eq!(std::fs::read(served.join("Up/plan.txt")).unwrap(), b"newer");
    assert_eq!(std::fs::read_dir(served.join(".trash")).unwrap().count(), 1);
    assert!(!provider
        .walk()
        .await
        .unwrap()
        .iter()
        .any(|item| item.path.starts_with(".trash")));

    moves_lose_nothing(&provider, &served).await;

    let rooted = CloudProvider::from_parts(
        "sftp",
        &served.join("Docs").to_string_lossy(),
        &options(port, &client_key, "misty"),
        &none,
    )
    .unwrap();
    let names: Vec<String> = rooted
        .list("deep")
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    assert_eq!(names, vec!["deep/inside.md"]);
    let relative = CloudProvider::from_parts(
        "sftp",
        "~/Docs",
        &options(port, &client_key, "misty"),
        &none,
    )
    .unwrap();
    assert_eq!(
        relative.read_range("notes.txt", 0, 5).await.unwrap(),
        b"hello"
    );
    let file_root = CloudProvider::from_parts(
        "sftp",
        &served.join("top.bin").to_string_lossy(),
        &options(port, &client_key, "misty"),
        &none,
    )
    .unwrap();
    assert!(file_root.check().await.is_err());

    files::disk::allow_files();
    cloud::set_credentials(move |_, _| Ok(BTreeMap::new()));
    let sources = Sources::open(&root.join("data")).unwrap();
    let runtime = tokio::runtime::Handle::current();
    let mut kinds = Kinds::new();
    sources::register_jobs(&mut kinds);
    let jobs = Jobs::in_memory(kinds, runtime, 2).unwrap();
    jobs.start().unwrap();
    sources::index::attach_queue(&jobs);
    let place = sources
        .add(
            SourceKind::Network,
            "Server",
            Origin::Cloud {
                service: "sftp".into(),
                account: format!("misty@127.0.0.1:{port}"),
                root: String::new(),
                options: options(port, &client_key, "misty"),
            },
            false,
        )
        .unwrap();
    let id = jobs
        .dispatch(ListJob {
            source: place.id.0.clone(),
            name: place.name.clone(),
        })
        .unwrap();
    assert!(matches!(jobs.wait(id).await, Outcome::Completed(_)));
    let store = sources.store(&place.id).unwrap();
    assert!(store.get("Docs/deep/inside.md").unwrap().is_some());
    assert!(store.get("Up/taken.txt").unwrap().is_some());
    let reading = jobs
        .dispatch(sources::index::ContentJob {
            source: place.id.0.clone(),
            name: place.name.clone(),
        })
        .unwrap();
    jobs.wait(reading).await;
    assert!(store
        .get("Docs/notes.txt")
        .unwrap()
        .unwrap()
        .content_id
        .is_some());
    assert!(CloudProvider::for_source(&place).is_ok());
}
