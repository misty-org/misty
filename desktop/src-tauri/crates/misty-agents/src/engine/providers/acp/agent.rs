//! What an agent that speaks ACP can say or do differently. Every answer has the ordinary one as its default, so an
//! agent's own folder holds only where it differs.

use std::ffi::OsString;
use std::ops::Deref;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::engine::capabilities::{named_acp, Capabilities};
use crate::engine::engine::{with_extra, AcpFlavor};
use crate::engine::harness::{
    AdapterError, OpenSession, Provider, RuntimePolicy, Selection, SteerError, SteerInput, Trust,
    TurnInput,
};
use crate::engine::items::{ItemBody, Question, QuestionOption};
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::output::Failure;
use crate::engine::providers;
use crate::engine::transport::CommandSpec;

use super::calls::Call;
use super::consent::{self, Setting};
use super::dialect::{Card, Dialect, Helper, Plain};
use super::forms::{self, Asks};
use super::{rpc, Shared};

pub const PROTOCOL_VERSION: u32 = 1;

pub type Env = Vec<(OsString, OsString)>;
/// The model and the effort a session really runs with.
pub type Chosen = (Option<String>, Option<String>);

/// An ACP agent by its ID, which answers as that agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flavor(pub AcpFlavor);

impl Deref for Flavor {
    type Target = dyn Agent;

    fn deref(&self) -> &Self::Target {
        providers::agent(self.0)
    }
}

/// What a request of the agent's own means.
pub enum Extension {
    Question {
        questions: Vec<Question>,
        context: Value,
    },
    Plan {
        markdown: String,
        native: String,
    },
    /// A plan the agent only tells. It gets this answer at once.
    PlanTold {
        markdown: String,
        answer: Value,
    },
    /// Nothing for the person: it gets this answer at once, also when no turn is open.
    Answer(Value),
    None,
}

/// A session that was just opened, before its model and mode are set.
#[derive(Clone, Copy)]
pub struct Opened<'a> {
    pub shared: &'a Arc<Shared>,
    pub open: &'a OpenSession,
    pub native: Option<&'a NativeMode>,
    pub session: &'a str,
    pub result: &'a Value,
    /// It is an old session that was opened again.
    pub loaded: bool,
}

/// Something an agent keeps that says why a turn failed, when its answer doesn't.
pub trait Diary: Send {
    fn failure(self: Box<Self>) -> BoxFuture<'static, Option<Failure>>;
}

pub fn initialize_params() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": { "fs": { "readTextFile": true, "writeTextFile": true } },
    })
}

/// A question an agent asks with an ordinary form.
pub fn form_extension(method: &str, params: &Value, asks: Asks) -> Extension {
    form_asked(method, forms::fields(params, asks))
}

/// The same, where the person may also write an answer that isn't one of the choices.
pub fn open_form_extension(method: &str, params: &Value, asks: Asks) -> Extension {
    let fields = forms::fields(params, asks);
    form_asked(method, fields.map(forms::with_own_answers))
}

fn form_asked(method: &str, fields: Option<Vec<Value>>) -> Extension {
    if method != "elicitation/create" {
        return Extension::None;
    }
    match fields {
        Some(fields) => Extension::Question {
            questions: forms::questions(&fields),
            context: json!({ "kind": "form", "fields": fields }),
        },
        None => Extension::Answer(json!({ "action": "decline" })),
    }
}

/// A question to the person that comes as an ask for permission, with its choices as the options.
pub fn choice(params: &Value, question: String) -> Extension {
    let options = super::translate::options_of(params);
    if options.is_empty() {
        return Extension::Answer(json!({ "outcome": { "outcome": "cancelled" } }));
    }
    let names: Vec<String> = options.iter().map(|option| option.label.clone()).collect();
    let labels = forms::distinct(&names);
    let choices: Vec<Value> = labels
        .iter()
        .zip(&options)
        .map(|(label, option)| json!({ "label": label, "id": option.id }))
        .collect();
    Extension::Question {
        context: json!({ "kind": "choice", "question": question, "options": choices }),
        questions: vec![Question {
            id: "choice".to_owned(),
            header: Some("Question".to_owned()),
            question,
            options: labels
                .into_iter()
                .map(|label| QuestionOption {
                    id: None,
                    label,
                    description: None,
                    preview: None,
                })
                .collect(),
            multiple: false,
            free_text: false,
        }],
    }
}

