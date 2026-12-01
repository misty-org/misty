use super::*;

struct Old {
    _dir: tempfile::TempDir,
    root: PathBuf,
    db: database::store::Store,
}

impl Old {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let db = database::store::Store::at(root.join("misty.db"));
        Self {
            _dir: dir,
            root,
            db,
        }
    }

    fn home(&self) -> PathBuf {
        self.root.join("Documents").join("Misty")
    }

    fn folder(&self, path: &Path) -> String {
        std::fs::create_dir_all(path).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn row(&self, account: &str, agent: &str, path: &str) {
        self.db
            .connect()
            .unwrap()
            .execute(
                "INSERT INTO agent_folders (account, agent_id, path, updated_at)
                 VALUES (?1, ?2, ?3, 0)",
                [account, agent, path],
            )
            .unwrap();
    }

    fn projects(&self, account: &str) -> Vec<String> {
        let mut paths: Vec<String> = store::projects(&self.db, account)
            .unwrap()
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        paths.sort();
        paths
    }
}

#[test]
fn with_no_old_folders_nothing_is_asked() {
    let old = Old::new();
    assert!(sort_old_folders(&old.db, Some(&old.home())).is_none());
}

#[test]
fn folders_the_person_picked_become_projects_without_asking() {
    let old = Old::new();
    let picked = old.folder(&old.root.join("code").join("site"));
    old.row("acct", "scout", &picked);
    let missing = old.home().join("gone").to_string_lossy().into_owned();
    old.row("acct", "ghost", &missing);
    assert!(sort_old_folders(&old.db, Some(&old.home())).is_none());
    assert_eq!(old.projects("acct"), [picked]);
    assert!(
        store::old_agent_folders(&old.db).unwrap().is_empty(),
        "nothing left to ask about"
    );
}

#[test]
fn folders_misty_made_are_listed_once_for_the_person_to_decide() {
    let old = Old::new();
    let made = old.folder(&old.home().join("scout"));
    let picked = old.folder(&old.root.join("code"));
    old.row("acct", "scout", &made);
    old.row("acct", "scout-copy", &made);
    old.row("other", "scout", &made);
    old.row("acct", "builder", &picked);
    let (folders, owners) = sort_old_folders(&old.db, Some(&old.home())).unwrap();
    assert_eq!(folders, [PathBuf::from(&made)]);
    assert_eq!(owners.len(), 3);
    assert_eq!(old.projects("acct"), [picked.clone()]);
    assert_eq!(
        store::old_agent_folders(&old.db).unwrap().len(),
        4,
        "kept until the person answers"
    );

    keep_old_folders(&old.db, &owners);
    let mut kept = vec![made.clone(), picked];
    kept.sort();
    assert_eq!(old.projects("acct"), kept);
    assert_eq!(old.projects("other"), [made]);
    assert!(store::old_agent_folders(&old.db).unwrap().is_empty());
}

#[test]
fn without_a_documents_folder_every_old_folder_is_one_the_person_picked() {
    let old = Old::new();
    let made = old.folder(&old.home().join("scout"));
    old.row("acct", "scout", &made);
    assert!(sort_old_folders(&old.db, None).is_none());
    assert_eq!(old.projects("acct"), [made]);
}
