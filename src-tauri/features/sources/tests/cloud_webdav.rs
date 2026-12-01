use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use sources::{bytes::ByteProvider, cloud::CloudProvider, SourceError};

struct Dav {
    endpoint: String,
    root: tempfile::TempDir,
    refuse: Arc<Mutex<Option<u16>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Dav {
    fn start() -> Self {
        let root = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/dav", listener.local_addr().unwrap());
        let refuse = Arc::new(Mutex::new(None));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let shared = (root.path().to_path_buf(), refuse.clone(), asked.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (top, refuse, asked) = shared.clone();
                std::thread::spawn(move || serve(stream, &top, &refuse, &asked));
            }
        });
        Self {
            endpoint,
            root,
            refuse,
            asked,
        }
    }

    fn provider(&self, secrets: &[(&str, &str)]) -> CloudProvider {
        let options = BTreeMap::from([("endpoint".to_owned(), self.endpoint.clone())]);
        let secrets = secrets
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        CloudProvider::from_parts("webdav", "", &options, &secrets).unwrap()
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    fn refuse_with(&self, status: Option<u16>) {
        *self.refuse.lock().unwrap() = status;
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    let mut request = Request {
        method,
        path: target,
        headers,
        body: Vec::new(),
    };
    if request
        .header("transfer-encoding")
        .is_some_and(|value| value.eq_ignore_ascii_case("chunked"))
    {
        loop {
            let mut size = String::new();
            reader.read_line(&mut size).ok()?;
            let size = usize::from_str_radix(size.trim(), 16).ok()?;
            let mut chunk = vec![0; size + 2];
            reader.read_exact(&mut chunk).ok()?;
            if size == 0 {
                break;
            }
            request.body.extend_from_slice(&chunk[..size]);
        }
    } else if let Some(length) = request.header("content-length") {
        let mut body = vec![0; length.parse().ok()?];
        reader.read_exact(&mut body).ok()?;
        request.body = body;
    }
    Some(request)
}

fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() + 1 {
            if let Ok(byte) = u8::from_str_radix(&path[index + 1..index + 3], 16) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap()
}

fn local(top: &Path, target: &str) -> PathBuf {
    let path = target
        .split_once("/dav")
        .map(|(_, rest)| rest)
        .unwrap_or(target);
    let path = path.split('?').next().unwrap_or("");
    top.join(decode(path).trim_matches('/'))
}

fn href(top: &Path, path: &Path) -> String {
    let relative = path
        .strip_prefix(top)
        .unwrap()
        .to_string_lossy()
        .replace(' ', "%20");
    let folder = if path.is_dir() { "/" } else { "" };
    if relative.is_empty() {
        "/dav/".to_owned()
    } else {
        format!("/dav/{relative}{folder}")
    }
}

fn entry(top: &Path, path: &Path) -> String {
    let meta = std::fs::metadata(path).unwrap();
    let kind = if meta.is_dir() {
        "<D:resourcetype><D:collection/></D:resourcetype>".to_owned()
    } else {
        format!(
            "<D:resourcetype/><D:getcontentlength>{0}</D:getcontentlength><D:getetag>\"e{0}\"</D:getetag>",
            meta.len()
        )
    };
    format!(
        "<D:response><D:href>{}</D:href><D:propstat><D:prop><D:getlastmodified>Mon, 01 Jan 2024 00:00:00 GMT</D:getlastmodified>{kind}</D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response>",
        href(top, path)
    )
}

fn under(path: &Path, deep: bool, into: &mut Vec<PathBuf>) {
    let mut children: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .flatten()
        .map(|child| child.path())
        .collect();
    children.sort();
    for child in children {
        into.push(child.clone());
        if deep && child.is_dir() {
            under(&child, deep, into);
        }
    }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for child in std::fs::read_dir(from)?.flatten() {
            copy_all(&child.path(), &to.join(child.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(drop)
    }
}

fn answer(top: &Path, request: &Request) -> (u16, Vec<u8>) {
    let path = local(top, &request.path);
    match request.method.as_str() {
        "PROPFIND" => {
            if !path.exists() {
                return (404, Vec::new());
            }
            let mut found = vec![path.clone()];
            match request.header("depth") {
                Some("1") if path.is_dir() => under(&path, false, &mut found),
                Some("infinity") if path.is_dir() => under(&path, true, &mut found),
                _ => {}
            }
            let body: String = found.iter().map(|one| entry(top, one)).collect();
            let xml = format!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?><D:multistatus xmlns:D=\"DAV:\">{body}</D:multistatus>"
            );
            (207, xml.into_bytes())
        }
        "GET" => match std::fs::read(&path) {
            Ok(bytes) => match request
                .header("range")
                .and_then(|range| range.strip_prefix("bytes="))
            {
                Some(range) => {
                    let (start, end) = range.split_once('-').unwrap();
                    let start: usize = start.parse().unwrap();
                    let end = end
                        .parse::<usize>()
                        .map(|end| end + 1)
                        .unwrap_or(bytes.len())
                        .min(bytes.len());
                    (206, bytes[start..end].to_vec())
                }
                None => (200, bytes),
            },
            Err(_) => (404, Vec::new()),
        },
        "PUT" => {
            if !path.parent().is_some_and(Path::is_dir) {
                return (409, Vec::new());
            }
            std::fs::write(&path, &request.body).unwrap();
            (201, Vec::new())
        }
        "MKCOL" => {
            if path.exists() {
                (405, Vec::new())
            } else if std::fs::create_dir(&path).is_ok() {
                (201, Vec::new())
            } else {
                (409, Vec::new())
            }
        }
        "DELETE" => {
            let gone = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            if gone.is_ok() {
                (204, Vec::new())
            } else {
                (404, Vec::new())
            }
        }
        "COPY" | "MOVE" => {
            let to = local(top, request.header("destination").unwrap_or(""));
            let done = if request.method == "MOVE" {
                std::fs::rename(&path, &to)
            } else {
                copy_all(&path, &to)
            };
            if done.is_ok() {
                (201, Vec::new())
            } else {
                (409, Vec::new())
            }
        }
        _ => (405, Vec::new()),
    }
}

fn serve(stream: TcpStream, top: &Path, refuse: &Mutex<Option<u16>>, asked: &Mutex<Vec<String>>) {
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    while let Some(request) = read_request(&mut reader) {
        asked.lock().unwrap().push(format!(
            "{} {} {}",
            request.method,
            decode(&request.path),
            request.header("authorization").unwrap_or("")
        ));
        let (status, body) = match *refuse.lock().unwrap() {
            Some(status) => (status, Vec::new()),
            None => answer(top, &request),
        };
        let head = format!(
            "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nContent-Type: application/xml\r\n\r\n",
            body.len()
        );
        if writer.write_all(head.as_bytes()).is_err() || writer.write_all(&body).is_err() {
            return;
        }
    }
}

fn message(error: SourceError) -> String {
    error.to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_webdav_share_lists_reads_and_names_its_files() {
    let dav = Dav::start();
    std::fs::create_dir_all(dav.at("notes/old")).unwrap();
    std::fs::write(dav.at("notes/plan.md"), b"the plan").unwrap();
    std::fs::write(dav.at("notes/old/draft.md"), b"draft").unwrap();
    std::fs::write(dav.at("top.txt"), b"top").unwrap();
    let provider = dav.provider(&[("username", "ada"), ("password", "secret")]);

    provider.check().await.unwrap();
    assert!(!provider.conditional());

    let mut listed = provider.list("notes").await.unwrap();
    listed.sort_by(|a, b| a.path.cmp(&b.path));
    let shown: Vec<_> = listed
        .iter()
        .map(|stat| {
            (
                stat.path.as_str(),
                stat.name.as_str(),
                stat.folder,
                stat.size,
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("notes/old", "old", true, 0),
            ("notes/plan.md", "plan.md", false, 8)
        ]
    );
    let top: Vec<_> = provider
        .list("")
        .await
        .unwrap()
        .into_iter()
        .map(|stat| stat.path)
        .collect();
    assert!(top.contains(&"top.txt".to_owned()) && top.contains(&"notes".to_owned()));

    let stat = provider.stat("notes/plan.md").await.unwrap();
    assert_eq!(stat.etag.as_deref(), Some("\"e8\""));
    assert_eq!(
        provider.read_range("notes/plan.md", 4, 100).await.unwrap(),
        b"plan"
    );
    assert_eq!(
        provider.read_range("notes/plan.md", 0, 3).await.unwrap(),
        b"the"
    );
    assert!(provider
        .read_range("notes/plan.md", 8, 5)
        .await
        .unwrap()
        .is_empty());

    let mut walked: Vec<_> = provider
        .walk()
        .await
        .unwrap()
        .into_iter()
        .map(|stat| stat.path)
        .filter(|path| !path.is_empty())
        .collect();
    walked.sort();
    assert_eq!(
        walked,
        [
            "notes",
            "notes/old",
            "notes/old/draft.md",
            "notes/plan.md",
            "top.txt"
        ]
    );

    assert!(dav
        .asked()
        .iter()
        .all(|line| line.ends_with("Basic YWRhOnNlY3JldA==")));
}

#[tokio::test(flavor = "multi_thread")]
async fn new_files_and_folders_take_a_free_plain_name() {
    let dav = Dav::start();
    std::fs::create_dir_all(dav.at("work")).unwrap();
    std::fs::write(dav.at("work/taken.md"), b"x").unwrap();
    let provider = dav.provider(&[]);

    let made = provider.create("/work/", "fresh.md", false).await.unwrap();
    assert_eq!(
        (made.path.as_str(), made.folder, made.size),
        ("work/fresh.md", false, 0)
    );
    assert!(dav.at("work/fresh.md").is_file());

    let folder = provider.create("", "Album", true).await.unwrap();
    assert_eq!((folder.path.as_str(), folder.folder), ("Album", true));
    assert!(dav.at("Album").is_dir());
    assert!(provider.taken("Album").await.unwrap());
    assert!(!provider.taken("Nothing").await.unwrap());

    assert_eq!(
        message(
            provider
                .create("work", "taken.md", false)
                .await
                .unwrap_err()
        ),
        "Something named taken.md is already there."
    );
    for bad in ["", " ", "..", "a/b", "a\\b"] {
        assert_eq!(
            message(provider.create("work", bad, false).await.unwrap_err()),
            "A name can't be empty or hold a slash.",
            "{bad:?}"
        );
    }
    assert_eq!(
        message(provider.create("", ".trash", true).await.unwrap_err()),
        "That name belongs to the storage's trash."
    );

    provider.make_folder("/deep/er/").await.unwrap();
    assert!(dav.at("deep/er").is_dir());
    assert!(dav.asked().iter().all(|line| line.ends_with(' ')));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_lands_whole_only_once_it_finishes() {
    let dav = Dav::start();
    let provider = dav.provider(&[]);

    let mut upload = provider.upload("/clips/take.mov").await.unwrap();
    upload.put(b"first ".to_vec()).await.unwrap();
    upload.put(b"second".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert_eq!(
        std::fs::read(dav.at("clips/take.mov")).unwrap(),
        b"first second"
    );

    let mut dropped = provider.upload("clips/left.mov").await.unwrap();
    dropped.put(b"half".to_vec()).await.unwrap();
    dropped.abandon().await;
    assert!(!dav.at("clips/left.mov").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn renames_move_files_and_whole_folders() {
    let dav = Dav::start();
    std::fs::create_dir_all(dav.at("trip/day1")).unwrap();
    std::fs::write(dav.at("trip/day1/a.jpg"), b"a").unwrap();
    std::fs::write(dav.at("trip/notes.md"), b"n").unwrap();
    std::fs::write(dav.at("trip/other.md"), b"o").unwrap();
    let provider = dav.provider(&[]);

    assert_eq!(
        provider.rename("trip/notes.md", "story.md").await.unwrap(),
        "trip/story.md"
    );
    assert_eq!(std::fs::read(dav.at("trip/story.md")).unwrap(), b"n");
    assert!(!dav.at("trip/notes.md").exists());

    assert_eq!(
        provider.rename("trip/other.md", "other.md").await.unwrap(),
        "trip/other.md"
    );
    assert_eq!(
        message(
            provider
                .rename("trip/other.md", "story.md")
                .await
                .unwrap_err()
        ),
        "Something named story.md is already there."
    );
    assert_eq!(
        message(provider.rename("/", "top").await.unwrap_err()),
        "That's the top of the storage."
    );

    assert_eq!(provider.rename("trip", "Holiday").await.unwrap(), "Holiday");
    assert_eq!(std::fs::read(dav.at("Holiday/day1/a.jpg")).unwrap(), b"a");
    assert_eq!(std::fs::read(dav.at("Holiday/story.md")).unwrap(), b"n");
    assert!(!dav.at("trip").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delete_keeps_a_copy_in_the_storage_s_trash_out_of_its_walk() {
    let dav = Dav::start();
    std::fs::create_dir_all(dav.at("box/inner")).unwrap();
    std::fs::write(dav.at("box/inner/x.txt"), b"x").unwrap();
    std::fs::write(dav.at("lone.txt"), b"lone").unwrap();
    let provider = dav.provider(&[]);

    let held = provider.trash("/lone.txt").await.unwrap();
    assert!(
        held.starts_with(".trash/") && held.ends_with("-lone.txt"),
        "{held}"
    );
    assert_eq!(std::fs::read(dav.at(&held)).unwrap(), b"lone");
    assert!(!dav.at("lone.txt").exists());

    let folder = provider.trash("box/inner").await.unwrap();
    assert!(folder.ends_with("-box%2Finner"), "{folder}");
    assert_eq!(std::fs::read(dav.at(&folder).join("x.txt")).unwrap(), b"x");
    assert!(!dav.at("box/inner").exists());

    let walked: Vec<_> = provider
        .walk()
        .await
        .unwrap()
        .into_iter()
        .map(|stat| stat.path)
        .filter(|path| !path.is_empty())
        .collect();
    assert_eq!(walked, ["box"]);

    for already in ["", "/", ".trash", ".trash/old"] {
        assert_eq!(
            message(provider.trash(already).await.unwrap_err()),
            "That's already the storage's trash.",
            "{already:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_never_write_where_the_storage_cannot_promise_a_safe_write() {
    let dav = Dav::start();
    let provider = dav.provider(&[]);
    assert_eq!(
        message(provider.write_if("a.md", b"x".to_vec(), None).await.unwrap_err()),
        "This storage can't promise a write won't overwrite someone else's, so agents don't write there."
    );
    assert!(!dav.at("a.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_storage_s_refusals_read_plainly() {
    let dav = Dav::start();
    let provider = dav.provider(&[]);
    assert_eq!(
        message(provider.stat("gone.md").await.unwrap_err()),
        "It isn't there any more."
    );
    dav.refuse_with(Some(403));
    assert_eq!(
        message(provider.check().await.unwrap_err()),
        "The storage refused: check the account's access."
    );
    dav.refuse_with(Some(500));
    let other = message(provider.stat("a.md").await.unwrap_err());
    assert!(other.contains("status: 500"), "{other}");
    dav.refuse_with(None);
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn each_service_asks_for_what_it_needs() {
    let missing = |service: &str, options: &[(&str, &str)], secrets: &[(&str, &str)]| {
        match CloudProvider::from_parts(service, "/", &map(options), &map(secrets)) {
            Ok(_) => String::new(),
            Err(error) => message(error),
        }
    };
    assert_eq!(missing("s3", &[], &[]), "The storage needs bucket.");
    assert_eq!(
        missing("s3", &[("bucket", "b")], &[("access_key_id", "k")]),
        "The storage needs secret_access_key."
    );
    assert_eq!(
        missing(
            "s3",
            &[("bucket", "b"), ("bucket", "")],
            &[("access_key_id", "k"), ("secret_access_key", "s")]
        ),
        "The storage needs bucket."
    );
    assert_eq!(
        missing("gcs", &[("bucket", "b")], &[]),
        "The storage needs credential."
    );
    assert_eq!(
        missing("azblob", &[("container", "c")], &[]),
        "The storage needs endpoint."
    );
    for service in ["gdrive", "onedrive", "dropbox"] {
        assert_eq!(
            missing(service, &[], &[]),
            "The storage needs access_token."
        );
    }
    assert_eq!(missing("webdav", &[], &[]), "The storage needs endpoint.");
    assert_eq!(missing("ftp", &[], &[]), "Misty doesn't reach ftp storage.");
}

#[test]
fn object_stores_promise_conditional_writes_and_drives_do_not() {
    let s3 = CloudProvider::from_parts(
        "s3",
        "",
        &map(&[("bucket", "b"), ("endpoint", "http://127.0.0.1:9")]),
        &map(&[("access_key_id", "k"), ("secret_access_key", "s")]),
    )
    .unwrap();
    assert!(s3.conditional());
    let regional = CloudProvider::from_parts(
        "s3",
        "/folder/",
        &map(&[("bucket", "b"), ("region", "eu-west-1")]),
        &map(&[("access_key_id", "k"), ("secret_access_key", "s")]),
    )
    .unwrap();
    assert!(regional.conditional());
    for service in ["gdrive", "onedrive", "dropbox"] {
        let drive = CloudProvider::from_parts(
            service,
            "",
            &BTreeMap::new(),
            &map(&[("access_token", "t")]),
        )
        .unwrap();
        assert!(!drive.conditional(), "{service}");
    }
    let blob = CloudProvider::from_parts(
        "azblob",
        "",
        &map(&[
            ("container", "c"),
            ("endpoint", "http://127.0.0.1:9"),
            ("account_name", "acct"),
        ]),
        &map(&[("account_key", "a2V5")]),
    );
    assert!(blob.is_ok());
}