/// The labels a person picked for a question, and what they wrote themselves.
pub fn picks<'a>(answer: &'a Value, offered: &[&str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let given: Vec<&str> = match answer {
        Value::String(text) => vec![text.as_str()],
        Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    given
        .into_iter()
        .filter(|text| !text.trim().is_empty())
        .partition(|text| offered.contains(text))
}

/// The reply to a question whose choices are the options of a permission ask.
fn choice_answer(context: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    let question = context["question"].as_str().unwrap_or_default();
    let picked = match answers.map(|answers| &answers[question]) {
        Some(Value::Array(list)) => list.first().and_then(Value::as_str),
        Some(answer) => answer.as_str(),
        None => None,
    };
    let Some(picked) = picked else {
        return Ok(json!({ "outcome": { "outcome": "cancelled" } }));
    };
    let option = context["options"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|option| option["label"] == picked)
        .ok_or("This question only takes one of its options")?;
    Ok(json!({ "outcome": { "outcome": "selected", "optionId": option["id"] } }))
}

pub fn answer_question(context: &Value, answers: Option<&Value>) -> Result<Value, &'static str> {
    match context["kind"].as_str() {
        Some("form") => forms::form_answer(&context["fields"], answers),
        Some("choice") => choice_answer(context, answers),
        _ => Err("nobody asked this"),
    }
}

/// Whether the agent asks in this mode, or was told to go ahead by itself.
fn asks_in(native: Option<&NativeMode>) -> bool {
    match native {
        Some(NativeMode::Asking { asks, .. }) => *asks,
        Some(NativeMode::Acp { mode_id }) => mode_id.as_deref() != Some("full-access"),
        _ => true,
    }
}

