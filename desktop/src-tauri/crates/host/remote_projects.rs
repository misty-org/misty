//! Projects on this computer, opened in the Editor of another device over Misty's server.
//!
//! `remote_control::handle_frame` has checked who asks. `ProjectBridge` checks the folder each time.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use protocol::HostEvent;
use serde_json::{json, Value};

use super::app_requests::Working;
use super::{
    lock, pieces, random_id, str_arg, ActiveStream, DispatchOutcome, IncomingRequest,
    RemoteControl, StreamKind,
};
use crate::project_bridge::parse_lsp_language;
use crate::project_folders::Refusal;

const LONGEST_ERROR: usize = 500;

type Answer = Result<Value, Refusal>;

pub(super) fn is_project_op(op: &str) -> bool {
    op.starts_with("project.")
}

/// Who a transfer, an answer or a stream belongs to.
pub(super) fn owner_of(request: &IncomingRequest) -> String {
    json!([request.from_device_id, request.from_jkt]).to_string()
}

fn count(args: &Value, key: &str) -> Result<usize, Refusal> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| ("invalid", format!("Missing {key}.")))
}

fn value(of: impl serde::Serialize) -> Answer {
    serde_json::to_value(of).map_err(|error| ("failed", error.to_string()))
}

impl RemoteControl {
    pub(super) fn project_op(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        let owner = owner_of(request);
        let bridge = self.project_bridge.clone();
        match request.op.as_str() {
            "project.folders" => {
                self.answer_later(request, subject, move || {
                    Ok(json!({ "folders": bridge.open_folders() }))
                });
            }
            "project.part" => {
                bridge.part(
                    &owner,
                    str_arg(args, "transfer_id")?,
                    count(args, "index")?,
                    count(args, "total")?,
                    str_arg(args, "chunk")?.to_owned(),
                )?;
                self.reply_small(&request.request_id, json!({}));
            }
            "project.call" => {
                let root = str_arg(args, "root")?.to_owned();
                let asked = match args.get("transfer_id").and_then(Value::as_str) {
                    Some(transfer) => bridge.whole(&owner, transfer)?,
                    None => str_arg(args, "request_json")?.to_owned(),
                };
                self.answer_later(request, subject, move || {
                    let answer = bridge.call(Path::new(&root), &asked)?;
                    let response: Value = serde_json::from_str(&answer)
                        .map_err(|error| ("failed", error.to_string()))?;
                    Ok(json!({ "response": response }))
                });
            }
            "project.subscribe" => {
                let root = str_arg(args, "root")?;
                if let Some(run) = args.get("run_id").and_then(Value::as_str) {
                    return self.run_stream(root, run, args["since"].as_u64().unwrap_or_default());
                }
                return self.project_stream(&owner, root);
            }
            op if op.starts_with("project.lsp.") => {
                return self.project_lsp(request, subject, &owner);
            }
            op => return Err(("unsupported", format!("Operation {op} is not supported."))),
        }
        Ok(DispatchOutcome::Async)
    }

    fn project_lsp(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        owner: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let args = &request.args;
        // Its messages go to the stream the device opened for this project, so it names that stream.
        let (client, root) = self.project_client(owner, str_arg(args, "stream_id")?)?;
        let language =
            parse_lsp_language(str_arg(args, "language")?).map_err(|error| ("invalid", error))?;
        let allow = args["allow"] == true;
        let bridge = self.project_bridge.clone();
        match request.op.as_str() {
            "project.lsp.status" => self.answer_later(request, subject, move || {
                value(bridge.lsp_status(client, &root, language)?)
            }),
            "project.lsp.start" => self.answer_later(request, subject, move || {
                value(bridge.lsp_start(client, &root, language, allow)?)
            }),
            "project.lsp.stop" => self.answer_later(request, subject, move || {
                bridge.lsp_stop(client, &root, language)?;
                Ok(json!({}))
            }),
            "project.lsp.install" => self.answer_later(request, subject, move || {
                value(bridge.lsp_install(client, &root, language, allow)?)
            }),
            // Messages keep their order, so they are handed on before the next request is read. They hold what the
            // person types, so the list of what other devices did says nothing about each.
            "project.lsp.send" => {
                if let Some(transfer) = args.get("transfer_id").and_then(Value::as_str) {
                    let message = bridge.whole(owner, transfer)?;
                    bridge.lsp_send(client, &root, language, message)?;
                }
                let messages = args.get("messages").and_then(Value::as_array);
                for message in messages.into_iter().flatten().filter_map(Value::as_str) {
                    bridge.lsp_send(client, &root, language, message.to_owned())?;
                }
                self.reply_small(&request.request_id, json!({}));
            }
            op => return Err(("unsupported", format!("Operation {op} is not supported."))),
        }
        Ok(DispatchOutcome::Async)
    }

