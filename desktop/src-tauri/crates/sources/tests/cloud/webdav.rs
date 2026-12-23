use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use sources::{bytes::ByteProvider, cloud::CloudProvider, SourceError};

use crate::fake::{self, decode, Answer, Request};

pub(crate) struct Dav {
    endpoint: String,
    root: tempfile::TempDir,
    refuse: Arc<Mutex<Option<u16>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Dav {
    pub(crate) fn start() -> Self {
        let root = tempfile::tempdir().unwrap();
        let refuse = Arc::new(Mutex::new(None));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (top, refusing, asking) = (root.path().to_path_buf(), refuse.clone(), asked.clone());
        let base = fake::serve(move |request| {
            asking.lock().unwrap().push(format!(
                "{} {} {}",
                request.method,
                decode(&request.path),
                request.header("authorization").unwrap_or("")
            ));
            let (status, body) = match *refusing.lock().unwrap() {
                Some(status) => (status, Vec::new()),
                None => answer(&top, request),
            };
            Answer::new(status, body).with("Content-Type", "application/xml")
        });
        let endpoint = format!("{base}/dav");
        Self {
            endpoint,
            root,
            refuse,
            asked,
        }
    }

    pub(crate) fn provider(&self, secrets: &[(&str, &str)]) -> CloudProvider {
        let options = BTreeMap::from([("endpoint".to_owned(), self.endpoint.clone())]);
        let secrets = secrets
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        CloudProvider::from_parts("webdav", "", &options, &secrets).unwrap()
    }

    pub(crate) fn at(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    fn refuse_with(&self, status: Option<u16>) {
        *self.refuse.lock().unwrap() = status;
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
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

fn under(path: &Path, into: &mut Vec<PathBuf>) {
    let mut children: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .flatten()
        .map(|child| child.path())
        .collect();
    children.sort();
    for child in children {
        into.push(child);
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
                Some("1") if path.is_dir() => under(&path, &mut found),
                // Many servers refuse to list everything at once.
                Some("infinity") if path.is_dir() => return (403, Vec::new()),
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
            if request.header("overwrite") == Some("F") && to.exists() {
                return (412, Vec::new());
            }
            if path.to_string_lossy().contains("stuck") {
                return (403, Vec::new());
            }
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

    let mut upload = provider.upload("/clips/take.mov", 12).await.unwrap();
    upload.put(b"first ".to_vec()).await.unwrap();
    upload.put(b"second".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert_eq!(
        std::fs::read(dav.at("clips/take.mov")).unwrap(),
        b"first second"
    );

    let mut dropped = provider.upload("clips/left.mov", 9).await.unwrap();
    dropped.put(b"half".to_vec()).await.unwrap();
    dropped.abandon().await;
    let mut short = provider.upload("clips/left.mov", 9).await.unwrap();
    short.put(b"half".to_vec()).await.unwrap();
    assert!(matches!(short.finish().await, Err(SourceError::Changed)));

    // Someone takes the name while the file is on its way.
    let mut late = provider.upload("clips/late.mov", 4).await.unwrap();
    std::fs::write(dav.at("clips/late.mov"), b"theirs").unwrap();
    late.put(b"mine".to_vec()).await.unwrap();
    assert!(matches!(late.finish().await, Err(SourceError::Taken(name)) if name == "late.mov"));
    assert_eq!(std::fs::read(dav.at("clips/late.mov")).unwrap(), b"theirs");
    assert!(matches!(
        provider.upload("clips/take.mov", 1).await,
        Err(SourceError::Taken(_))
    ));
    settled(&dav.at("clips"), &["late.mov", "take.mov"]);
}

/// Waits for what an upload left to be cleared, since a server may still be writing it down.
fn settled(folder: &Path, names: &[&str]) {
    let there = || {
        let mut found: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        found
    };
    for _ in 0..100 {
        if there() == names {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(there(), names);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_file_goes_to_the_trash_and_only_if_it_is_the_one_that_was_read() {
    let dav = Dav::start();
    std::fs::write(dav.at("plan.md"), b"old").unwrap();
    let provider = dav.provider(&[]);
    let was = provider.stat("plan.md").await.unwrap();

    let (part, mut upload) = provider.upload_beside("plan.md", 5).await.unwrap();
    upload.put(b"newer".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert_eq!(std::fs::read(dav.at("plan.md")).unwrap(), b"old");
    assert!(provider
        .list("")
        .await
        .unwrap()
        .iter()
        .all(|item| item.name == "plan.md"));
    provider.replace("plan.md", &part, &was).await.unwrap();
    assert_eq!(std::fs::read(dav.at("plan.md")).unwrap(), b"newer");
    let kept: Vec<_> = std::fs::read_dir(dav.at(".trash"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"old");
    let walked = provider.walk().await.unwrap();
    assert!(walked.iter().all(|item| !item.path.starts_with(".trash")));

    let (part, mut upload) = provider.upload_beside("plan.md", 1).await.unwrap();
    upload.put(b"x".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert!(matches!(
        provider.replace("plan.md", &part, &was).await,
        Err(SourceError::Changed)
    ));
    assert_eq!(std::fs::read(dav.at("plan.md")).unwrap(), b"newer");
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
async fn a_delete_is_for_good_and_only_of_what_was_named() {
    let dav = Dav::start();
    std::fs::create_dir_all(dav.at("box/inner")).unwrap();
    std::fs::write(dav.at("box/inner/x.txt"), b"x").unwrap();
    std::fs::write(dav.at("box/kept.txt"), b"k").unwrap();
    std::fs::write(dav.at("lone.txt"), b"lone").unwrap();
    let provider = dav.provider(&[]);

    assert!(!provider.keeps_trash());
    provider.delete("/lone.txt").await.unwrap();
    provider.delete("box/inner").await.unwrap();
    assert!(dav
        .asked()
        .iter()
        .any(|line| line.starts_with("DELETE /dav/box/inner/ ")));
    settled(&dav.at(""), &["box"]);
    settled(&dav.at("box"), &["kept.txt"]);
    assert!(matches!(
        provider.delete("lone.txt").await,
        Err(SourceError::Missing)
    ));
    for top in ["", "/", ".."] {
        assert!(provider.delete(top).await.is_err(), "{top:?}");
    }
    assert!(dav.at("box/kept.txt").exists());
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
    dav.refuse_with(Some(401));
    assert!(matches!(
        provider.stat("a.md").await,
        Err(SourceError::SignedOut)
    ));
    dav.refuse_with(None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_that_does_not_answer_is_offline_and_its_address_stays_private() {
    let options = BTreeMap::from([(
        "endpoint".to_owned(),
        "http://127.0.0.1:9/private-folder".to_owned(),
    )]);
    let provider = CloudProvider::from_parts("webdav", "", &options, &BTreeMap::new()).unwrap();
    for error in [
        provider.check().await.unwrap_err(),
        provider.stat("a").await.unwrap_err(),
        provider.taken("a").await.unwrap_err(),
    ] {
        assert!(error.offline(), "{error:?}");
        assert!(!error.to_string().contains("private-folder"), "{error}");
    }
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_share_s_file_with_a_space_at_its_end_is_not_the_one_without() {
    let dav = Dav::start();
    std::fs::write(dav.at("report.txt"), b"plain").unwrap();
    std::fs::write(dav.at("report.txt "), b"spaced").unwrap();
    let provider = dav.provider(&[]);
    assert!(provider.stat("report.txt ").await.is_err());
    assert!(provider.delete("report.txt ").await.is_err());
    assert!(provider.rename("report.txt ", "new.txt").await.is_err());
    assert_eq!(std::fs::read(dav.at("report.txt")).unwrap(), b"plain");
    assert_eq!(std::fs::read(dav.at("report.txt ")).unwrap(), b"spaced");
}

#[test]
fn a_password_is_never_sent_unencrypted() {
    let made = |endpoint: &str, secrets: &[(&str, &str)]| {
        CloudProvider::from_parts("webdav", "", &map(&[("endpoint", endpoint)]), &map(secrets))
            .map(drop)
    };
    let signed = [("username", "ana"), ("password", "secret")];
    let refused = message(made("http://nas.example/dav", &signed).unwrap_err());
    assert!(refused.contains("https"), "{refused}");
    assert!(made("http://nas.example/dav", &[("password", "secret")]).is_err());
    assert!(made("https://nas.example/dav", &signed).is_ok());
    assert!(made("http://127.0.0.1:81/dav", &signed).is_ok());
    assert!(made("http://nas.example/dav", &[]).is_ok());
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
        missing(
            "s3",
            &[("bucket", "b")],
            &[("access_key_id", "k"), ("secret_access_key", "s")]
        ),
        "The storage needs region."
    );
    for gone in ["gcs", "azblob"] {
        assert_eq!(
            missing(gone, &[], &[]),
            format!("Misty doesn't reach {gone} storage.")
        );
    }
    for service in ["gdrive", "onedrive", "dropbox"] {
        assert_eq!(
            missing(service, &[], &[]),
            "The storage needs access_token."
        );
    }
    assert_eq!(missing("webdav", &[], &[]), "The storage needs endpoint.");
    assert_eq!(missing("ftp", &[], &[]), "Misty doesn't reach ftp storage.");
}