pub trait Agent: Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn binary(&self) -> &'static str {
        self.id()
    }
    fn args(&self) -> &'static [&'static str] {
        &["acp"]
    }
    /// What it can do before it says so itself. Whether it can resume is read from its own handshake.
    fn capabilities(&self) -> Capabilities {
        named_acp(false, false)
    }
    fn chat_problem(&self) -> Option<&'static str> {
        None
    }
    fn does_unasked(&self) -> Option<&'static str> {
        None
    }
    fn usual_context(&self) -> u64 {
        128_000
    }

    // How it is made to ask first.

    /// The setting that decides how much it asks, if it has one.
    fn setting(&self) -> Option<Setting> {
        None
    }
    /// Whether Misty puts it in its asking mode, so the chosen mode answers for it.
    fn misty_decides(&self) -> bool {
        true
    }
    /// It asks before each edit, and Misty answers for the ones inside the folder.
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust {
            auto: self.setting().is_some_and(|setting| setting.auto.is_some()),
            ..Trust::EVERY
        }
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Asking {
            asks: mode != MistyMode::FullAccess,
            value: self.setting().map(|setting| setting.value(mode).to_owned()),
        })
    }
    fn asking_args(&self, _asks: bool) -> &'static [&'static str] {
        &[]
    }
    fn asking_env(&self, _asks: bool, _env: &mut Env) {}
    /// Runs once its setting took, for anything else that could make it act alone.
    fn made_to_ask<'a>(
        &'a self,
        _shared: &'a Arc<Shared>,
        _session: &'a str,
    ) -> BoxFuture<'a, Result<(), AdapterError>> {
        Box::pin(async { Ok(()) })
    }
    /// Whether it was started in a sandbox of its own, where Misty answers by the mode.
    fn is_boxed(&self, _args: &[OsString]) -> bool {
        false
    }

    // Starting it.

    fn check(&self, _open: &OpenSession) -> Result<(), AdapterError> {
        Ok(())
    }
    fn check_mode(&self, _policy: &RuntimePolicy) -> Result<(), AdapterError> {
        Ok(())
    }
    fn check_selection(&self, _selection: &Selection) -> Result<(), AdapterError> {
        Ok(())
    }
    fn command(&self, open: &OpenSession, native: Option<&NativeMode>) -> CommandSpec {
        let asks = asks_in(native);
        let mut env = open.env.clone();
        self.asking_env(asks, &mut env);
        let mut args = with_extra(self.args(), &open.args);
        args.extend(self.asking_args(asks).iter().map(OsString::from));
        CommandSpec {
            program: open.binary.clone(),
            args,
            env,
            cwd: open.folder.clone(),
        }
    }
    /// What Misty says it can do, in the agent's own words.
    fn meta(&self) -> Value {
        Value::Null
    }
    fn initialize(&self) -> Value {
        let mut params = initialize_params();
        let ours = &mut params["clientCapabilities"];
        ours["elicitation"] = json!({ "form": {} });
        ours["session"] = json!({ "notices": {}, "compaction": {} });
        let meta = self.meta();
        if !meta.is_null() {
            ours["_meta"] = meta;
        }
        params
    }
    /// What it said about itself, with what it leaves out.
    fn introduced(&self, initialized: &Value) -> Value {
        initialized.clone()
    }
    /// Takes back what it can't do here, whatever it says.
    fn restrict(&self, _caps: &mut Capabilities, _agent: &Value) {}
    fn resume_method(&self, agent: &Value) -> &'static str {
        let agent = &agent["agentCapabilities"];
        let resumes = agent["sessionCapabilities"]["resume"].is_object();
        if resumes && agent["loadSession"] != true {
            "session/resume"
        } else {
            "session/load"
        }
    }
    /// Adds what it needs to be told with a new session.
    fn new_session(&self, _open: &OpenSession, _params: &mut Value) {}
    /// Opens its session: the ID, its answer and whether it is an old one.
    fn attach<'a>(
        &'a self,
        shared: &'a Arc<Shared>,
        open: &'a OpenSession,
        agent: &'a Value,
        servers: Value,
        known: Option<String>,
    ) -> BoxFuture<'a, Result<(String, Value, bool), AdapterError>> {
        Box::pin(super::attach_session(shared, open, agent, servers, known))
    }
    /// Sets the model and the mode of a session that was just opened.
    fn settle_in<'a>(&'a self, opened: Opened<'a>) -> BoxFuture<'a, Result<Chosen, AdapterError>> {
        Box::pin(super::settle_session(opened))
    }
    /// It takes its model only as this session option.
    fn model_option(&self) -> Option<&'static str> {
        None
    }
    /// Why it may not start when it doesn't list the mode it needs.
    fn mode_missing(&self, _mode: &str) -> Option<String> {
        None
    }
    /// Puts a running session in another mode. `false` when it has to be started again for that.
    fn switch_mode<'a>(
        &'a self,
        shared: &'a Arc<Shared>,
        session: &'a str,
        before: Option<&'a NativeMode>,
        after: Option<&'a NativeMode>,
    ) -> BoxFuture<'a, Result<bool, AdapterError>> {
        Box::pin(super::switch_session_mode(shared, session, before, after))
    }
    /// The model and the effort as they are shown.
    fn served(&self, model: Option<String>, effort: Option<String>) -> Chosen {
        (model, effort)
    }

    // A turn.

    /// Adds to a prompt before it goes out, or refuses it.
    fn prepare_prompt(
        &self,
        _shared: &Shared,
        _input: &TurnInput,
        _blocks: &mut Vec<Value>,
    ) -> Result<(), AdapterError> {
        Ok(())
    }
    /// Whether it took this message by a way of its own, so that no prompt goes out.
    fn takes_message(&self, _shared: &Arc<Shared>, _session: &str, _input: &TurnInput) -> bool {
        false
    }
    fn diary(&self, _env: &[(OsString, OsString)], _session: &str) -> Option<Box<dyn Diary>> {
        None
    }
    /// Takes a message by a way of its own while it works.
    fn steer<'a>(
        &'a self,
        _shared: &'a Shared,
        _session: &'a str,
        _text: &'a str,
        _blocks: &'a [Value],
    ) -> BoxFuture<'a, bool> {
        Box::pin(async { false })
    }
    fn steer_blocks(&self, shared: &Shared, input: &SteerInput) -> Result<Vec<Value>, SteerError> {
        Ok(super::ordinary_steer_blocks(shared, input))
    }
    /// Whether an answer was only to a message it took while it worked, and the turn goes on.
    fn goes_again(
        &self,
        _shared: &Arc<Shared>,
        _key: &str,
        _result: &Result<Value, rpc::RpcError>,
    ) -> bool {
        false
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        false
    }
    fn advertises_steer(&self, agent: &Value) -> bool {
        let caps = &agent["agentCapabilities"];
        let advertised = |value: &Value| !value.is_null() && value != &Value::Bool(false);
        advertised(&caps["sessionCapabilities"]["steer"])
            || advertised(&caps["promptCapabilities"]["steer"])
    }
    /// Stopping it always stops too much, so a message has to wait for the end of the turn.
    fn waits_to_steer(&self) -> bool {
        false
    }
    fn before_stop<'a>(&'a self, _shared: &'a Shared) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }

    // What it sends.

    /// What it says in its own way, and what has to be remembered to read it.
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::new(Plain)
    }
    /// Whether this line means that it can't go on. It is then stopped, after `shared` was told why.
    fn gives_up(&self, _shared: &Shared, _generation: u64, _line: &str) -> bool {
        false
    }
    /// Takes out of a line what nobody may keep.
    fn clean(&self, _frame: &mut Value) {}
    /// Why a request of its may not be answered.
    fn refuses_request(
        &self,
        _shared: &Shared,
        _method: &str,
        _params: &Value,
    ) -> Option<&'static str> {
        None
    }
    fn asks(&self) -> Asks {
        Asks::Plain
    }
    /// What a request means. An ask for permission can be a question to the person too.
    fn extension(&self, method: &str, params: &Value) -> Extension {
        form_extension(method, params, self.asks())
    }
    fn question_answer(
        &self,
        context: &Value,
        answers: Option<&Value>,
    ) -> Result<Value, &'static str> {
        answer_question(context, answers)
    }
    fn plan_answer(&self, _approved: bool, _note: Option<&str>) -> Value {
        json!({ "outcome": "cancelled" })
    }

    // Permission asks.

    /// An ask for permission that comes as a form, as an ordinary one.
    fn permission_form(&self, _params: &Value) -> Option<Value> {
        None
    }
    /// The answer to such a form for this option, if the option came from one.
    fn form_reply(&self, _option: &str) -> Option<Value> {
        None
    }
    /// The answer that allows a form about a command the person just allowed the ordinary way.
    fn asks_again(&self) -> Option<Value> {
        None
    }
    /// Fills in what the call in an ask leaves out.
    fn name_command(&self, _call: &mut Value) {}
    /// Whether an option of an ask may be shown at all.
    fn may_offer(&self, _option: &str) -> bool {
        true
    }
    /// What an ask is about, when its title doesn't say.
    fn reason(&self, _call: &Value) -> Option<String> {
        None
    }
    fn card(&self, _params: &Value, _call: &Value) -> Card {
        Card::default()
    }

    // Its steps.

    /// Puts what an update says about a call in the usual words, before anything else reads it.
    fn tidy(&self, _update: &mut Value) {}
    /// The row a call is, and its title.
    fn row(&self, call: &Call) -> (ItemBody, Option<String>) {
        (call.row(), call.sentence())
    }
    /// A picture a call made, as a file on this computer.
    fn picture(&self, _call: &Call) -> Option<String> {
        None
    }
    /// Whether a tool it says failed was only stopped.
    fn stopped(&self, _call: &Call) -> bool {
        false
    }
    /// Whether a call waits for a time to come.
    fn waits(&self, _call: &Call) -> bool {
        false
    }
    /// Whether a command goes on after its turn. `held` when the turn ended before its prompt was answered.
    fn goes_on(&self, _call: &Call, _held: bool) -> bool {
        false
    }

    // Its helpers.

    /// The helper a call started, as far as the call tells about it.
    fn helper(&self, _native: &str, _call: &Call) -> Option<Helper> {
        None
    }
    /// Whether helpers can have helpers.
    fn helpers_have_helpers(&self) -> bool {
        true
    }
    /// Helpers work in sessions nothing links to them at first, so the first new session is the oldest helper's.
    fn guesses_children(&self) -> bool {
        false
    }
    /// Says when a helper in the background is done. One that nobody hears about again can't outlive its turn.
    fn tells_helpers_end(&self) -> bool {
        false
    }

    // How a turn ends.

    /// Goes on talking by itself after its prompt ended, for example once work in the background is done.
    fn speaks_by_itself(&self) -> bool {
        false
    }
    /// Never says when a reply it began by itself is over, so a short silence ends it.
    fn replies_whole(&self) -> bool {
        false
    }
    /// Never says when a command in the background is done. It only begins to talk again by itself.
    fn wakes_after_commands(&self) -> bool {
        false
    }
    /// Stopping its turn also ends what it left in the background.
    fn stop_ends_background(&self) -> bool {
        false
    }
    /// What it means by refusing to answer, if it isn't that.
    fn refused(&self) -> Option<Failure> {
        None
    }
    fn failure(&self, _error: &rpc::RpcError) -> Option<Failure> {
        None
    }
    /// Counts what it read from its cache apart from the rest of the input.
    fn counts_cache_apart(&self) -> bool {
        false
    }
}

/// Every ACP agent is a provider with the answers it already gives.
impl<A: Agent> Provider for A {
    fn id(&self) -> &'static str {
        Agent::id(self)
    }
    fn name(&self) -> &'static str {
        Agent::name(self)
    }
    fn binary(&self) -> &'static str {
        Agent::binary(self)
    }
    fn args(&self) -> &'static [&'static str] {
        Agent::args(self)
    }
    fn capabilities(&self) -> Capabilities {
        Agent::capabilities(self)
    }
    fn chat_problem(&self) -> Option<&'static str> {
        Agent::chat_problem(self)
    }
    fn does_unasked(&self) -> Option<&'static str> {
        Agent::does_unasked(self)
    }
    fn usual_context(&self) -> u64 {
        Agent::usual_context(self)
    }
    fn trust(&self, listed: &[String]) -> Trust {
        Agent::trust(self, listed)
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        Agent::native_mode(self, mode, listed)
    }
}

/// Puts one of a program's environment variables on a value.
pub fn set(env: &mut Env, name: &str, value: &str) {
    consent::unset(env, name);
    env.push((name.into(), value.into()));
}