    fn project_client(
        &self,
        owner: &str,
        stream: &str,
    ) -> Result<(u64, std::path::PathBuf), Refusal> {
        match lock(&self.streams).get(stream) {
            Some(ActiveStream {
                virtual_client,
                kind: StreamKind::Project { owner: of, root },
            }) if of == owner => Ok((*virtual_client, root.clone())),
            _ => Err((
                "stream_gone",
                "The connection to that project ended. Open it again.".into(),
            )),
        }
    }

    /// Code help in one project, as it happens. Its language servers end with the stream.
    fn project_stream(
        self: &Arc<Self>,
        owner: &str,
        root: &str,
    ) -> Result<DispatchOutcome, Refusal> {
        let root = self.project_bridge.followed(Path::new(root))?;
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (queue, items) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| {
                if let HostEvent::ProjectLsp { event_json, .. } = event {
                    if let Ok(event) = serde_json::from_str::<Value>(&event_json) {
                        queue.push(json!({ "event": "lsp", "lsp": event }));
                    }
                }
            }),
        );
        let result = json!({ "root": root.to_string_lossy() });
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Project {
                    owner: owner.to_owned(),
                    root,
                },
            },
        );
        let (this, sid) = (self.clone(), stream_id.clone());
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || this.drain_stream(sid, overflow, None, Some(items))),
        })
    }

    /// Does the work away from the connection, which other requests share.
    pub(super) fn answer_later(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        work: impl FnOnce() -> Answer + Send + 'static,
    ) {
        let (done, answer) = tokio::sync::oneshot::channel();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(work)
                .await
                .unwrap_or_else(|error| Err(("failed", error.to_string())));
            let _ = done.send(result.map_err(|(code, why)| protocol::Refusal {
                code: code.into(),
                why: why.chars().take(LONGEST_ERROR).collect(),
            }));
        });
        let mut working = Working::new(request, subject, answer);
        working.routine = is_routine(&request.op, &request.args);
        self.runtime.spawn(self.clone().give_app_answer(
            request.request_id.clone(),
            random_id("prj_"),
            working,
        ));
    }
}

/// What an open project asks for by itself all the time.
fn is_routine(op: &str, args: &Value) -> bool {
    op == "project.lsp.status"
        || asked_of(args)
            .is_some_and(|asked| asked["op"] == "waitForChange" || asked["op"] == "waitForRuns")
}

fn asked_of(args: &Value) -> Option<Value> {
    serde_json::from_str(args["request_json"].as_str()?).ok()
}

