use storage::tabs::local::LocalKey;

use super::*;

struct Fixture {
    _folder: tempfile::TempDir,
    store: Arc<Mutex<LocalStore>>,
    profile: String,
}

fn fixture(tabs: &[&str]) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let mut store =
        LocalStore::open(&folder.path().join("records.sqlite"), &LocalKey::generate()).unwrap();
    let profile = format!("tabs-test-{}", uuid::Uuid::new_v4().simple());
    let writes = tabs
        .iter()
        .map(|id| ((*id).to_owned(), Some(record(id))))
        .collect();
    store.write(&profile, TABS, writes).unwrap();
    Fixture {
        _folder: folder,
        store: Arc::new(Mutex::new(store)),
        profile,
    }
}

fn record(id: &str) -> ViewRecord {
    ViewRecord {
        kind: Kind::OpenTab,
        id: id.to_owned(),
        fields: fields(id),
    }
}

fn fields(title: &str) -> Fields {
    [("title".to_owned(), serde_json::json!(title))]
        .into_iter()
        .collect()
}

fn set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn list(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

impl Fixture {
    fn sync(&self, window: &str, local: &[&str], open: &[&str], claims_new: bool) -> TabsForWindow {
        let store = self.store.lock().unwrap();
        sync_with(
            &store,
            &self.profile,
            window,
            list(local),
            &set(open),
            claims_new,
        )
        .unwrap()
    }

    fn ids(&self, tabs: &TabsForWindow) -> Vec<String> {
        let _ = self;
        tabs.tabs.iter().map(|tab| tab.id.clone()).collect()
    }

    fn owners(&self) -> BTreeMap<String, String> {
        read_owners(&self.store.lock().unwrap(), &self.profile)
    }

    async fn publish(&self, window: &str, present: &[&str], changed: Vec<TabRecord>) {
        publish_into(
            Arc::clone(&self.store),
            self.profile.clone(),
            window.to_owned(),
            list(present),
            changed,
        )
        .await
        .unwrap();
    }
}

#[test]
fn the_window_that_takes_new_tabs_gets_every_unheld_one() {
    let fixture = fixture(&["a", "b", "c"]);
    let first = fixture.sync("w1", &[], &["w1"], true);
    assert_eq!(fixture.ids(&first), ["a", "b", "c"]);
    assert_eq!(first.tabs[0].fields, fields("a"));
    assert!(first.removed.is_empty());
    assert_eq!(
        fixture.owners().values().collect::<BTreeSet<_>>(),
        [&"w1".to_owned()].into()
    );

    let second = fixture.sync("w2", &[], &["w1", "w2"], true);
    assert!(second.tabs.is_empty());
}

#[test]
fn a_window_keeps_the_tabs_it_already_shows_once_their_holder_is_gone() {
    let fixture = fixture(&["a", "b"]);
    fixture.sync("w1", &[], &["w1"], true);
    let held = fixture.sync("w2", &["a"], &["w1", "w2"], false);
    assert!(held.tabs.is_empty());
    let kept = fixture.sync("w2", &["a"], &["w2"], false);
    assert_eq!(fixture.ids(&kept), ["a"]);
    assert_eq!(fixture.owners()["a"], "w2");
    let unknown = fixture.sync("w2", &["zzz"], &["w2"], false);
    assert!(!fixture.owners().contains_key("zzz"));
    assert_eq!(fixture.ids(&unknown), ["a"]);
}

#[test]
fn a_tab_closed_elsewhere_before_it_synced_is_simply_gone() {
    let fixture = fixture(&["a", "b"]);
    fixture
        .store
        .lock()
        .unwrap()
        .write(&fixture.profile, TABS, vec![("b".to_owned(), None)])
        .unwrap();
    let synced = fixture.sync("w1", &["a", "b", "never"], &["w1"], true);
    assert_eq!(fixture.ids(&synced), ["a"]);
    assert!(synced.removed.is_empty());
    assert!(!fixture.owners().contains_key("b"));
}

#[tokio::test]
async fn publishing_writes_only_the_tabs_still_present() {
    let fixture = fixture(&[]);
    fixture
        .publish(
            "w1",
            &["a"],
            vec![
                TabRecord {
                    id: "a".into(),
                    fields: fields("Alpha"),
                },
                TabRecord {
                    id: "gone".into(),
                    fields: fields("Gone"),
                },
            ],
        )
        .await;
    let store = fixture.store.lock().unwrap();
    let stored = store.list(&fixture.profile, TABS).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, "a");
    assert_eq!(stored[0].fields, fields("Alpha"));
    assert_eq!(read_owners(&store, &fixture.profile)["a"], "w1");
}

#[tokio::test]
async fn a_tab_a_window_lets_go_of_closes_unless_another_takes_it() {
    let fixture = fixture(&["a", "b"]);
    fixture.publish("w1", &["a", "b"], Vec::new()).await;
    fixture.publish("w1", &["b"], Vec::new()).await;
    assert!(leaving_from(&fixture.profile).contains("a"));
    let other = fixture.sync("w2", &[], &["w2"], true);
    assert!(!fixture.ids(&other).contains(&"a".to_owned()));
    tokio::time::sleep(CLAIM_WAIT + Duration::from_millis(700)).await;
    assert!(!leaving_from(&fixture.profile).contains("a"));
    let store = fixture.store.lock().unwrap();
    let ids: Vec<String> = store
        .list(&fixture.profile, TABS)
        .unwrap()
        .into_iter()
        .map(|record| record.id)
        .collect();
    assert_eq!(ids, ["b"]);
    assert!(!read_owners(&store, &fixture.profile).contains_key("a"));
}

#[tokio::test]
async fn a_tab_taken_back_in_time_stays_open() {
    let fixture = fixture(&["a"]);
    fixture.publish("w1", &["a"], Vec::new()).await;
    fixture.publish("w1", &[], Vec::new()).await;
    fixture.publish("w2", &["a"], Vec::new()).await;
    assert!(!leaving_from(&fixture.profile).contains("a"));
    tokio::time::sleep(CLAIM_WAIT + Duration::from_millis(700)).await;
    let store = fixture.store.lock().unwrap();
    assert!(store
        .deleted_ids(&fixture.profile, TABS)
        .unwrap()
        .is_empty());
    assert_eq!(read_owners(&store, &fixture.profile)["a"], "w2");
}
