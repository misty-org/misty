//! Listings of a place as the background job makes them, against a stand-in for Dropbox.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
};

use jobs::{Jobs, Kinds, Outcome};
use serde_json::json;
use sources::{
    bytes::ByteProvider,
    cloud::{self, CloudProvider, ListJob},
    index, Origin, Source, SourceKind, Sources,
};

use crate::fake::{self, Answer};

/// What a place's account is signed in with, by its name.
#[derive(Clone, Default)]
struct Signed {
    token: String,
    next: String,
    ends_in_s: i64,
    asked: usize,
}

static SIGNED: Mutex<BTreeMap<String, Signed>> = Mutex::new(BTreeMap::new());
static ANNOUNCED: AtomicUsize = AtomicUsize::new(0);
/// The tests share one queue and one count of what was announced.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn now_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn opened() -> (&'static Sources, &'static Jobs) {
    static OPENED: OnceLock<(tokio::runtime::Runtime, Jobs)> = OnceLock::new();
    let (_, jobs) = OPENED.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap().keep();
        Sources::open(&dir).unwrap();
        cloud::set_credentials(|id, refused| {
            let mut signed = SIGNED.lock().unwrap();
            let kept = signed.get_mut(&id.0).ok_or("Sign in again.")?;
            kept.asked += 1;
            if refused == Some(kept.token.as_str()) {
                kept.token = kept.next.clone();
                kept.ends_in_s = 3600;
            }
            Ok(BTreeMap::from([
                ("access_token".to_owned(), kept.token.clone()),
                (
                    "expires_at".to_owned(),
                    (now_s() + kept.ends_in_s).to_string(),
                ),
            ]))
        });
        index::set_announcer(|| {
            ANNOUNCED.fetch_add(1, Ordering::SeqCst);
        });
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut kinds = Kinds::new();
        sources::register_jobs(&mut kinds);
        let jobs = Jobs::in_memory(kinds, runtime.handle().clone(), 2).unwrap();
        jobs.start().unwrap();
        index::attach_queue(&jobs);
        (runtime, jobs)
    });
    (Sources::get().unwrap(), jobs)
}

#[derive(Default)]
struct Far {
    /// A folder's path to the names in it; one that is also a key here is a folder.
    folders: BTreeMap<String, Vec<String>>,
    shut: BTreeSet<String>,
    token: String,
    refused: usize,
    /// A folder whose listing waits, and whether it was asked for.
    held: Option<String>,
    waiting: bool,
}

type Shared = Arc<(Mutex<Far>, Condvar)>;

fn folders(of: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    of.iter()
        .map(|(path, names)| {
            let names = names.iter().map(|name| (*name).to_owned()).collect();
            ((*path).to_owned(), names)
        })
        .collect()
}

fn far(name: &str, holds: &[(&str, &[&str])]) -> (Shared, Source) {
    let (sources, _) = opened();
    let shared: Shared = Arc::default();
    {
        let mut far = shared.0.lock().unwrap();
        far.folders = folders(holds);
        far.token = "first".into();
    }
    let served = shared.clone();
    let base = fake::serve(move |request| {
        let (far, bell) = &*served;
        let mut far = far.lock().unwrap();
        if request.header("authorization") != Some(&format!("Bearer {}", far.token)) {
            far.refused += 1;
            return Answer::json(401, json!({}));
        }
        let body = request.json();
        let path = body["path"].as_str().unwrap_or("").to_owned();
        let show = |far: &Far, path: &str| {
            json!({
                ".tag": if far.folders.contains_key(path) { "folder" } else { "file" },
                "name": path.rsplit('/').next().unwrap(),
                "size": 1,
                "rev": path,
                "server_modified": "2024-01-01T00:00:00Z",
            })
        };
        if request.place().ends_with("get_metadata") {
            return Answer::json(200, show(&far, &path));
        }
        if far.shut.contains(&path) {
            return Answer::json(403, json!({}));
        }
        let entries: Vec<_> = far.folders[&path]
            .iter()
            .map(|name| show(&far, &format!("{path}/{name}")))
            .collect();
        while far.held.as_ref() == Some(&path) {
            far.waiting = true;
            bell.notify_all();
            far = bell.wait(far).unwrap();
        }
        Answer::json(
            200,
            json!({ "entries": entries, "cursor": "", "has_more": false }),
        )
    });
    let origin = Origin::Cloud {
        service: "dropbox".into(),
        account: name.into(),
        root: String::new(),
        options: BTreeMap::from([("test_base".to_owned(), base)]),
    };
    let source = sources
        .add(SourceKind::CloudDrive, name, origin, false)
        .unwrap();
    SIGNED.lock().unwrap().insert(
        source.id.0.clone(),
        Signed {
            token: "first".into(),
            next: "second".into(),
            ends_in_s: 3600,
            asked: 0,
        },
    );
    (shared, source)
}

fn job(source: &Source) -> ListJob {
    ListJob {
        source: source.id.0.clone(),
        name: source.name.clone(),
    }
}