/// What a request is about, for the owner's list of what other devices did here. Never what a file holds.
pub(super) fn subject(args: &Value) -> String {
    let root = args["root"].as_str().unwrap_or_default();
    let Some(asked) = asked_of(args) else {
        return root.to_owned();
    };
    let named = ["relative", "from", "path"]
        .iter()
        .find_map(|key| asked[*key].as_str())
        .unwrap_or_default();
    let op = asked["op"].as_str().unwrap_or_default();
    format!("{root}: {op} {named}")
        .trim_end()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(1024)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{harness, next_frame, signed_frame};
    use super::*;
    use std::path::PathBuf;
    use tokio::sync::mpsc::UnboundedReceiver;

    struct Device {
        _dir: tempfile::TempDir,
        site: PathBuf,
        runtime: tokio::runtime::Runtime,
        remote: Arc<RemoteControl>,
        frames: UnboundedReceiver<String>,
        key: session::ProofKey,
        asked: std::cell::Cell<u32>,
    }

    impl Device {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let site = std::fs::canonicalize(dir.path()).unwrap().join("site");
            std::fs::create_dir(&site).unwrap();
            let runtime = tokio::runtime::Runtime::new().unwrap();
            let (remote, settings, _, frames) = harness(dir.path(), &runtime);
            settings
                .apply(protocol::HostSettingsPatch {
                    remote_control: Some(true),
                    ..Default::default()
                })
                .unwrap();
            let key = session::ProofKey::generate().unwrap();
            remote
                .trust(
                    "dev-phone".into(),
                    key.thumbprint().into(),
                    key.thumbprint().into(),
                )
                .unwrap();
            remote
                .trust(
                    "dev-other".into(),
                    key.thumbprint().into(),
                    key.thumbprint().into(),
                )
                .unwrap();
            Self {
                _dir: dir,
                site,
                runtime,
                remote,
                frames,
                key,
                asked: Default::default(),
            }
        }

        fn ask_from(&mut self, device: &str, second_factor: bool, op: &str, args: Value) -> Value {
            self.asked.set(self.asked.get() + 1);
            let id = format!("req_{:020}", self.asked.get());
            let mut frame = signed_frame(&self.key, &id, device, "dev-computer", op, args);
            frame["two_factor_verified"] = json!(second_factor);
            self.remote.handle_frame(&frame);
            loop {
                let frame = next_frame(&self.runtime, &mut self.frames);
                if frame["type"] == "host.answer" && frame["request_id"] == id.as_str() {
                    return frame;
                }
            }
        }

        fn ask(&mut self, op: &str, args: Value) -> Value {
            self.ask_from("dev-phone", true, op, args)
        }

        fn call(&mut self, request: Value) -> Value {
            let root = self.site.clone();
            self.ask(
                "project.call",
                json!({ "root": root, "request_json": request.to_string() }),
            )
        }
    }

    #[test]
    fn a_folder_opens_only_after_the_owner_allowed_it_and_with_a_second_factor() {
        let mut device = Device::new();
        let list = json!({ "op": "listDir" });
        assert_eq!(
            device.call(list.clone())["error"]["code"],
            "folder_not_open"
        );
        let folders = &device.remote.project_bridge.folders;
        folders.link(vec![device.site.clone()], None).unwrap();
        assert_eq!(
            device.call(list)["result"]["response"]["kind"],
            "dirEntries"
        );
        let open = device.ask("project.folders", json!({}));
        assert_eq!(open["result"]["folders"][0]["name"], "site");
        for op in [
            "project.folders",
            "project.call",
            "project.subscribe",
            "project.lsp.start",
        ] {
            let refused = device.ask_from("dev-phone", false, op, json!({}));
            assert_eq!(refused["error"]["code"], "two_factor_required", "{op}");
        }
    }

    #[test]
    fn a_large_file_is_saved_in_parts_and_read_back_in_pieces() {
        let mut device = Device::new();
        device
            .remote
            .project_bridge
            .folders
            .link(vec![device.site.clone()], None)
            .unwrap();
        let text = "<é>\n".repeat(20_000);
        let asked =
            json!({ "op": "createFile", "relative": "big.txt", "content": text }).to_string();
        let parts: Vec<String> = asked
            .chars()
            .collect::<Vec<_>>()
            .chunks(4000)
            .map(|part| part.iter().collect())
            .collect();
        for (index, chunk) in parts.iter().enumerate().rev() {
            let part = json!({ "transfer_id": "t1", "index": index, "total": parts.len(), "chunk": chunk });
            assert_eq!(device.ask("project.part", part)["ok"], true);
        }
        let root = device.site.clone();
        let whole = json!({ "root": root, "transfer_id": "t1" });
        assert_eq!(
            device.ask_from("dev-other", true, "project.call", whole.clone())["error"]["code"],
            "parts_missing"
        );
        assert_eq!(
            device.ask("project.call", whole)["result"]["response"]["kind"],
            "ok"
        );
        assert_eq!(
            std::fs::read_to_string(device.site.join("big.txt")).unwrap(),
            text
        );
        let read = device.call(json!({ "op": "readFile", "relative": "big.txt" }));
        assert_eq!(read["result"]["in_pieces"], true);
    }

    #[test]
    fn what_takes_long_is_asked_about_again_by_the_same_device() {
        let mut device = Device::new();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let request: IncomingRequest = serde_json::from_value(json!({
            "request_id": "req_long_long_long_long", "op": "project.call", "from_device_id": "dev-phone",
            "from_jkt": device.key.thumbprint(),
        }))
        .unwrap();
        device.remote.answer_later(&request, "", move || {
            wait.recv().unwrap();
            Ok(json!({ "done": true }))
        });
        let answer = next_frame(&device.runtime, &mut device.frames);
        let id = answer["result"]["stillWorking"]
            .as_str()
            .unwrap()
            .to_owned();
        go.send(()).unwrap();
        let other = device.ask_from("dev-other", true, "app.wait", json!({ "id": id }));
        assert_eq!(other["error"]["code"], "not_found");
        let answer = device.ask("app.wait", json!({ "id": id }));
        assert_eq!(answer["result"]["done"], true);
    }

    #[test]
    fn watching_an_open_file_stays_out_of_the_owners_list() {
        let mut device = Device::new();
        device
            .remote
            .project_bridge
            .folders
            .link(vec![device.site.clone()], None)
            .unwrap();
        std::fs::write(device.site.join("a.txt"), "one").unwrap();
        let wait = json!({ "op": "waitForChange", "relative": "a.txt", "revision": "0" });
        assert_eq!(
            device.call(wait)["result"]["response"]["data"]["changed"],
            true
        );
        device.call(json!({ "op": "readFile", "relative": "a.txt" }));
        let kept = device.remote.audit(0);
        assert!(kept
            .iter()
            .any(|entry| entry.subject.ends_with("readFile a.txt")));
        assert!(!kept
            .iter()
            .any(|entry| entry.subject.contains("waitForChange")));
    }

    #[test]
    fn code_help_asks_first_and_reaches_only_the_device_that_opened_the_project() {
        let mut device = Device::new();
        device
            .remote
            .project_bridge
            .folders
            .link(vec![device.site.clone()], None)
            .unwrap();
        let root = device.site.clone();
        let opened = device.ask("project.subscribe", json!({ "root": root }));
        let stream = opened["stream_id"].as_str().unwrap().to_owned();
        let start = json!({ "stream_id": stream, "language": "go" });
        assert_eq!(
            device.ask("project.lsp.start", start.clone())["error"]["code"],
            "trust_required"
        );
        assert_eq!(
            device.ask_from("dev-other", true, "project.lsp.start", start.clone())["error"]["code"],
            "stream_gone"
        );
        let client = lock(&device.remote.streams)[&stream].virtual_client;
        device.remote.clients.send(
            client,
            HostEvent::ProjectLsp {
                root: String::new(),
                language: "go".into(),
                event_json: r#"{"hello":1}"#.into(),
            },
        );
        let pushed = next_frame(&device.runtime, &mut device.frames);
        assert_eq!(pushed["type"], "host.stream");
        assert_eq!(
            pushed["data"],
            json!({ "event": "lsp", "lsp": { "hello": 1 } })
        );
        device.remote.close_stream(&stream);
        assert_eq!(
            device.ask("project.lsp.start", start)["error"]["code"],
            "stream_gone"
        );
    }

    #[test]
    fn the_list_of_what_devices_did_names_a_file_and_never_what_it_holds() {
        let asked = json!({ "op": "writeFile", "relative": "a.txt", "content": "secret" });
        let args = json!({ "root": "/work", "request_json": asked.to_string() });
        assert_eq!(subject(&args), "/work: writeFile a.txt");
        assert_eq!(
            subject(&json!({ "root": "/work", "transfer_id": "t" })),
            "/work"
        );
    }
}
