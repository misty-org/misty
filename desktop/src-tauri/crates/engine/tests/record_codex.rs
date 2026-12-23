#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "recordings run in a throwaway folder the developer names and write into testdata"
)]
mod codex_support;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use codex_support::{open, Run, Setup};
use engine::modes::MistyMode;
use engine::replay::{Entry, ExitKind, Header, Recorder, Scrubber, Transcript};
use engine::transport::{CommandSpec, LocalSpawner, ProcessControl, Spawned, Spawner};
use futures_util::future::BoxFuture;
use serde_json::{json, Map};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn scratch() -> PathBuf {
    PathBuf::from(std::env::var("MISTY_RECORD_SCRATCH").expect("MISTY_RECORD_SCRATCH"))
}

fn codex_home() -> PathBuf {
    PathBuf::from(std::env::var("MISTY_RECORD_CODEX_HOME").expect("MISTY_RECORD_CODEX_HOME"))
}

fn out_dir() -> PathBuf {
    std::env::var_os("MISTY_RECORD_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/codex"))
}

fn codex_version() -> String {
    let output = Command::new("codex").arg("--version").output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn fresh_folder(name: &str) -> PathBuf {
    let folder = scratch().join("codex-rec").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

pub fn scrubber_for(folder: &Path) -> Scrubber {
    let scratch = scratch();
    let real_scratch = std::fs::canonicalize(&scratch).unwrap_or_else(|_| scratch.clone());
    let home = codex_home();
    let real_home = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    Scrubber::new()
        .folder(folder)
        .replace(real_home.to_string_lossy().into_owned(), "$CODEX_HOME")
        .replace(home.to_string_lossy().into_owned(), "$CODEX_HOME")
        .replace(real_scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .replace(scratch.to_string_lossy().into_owned(), "$SCRATCH")
        .person()
        .field("credits", json!(null))
        .field("planType", json!("plus"))
        .field("individualLimit", json!(null))
        .field("serverName", json!("computer.local"))
        .field(
            "installationId",
            json!("00000000-0000-0000-0000-000000000000"),
        )
}

struct Tee {
    scenario: String,
    folder: PathBuf,
    spawns: AtomicUsize,
    controls: Arc<Mutex<Vec<Arc<dyn ProcessControl>>>>,
}

struct TeeSpawner(Arc<Tee>);

impl Spawner for TeeSpawner {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let tee = Arc::clone(&self.0);
        Box::pin(async move {
            let n = tee.spawns.fetch_add(1, Ordering::SeqCst) + 1;
            let name = if n == 1 {
                tee.scenario.clone()
            } else {
                format!("{}-{n}", tee.scenario)
            };
            let mut metadata = Map::new();
            metadata.insert("recordedArgv".into(), json!(spec.args_text()));
            metadata.insert(
                "scrubbedFields".into(),
                json!([
                    "credits",
                    "planType",
                    "individualLimit",
                    "serverName",
                    "installationId"
                ]),
            );
            let header = Header {
                provider: "codex".into(),
                protocol: "app-server".into(),
                version: codex_version(),
                scenario: name.clone(),
                metadata,
            };
            let recorder = Arc::new(Recorder::create(
                &out_dir().join(format!("{name}.ndjson")),
                &header,
                scrubber_for(&tee.folder),
            )?);
            let real = LocalSpawner.spawn(spec).await?;
            tee.controls.lock().unwrap().push(Arc::clone(&real.control));
            let (ours_in, theirs_in) = tokio::io::duplex(1 << 20);
            let (theirs_out, ours_out) = tokio::io::duplex(1 << 20);
            let input_closed = Arc::new(AtomicBool::new(false));
            let mut stdin = real.stdin;
            let outbound = Arc::clone(&recorder);
            let closed = Arc::clone(&input_closed);
            tokio::spawn(async move {
                let mut lines = BufReader::new(theirs_in).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    outbound.outbound(&line);
                    if stdin
                        .write_all(format!("{line}\n").as_bytes())
                        .await
                        .is_err()
                    {
                        break;
                    }
                    let _ = stdin.flush().await;
                }
                closed.store(true, Ordering::SeqCst);
                drop(stdin);
            });
            let inbound = Arc::clone(&recorder);
            let control = Arc::clone(&real.control);
            let stdout = real.stdout;
            tokio::spawn(async move {
                let mut writer = theirs_out;
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    inbound.inbound(&line);
                    if writer
                        .write_all(format!("{line}\n").as_bytes())
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                let code = control.wait().await;
                let after_input_closed = input_closed.load(Ordering::SeqCst);
                let kind = match code {
                    Some(0) => ExitKind::Success,
                    None | Some(130) | Some(137) => ExitKind::Cancelled,
                    Some(_) => ExitKind::Error,
                };
                inbound.exit(
                    kind,
                    None,
                    after_input_closed && kind != ExitKind::Cancelled,
                );
                drop(writer);
            });
            Ok(Spawned {
                stdin: Box::new(ours_in),
                stdout: Box::new(ours_out),
                control: real.control,
            })
        })
    }
}

fn env() -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> =
        ["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SHELL"]
            .into_iter()
            .filter_map(|key| Some((OsString::from(key), std::env::var_os(key)?)))
            .collect();
    env.push(("CODEX_HOME".into(), codex_home().into_os_string()));
    env
}

