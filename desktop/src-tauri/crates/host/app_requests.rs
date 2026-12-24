//! Requests from the owner's other devices that only the Misty app can answer, such as which models an agent offers.
//! The host checks each one like any other request. The app then takes it, does the work and says how it went.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use protocol::{AppSide, HostError, HostEvent, Refusal, Reply};
use serde_json::{json, Value};

use super::{lock, random_id, IncomingRequest, RemoteControl};

/// How long a window of the app has to pick a request up.
const TAKEN_WITHIN: Duration = Duration::from_secs(5);
/// The device that asks gives up after 30 seconds. Work that takes longer, such as a push, is asked about again.
const ANSWERED_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 20 });
/// How long an answer that nobody has come for is kept.
const KEPT_FOR: Duration = Duration::from_secs(15 * 60);

const OPS: &[&str] = &[
    "agents.list",
    "agents.options",
    "agents.commands",
    "agents.speed",
    "workspaces.list",
    "workspaces.folders",
    "workspaces.add",
    "workspaces.clone",
    "workspaces.worktree",
    "workspaces.worktree.defaults",
    "workspaces.setup",
    "workspaces.change",
    "workspace.terminal",
    "workspace.files.find",
    "workspace.files.list",
    "workspace.files.read",
    "workspace.files.save",
    "workspace.files.search",
    "workspace.files.change",
    "git.changes",
    "git.diff",
    "git.commits",
    "git.stage",
    "git.discard",
    "git.commit",
    "git.push",
    "git.pull",
    "git.conflict",
    "git.conflict.resolve",
    "git.branches",
    "git.switch",
    "pulls.list",
    "pulls.get",
    "pulls.create",
    "pulls.comment",
    "pulls.review",
    "pulls.change",
    "pulls.merge",
    "pulls.merge.options",
    "pulls.checkout",
    "pulls.threads",
    "pulls.thread",
    "pulls.reviewers",
    "pulls.reviewer",
    "pulls.check",
    "pulls.check.rerun",
    "issues.list",
    "issues.get",
    "issues.templates",
    "issues.create",
    "issues.comment",
    "issues.comment.change",
    "issues.state",
    "issues.reactions",
    "issues.react",
    "items.details",
    "items.update",
    "items.fields",
    "items.field",
    "extensions.list",
    "extensions.change",
    "extensions.repo.scan",
    "extensions.repo.save",
    "extensions.repo.remove",
    "usage.limits",
    "usage.history",
    "computer.settings",
    "computer.settings.change",
    "computer.agents",
    "computer.permissions",
    "computer.permissions.forget",
    "computer.log",
    "computer.access.off",
];
/// Asks again for an answer that took too long to wait for in one go.
const WAIT: &str = "app.wait";
const LONGEST_SUBJECT: usize = 1024;

/// The app's Files answers everything under this name and checks each one itself. The name after the dot is as the
/// server lets it through.
fn is_files_op(op: &str) -> bool {
    let Some(name) = op.strip_prefix("files.") else {
        return false;
    };
    let mut letters = name.bytes();
    name.len() <= 40
        && letters.next().is_some_and(|byte| byte.is_ascii_lowercase())
        && letters.all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

pub(super) fn is_app_op(op: &str) -> bool {
    op == WAIT || is_files_op(op) || OPS.contains(&op)
}

fn side_of(op: &str) -> AppSide {
    if is_files_op(op) {
        AppSide::Files
    } else {
        AppSide::Window
    }
}

/// What a request is about, for the owner's list of what other devices did here.
pub(super) fn subject(op: &str, args: &Value) -> String {
    if is_files_op(op) {
        return files_subject(args);
    }
    ["workspace", "conversation", "engine"]
        .iter()
        .find_map(|name| args[*name].as_str())
        .unwrap_or("")
        .to_owned()
}

/// The paths a request names, never what is in them.
fn files_subject(args: &Value) -> String {
    let text = |key: &str| args.get(key).and_then(Value::as_str);
    let first = |key: &str| {
        let list = args.get(key).and_then(Value::as_array)?;
        let first = list.first().and_then(Value::as_str)?;
        Some(match list.len() {
            1 => first.to_owned(),
            count => format!("{first} and {} more", count - 1),
        })
    };
    let mut said = ["path", "root"]
        .iter()
        .find_map(|key| text(key).map(str::to_owned))
        .or_else(|| ["paths", "sources"].iter().find_map(|key| first(key)))
        .unwrap_or_default();
    if let Some(into) = ["into", "dir"].iter().find_map(|key| text(key)) {
        let into = match text("name") {
            Some(name) => format!("{}/{name}", into.trim_end_matches('/')),
            None => into.to_owned(),
        };
        said = if said.is_empty() {
            into
        } else {
            format!("{said} to {into}")
        };
    } else if let (Some(_), Some(name)) = (text("path"), text("name")) {
        said = format!("{said} to {name}");
    }
    if said.is_empty() {
        said = text("id")
            .map(str::to_owned)
            .or_else(|| first("ids"))
            .unwrap_or_default();
    }
    said.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST_SUBJECT)
        .collect()
}

