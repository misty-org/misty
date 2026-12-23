use super::*;
use std::fs;
fn draft() -> ProjectSkill {
    ProjectSkill{
        destination:"agents".into(),name:"demo".into(),description:"Draft: example".into(),instructions:"Review the current diff.".into(),
        preview:"---\nname: demo\ndescription: \"Draft: example\"\ndisable-model-invocation: true\n---\n\nReview the current diff.\n".into()
    }
}
#[test]
fn destination_and_source_must_match_and_never_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for bad in [
        "../demo",
        "demo/other",
        "NUL",
        "a--b",
        "com1",
        "nul",
        "",
        "bad\nkey",
    ] {
        let mut edited = draft();
        edited.name = bad.into();
        assert!(install(&root, &edited, || Ok(())).is_err());
    }
    let mut stale = draft();
    stale.preview.push_str("Changed");
    assert!(install(&root, &stale, || Ok(())).is_err());
    assert!(install(&root, &draft(), || Err("revoked".into())).is_err());
    assert!(!root.join(".agents").exists());
    install(&root, &draft(), || Ok(())).unwrap();
    let path = root.join(".agents/skills/demo/SKILL.md");
    let stamp = timestamp(&path);
    assert!(read_manifest(&root, &path, true, stamp.wrapping_sub(1)).is_err());
    assert_eq!(
        read_manifest(&root, &path, true, stamp).unwrap(),
        draft().preview
    );
    assert!(read_manifest(&root, &root.join("OTHER.md"), true, stamp).is_err());
    assert!(read_manifest(
        &root,
        &root.join(".agents/skills/../demo/SKILL.md"),
        true,
        stamp
    )
    .is_err());
    fs::write(&path, "keep existing").unwrap();
    assert!(install(&root, &draft(), || Ok(())).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep existing");
    fs::write(&path, vec![b'x'; LIMIT + 1]).unwrap();
    assert!(read_manifest(&root, &path, true, stamp)
        .unwrap_err()
        .contains("256"));
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_and_shared_inodes_for_manifest_reads_and_writes() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let external = root.join("outside");
    fs::create_dir_all(external.join("skills/demo")).unwrap();
    let file = external.join("skills/demo/SKILL.md");
    fs::write(&file, "private").unwrap();
    let stamp = timestamp(&file);
    symlink(&external, root.join(".agents")).unwrap();
    let path = root.join(".agents/skills/demo/SKILL.md");
    assert!(read_manifest(&root, &path, false, stamp).is_err());
    assert!(install(&root, &draft(), || Ok(())).is_err());
    fs::remove_file(root.join(".agents")).unwrap();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    symlink(&file, &path).unwrap();
    assert!(read_manifest(&root, &path, false, stamp).is_err());
    fs::remove_file(&path).unwrap();
    fs::hard_link(&file, &path).unwrap();
    assert!(read_manifest(&root, &path, false, stamp).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "private");
}

fn timestamp(p: &Path) -> u64 {
    fs::metadata(p)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn only_live_owned_linked_checkouts_can_publish_a_project_skill() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    use crate::{
        agents::run_control::windows::note_window,
        browser::app_windows::{forget_current, set_current, WindowState},
    };
    let temp = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        temp.path().to_path_buf(),
    )));
    let label = "window-49359";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = || app.get_webview(label).unwrap();
    let folder = temp.path().join("project");
    fs::create_dir_all(&folder).unwrap();
    let root = folder.canonicalize().unwrap();
    let folder = || root.to_string_lossy().into_owned();
    let scope = || serde_json::json!(["account", "work", "a", "develop"]).to_string();
    set_current(
        label,
        WindowState {
            profile: "work".into(),
            window_id: "a".into(),
            space: Some("develop".into()),
        },
    );
    note_window(label, "account");
    assert!(skills_create_project(view(), scope(), folder(), draft())
        .await
        .is_err());
    let db = app.state::<MistyRuntime>().environment.store();
    store::add_project(&db, "account", &folder()).unwrap();
    note_window(label, "other");
    assert!(skills_create_project(view(), scope(), folder(), draft())
        .await
        .is_err());
    assert!(!root.join(".agents").exists());
    note_window(label, "account");
    skills_create_project(view(), scope(), folder(), draft())
        .await
        .unwrap();
    let path = root.join(".agents/skills/demo/SKILL.md");
    let read = || {
        skills_review(
            view(),
            scope(),
            Some(folder()),
            path.to_string_lossy().into_owned(),
            timestamp(&path),
        )
    };
    assert_eq!(read().await.unwrap(), draft().preview);
    set_current(
        label,
        WindowState {
            profile: "work".into(),
            window_id: "a".into(),
            space: None,
        },
    );
    assert!(read().await.is_err());
    forget_current(label);
}
