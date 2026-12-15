use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 2;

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

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ThreadRef {
    pub space: String,
    pub channel: String,
    pub thread: String,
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
    pub thread: Option<ThreadRef>,
    pub request: Option<String>,
    pub processes: Vec<String>,
    pub exit: Option<ProcessExit>,
    pub resumed: bool,
    pub started_at_ms: u64,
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
        thread: Option<ThreadRef>,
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
    RealtimeConnectionId,
    LeaseHold {
        thread: ThreadRef,
        run_id: String,
    },
    LeaseRelease {
        thread: ThreadRef,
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
    Handoff {
        import_exe: Option<PathBuf>,
    },
    Stop {
        runs: StopRuns,
    },
    EndRuns,
    LeasesKept {
        threads: Vec<String>,
    },
    ShellCancel {
        job: String,
    },
    ProcessForget {
        process: String,
    },
    RunList,
    HostSession(HostSessionRequest),
    RealtimeSend {
        text: String,
    },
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
        thread: Option<ThreadRef>,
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
    RemoteControlTrust {
        device_id: String,
        jkt: String,
    },
    TurnStore {
        thread: ThreadRef,
        turn_id: Option<String>,
        body_json: String,
    },
    PluginList,
    PluginToggle {
        name: String,
        enabled: bool,
    },
    PluginInstall {
        source: String,
        #[serde(default)]
        name: Option<String>,
    },
    PluginUninstall {
        name: String,
    },
    PluginInvoke {
        name: String,
        method: String,
        params_json: String,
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
            Self::RealtimeConnectionId => "realtime.connection_id",
            Self::LeaseHold { .. } => "lease.hold",
            Self::LeaseRelease { .. } => "lease.release",
            Self::Worktree(_) => "worktree",
            Self::GitInfo { .. } => "git.info",
            Self::Notify { .. } => "notify",
            Self::Settings(_) => "settings",
            Self::Handoff { .. } => "handoff",
            Self::Stop { .. } => "stop",
            Self::EndRuns => "runs.end",
            Self::LeasesKept { .. } => "lease.kept",
            Self::ShellCancel { .. } => "shell.cancel",
            Self::ProcessForget { .. } => "process.forget",
            Self::RunList => "run.list",
            Self::HostSession(_) => "host.session",
            Self::RealtimeSend { .. } => "realtime.send",
            Self::TurnStore { .. } => "turn.store",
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
            Self::PluginList => "plugin.list",
            Self::PluginToggle { .. } => "plugin.toggle",
            Self::PluginInstall { .. } => "plugin.install",
            Self::PluginUninstall { .. } => "plugin.uninstall",
            Self::PluginInvoke { .. } => "plugin.invoke",
            Self::TerminalSetLabel { .. } => "terminal.set_label",
            Self::TerminalResume { .. } => "terminal.resume",
            Self::TerminalRead { .. } => "terminal.read",
            Self::RemoteControlGet => "remote.get",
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
                | Self::PluginInstall { .. }
                | Self::PluginInvoke { .. }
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
    pub turns: u32,
    pub leases: u32,
    pub shell_jobs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Welcome(Welcome),
    Pong,
    Info(HostInfo),
    Done,
    Stopping { runs: StopRuns },
    ConnectionId(Option<String>),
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
    Plugins(Vec<PluginInfo>),
    TerminalText { id: String, text: String },
    Json(String),
    RemoteControl(bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub entry: String,
    pub permissions: Vec<String>,
    pub enabled: bool,
    pub path: PathBuf,
    pub source: String,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub hooks: Vec<String>,
    #[serde(default)]
    pub commands: Vec<String>,
    #[serde(default)]
    pub keybindings: Vec<String>,
    #[serde(default)]
    pub running: bool,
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
    pub thread: Option<ThreadRef>,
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
    LeaseLost {
        thread: ThreadRef,
    },
    HostStopping {
        reason: String,
        handoff: bool,
    },
    RealtimeChanged {
        connection_id: Option<String>,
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
    RealtimeMessage {
        text: String,
    },
    Lagged,
    AgentPrompt {
        run_id: String,
        agent: Option<String>,
        thread: ThreadRef,
        text: String,
    },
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
}