async fn list(source: &Source) -> Outcome {
    let (_, jobs) = opened();
    let id = jobs.dispatch(job(source)).unwrap();
    jobs.wait(id).await
}

fn hold(far: &Shared, folder: &str) {
    let mut held = far.0.lock().unwrap();
    held.held = Some(folder.into());
    held.waiting = false;
}

fn wait_until_held(far: &Shared) {
    let mut held = far.0.lock().unwrap();
    while !held.waiting {
        held = far.1.wait(held).unwrap();
    }
}

fn let_go(far: &Shared) {
    far.0.lock().unwrap().held = None;
    far.1.notify_all();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_the_service_ends_is_got_again_and_the_work_goes_on() {
    let _turn = TURN.lock().await;
    let (far, source) = far("Renewed", &[("", &["a.txt"])]);
    let provider = CloudProvider::for_source(&source).unwrap();
    assert_eq!(provider.list("").await.unwrap().len(), 1);
    far.0.lock().unwrap().token = "second".into();
    assert_eq!(provider.list("").await.unwrap().len(), 1);
    assert_eq!(provider.list("").await.unwrap().len(), 1);
    assert_eq!(far.0.lock().unwrap().refused, 1);
    // One that is refused even when it is new says so, once.
    far.0.lock().unwrap().token = "third".into();
    assert!(provider.list("").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_about_to_end_is_not_used_again() {
    let _turn = TURN.lock().await;
    let (far, source) = far("Ending", &[("", &["a.txt"])]);
    let set = |token: &str, ends_in_s: i64| {
        let mut signed = SIGNED.lock().unwrap();
        let kept = signed.get_mut(&source.id.0).unwrap();
        kept.token = token.into();
        kept.ends_in_s = ends_in_s;
    };
    set("first", 20);
    let provider = CloudProvider::for_source(&source).unwrap();
    set("second", 3600);
    far.0.lock().unwrap().token = "second".into();
    provider.list("").await.unwrap();
    provider.list("").await.unwrap();
    assert_eq!(far.0.lock().unwrap().refused, 0);
    assert_eq!(SIGNED.lock().unwrap()[&source.id.0].asked, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_made_while_a_place_is_listed_is_listed_too() {
    let _turn = TURN.lock().await;
    // The last folder is read first, so what comes into it later was missed.
    let (far, source) = far(
        "Changing",
        &[("", &["slow", "early"]), ("/slow", &[]), ("/early", &[])],
    );
    let (sources, jobs) = opened();
    hold(&far, "/slow");
    let id = jobs.dispatch(job(&source)).unwrap();
    wait_until_held(&far);
    {
        let mut far = far.0.lock().unwrap();
        far.folders.insert("/early".into(), vec!["late.txt".into()]);
    }
    index::changed(&source).unwrap();
    let_go(&far);
    assert!(matches!(jobs.wait(id).await, Outcome::Completed(_)));
    let store = sources.store(&source.id).unwrap();
    assert!(store.get("early/late.txt").unwrap().is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listing_is_announced_only_when_it_found_something_else() {
    let _turn = TURN.lock().await;
    let (far, source) = far("Announced", &[("", &["a.txt"])]);
    let announced = || ANNOUNCED.load(Ordering::SeqCst);
    let start = announced();
    list(&source).await;
    assert_eq!(announced(), start + 1);
    list(&source).await;
    assert_eq!(announced(), start + 1);
    far.0.lock().unwrap().folders = folders(&[("", &[])]);
    list(&source).await;
    assert_eq!(announced(), start + 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_closed_for_now_keeps_what_was_known_of_it() {
    let _turn = TURN.lock().await;
    let (far, source) = far(
        "Closed",
        &[
            ("", &["shut", "gone.txt"]),
            ("/shut", &["deep"]),
            ("/shut/deep", &["kept.txt"]),
        ],
    );
    list(&source).await;
    {
        let mut far = far.0.lock().unwrap();
        far.shut.insert("/shut".into());
        far.folders.insert(String::new(), vec!["shut".into()]);
    }
    let Outcome::Completed(said) = list(&source).await else {
        panic!("a closed folder stopped the listing");
    };
    assert_eq!(
        said["leftOut"],
        json!([{ "path": "shut", "why": "closed" }])
    );
    assert_eq!(said["source"], json!(source.id.0));
    let (sources, _) = opened();
    let store = sources.store(&source.id).unwrap();
    assert!(store.get("shut/deep/kept.txt").unwrap().is_some());
    assert!(store.get("gone.txt").unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_removed_while_it_is_listed_stays_removed() {
    let _turn = TURN.lock().await;
    let (far, source) = far("Removed", &[("", &["slow"]), ("/slow", &["a.txt"])]);
    let (sources, jobs) = opened();
    hold(&far, "/slow");
    let id = jobs.dispatch(job(&source)).unwrap();
    wait_until_held(&far);
    sources.remove(&source.id).unwrap();
    let_go(&far);
    assert!(matches!(jobs.wait(id).await, Outcome::Cancelled));
    assert!(sources.store(&source.id).is_err());
    assert!(!sources.dir().join(&source.id.0).exists());
}