pub(super) type Answer = Result<Value, Refusal>;

struct Waiting {
    /// Who may take and answer this, by what was really asked.
    side: AppSide,
    /// What a window needs to do this, until one takes it.
    asked: Option<Value>,
    taken: Option<tokio::sync::oneshot::Sender<()>>,
    answered: tokio::sync::oneshot::Sender<Answer>,
}

impl Waiting {
    fn is_for(&self, side: AppSide) -> Result<(), HostError> {
        if self.side == side {
            return Ok(());
        }
        Err(HostError::Denied(match self.side {
            AppSide::Files => "Only Files itself answers that, not a window.".into(),
            AppSide::Window => "Only a window answers that.".into(),
        }))
    }
}

/// A request the app or this computer has taken and not answered yet.
pub(super) struct Working {
    from: String,
    key: String,
    op: String,
    subject: String,
    /// Left out of the owner's list of what other devices did, which would hold little else.
    pub(super) routine: bool,
    asked_at: Instant,
    answer: tokio::sync::oneshot::Receiver<Answer>,
}

impl Working {
    pub(super) fn new(
        request: &IncomingRequest,
        subject: &str,
        answer: tokio::sync::oneshot::Receiver<Answer>,
    ) -> Self {
        Self {
            from: request.from_device_id.clone(),
            key: request.from_jkt.clone(),
            op: request.op.clone(),
            subject: subject.to_owned(),
            routine: false,
            asked_at: Instant::now(),
            answer,
        }
    }

    fn asked_by(&self, request: &IncomingRequest) -> bool {
        self.from == request.from_device_id && self.key == request.from_jkt
    }
}

#[derive(Default)]
pub(super) struct AppRequests {
    waiting: Mutex<HashMap<String, Waiting>>,
    /// Answers another device was told to come back for.
    working: Mutex<HashMap<String, Working>>,
}

impl RemoteControl {
    /// Files asks the person about a device's new key, so its requests reach the app, and so does coming back for an
    /// answer that the same key asked for.
    pub(super) fn app_checks_key(&self, request: &IncomingRequest) -> bool {
        if request.op != WAIT {
            return is_files_op(&request.op);
        }
        request.args["id"].as_str().is_some_and(|id| {
            lock(&self.app_requests.working)
                .get(id)
                .is_some_and(|asked| is_files_op(&asked.op) && asked.asked_by(request))
        })
    }