fn live(scenario: &str, mode: MistyMode) -> Run {
    let folder = fresh_folder(scenario);
    let controls = Arc::new(Mutex::new(Vec::new()));
    let tee = Arc::new(Tee {
        scenario: scenario.into(),
        folder: folder.clone(),
        spawns: AtomicUsize::new(0),
        controls: Arc::clone(&controls),
    });
    open(
        Setup {
            folder,
            binary: PathBuf::from("codex"),
            env: env(),
            mode,
            resume: None,
        },
        Arc::new(TeeSpawner(tee)),
        controls,
    )
}

macro_rules! record {
    ($name:ident, $mode:expr) => {
        #[tokio::test(flavor = "multi_thread")]
        #[ignore = "records against the installed Codex with the person's sign-in"]
        async fn $name() {
            let mut run = live(stringify!($name), $mode);
            codex_support::$name(&mut run).await;
            run.close().await;
        }
    };
}

record!(plain_answer, MistyMode::AcceptEdits);
record!(edit_passes_command_asks, MistyMode::AcceptEdits);
record!(allow_thread_then_auto, MistyMode::AcceptEdits);
record!(deny_with_note, MistyMode::AcceptEdits);
record!(cancel, MistyMode::AcceptEdits);
record!(full_access, MistyMode::FullAccess);
record!(supervised_edit_asks, MistyMode::Supervised);
record!(steer_mid_turn, MistyMode::FullAccess);
record!(interrupt_during_tool, MistyMode::FullAccess);
record!(process_exit_mid_turn, MistyMode::FullAccess);
record!(rollback, MistyMode::AcceptEdits);
record!(resume_after_exit, MistyMode::AcceptEdits);
record!(plan_approved, MistyMode::Plan);

#[tokio::test(flavor = "multi_thread")]
#[ignore = "records against the installed Codex with the person's sign-in"]
async fn fork() {
    let mut run = live("fork", MistyMode::AcceptEdits);
    let forked = codex_support::fork(&mut run).await;
    assert!(!forked.session_id.is_empty());
    run.close().await;
}

#[test]
#[ignore = "scrubs the recorded fixtures again after the scrubber changes"]
fn rescrub_recorded_fixtures() {
    for file in std::fs::read_dir(out_dir()).unwrap().flatten() {
        let path = file.path();
        if path.extension().and_then(|e| e.to_str()) != Some("ndjson") {
            continue;
        }
        let mut transcript = Transcript::load(&path).unwrap();
        if transcript.header.metadata.contains_key("handMade") {
            continue;
        }
        let scenario = transcript.header.scenario.clone();
        let base = scenario
            .rsplit_once('-')
            .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
            .map(|(base, _)| base.to_owned())
            .unwrap_or(scenario);
        let scrubber = scrubber_for(&scratch().join("codex-rec").join(base));
        for entry in &mut transcript.entries {
            match entry {
                Entry::ExpectOutbound { frame, .. } | Entry::EmitInbound { frame, .. } => {
                    *frame = scrubber.value(frame);
                }
                Entry::RuntimeExit { .. } => {}
            }
        }
        std::fs::write(&path, transcript.to_ndjson()).unwrap();
    }
}
