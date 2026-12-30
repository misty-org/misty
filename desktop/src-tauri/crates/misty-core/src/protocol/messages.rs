use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 8;

/// Terminals an older Misty started an agent's program in. None are started any more, but one that is still
/// running keeps its owner checks, and can be shown and closed.
pub const AGENT_TERMINAL_PREFIX: &str = "mode-terminal-agent-";
pub fn valid_agent_terminal_id(id: &str) -> bool {
    id.strip_prefix(AGENT_TERMINAL_PREFIX)
        .is_some_and(valid_client_uuid)
}

/// Shells a signed-in device opened on this computer. Never on shell or bridge APIs.
pub const PAIRED_PREFIX: &str = "paired-";
pub const SCRATCH_SHELL_PREFIX: &str = "mode-terminal-scratch-";

pub fn private_terminal_id(id: &str) -> bool {
    id.starts_with(PAIRED_PREFIX)
        || id.starts_with(SCRATCH_SHELL_PREFIX)
        || id.starts_with(AGENT_TERMINAL_PREFIX)
}

pub fn valid_scratch_shell_id(id: &str) -> bool {
    id.strip_prefix(SCRATCH_SHELL_PREFIX)
        .is_some_and(valid_client_uuid)
}

fn valid_client_uuid(uuid: &str) -> bool {
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            14 => byte == b'4',
            19 => matches!(byte, b'8' | b'9' | b'a' | b'b'),
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchOwner {
    pub account: String,
    pub profile: String,
    pub window_id: String,
    pub space: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub req: u64,
    pub body: ClientMessage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostFrame {
    Reply {
        req: u64,
        result: Result<Reply, HostError>,
    },
    Event(HostEvent),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientKind {
    App,
    Bridge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, Option<String>)>,
    pub cwd: Option<PathBuf>,
    pub process_group: bool,
    pub windows_hide_console: bool,
    pub windows_kill_on_close: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StdinMode {
    Piped,
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunState {
    Running,
    Waiting,
    Exited,
    Interrupted,
    Resumed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunNote {
    SessionId(String),
    Engine(String),
    State(RunState),
    Waiting(bool),
    Title(String),
    McpToken(String),
    Request(String),
    Agent(String),
    Invocation(String),
    Handled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostSessionRequest {
    Status,
    Proof {
        method: String,
        url: String,
        nonce: Option<String>,
    },
    Keep {
        api_base: String,
        account: String,
        access: String,
        refresh: String,
    },
    End,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSessionState {
    pub api_base: Option<String>,
    pub account: Option<String>,
    pub signed_in: bool,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunInfo {
    pub run_id: String,
    pub state: RunState,
    pub engine: Option<String>,
    pub agent: Option<String>,
    pub session_id: Option<String>,
    pub request: Option<String>,
    pub processes: Vec<String>,
    pub exit: Option<ProcessExit>,
    pub resumed: bool,
    pub started_at_ms: u64,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub needs_review: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorktreeRequest {
    List {
        repo: PathBuf,
    },
    Add {
        repo: PathBuf,
        branch: Option<String>,
        new_branch: bool,
        base: Option<String>,
        path: Option<PathBuf>,
    },
    Remove {
        path: PathBuf,
        force: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub prunable: bool,
    pub main: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitInfo {
    pub repo_root: PathBuf,
    pub repo_name: String,
    pub common_dir: PathBuf,
    pub linked_worktree: bool,
    pub bare: bool,
    pub branch: Option<String>,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sound {
    Done,
    Request,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationSeverity {
    NeedsAction,
    Failure,
    Done,
    Info,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSettingsPatch {
    pub sounds: Option<bool>,
    pub notices: Option<bool>,
    pub remote_control: Option<bool>,
    pub agent_finished: Option<bool>,
    pub agent_needs_input: Option<bool>,
    #[serde(default)]
    pub notify_needs_action: Option<bool>,
    #[serde(default)]
    pub notify_failure: Option<bool>,
    #[serde(default)]
    pub notify_done: Option<bool>,
    #[serde(default)]
    pub notify_info: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopRuns {
    Keep,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentState {
    Idle,
    Working,
    Blocked,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    Hello {
        protocol: u32,
        app_version: String,
        kind: ClientKind,
    },
    Ping,
    Info,
    TerminalOpen {
        id: String,
        account: String,
        window: String,
        folder: PathBuf,
        lent: Vec<(PathBuf, bool)>,
        engine_folders: Vec<PathBuf>,
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
        #[serde(default)]
        pixel_width: u16,
        #[serde(default)]
        pixel_height: u16,
    },
    TerminalAttach {
        id: String,
        since_seq: Option<u64>,
    },
    TerminalDetach {
        id: String,
    },
    TerminalWrite {
        id: String,
        bytes: Vec<u8>,
    },
    TerminalPaste {
        id: String,
        text: String,
    },
    TerminalResize {
        id: String,
        cols: u16,
        rows: u16,
        #[serde(default)]
        pixel_width: u16,
        #[serde(default)]
        pixel_height: u16,
    },
    TerminalClose {
        id: String,
    },
    TerminalList,
    // Never sent. These, `Unused27` and `Reply::Unused7` keep the numbers of everything after them, so this app
    // and a host of the same protocol version still understand each other.
    Unused11,
    Unused12,
    ProcessSpawn {
        process: String,
        run_id: String,
        account: String,
        spec: CommandSpec,
        stdin: StdinMode,
        grants: Vec<(PathBuf, bool)>,
    },
    ProcessAttach {
        process: String,
        stdout_from: u64,
        stderr_from: u64,
    },
    ProcessStdin {
        process: String,
        bytes: Vec<u8>,
    },
    ProcessCloseStdin {
        process: String,
    },
    ProcessKill {
        process: String,
    },
    ProcessList,
    RunNote {
        run_id: String,
        note: RunNote,
    },
    RunForget {
        run_id: String,
    },
    Worktree(WorktreeRequest),
    GitInfo {
        path: PathBuf,
    },
    Notify {
        title: String,
        body: String,
        route: String,
        sound: Option<Sound>,
    },
    Settings(HostSettingsPatch),
    Stop {
        runs: StopRuns,
    },
    EndRuns,
    Unused27,
    // Always number 28, so a new app can still ask an older host to hand over.
    Handoff {
        import_exe: Option<PathBuf>,
    },
    ProcessForget {
        process: String,
    },
    RunList,
    HostSession(HostSessionRequest),
    EngineOpen {
        session: String,
        run_id: String,
        account: String,
        spec: String,
        grants: Vec<(PathBuf, bool)>,
        wake: bool,
    },
    EngineSend {
        session: String,
        run_id: String,
        input: String,
        client_message_id: String,
        skills: Vec<(String, String)>,
    },
    EngineStop {
        session: String,
        by: String,
        force: bool,
    },
    EngineAnswer {
        session: String,
        request: String,
        answer: String,
        by: String,
    },
    EngineCall {
        session: String,
        call: String,
    },
    EngineClose {
        session: String,
    },
    EngineAttach {
        session: String,
        since: u64,
    },
    EngineVerdict {
        session: String,
        ask: u64,
        verdict: String,
    },
    EngineList,
    EngineWaker {
        session: String,
        wake: bool,
    },
    McpTokens,
    RemoteControlAudit {
        limit: u32,
    },
    /// Lets a confirmed device control this computer, once the owner compared its check code here.
    RemoteControlTrust {
        device_id: String,
        user_present_jkt: String,
        background_jkt: String,
    },
    TerminalSetLabel {
        id: String,
        label: Option<String>,
    },
    TerminalResume {
        id: String,
    },
    TerminalRead {
        id: String,
        lines: usize,
    },
    RemoteControlGet,
    /// A private shell with no project. The host derives its folder from the owner.
    TerminalScratchOpen {
        id: String,
        owner: ScratchOwner,
        window: String,
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
        #[serde(default)]
        pixel_width: u16,
        #[serde(default)]
        pixel_height: u16,
    },
    ProvidersProbe {
        refresh: bool,
    },
    EnvironmentGet,
    EnvironmentApply {
        toml: String,
    },
    /// Checks and takes a message another device sent to a conversation on this computer. It answers with what to
    /// run, or `null` when there is nothing left to run.
    QueuedTake {
        id: String,
    },
    /// Says that a taken message has started, or why it never will.
    QueuedFinish {
        id: String,
        refusal: Option<String>,
    },
    /// Takes a request another device made of the app, as JSON, or `null` when another window has it.
    AppRequestTake {
        id: String,
    },
    AppRequestAnswer {
        id: String,
        /// The answer as JSON, or why there is none.
        result: Result<String, Refusal>,
    },
    /// Executes a unified `crate::project::ProjectRequest` against a workspace folder on this host.
    ProjectCall {
        root: PathBuf,
        request_json: String,
    },
    /// The folders on this host that are open to the owner's other devices.
    ProjectFolders,
    /// The folders the owner linked in Misty on this computer. Only the app says so.
    ProjectFoldersLinked {
        folders: Vec<PathBuf>,
        /// Folders on the owner's SSH servers, as `ssh:<name>:/path`. Without it they stay as they are.
        #[serde(default)]
        ssh: Option<Vec<String>>,
        /// Which of the owner's workspaces opens which folder here, by the workspace's ID. Without it they stay.
        #[serde(default)]
        workspaces: Option<std::collections::BTreeMap<String, PathBuf>>,
    },
    /// One part of a request that is too large for a frame.
    ProjectPart {
        transfer: String,
        index: usize,
        total: usize,
        chunk: String,
    },
    /// Like `ProjectCall`, with the request that came in parts.
    ProjectCallParts {
        root: PathBuf,
        transfer: String,
    },
    /// One part of an answer that is too large for a frame.
    ProjectAnswerPart {
        answer: String,
        part: usize,
    },
    /// What another of the owner's devices would ask over the relay, from a computer that came over SSH.
    DeviceFrame {
        frame: String,
    },
    /// The devices that may control this computer, by the keys it knows them by.
    RemoteControlTrusted,
    /// The keys this computer signs with, so the host counts what was signed here. The app keeps them in its own
    /// store, which the host can't read. The one that needs the person present never leaves it. The host gets the
    /// background key itself, which signs what one Bot asks another.
    RemoteControlOwnKeys {
        device_id: String,
        user_present_jkt: String,
        background_key: String,
    },
    /// The key this computer's app signed in with. It signs what the app asks this same computer over the relay,
    /// such as a message for a Bot that runs here.
    RemoteControlOwnSignIn {
        device_id: String,
        jkt: String,
    },
    /// An agent's run starts in the app (`agent_runs::AgentRun`). It is answered with what the run can't do.
    AgentRunStart {
        run: String,
    },
    /// Whether that run may do something the app does itself (`agent_runs::AgentCall`). It may ask the owner.
    AgentRunCheck {
        call: String,
    },
    /// `agent_runs::AgentRunEnded`.
    AgentRunEnd {
        ended: String,
    },
    /// The app's answer to `HostEvent::AppCall`, as JSON, or why there is none.
    AppCallAnswer {
        id: String,
        result: Result<String, String>,
    },
    /// Turns chats take by themselves (`agent_runs::ChatTurnAsk`).
    ChatTurns {
        ask: String,
    },
    /// Stops every Bot on this computer, also without the server. Each stays stopped until its owner confirms it again.
    /// Ordinary chats and terminals go on. It is answered with how many jobs were stopped.
    StopAllBots,
    /// One question about the workflows of the Automations page, as JSON (the `workflows` crate).
    Workflows {
        ask: String,
    },
    /// One question about a Bot's own computer, as JSON (`host::bots::bot_machine`).
    BotComputer {
        ask: String,
    },
    /// One question about Build, as JSON, for one area of it (`host::build`).
    Build {
        area: String,
        ask: String,
    },
}

/// Why the app doesn't do what another device asked: a code for that device's app, and words for its owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub code: String,
    pub why: String,
}

impl ClientMessage {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hello { .. } => "hello",
            Self::Ping => "ping",
            Self::Info => "info",
            Self::TerminalOpen { .. } => "terminal.open",
            Self::TerminalAttach { .. } => "terminal.attach",
            Self::TerminalDetach { .. } => "terminal.detach",
            Self::TerminalWrite { .. } => "terminal.write",
            Self::TerminalPaste { .. } => "terminal.paste",
            Self::TerminalResize { .. } => "terminal.resize",
            Self::TerminalClose { .. } => "terminal.close",
            Self::TerminalList => "terminal.list",
            Self::Unused11 | Self::Unused12 | Self::Unused27 => "unused",
            Self::ProcessSpawn { .. } => "process.spawn",
            Self::ProcessAttach { .. } => "process.attach",
            Self::ProcessStdin { .. } => "process.stdin",
            Self::ProcessCloseStdin { .. } => "process.close_stdin",
            Self::ProcessKill { .. } => "process.kill",
            Self::ProcessList => "process.list",
            Self::RunNote { .. } => "run.note",
            Self::RunForget { .. } => "run.forget",
            Self::Worktree(_) => "worktree",
            Self::GitInfo { .. } => "git.info",
            Self::Notify { .. } => "notify",
            Self::Settings(_) => "settings",
            Self::Handoff { .. } => "handoff",
            Self::Stop { .. } => "stop",
            Self::EndRuns => "runs.end",
            Self::ProcessForget { .. } => "process.forget",
            Self::RunList => "run.list",
            Self::HostSession(_) => "host.session",
            Self::EngineOpen { .. } => "engine.open",
            Self::EngineSend { .. } => "engine.send",
            Self::EngineStop { .. } => "engine.stop",
            Self::EngineAnswer { .. } => "engine.answer",
            Self::EngineCall { .. } => "engine.call",
            Self::EngineClose { .. } => "engine.close",
            Self::EngineAttach { .. } => "engine.attach",
            Self::EngineVerdict { .. } => "engine.verdict",
            Self::EngineList => "engine.list",
            Self::EngineWaker { .. } => "engine.waker",
            Self::McpTokens => "mcp.tokens",
            Self::RemoteControlAudit { .. } => "remote.audit",
            Self::RemoteControlTrust { .. } => "remote.trust",
            Self::RemoteControlTrusted => "remote.trusted",
            Self::RemoteControlOwnKeys { .. } => "remote.own_keys",
            Self::RemoteControlOwnSignIn { .. } => "remote.own_sign_in",
            Self::TerminalSetLabel { .. } => "terminal.set_label",
            Self::TerminalResume { .. } => "terminal.resume",
            Self::TerminalRead { .. } => "terminal.read",
            Self::RemoteControlGet => "remote.get",
            Self::TerminalScratchOpen { .. } => "terminal.scratch.open",
            Self::ProvidersProbe { .. } => "providers.probe",
            Self::EnvironmentGet => "environment.get",
            Self::EnvironmentApply { .. } => "environment.apply",
            Self::QueuedTake { .. } => "queued.take",
            Self::QueuedFinish { .. } => "queued.finish",
            Self::AppRequestTake { .. } => "app_request.take",
            Self::AppRequestAnswer { .. } => "app_request.answer",
            Self::ProjectCall { .. } => "project.call",
            Self::ProjectFolders => "project.folders",
            Self::ProjectFoldersLinked { .. } => "project.folders.linked",
            Self::ProjectPart { .. } => "project.part",
            Self::ProjectCallParts { .. } => "project.call",
            Self::ProjectAnswerPart { .. } => "project.answer",
            Self::DeviceFrame { .. } => "device.frame",
            Self::AgentRunStart { .. } => "agent_run.start",
            Self::AgentRunCheck { .. } => "agent_run.check",
            Self::AgentRunEnd { .. } => "agent_run.end",
            Self::StopAllBots => "bots.stop_all",
            Self::AppCallAnswer { .. } => "app_call.answer",
            Self::ChatTurns { .. } => "chat.turns",
            Self::Workflows { .. } => "workflows",
            Self::BotComputer { .. } => "bot.computer",
            Self::Build { .. } => "build",
        }
    }

    pub fn is_long(&self) -> bool {
        matches!(
            self,
            Self::ProcessSpawn { .. }
                | Self::Handoff { .. }
                | Self::Stop { .. }
                | Self::Worktree(_)
                | Self::EngineAnswer { .. }
                | Self::EngineCall { .. }
                | Self::ProvidersProbe { .. }
                | Self::QueuedTake { .. }
                | Self::QueuedFinish { .. }
                | Self::ProjectCall { .. }
                | Self::ProjectCallParts { .. }
                | Self::AgentRunStart { .. }
                | Self::AgentRunCheck { .. }
                | Self::Workflows { .. }
                | Self::BotComputer { .. }
                | Self::Build { .. }
        )
    }

    pub fn is_slow(&self) -> bool {
        matches!(
            self,
            Self::EngineSend { .. } | Self::EngineStop { .. } | Self::EngineClose { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    pub protocol: u32,
    pub host_version: String,
    pub session: String,
    pub pid: u32,
    pub started_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub host_version: String,
    pub protocol: u32,
    pub pid: u32,
    pub session: String,
    pub started_at_ms: u64,
    pub clients: u32,
    pub terminals: u32,
    pub running: u32,
    pub waiting: u32,
    /// Always 0. It keeps this record's layout for a host or an app of the same protocol version.
    pub shell_jobs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Welcome(Welcome),
    Pong,
    Info(HostInfo),
    Done,
    Stopping { runs: StopRuns },
    Terminal(TerminalInfo),
    Terminals(Vec<TerminalInfo>),
    Unused7,
    Spawned { pid: u32 },
    Processes(Vec<ProcessInfo>),
    Runs(Vec<RunInfo>),
    Session(HostSessionState),
    Proof(String),
    Worktrees(Vec<WorktreeInfo>),
    Worktree(WorktreeInfo),
    Git(Option<GitInfo>),
    Engine(String),
    Engines(Vec<EngineInfo>),
    McpTokens(Vec<(String, String)>),
    RemoteControlAudit(Vec<RemoteAuditEntry>),
    TerminalText { id: String, text: String },
    Json(String),
    RemoteControl(bool),
    Providers(Vec<HostProviderStatus>),
    Environment(HostEnvironmentSummary),
    EnvironmentApplied(HostEnvironmentApplyResult),
    RemoteControlTrusted(std::collections::BTreeMap<String, String>),
    Count(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthState {
    SignedIn,
    SignedOut,
    Expired,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostProviderStatus {
    pub id: String,
    pub installed: bool,
    pub version: Option<String>,
    pub auth_state: AuthState,
    pub checked_at_ms: u64,
    pub setup_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostEnvironmentSummary {
    pub device_id: String,
    pub device_name: String,
    pub kind: String,
    pub root: Option<String>,
    pub sandbox_profile: Option<String>,
    pub approval_policy: String,
    pub allowed_folders: Vec<String>,
    pub required_providers: Vec<String>,
    pub path: String,
    pub loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostEnvironmentApplyResult {
    pub accepted: bool,
    pub summary: HostEnvironmentSummary,
    pub pending_local_approvals: Vec<String>,
    pub blocked_reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteAuditEntry {
    pub at_ms: u64,
    pub from_device_id: String,
    pub op: String,
    pub subject: String,
    pub outcome: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub session: String,
    pub run_id: String,
    pub account: String,
    pub engine: String,
    pub folder: Option<PathBuf>,
    pub open_turn: Option<String>,
    pub native_session: Option<String>,
    pub seq: u64,
    pub turn_from: u64,
    pub request: Option<String>,
    pub waiting: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalInfo {
    pub id: String,
    #[serde(default)]
    pub account: Option<String>,
    pub window: String,
    pub folder: PathBuf,
    pub seq: u64,
    pub created: bool,
    pub running: bool,
    pub title: Option<String>,
    #[serde(default)]
    pub resume_command: Option<Vec<String>>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub state: AgentState,
    #[serde(default)]
    pub custom_label: Option<String>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub process: String,
    pub run_id: String,
    pub pid: u32,
    pub stdout_len: u64,
    pub stderr_len: u64,
    pub exit: Option<ProcessExit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessExit {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum HostError {
    #[error("{0}")]
    Incompatible(String),
    #[error("the host has no {0} yet")]
    Unsupported(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("not allowed: {0}")]
    Denied(String),
    #[error("{0}")]
    Failed(String),
    #[error("the host is gone")]
    Gone,
    #[error("the host didn't answer in time")]
    Timeout,
    #[error("say hello first")]
    NoHello,
    /// Refused for a reason that the app knows by its code.
    #[error("{message}")]
    Refused { code: String, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostEvent {
    TerminalOutput {
        id: String,
        seq: u64,
        bytes: Vec<u8>,
    },
    TerminalSnapshot {
        id: String,
        seq: u64,
        ansi: Vec<u8>,
    },
    TerminalState {
        id: String,
        agent: Option<String>,
        state: AgentState,
        title: Option<String>,
        cwd: Option<PathBuf>,
        #[serde(default)]
        custom_label: Option<String>,
        #[serde(default)]
        resume_command: Option<Vec<String>>,
    },
    TerminalClosed {
        id: String,
        code: Option<i32>,
    },
    ProcessOutput {
        process: String,
        stream: Stream,
        offset: u64,
        bytes: Vec<u8>,
    },
    ProcessExited {
        process: String,
        exit: ProcessExit,
        stdout_len: u64,
        stderr_len: u64,
    },
    RunsChanged {
        running: u32,
        waiting: u32,
    },
    RunInterrupted {
        run_id: String,
    },
    HostStopping {
        reason: String,
        handoff: bool,
    },
    Lagged,
    EngineOutput {
        session: String,
        seq: u64,
        output: String,
    },
    EngineGate {
        session: String,
        ask: u64,
        gate: String,
    },
    EngineGranted {
        session: String,
        grant: String,
    },
    EngineFrame {
        session: String,
        frame: String,
    },
    EngineWake {
        session: String,
        wake: String,
    },
    EngineClosed {
        session: String,
    },
    /// Another device asks for something only the app can answer. The app takes it by its ID.
    AppRequest {
        id: String,
        op: String,
    },
    /// An answer or a stream frame for a computer that asked with `ClientMessage::DeviceFrame`.
    DeviceFrame {
        frame: String,
    },
    /// A Bot's job needs the app: its browser, or a signature (`agent_runs::AppAsk`).
    AppCall {
        id: String,
        ask: String,
    },
    /// Something happened to a run the app started (`agent_runs::AgentNotice`).
    AgentNotice {
        notice: String,
    },
    /// A workflow ran a step, ended or was changed, as JSON.
    Workflows {
        event: String,
    },
    /// Something about Build changed: `{ area, event }`, as JSON.
    Build {
        event: String,
    },
}
