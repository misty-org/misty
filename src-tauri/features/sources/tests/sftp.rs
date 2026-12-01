use std::{
    collections::{BTreeMap, HashMap},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Arc,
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

const SERVER_KEY: &str = r#"-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW
QyNTUxOQAAACA16oH4EnyZgI03/mytM0Eh3bk2DmCrP0Fi0jOfHEJ/kwAAAJDg3tTn4N7U
5wAAAAtzc2gtZWQyNTUxOQAAACA16oH4EnyZgI03/mytM0Eh3bk2DmCrP0Fi0jOfHEJ/kw
AAAEB40amVBvh3DgTnbEtHAVQXsSg+5JFGM/QRpyc/KgGHZTXqgfgSfJmAjTf+bK0zQSHd
uTYOYKs/QWLSM58cQn+TAAAAC3Rlc3Qtc2VydmVyAQI=
-----END OPENSSH PRIVATE KEY-----
"#;
const SERVER_PUBLIC: &str = r#"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDXqgfgSfJmAjTf+bK0zQSHduTYOYKs/QWLSM58cQn+T test-server"#;
const CLIENT_KEY: &str = r#"-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW
QyNTUxOQAAACCjBJCIt95GS5mpkvm4DdcO6Ipedji3UNMAD98KH9pHwwAAAJAmfLoSJny6
EgAAAAtzc2gtZWQyNTUxOQAAACCjBJCIt95GS5mpkvm4DdcO6Ipedji3UNMAD98KH9pHww
AAAEAKeUqwtO/DGCjKaQuxLJJE+KfWTU0sEJ9Q6xy5KX2K76MEkIi33kZLmamS+bgN1w7o
il52OLdQ0wAP3wof2kfDAAAAC3Rlc3QtY2xpZW50AQI=
-----END OPENSSH PRIVATE KEY-----
"#;
const CLIENT_PUBLIC: &str = r#"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIKMEkIi33kZLmamS+bgN1w7oil52OLdQ0wAP3wof2kfD test-client"#;
const OTHER_PUBLIC: &str = r#"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINfHoVMwcXwKKX2ucFlVKnX7JwdaR9t3Us//VsMxLfrF test-other"#;
const LOCKED_KEY: &str = r#"-----BEGIN OPENSSH PRIVATE KEY-----
b3BlbnNzaC1rZXktdjEAAAAACmFlczI1Ni1jdHIAAAAGYmNyeXB0AAAAGAAAABDwE3aQcS
OUrGr+mIwcrlmoAAAAGAAAAAEAAAAzAAAAC3NzaC1lZDI1NTE5AAAAIN7HIWmi8YU1K4Za
eLKYbFBbDw0ccbvFAQGhd6cyVx2ZAAAAkPGG+giyo+tGUZMOX/LJPk1wotOtzU4+tPEa9x
p0GONs5drzlqMa3O/qP2J66fSjKz6HRJW+VIhL/ez0H0/73bmuDaDSH9f+MJX8sckjFTuF
GNO6A1HUTIfiA5FGHL5aPmueicCrY/MTJ4EEz9fZ6fG+uAiexAlOhB5mP5MdhWgid2inZV
x/vtO0zh38PwVlKg==
-----END OPENSSH PRIVATE KEY-----
"#;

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
        std::fs::rename(from, to).map_err(failed)?;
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
        keys: vec![keys::PrivateKey::from_openssh(SERVER_KEY).unwrap()],
        ..Default::default()
    });
    let mut server = FakeServer {
        client: keys::PublicKey::from_openssh(CLIENT_PUBLIC).unwrap(),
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
    std::fs::write(&client_key, CLIENT_KEY).unwrap();
    let locked_key = root.join("id_locked");
    std::fs::write(&locked_key, LOCKED_KEY).unwrap();
    let known = root.join("known_hosts");
    sftp::set_known_hosts(known.clone());

    let port = serve().await;
    let endpoint = format!("misty@127.0.0.1:{port}");
    let none = BTreeMap::new();

    let seen = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(seen.port, port);
    assert_eq!(seen.algorithm, "ssh-ed25519");
    assert!(seen.fingerprint.starts_with("SHA256:"));
    assert!(SERVER_PUBLIC.starts_with(&seen.key));
    assert_eq!(serde_json::to_value(&seen).unwrap()["standing"], "unknown");
    let provider =
        CloudProvider::from_parts("sftp", "", &options(port, &client_key, "misty"), &none).unwrap();
    let refused = provider.check().await.unwrap_err().to_string();
    assert!(
        refused.contains("doesn't know this server's key"),
        "{refused}"
    );
    assert!(!known.exists());

    std::fs::write(&known, known_line(port, OTHER_PUBLIC)).unwrap();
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
    std::fs::remove_file(&known).unwrap();

    assert!(sftp::trust("127.0.0.1", port, "not a key").is_err());
    sftp::trust("127.0.0.1", port, &seen.key).unwrap();
    assert!(std::fs::read_to_string(&known)
        .unwrap()
        .contains("ssh-ed25519"));
    sftp::trust("127.0.0.1", port, &seen.key).unwrap();
    let trusted = sftp::server_key(&endpoint).await.unwrap();
    assert_eq!(serde_json::to_value(&trusted).unwrap()["standing"], "known");
    assert!(!home.join(".ssh").exists());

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
    assert!(!provider.conditional());
    assert!(provider
        .write_if("x.txt", b"x".to_vec(), None)
        .await
        .is_err());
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

    let mut upload = provider.upload("Up/load.txt").await.unwrap();
    upload.put(b"first ".to_vec()).await.unwrap();
    upload.put(b"second".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert_eq!(
        std::fs::read(served.join("Up/load.txt")).unwrap(),
        b"first second"
    );
    assert!(provider.upload("Up/load.txt").await.is_err());
    let mut dropped = provider.upload("Up/dropped.txt").await.unwrap();
    dropped.put(b"half".to_vec()).await.unwrap();
    dropped.abandon().await;
    assert!(!served.join("Up/dropped.txt").exists());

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
    let held = provider.trash("Up/renamed.txt").await.unwrap();
    assert!(held.starts_with(".trash/") && held.ends_with("Up%2Frenamed.txt"));
    assert!(served.join(&held).exists());
    assert!(!served.join("Up/renamed.txt").exists());
    assert!(provider.trash(".trash/x").await.is_err());
    assert!(provider.trash("").await.is_err());
    assert!(!provider
        .walk()
        .await
        .unwrap()
        .iter()
        .any(|item| item.path.starts_with(".trash")));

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

    cloud::set_credentials(move |_| Ok(BTreeMap::new()));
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
    assert!(place.uri().starts_with("sftp://misty@127.0.0.1"));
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
    assert!(cloud::provider(&place).is_ok());
}
