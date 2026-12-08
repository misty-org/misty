use std::sync::Mutex as StdMutex;

use tauri::{test::MockRuntime, Listener, Manager};

use super::*;
use crate::app::runtime::MistyRuntime;

const ACCOUNT: &str = "acct-terminal";

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    folder: std::path::PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            data.path().to_path_buf(),
        )));
        for label in ["window-31", "window-32", "settings"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        let folder = data.path().join("project");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let store = app.state::<MistyRuntime>().environment.store();
        crate::engines::store::add_project(&store, ACCOUNT, &folder.to_string_lossy()).unwrap();
        Self {
            app,
            _data: data,
            folder,
        }
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        self.app.get_webview(label).unwrap()
    }
}

fn cat_session(window: &str, folder: &std::path::Path) -> (Arc<Session>, Box<dyn Read + Send>) {
    let pair = native_pty_system().openpty(size(80, 24)).unwrap();
    let mut command = portable_pty::CommandBuilder::new("/bin/cat");
    command.cwd(folder);
    let child = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().unwrap();
    let writer = pair.master.take_writer().unwrap();
    (
        Arc::new(Session {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
            window: window.to_owned(),
            group: None,
        }),
        reader,
    )
}

#[tokio::test]
async fn a_terminal_opens_only_in_a_linked_folder_of_a_profile_window() {
    let fixture = Fixture::new();
    let open_in = |label: &str, id: &str, folder: String| {
        project_terminal_open(
            fixture.app.handle().clone(),
            fixture.webview(label),
            ACCOUNT.into(),
            id.into(),
            folder,
            80,
            24,
        )
    };
    let folder = fixture.folder.to_string_lossy().into_owned();
    assert_eq!(
        open_in("settings", "t-1", folder.clone())
            .await
            .unwrap_err(),
        "Only a profile's window can do this."
    );
    assert_eq!(
        open_in("window-31", "", folder.clone()).await.unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", &"x".repeat(129), folder.clone())
            .await
            .unwrap_err(),
        "That isn't a terminal."
    );
    assert_eq!(
        open_in("window-31", "t-1", "/elsewhere".into())
            .await
            .unwrap_err(),
        "That path isn't in a linked folder."
    );
    let file = fixture.folder.join("note.txt");
    std::fs::write(&file, b"x").unwrap();
    assert_eq!(
        open_in("window-31", "t-1", file.to_string_lossy().into_owned())
            .await
            .unwrap_err(),
        "That folder is gone."
    );

    let (held, _reader) = cat_session("window-32", &fixture.folder);
    open().insert("t-taken".into(), held.clone());
    assert_eq!(
        open_in("window-31", "t-taken", folder.clone())
            .await
            .unwrap_err(),
        "That terminal belongs to another window."
    );
    assert!(open_in("window-32", "t-taken", folder).await.is_ok());
    close_window("window-32");
    assert!(!open().contains_key("t-taken"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_echoes_what_is_written_and_ends_when_closed() {
    let fixture = Fixture::new();
    let heard: Arc<StdMutex<String>> = Arc::default();
    let closed: Arc<StdMutex<Vec<String>>> = Arc::default();
    {
        let heard = heard.clone();
        fixture.app.listen_any(OUTPUT, move |event| {
            heard.lock().unwrap().push_str(event.payload());
        });
        let closed = closed.clone();
        fixture.app.listen_any(CLOSED, move |event| {
            closed.lock().unwrap().push(event.payload().to_owned());
        });
    }
    let (session, reader) = cat_session("window-31", &fixture.folder);
    open().insert("t-echo".into(), session.clone());
    pump(
        fixture.app.handle().clone(),
        "t-echo".into(),
        session.clone(),
        reader,
    );

    let mine = fixture.webview("window-31");
    let theirs = fixture.webview("window-32");
    assert_eq!(
        project_terminal_write(theirs.clone(), "t-echo".into(), "x".into())
            .await
            .unwrap_err(),
        "That terminal belongs to another window."
    );
    assert_eq!(
        project_terminal_write(mine.clone(), "t-none".into(), "x".into())
            .await
            .unwrap_err(),
        GONE
    );
    project_terminal_write(mine.clone(), "t-echo".into(), "misty-echo-line\n".into())
        .await
        .unwrap();
    let mut seen = false;
    for _ in 0..100 {
        if heard.lock().unwrap().contains("misty-echo-line") {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(seen);

    assert!(project_terminal_resize(mine.clone(), "t-echo".into(), 1, 1).is_ok());
    assert!(project_terminal_resize(mine.clone(), "t-none".into(), 100, 40).is_ok());
    assert!(project_terminal_resize(theirs.clone(), "t-echo".into(), 100, 40).is_err());
    assert!(project_terminal_close(theirs, "t-echo".into()).is_err());
    assert!(project_terminal_close(mine.clone(), "t-none".into()).is_ok());

    let (ended, ended_reader) = cat_session("window-31", &fixture.folder);
    open().insert("t-ends".into(), ended.clone());
    pump(
        fixture.app.handle().clone(),
        "t-ends".into(),
        ended.clone(),
        ended_reader,
    );
    ended.kill();
    let mut told = false;
    for _ in 0..100 {
        if closed
            .lock()
            .unwrap()
            .iter()
            .any(|text| text.contains("t-ends"))
        {
            told = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(told);
    assert!(!open().contains_key("t-ends"));

    project_terminal_close(mine.clone(), "t-echo".into()).unwrap();
    assert!(!open().contains_key("t-echo"));
    let info = project_terminal_host_info(mine).unwrap();
    assert_eq!(info.platform, std::env::consts::OS);
    assert!(!info.shell_path.is_empty());
}

#[test]
fn a_terminal_is_never_smaller_than_two_by_two() {
    let small = size(0, 1);
    assert_eq!((small.cols, small.rows), (2, 2));
    assert!(!locale().is_empty());
    assert!(!shell().is_empty());
}
