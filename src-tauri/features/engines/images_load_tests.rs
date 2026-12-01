use base64::Engine as _;
use serde_json::Value;

use super::*;

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3];

struct Workspace {
    _dir: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

fn workspace() -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("work");
    std::fs::create_dir_all(root.join("shots")).unwrap();
    std::fs::write(root.join("shots").join("a.png"), PNG).unwrap();
    std::fs::write(root.join("photo.JPEG"), b"jpeg").unwrap();
    std::fs::write(root.join("anim.gif"), b"gif").unwrap();
    std::fs::write(root.join("logo.svg"), b"<svg/>").unwrap();
    std::fs::write(root.join("pic.webp"), b"webp").unwrap();
    std::fs::write(root.join("raw.bin"), b"raw").unwrap();
    let outside = base.join("outside.png");
    std::fs::write(&outside, PNG).unwrap();
    Workspace {
        _dir: dir,
        root,
        outside,
    }
}

fn encoded(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[test]
fn an_image_in_the_workspace_loads_with_the_type_its_name_says() {
    let ws = workspace();
    let (mime, data) = load_image("shots/a.png", &ws.root).unwrap();
    assert_eq!((mime.as_str(), data), ("image/png", encoded(PNG)));
    let whole = ws.root.join("shots").join("a.png");
    assert_eq!(
        load_image(&format!("file://{}", whole.display()), &ws.root)
            .unwrap()
            .1,
        encoded(PNG)
    );
    for (name, mime) in [
        ("photo.JPEG", "image/jpeg"),
        ("anim.gif", "image/gif"),
        ("logo.svg", "image/svg+xml"),
        ("pic.webp", "image/webp"),
        ("raw.bin", "image/png"),
    ] {
        assert_eq!(load_image(name, &ws.root).unwrap().0, mime, "{name}");
    }
}

#[test]
fn an_image_outside_the_workspace_and_pasted_images_is_refused() {
    let ws = workspace();
    let refused = load_image(&ws.outside.to_string_lossy(), &ws.root).unwrap_err();
    assert!(refused.contains("outside the workspace"), "{refused}");
    let climbing = load_image("../outside.png", &ws.root).unwrap_err();
    assert!(climbing.contains("outside the workspace"), "{climbing}");
    assert!(load_image("shots/missing.png", &ws.root).is_err());
    assert_eq!(
        load_image("  ", &ws.root).unwrap_err(),
        "empty image reference"
    );
}

#[test]
fn a_pasted_image_loads_from_any_workspace() {
    let ws = workspace();
    let saved = save_pasted_image(encoded(PNG), "PNG".into()).unwrap();
    let (mime, data) = load_image(&saved, &ws.root).unwrap();
    assert_eq!((mime.as_str(), data), ("image/png", encoded(PNG)));
    let _ = std::fs::remove_file(saved);
}

#[test]
fn a_data_url_is_checked_and_passed_through() {
    let ws = workspace();
    let url = format!("data:image/webp;base64,{}", encoded(b"webp"));
    assert_eq!(
        load_image(&url, &ws.root).unwrap(),
        ("image/webp".to_string(), encoded(b"webp"))
    );
    assert_eq!(
        load_image("data:image/png;base64", &ws.root).unwrap_err(),
        "malformed data url"
    );
    assert_eq!(
        load_image("data:image/png;base64,", &ws.root).unwrap_err(),
        "empty data url payload"
    );
    assert_eq!(
        load_image("data:image/png;base64,@@@@", &ws.root).unwrap_err(),
        "invalid base64 payload"
    );
    let huge = format!("data:image/png;base64,{}", "A".repeat(12 * 1024 * 1024));
    assert_eq!(
        load_image(&huge, &ws.root).unwrap_err(),
        "image data url exceeds 8MB"
    );
}

#[test]
fn claude_gets_its_images_before_the_prompt_in_one_user_message() {
    let ws = workspace();
    let line = claude_stdin_message("What is this?", &["shots/a.png".into()], &ws.root).unwrap();
    let message: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(message["type"], "user");
    let content = message["message"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 2);
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["source"]["media_type"], "image/png");
    assert_eq!(content[0]["source"]["data"], encoded(PNG));
    assert_eq!(
        content[1],
        serde_json::json!({ "type": "text", "text": "What is this?" })
    );

    let only_image: Value = serde_json::from_str(
        &claude_stdin_message("  ", &["shots/a.png".into()], &ws.root).unwrap(),
    )
    .unwrap();
    assert_eq!(
        only_image["message"]["content"].as_array().unwrap().len(),
        1
    );
    assert!(claude_stdin_message("hi", &[ws.outside.to_string_lossy().into()], &ws.root).is_err());
}

#[test]
fn minimax_is_told_the_paths_to_read_after_the_prompt() {
    let ws = workspace();
    assert_eq!(
        minimax_prompt_with_images(
            "hello",
            &["data:image/png;base64,AA".into(), " ".into()],
            &ws.root
        ),
        "hello"
    );
    let prompt = minimax_prompt_with_images("Look  \n", &["shots/a.png".into()], &ws.root);
    let path = ws.root.join("shots").join("a.png");
    assert!(prompt.starts_with(&format!("Look{MINIMAX_IMAGE_MARKER}")));
    assert!(prompt.contains(&format!("1. {}\n", path.display())));
    assert!(prompt.contains(&format!("<image path=\"{}\"></image>", path.display())));
}
