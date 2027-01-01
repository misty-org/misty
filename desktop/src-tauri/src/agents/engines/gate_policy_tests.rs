use serde_json::json;

use super::*;

struct Folder {
    _dir: tempfile::TempDir,
    root: PathBuf,
    extra: PathBuf,
    outside: PathBuf,
}

const MODES: [ModeKind; 4] = [
    ModeKind::Asks,
    ModeKind::Edits,
    ModeKind::Plans,
    ModeKind::NoAsking,
];

fn folder() -> Folder {
    let dir = tempfile::tempdir().unwrap();
    let base = real_path(dir.path()).unwrap_or_else(|| dir.path().to_path_buf());
    let (root, extra, outside) = (base.join("work"), base.join("extra"), base.join("outside"));
    for made in [&root, &extra, &outside] {
        std::fs::create_dir_all(made).unwrap();
    }
    Folder {
        _dir: dir,
        root,
        extra,
        outside,
    }
}

impl Folder {
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }

    fn roots(&self) -> Vec<PathBuf> {
        vec![self.root.clone(), self.extra.clone()]
    }
}

#[test]
fn every_kind_in_every_mode() {
    use Verdict::{Allow, Ask, Deny};
    let place = folder();
    let inside = place.at("a.txt");
    let request = |kind: RequestKind, engine_decided: bool| Request {
        kind,
        tool: "t".into(),
        input: json!({}),
        touches: Touches::Paths(vec![inside.clone()]),
        removes: false,
        consent_only: true,
        engine_decided,
        roots: place.roots(),
    };
    let table: [(RequestKind, bool, [Verdict; 4]); 10] = [
        (
            RequestKind::Command,
            false,
            [Ask, Ask, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::Command,
            true,
            [Ask, Ask, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::FileRead,
            false,
            [Allow, Allow, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::FileRead,
            true,
            [Ask, Ask, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::FileChange,
            false,
            [Ask, Allow, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::FileChange,
            true,
            [Ask, Ask, Deny(PLANNING), Allow],
        ),
        (
            RequestKind::McpElicitation,
            false,
            [Ask, Ask, Deny(PLANNING), Ask],
        ),
        (
            RequestKind::McpElicitation,
            true,
            [Ask, Ask, Deny(PLANNING), Ask],
        ),
        (
            RequestKind::Permission,
            false,
            [Ask, Ask, Deny(PLANNING), Ask],
        ),
        (
            RequestKind::Permission,
            true,
            [Ask, Ask, Deny(PLANNING), Ask],
        ),
    ];
    for (kind, decided, wanted) in table {
        for (mode, wanted) in MODES.iter().zip(wanted) {
            assert_eq!(
                verdict(*mode, &request(kind, decided)),
                wanted,
                "{kind:?} engine_decided={decided} in {mode:?}"
            );
        }
    }
    let form = Request {
        consent_only: false,
        ..request(RequestKind::McpElicitation, true)
    };
    for mode in [ModeKind::Asks, ModeKind::Edits, ModeKind::NoAsking] {
        assert_eq!(verdict(mode, &form), Deny(UNANSWERABLE), "{mode:?}");
    }
    assert_eq!(verdict(ModeKind::Plans, &form), Deny(PLANNING));
}

#[test]
fn an_engine_that_already_decided_always_asks_in_accept_edits() {
    let place = folder();
    let edit = Request {
        roots: place.roots(),
        ..claude_request("Edit", &json!({ "file_path": place.at("a.txt") }))
    };
    assert!(edit.engine_decided);
    assert_eq!(edit.kind, RequestKind::FileChange);
    assert_eq!(edit.touches, Touches::Paths(vec![place.at("a.txt")]));
    assert_eq!(verdict(ModeKind::Edits, &edit), Verdict::Ask);
    let read = claude_request("Read", &json!({ "file_path": place.at("a.txt") }));
    assert_eq!(verdict(ModeKind::Asks, &read), Verdict::Ask);
    assert_eq!(
        claude_request("Bash", &json!({ "command": "ls" })).touches,
        Touches::Unknown
    );
}

#[test]
fn claude_tools_are_classified_as_t3_does() {
    for (tool, kind) in [
        ("Bash", RequestKind::Command),
        ("Edit", RequestKind::FileChange),
        ("MultiEdit", RequestKind::FileChange),
        ("NotebookEdit", RequestKind::FileChange),
        ("Write", RequestKind::FileChange),
        ("Read", RequestKind::FileRead),
        ("Glob", RequestKind::FileRead),
        ("Grep", RequestKind::FileRead),
        ("LS", RequestKind::FileRead),
        ("WebFetch", RequestKind::Command),
        ("WebSearch", RequestKind::Command),
        ("Task", RequestKind::Command),
        ("mcp__github__merge", RequestKind::Command),
        ("multi_edit", RequestKind::FileChange),
        ("Notebook-Edit", RequestKind::FileChange),
        ("Something New", RequestKind::Command),
    ] {
        assert_eq!(claude_kind(tool), kind, "{tool}");
    }
}

#[test]
fn a_missing_directory_cannot_hide_a_parent_step() {
    let place = folder();
    let roots = place.roots();
    for sneaky in [
        format!("{}/missing/../../elsewhere/x", place.root.display()),
        "missing/../../elsewhere/x".to_string(),
        format!("{}/missing/./../x", place.root.display()),
    ] {
        assert!(!inside_roots(&sneaky, &roots, &place.root), "{sneaky}");
    }
    assert!(real_path(&place.root.join("missing/../x")).is_none());
    assert_eq!(
        real_path(&place.root.join("missing/x")),
        Some(place.root.join("missing/x"))
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_folder_is_outside() {
    let place = folder();
    std::os::unix::fs::symlink(&place.outside, place.root.join("door")).unwrap();
    std::os::unix::fs::symlink(place.root.join("nowhere"), place.root.join("dangling")).unwrap();
    let roots = place.roots();
    assert!(!inside_roots(&place.at("door/x.txt"), &roots, &place.root));
    assert!(!inside_roots("door/x.txt", &roots, &place.root));
    assert!(!inside_roots(&place.at("dangling"), &roots, &place.root));
    assert!(!inside_roots(&place.at("dangling/x"), &roots, &place.root));
    assert!(inside_roots(&place.at("real.txt"), &roots, &place.root));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_tmp_symlink_roots_still_match() {
    let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let plain = dir.path().to_path_buf();
    let private = Path::new("/private").join(plain.strip_prefix("/").unwrap());
    assert!(inside_roots(
        &private.join("a.txt").to_string_lossy(),
        std::slice::from_ref(&plain),
        &plain
    ));
    assert!(inside_roots(
        &plain.join("new/a.txt").to_string_lossy(),
        std::slice::from_ref(&private),
        &private
    ));
}

#[test]
fn relative_paths_join_the_workspace_and_home_or_schemes_are_refused() {
    let place = folder();
    let roots = place.roots();
    assert!(inside_roots("notes/today.md", &roots, &place.root));
    assert!(!inside_roots("~/x", &roots, &place.root));
    assert!(!inside_roots("file:x", &roots, &place.root));
    assert!(!inside_roots("", &roots, &place.root));
    assert!(!all_inside(&Touches::Paths(vec!["a".into()]), &[], true));
    assert!(all_inside(&Touches::Paths(Vec::new()), &roots, true));
    assert!(!all_inside(&Touches::Paths(Vec::new()), &roots, false));
    assert!(!all_inside(&Touches::Unknown, &roots, true));
}