    pub(super) fn ask_app(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<(), (&'static str, String)> {
        if request.op == WAIT {
            let id = super::str_arg(&request.args, "id")?;
            let mut working = lock(&self.app_requests.working);
            let asked = match working.remove(id) {
                Some(asked) if asked.asked_by(request) => asked,
                other => {
                    if let Some(theirs) = other {
                        working.insert(id.to_owned(), theirs);
                    }
                    return Err((
                        "not_found",
                        "That computer isn’t doing this anymore.".into(),
                    ));
                }
            };
            drop(working);
            self.runtime.spawn(self.clone().give_app_answer(
                request.request_id.clone(),
                id.to_owned(),
                asked,
            ));
            return Ok(());
        }
        let id = random_id("app_");
        let (taken, was_taken) = tokio::sync::oneshot::channel();
        let (answered, answer) = tokio::sync::oneshot::channel();
        lock(&self.app_requests.waiting).insert(
            id.clone(),
            Waiting {
                side: side_of(&request.op),
                // The key was checked against the proof before this.
                asked: Some(json!({
                    "op": request.op,
                    "args": request.args,
                    "from": request.from_device_id,
                    "key": request.from_jkt,
                })),
                taken: Some(taken),
                answered,
            },
        );
        if !self.clients.tell_apps(&HostEvent::AppRequest {
            id: id.clone(),
            op: request.op.clone(),
        }) {
            lock(&self.app_requests.waiting).remove(&id);
            return Err(("app_closed", "Open Misty on that computer first.".into()));
        }
        let this = self.clone();
        let request_id = request.request_id.clone();
        let asked = Working::new(request, subject, answer);
        self.runtime.spawn(async move {
            if tokio::time::timeout(TAKEN_WITHIN, was_taken).await.is_err() {
                lock(&this.app_requests.waiting).remove(&id);
                let why = "Open a Misty window on that computer first.";
                this.record_audit(
                    &asked.from,
                    &asked.op,
                    &asked.subject,
                    "refused",
                    "app_closed",
                );
                this.reply_error(&request_id, "app_closed", why);
                return;
            }
            this.give_app_answer(request_id, id, asked).await;
        });
        Ok(())
    }

    /// Passes the answer on, or says to come back for it when the work takes longer than one request may.
    pub(super) async fn give_app_answer(
        self: Arc<Self>,
        request_id: String,
        id: String,
        mut asked: Working,
    ) {
        let result = match tokio::time::timeout(ANSWERED_WITHIN, &mut asked.answer).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(refusal))) => Err((refusal.code, refusal.why)),
            Err(_) if asked.asked_at.elapsed() < KEPT_FOR => {
                let mut working = lock(&self.app_requests.working);
                let mut waiting = lock(&self.app_requests.waiting);
                working.retain(|id, old| {
                    let kept = old.asked_at.elapsed() < KEPT_FOR;
                    if !kept {
                        waiting.remove(id);
                    }
                    kept
                });
                working.insert(id.clone(), asked);
                drop((working, waiting));
                self.reply_ok(&request_id, json!({ "stillWorking": id }));
                return;
            }
            Ok(Err(_)) => Err((
                "app_closed".to_owned(),
                "Misty on that computer closed before it answered.".to_owned(),
            )),
            Err(_) => Err((
                "timeout".to_owned(),
                "Misty on that computer took too long to answer.".to_owned(),
            )),
        };
        lock(&self.app_requests.waiting).remove(&id);
        let Working {
            from, op, subject, ..
        } = &asked;
        match result {
            Ok(value) => {
                if !asked.routine {
                    self.record_audit(from, op, subject, "allowed", "");
                }
                self.reply_ok(&request_id, value);
            }
            Err((code, why)) => {
                self.record_audit(from, op, subject, "refused", &code);
                self.reply_error(&request_id, &code, &why);
            }
        }
    }

    /// Ends what an app took and can't answer any more, now that the last one is gone.
    pub(crate) fn apps_gone(&self) {
        lock(&self.app_requests.waiting).retain(|_, waiting| waiting.asked.is_some());
    }

    /// Gives a request to the first window or the first Files that asks for it, and nothing to the rest.
    pub(crate) fn take_app_request(&self, id: &str, by: AppSide) -> Result<Reply, HostError> {
        let mut all = lock(&self.app_requests.waiting);
        let asked = match all.get_mut(id) {
            Some(waiting) => {
                waiting.is_for(by)?;
                let asked = waiting.asked.take();
                if let Some(taken) = waiting.taken.take() {
                    let _ = taken.send(());
                }
                asked
            }
            None => None,
        };
        Ok(Reply::Json(asked.unwrap_or(Value::Null).to_string()))
    }

    pub(crate) fn answer_app_request(
        &self,
        id: &str,
        by: AppSide,
        result: Result<String, Refusal>,
    ) -> Result<Reply, HostError> {
        let answer = match result {
            Ok(text) => Ok(serde_json::from_str(&text)
                .map_err(|error| HostError::Failed(error.to_string()))?),
            Err(refusal) => Err(refusal),
        };
        let mut all = lock(&self.app_requests.waiting);
        // Nobody waits for an answer that comes too late.
        let Some(waiting) = all.get(id) else {
            return Ok(Reply::Done);
        };
        waiting.is_for(by)?;
        if waiting.asked.is_some() {
            return Err(HostError::Denied("Nobody took that request yet.".into()));
        }
        if let Some(waiting) = all.remove(id) {
            let _ = waiting.answered.send(answer);
        }
        Ok(Reply::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{harness, next_frame, signed_frame};
    use super::*;
    use crate::clients::{Client, Clients};
    use crate::outbox::{Outbox, OUTBOX_LIMIT};
    use crate::peer::PeerClass;
    use session::ProofKey;

    #[derive(Clone, Default)]
    struct Wire(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Wire {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Connects something to the host. What the host tells it ends up in the wire.
    fn connect(clients: &Clients, id: u64, class: PeerClass) -> (Arc<Client>, Wire) {
        let wire = Wire::default();
        let outbox = Outbox::start(wire.clone(), OUTBOX_LIMIT).unwrap();
        let client = Arc::new(Client { outbox, class });
        clients.insert(id, client.clone());
        (client, wire)
    }

    fn asked_id((client, wire): &(Arc<Client>, Wire)) -> String {
        assert!(client.outbox.flush(Duration::from_secs(5)));
        let mut bytes: &[u8] = &std::mem::take(&mut *lock(&wire.0));
        let frame: protocol::HostFrame =
            protocol::wire::read_message(&mut bytes, protocol::wire::MAX_FRAME).unwrap();
        match frame {
            protocol::HostFrame::Event(HostEvent::AppRequest { id, .. }) => id,
            other => panic!("the app heard {other:?}"),
        }
    }

    #[test]
    fn a_window_answers_what_another_device_asks_once() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, clients, mut sent) = harness(dir.path(), &runtime);
        settings
            .apply(protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        let phone = ProofKey::generate().unwrap();
        remote
            .trust(
                "dev-phone".into(),
                phone.thumbprint().into(),
                phone.thumbprint().into(),
            )
            .unwrap();
        remote
            .trust(
                "dev-tablet".into(),
                phone.thumbprint().into(),
                phone.thumbprint().into(),
            )
            .unwrap();
        let mut count = 0;
        let mut ask = |two_factor: bool| {
            count += 1;
            let mut frame = signed_frame(
                &phone,
                &format!("req_0123456789abcd{count:02}"),
                "dev-phone",
                "dev-computer",
                "agents.commands",
                json!({ "engine": "claude", "workspace": "misty" }),
            );
            frame["two_factor_verified"] = json!(two_factor);
            remote.handle_frame(&frame);
        };

        ask(false);
        let refused = next_frame(&runtime, &mut sent);
        assert_eq!(refused["error"]["code"], "two_factor_required");

        let (_tool, heard_by_tool) = connect(&clients, 1, PeerClass::Tool);
        ask(true);
        let refused = next_frame(&runtime, &mut sent);
        assert_eq!(refused["error"]["code"], "app_closed");
        assert!(lock(&heard_by_tool.0).is_empty());

        let app = connect(&clients, 2, PeerClass::App);
        ask(true);
        let id = asked_id(&app);
        let Ok(Reply::Json(taken)) = remote.take_app_request(&id, AppSide::Window) else {
            panic!("nothing to take");
        };
        let taken: Value = serde_json::from_str(&taken).unwrap();
        assert_eq!(taken["op"], "agents.commands");
        assert_eq!(taken["args"]["workspace"], "misty");
        assert_eq!(taken["from"], "dev-phone");
        assert_eq!(taken["key"], phone.thumbprint());
        assert_eq!(
            remote.take_app_request(&id, AppSide::Window),
            Ok(Reply::Json("null".into()))
        );
        remote
            .answer_app_request(
                &id,
                AppSide::Window,
                Ok(json!({ "commands": [] }).to_string()),
            )
            .unwrap();
        let answer = next_frame(&runtime, &mut sent);
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["result"]["commands"], json!([]));

        ask(true);
        let id = asked_id(&app);
        remote.take_app_request(&id, AppSide::Window).unwrap();
        remote
            .answer_app_request(
                &id,
                AppSide::Window,
                Err(Refusal {
                    code: "gone".into(),
                    why: "That workspace is gone.".into(),
                }),
            )
            .unwrap();
        let refused = next_frame(&runtime, &mut sent);
        assert_eq!(refused["error"]["code"], "gone");
        assert_eq!(refused["error"]["message"], "That workspace is gone.");
        assert!(lock(&remote.app_requests.waiting).is_empty());
        assert_eq!(
            remote.answer_app_request(&id, AppSide::Window, Ok("1".into())),
            Ok(Reply::Done)
        );

        ask(true);
        let id = asked_id(&app);
        remote.take_app_request(&id, AppSide::Window).unwrap();
        let later = next_frame(&runtime, &mut sent);
        assert_eq!(later["result"]["stillWorking"], id);
        let come_back = |from: &str, request_id: &str| {
            let args = json!({ "id": id });
            let mut frame =
                signed_frame(&phone, request_id, from, "dev-computer", "app.wait", args);
            frame["two_factor_verified"] = json!(true);
            remote.handle_frame(&frame);
        };
        come_back("dev-tablet", "req_0123456789abcd90");
        let refused = next_frame(&runtime, &mut sent);
        assert_eq!(refused["ok"], false);
        remote
            .answer_app_request(
                &id,
                AppSide::Window,
                Ok(json!({ "pushed": true }).to_string()),
            )
            .unwrap();
        come_back("dev-phone", "req_0123456789abcd91");
        let answer = next_frame(&runtime, &mut sent);
        assert_eq!(answer["result"]["pushed"], true);
        assert!(lock(&remote.app_requests.waiting).is_empty());

        ask(true);
        let id = asked_id(&app);
        remote.take_app_request(&id, AppSide::Window).unwrap();
        remote.apps_gone();
        let refused = next_frame(&runtime, &mut sent);
        assert_eq!(refused["error"]["code"], "app_closed");
        assert!(lock(&remote.app_requests.working).is_empty());
    }

    struct Computer {
        runtime: tokio::runtime::Runtime,
        remote: Arc<RemoteControl>,
        clients: Arc<Clients>,
        sent: tokio::sync::mpsc::UnboundedReceiver<String>,
        asked: u32,
        _dir: tempfile::TempDir,
    }

    fn computer() -> Computer {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, clients, sent) = harness(dir.path(), &runtime);
        settings
            .apply(protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        Computer {
            runtime,
            remote,
            clients,
            sent,
            asked: 0,
            _dir: dir,
        }
    }

    impl Computer {
        fn ask(&mut self, key: &ProofKey, op: &str, args: Value) {
            self.asked += 1;
            let id = format!("req_{:016x}", self.asked);
            let mut frame = signed_frame(key, &id, "dev-phone", "dev-computer", op, args);
            frame["two_factor_verified"] = json!(true);
            self.remote.handle_frame(&frame);
        }

        fn heard(&mut self) -> Value {
            next_frame(&self.runtime, &mut self.sent)
        }

        fn take(&self, id: &str, by: AppSide) -> Value {
            match self.remote.take_app_request(id, by) {
                Ok(Reply::Json(taken)) => serde_json::from_str(&taken).unwrap(),
                other => panic!("{other:?}"),
            }
        }

        fn answer(&self, id: &str, by: AppSide, answer: Value) -> Result<Reply, HostError> {
            self.remote
                .answer_app_request(id, by, Ok(answer.to_string()))
        }
    }

    #[test]
    fn a_window_never_takes_or_answers_what_files_is_asked() {
        let mut computer = computer();
        let app = connect(&computer.clients, 1, PeerClass::App);
        let phone = ProofKey::generate().unwrap();
        computer
            .remote
            .trust(
                "dev-phone".into(),
                phone.thumbprint().into(),
                phone.thumbprint().into(),
            )
            .unwrap();
        computer.ask(&phone, "files.list", json!({ "path": "/a" }));
        let id = asked_id(&app);
        let denied = |result: Result<Reply, HostError>| {
            assert!(matches!(result, Err(HostError::Denied(_))), "{result:?}");
        };
        denied(computer.remote.take_app_request(&id, AppSide::Window));
        denied(computer.answer(&id, AppSide::Window, json!({ "forged": true })));
        // Nobody answers before taking it.
        denied(computer.answer(&id, AppSide::Files, json!({ "early": true })));

        assert_eq!(computer.take(&id, AppSide::Files)["op"], "files.list");
        denied(computer.answer(&id, AppSide::Window, json!({ "forged": true })));
        assert_eq!(computer.take(&id, AppSide::Files), Value::Null);
        computer
            .answer(&id, AppSide::Files, json!({ "entries": [] }))
            .unwrap();
        assert_eq!(computer.heard()["result"], json!({ "entries": [] }));

        computer.ask(&phone, "agents.list", json!({}));
        let id = asked_id(&app);
        denied(computer.remote.take_app_request(&id, AppSide::Files));
        assert_eq!(computer.take(&id, AppSide::Window)["op"], "agents.list");
    }

    #[test]
    fn a_new_key_reaches_files_and_nothing_else() {
        let mut computer = computer();
        let app = connect(&computer.clients, 1, PeerClass::App);
        let (phone, other) = (ProofKey::generate().unwrap(), ProofKey::generate().unwrap());
        computer
            .remote
            .trust(
                "dev-phone".into(),
                phone.thumbprint().into(),
                phone.thumbprint().into(),
            )
            .unwrap();
        computer.ask(&phone, "files.hello", json!({}));
        let id = asked_id(&app);
        assert_eq!(
            computer.take(&id, AppSide::Files)["key"],
            phone.thumbprint()
        );
        computer.answer(&id, AppSide::Files, json!(1)).unwrap();
        computer.heard();

        computer.ask(&other, "files.hello", json!({}));
        let id = asked_id(&app);
        assert_eq!(
            computer.take(&id, AppSide::Files)["key"],
            other.thumbprint()
        );
        assert_eq!(computer.heard()["result"]["stillWorking"], id);
        computer.ask(&phone, "app.wait", json!({ "id": id }));
        assert_eq!(computer.heard()["error"]["code"], "not_found");
        computer.answer(&id, AppSide::Files, json!(2)).unwrap();
        computer.ask(&other, "app.wait", json!({ "id": id }));
        assert_eq!(computer.heard()["result"], 2);

        for op in ["agents.list", "terminal.list", "app.wait"] {
            computer.ask(&other, op, json!({ "id": "app_gone" }));
            assert_eq!(computer.heard()["error"]["code"], "device_key_changed");
        }
    }

    #[test]
    fn the_log_keeps_the_paths_and_how_it_went() {
        let mut computer = computer();
        let app = connect(&computer.clients, 1, PeerClass::App);
        let phone = ProofKey::generate().unwrap();
        computer.ask(&phone, "files.rename", json!({ "path": "/a", "name": "b" }));
        let id = asked_id(&app);
        computer.take(&id, AppSide::Files);
        computer
            .remote
            .answer_app_request(
                &id,
                AppSide::Files,
                Err(Refusal {
                    code: "device_waiting".into(),
                    why: "Say yes there.".into(),
                }),
            )
            .unwrap();
        assert_eq!(computer.heard()["error"]["code"], "device_waiting");
        let log = computer.remote.audit(10);
        let one = log.iter().find(|one| one.op == "files.rename").unwrap();
        assert_eq!(one.subject, "/a to b");
        assert_eq!(one.outcome, "refused");
        assert_eq!(one.detail, "device_waiting");
    }

    #[test]
    fn only_names_the_server_lets_through_go_to_files() {
        for op in ["files.list", "files.a", "files.read_head"] {
            assert!(is_files_op(op), "{op}");
        }
        let long = format!("files.{}", "a".repeat(41));
        for op in [
            "files.",
            "files._a",
            "files.List",
            "files.a-b",
            "files.a.b",
            "folder.list",
            "files",
            &long,
        ] {
            assert!(!is_app_op(op), "{op}");
        }
    }

    #[test]
    fn the_log_names_paths_and_nothing_else() {
        for (args, said) in [
            (json!({}), ""),
            (json!({ "path": "/a\n/b" }), "/a /b"),
            (
                json!({ "paths": ["/a", "/b", "/c"], "into": "/d" }),
                "/a and 2 more to /d",
            ),
            (
                json!({ "transfer": "t", "into": "/d/", "name": "x.txt", "hash": "secret" }),
                "/d/x.txt",
            ),
            (json!({ "dir": "/d", "name": "New" }), "/d/New"),
            (json!({ "query": "salary" }), ""),
            (json!({ "id": "job-1" }), "job-1"),
            (json!({ "agent": "a", "root": "/r", "name": "Work" }), "/r"),
        ] {
            assert_eq!(subject("files.any", &args), said, "{args}");
        }
        assert_eq!(subject("git.push", &json!({ "workspace": "w" })), "w");
    }
}
