use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 4;

pub const AGENT_TERMINAL_PREFIX: &str = "mode-terminal-agent-";
pub fn valid_agent_terminal_id(id: &str) -> bool {
    id.strip_prefix(AGENT_TERMINAL_PREFIX)
        .is_some_and(valid_client_uuid)
}

pub use crate::terminal_catalog::TerminalAgent;

// Only the desktop resolves a configured program. The webview sends the enum.
// Deliberately no shell input, arguments, chat credentials or extra file grants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAgentLaunch {
    pub id: String,
    #[serde(default)]
    pub account: Option<String>,
    pub window: String,
    pub folder: PathBuf,
    pub engine: TerminalAgent,
    pub program: PathBuf,
    pub engine_folders: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSettingsPatch {
    pub sounds: Option<bool>,
    pub notices: Option<bool>,
    pub remote_control: Option<bool>,
    pub agent_finished: Option<bool>,
    pub agent_needs_input: Option<bool>,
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
    },
    TerminalClose {
        id: String,
    },
    TerminalList,
    ShellRun {
        job: String,
        workspace: PathBuf,
        command: String,
        timeout_ms: u64,
        folder: Option<(PathBuf, bool)>,
    },
    ShellForget {
        workspace: PathBuf,
    },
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
    ShellCancel {
        job: String,
    },
    // Always number 28, so a new app can still ask an older host to hand over.
    Handoff {
        import_exe: Option<PathBuf>,
    },
    ProcessForget {
        process: String,
    },
    RunList,
    HostSession(HostSessionRequest),
    McpPort {
        upstream: Option<u16>,
    },
    McpData {
        conn: u64,
        bytes: Vec<u8>,
    },
    McpClose {
        conn: u64,
    },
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
    },
    TerminalAgentOpen(TerminalAgentLaunch),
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
        by: AppSide,
    },
    AppRequestAnswer {
        id: String,
        by: AppSide,
        /// The answer as JSON, or why there is none.
        result: Result<String, Refusal>,
    },
    /// Executes a unified `project::ProjectRequest` against a workspace folder on this host.
    ProjectCall {
        root: PathBuf,
        request_json: String,
    },
    ProjectLspStatus {
        root: PathBuf,
        language: String,
    },
    ProjectLspStart {
        root: PathBuf,
        language: String,
        /// The owner said that code help may run this project's code there.
        allow: bool,
    },
    ProjectLspSend {
        root: PathBuf,
        language: String,
        message: String,
    },
    ProjectLspStop {
        root: PathBuf,
        language: String,
    },
    ProjectLspInstall {
        root: PathBuf,
        language: String,
        allow: bool,
    },
    /// The folders on this host that are open to the owner's other devices.
    ProjectFolders,
    /// The folders the owner linked in Misty on this computer. Only the app says so.
    ProjectFoldersLinked {
        folders: Vec<PathBuf>,
        /// Folders on the owner's SSH servers, as `ssh:<name>:/path`. Without it they stay as they are.
        #[serde(default)]
        ssh: Option<Vec<String>>,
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
    /// The keys the app on this computer signs with, so the host counts what was signed here. The app keeps
    /// them in its own store, which the host can't read.
    RemoteControlOwnKeys {
        device_id: String,
        user_present_jkt: String,
        background_jkt: String,
    },
}

/// Which part of the app does what another device asked. The app's own code says so, never a page, and the host
/// checks it against what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppSide {
    Window,
    Files,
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
            Self::ShellRun { .. } => "shell.run",
            Self::ShellForget { .. } => "shell.forget",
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
            Self::ShellCancel { .. } => "shell.cancel",
            Self::ProcessForget { .. } => "process.forget",
            Self::RunList => "run.list",
            Self::HostSession(_) => "host.session",
            Self::McpPort { .. } => "mcp.port",
            Self::McpData { .. } => "mcp.data",
            Self::McpClose { .. } => "mcp.close",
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
            Self::TerminalSetLabel { .. } => "terminal.set_label",
            Self::TerminalResume { .. } => "terminal.resume",
            Self::TerminalRead { .. } => "terminal.read",
            Self::RemoteControlGet => "remote.get",
            Self::TerminalScratchOpen { .. } => "terminal.scratch.open",
            Self::TerminalAgentOpen(_) => "terminal.agent.open",
            Self::ProvidersProbe { .. } => "providers.probe",
            Self::EnvironmentGet => "environment.get",
            Self::EnvironmentApply { .. } => "environment.apply",
            Self::QueuedTake { .. } => "queued.take",
            Self::QueuedFinish { .. } => "queued.finish",
            Self::AppRequestTake { .. } => "app_request.take",
            Self::AppRequestAnswer { .. } => "app_request.answer",
            Self::ProjectCall { .. } => "project.call",
            Self::ProjectLspStatus { .. } => "project.lsp.status",
            Self::ProjectLspStart { .. } => "project.lsp.start",
            Self::ProjectLspSend { .. } => "project.lsp.send",
            Self::ProjectLspStop { .. } => "project.lsp.stop",
            Self::ProjectLspInstall { .. } => "project.lsp.install",
            Self::ProjectFolders => "project.folders",
            Self::ProjectFoldersLinked { .. } => "project.folders.linked",
            Self::ProjectPart { .. } => "project.part",
            Self::ProjectCallParts { .. } => "project.call",
            Self::ProjectAnswerPart { .. } => "project.answer",
            Self::DeviceFrame { .. } => "device.frame",
        }
    }

    pub fn is_long(&self) -> bool {
        matches!(
            self,
            Self::ProcessSpawn { .. }
                | Self::ShellRun { .. }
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
                | Self::ProjectLspStart { .. }
                | Self::ProjectLspInstall { .. }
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
    Shell(ShellResult),
    Spawned { pid: u32 },
    Processes(Vec<ProcessInfo>),
    Runs(Vec<RunInfo>),
    Session(HostSessionState),
    Proof(String),
    McpPort(u16),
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
    #[serde(default)]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellResult {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub shared_folder: Option<String>,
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
    McpOpen {
        conn: u64,
    },
    McpData {
        conn: u64,
        bytes: Vec<u8>,
    },
    McpClosed {
        conn: u64,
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
    /// Language server event emitted by the host's shared `project::LspManager`.
    ProjectLsp {
        root: String,
        language: String,
        event_json: String,
    },
    /// An answer or a stream frame for a computer that asked with `ClientMessage::DeviceFrame`.
    DeviceFrame {
        frame: String,
    },
}
