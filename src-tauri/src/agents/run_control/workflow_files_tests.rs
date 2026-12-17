use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn me() -> Owner {
    Owner {
        account: "me".into(),
        profile: "work".into(),
        space_id: "space".into(),
    }
}

fn save(source: &str, expected: Option<String>) -> Request {
    Request::Save {
        name: "test.ts".into(),
        source: source.into(),
        expected,
    }
}

#[test]
fn isolated_round_trip_rejects_stale_writes_and_stale_deletes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dir = folder(root, &me()).unwrap();
    let ok = || Ok(());
    let source = "const x = 42;\r\n";
    let Response::File(Some(before)) = operate(&dir, save(source, None), &ok).unwrap() else {
        panic!()
    };
    assert_eq!(list(&dir).unwrap(), ["test.ts"]);
    for changes in [
        Owner {
            account: "you".into(),
            ..me()
        },
        Owner {
            profile: "other".into(),
            ..me()
        },
        Owner {
            space_id: "personal".into(),
            ..me()
        },
    ] {
        assert!(list(&folder(root, &changes).unwrap()).unwrap().is_empty());
    }
    let file = dir.join("test.ts");
    assert_eq!(load(&file).unwrap().unwrap().source, source);
    let revision = before.revision;
    assert!(operate(&dir, save("overwritten", None), &ok).is_err());
    assert!(operate(&dir, save("no", Some(revision.clone())), &|| Err(
        WRONG_OWNER.into()
    ))
    .is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    let Response::File(Some(after)) =
        operate(&dir, save("edited", Some(revision.clone())), &ok).unwrap()
    else {
        panic!()
    };
    assert!(operate(&dir, save("old", Some(revision.clone())), &ok).is_err());
    let delete = |expected| Request::Delete {
        name: "test.ts".into(),
        expected,
    };
    assert!(operate(&dir, delete(revision), &ok).is_err());
    assert_eq!(load(&file).unwrap().unwrap().source, "edited");
    operate(&dir, delete(after.revision), &ok).unwrap();
    assert!(load(&file).unwrap().is_none());
}

#[test]
fn names_and_source_are_bounded() {
    for name in [
        "a.ts",
        "fix-bug.2.ts",
        "_try.ts",
        "demo.mjs",
        "demo.js",
        "test.mts",
    ] {
        assert!(valid_name(name));
    }
    for name in [
        ".ts",
        ".secret.ts",
        "foo bar.ts",
        "../x.ts",
        "/tmp/x.ts",
        "x\\file.ts",
        "con.ts",
        "a:other.ts",
        "A.ts/thing.ts",
        "a.json",
        "COM4.ts",
        "-a.ts",
    ] {
        assert!(!valid_name(name), "{name}");
    }
    let dir = tempfile::tempdir().unwrap();
    for text in ["".into(), "a\0b".into(), "a".repeat(LIMIT as usize + 1)] {
        assert!(operate(dir.path(), save(&text, None), &|| Ok(())).is_err());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn cannot_follow_linked_definitions_or_directories() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let dir = folder(temp.path(), &me()).unwrap();
    let outside = temp.path().join("outside.ts");
    fs::write(&outside, "hidden").unwrap();
    symlink(&outside, dir.join("test.ts")).unwrap();
    assert!(load(&dir.join("test.ts")).is_err());
    assert!(operate(&dir, save("changed", None), &|| Ok(())).is_err());
    fs::hard_link(&outside, dir.join("other.ts")).unwrap();
    assert!(load(&dir.join("other.ts")).is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), "hidden");
    fs::rename(&dir, temp.path().join("moved")).unwrap();
    symlink(temp.path(), dir).unwrap();
    assert!(folder(temp.path(), &me()).is_err());
}

#[tokio::test]
async fn checks_person_window_before_any_filesystem_access() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let fixture = Fixture::new();
    let label = "window-70964";
    let view = fixture.window(label, "me");
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: "work".into(),
            window_id: "test".into(),
            space: Some("space".into()),
        },
    );
    assert_eq!(owner(label).unwrap(), me());
    for other in [
        Owner {
            account: "not-me".into(),
            ..me()
        },
        Owner {
            profile: "second".into(),
            ..me()
        },
        Owner {
            space_id: "elsewhere".into(),
            ..me()
        },
    ] {
        let result =
            agent_workflow_files(fixture.handle(), view.clone(), other, Request::List).await;
        assert_eq!(result.unwrap_err(), WRONG_OWNER);
    }
    assert!(owner("misty-browser-42").is_err());
}
