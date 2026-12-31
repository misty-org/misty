//! Makes the start of a ticket whose turn has come: the agent's real program, with the person's own settings and the
//! rights of the run. The host opens the program and adds Misty's own tools.

use std::ffi::OsString;
use std::path::PathBuf;

use misty_agents::engine::harness::{NativeSession, RuntimePolicy, Selection};
use misty_agents::engine::engine::AcpFlavor;
use misty_agents::engine::hosted::HostedSpec;
use misty_agents::engine::items::Attachment;
use misty_agents::engine::modes::MistyMode;
use misty_agents::engine::run_env::run_env;
use misty_agents::engine::turn_runner::Caps;
use misty_agents::engine::{EngineKind, ThreadId};
use serde_json::{json, Value};

use super::{acp_core, claude_core, codex_core, support};

/// The engine a run names, when Misty has an adapter for it.
pub(crate) fn kind_of(engine: &str) -> Option<EngineKind> {
    EngineKind::from_id(engine).filter(|kind| *kind != EngineKind::ACP)
}

pub(super) fn mode_of(launch: &str) -> MistyMode {
    match launch {
        "bypass" => MistyMode::FullAccess,
        "plan" => MistyMode::Plan,
        "auto_judge" => MistyMode::Auto,
        "auto" => MistyMode::AcceptEdits,
        _ => MistyMode::Supervised,
    }
}

/// The folders a run may write in: its own, and those lent to its agent.
pub(crate) fn writable_roots(run_id: &str, folder: Option<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = folder
        .or_else(|| super::runs::folder_of(run_id))
        .into_iter()
        .collect();
    let agent = super::runs::request_of(run_id).and_then(|body| {
        body["agent_id"]
            .as_str()
            .filter(|agent| !agent.is_empty())
            .map(str::to_owned)
    });
    if let (Some(agent), Some(app)) = (agent, super::runs::app()) {
        for grant in crate::agents::file_grants::live_for(&app, &agent).unwrap_or_default() {
            if grant.live() && grant.caps.writes() && !roots.contains(&grant.root) {
                roots.push(grant.root);
            }
        }
    }
    roots
}

pub(crate) struct Launch {
    pub(crate) kind: EngineKind,
    pub(crate) run_id: String,
    pub(crate) account: String,
    pub(crate) thread: String,
    pub(crate) folder: String,
    /// Where the agent keeps its own notes for the project.
    pub(crate) notes: Option<PathBuf>,
    pub(crate) resume: Option<NativeSession>,
    pub(crate) rollback_before_turn: Option<String>,
    pub(crate) prompt: String,
    pub(crate) images: Vec<String>,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) profile_id: Option<String>,
    pub(crate) permission: String,
    pub(crate) sandboxed: bool,
    pub(crate) mcp_servers: Option<Value>,
    pub(crate) system: Option<String>,
    pub(crate) key: Vec<String>,
    pub(crate) caps: Caps,
}

/// What an engine needs to start.
pub(super) struct Prepared {
    pub(super) req: super::SendRequest,
    pub(super) bin: PathBuf,
    pub(super) args: Vec<OsString>,
    pub(super) env: Vec<(OsString, OsString)>,
    pub(super) extra_dirs: Vec<PathBuf>,
    pub(super) attachments: Vec<Attachment>,
    pub(super) config: Value,
    /// Anything else that means a program that is open can't be used again.
    pub(super) identity: Value,
    pub(super) cleanup: Vec<PathBuf>,
}

/// A start, ready for the host.
pub(super) struct Start {
    pub(super) spec: HostedSpec,
    /// What the program was started with. A ticket that needs anything else gets a new one, which goes on with the
    /// agent's session.
    pub(super) fingerprint: String,
    pub(super) text: String,
    pub(super) attachments: Vec<Attachment>,
    pub(super) skills: Vec<(String, String)>,
    /// Files the program reads. They go once it is closed.
    pub(super) staged: Vec<PathBuf>,
}

async fn prepare(launch: &Launch) -> Result<Prepared, String> {
    let engine = launch.kind.id();
    let gemini = launch.kind == EngineKind::Acp(AcpFlavor::Gemini);
    support::state().ok_or_else(super::not_ready)?;
    let model = match launch.model.clone() {
        Some(model) => Some(model),
        None if gemini => None,
        None => super::models::usable::model_for_run(engine).await,
    };
    let folders =
        super::folder_answers::for_launch(&launch.run_id, &launch.folder, launch.notes.as_deref())?;
    let full_access = mode_of(&launch.permission) == MistyMode::FullAccess;
    if let Some(refusal) =
        super::folder_answers::cannot_start(launch.kind, full_access, &launch.folder, &folders)
    {
        return Err(refusal);
    }
    let mut started = super::prepare_launch(
        engine,
        &launch.folder,
        None,
        launch.prompt.clone(),
        Vec::new(),
        Some(launch.images.clone()),
        model,
        launch.effort.clone(),
        Some(launch.permission.clone()),
        folders,
        launch.profile_id.clone(),
        launch.mcp_servers.clone(),
        launch.system.clone(),
    )?;
    if launch.kind == EngineKind::Codex {
        super::codex_provider_env::apply(&mut started.built.command).await;
    }
    let command = started.built.command.as_std();
    let mut prepared = Prepared {
        bin: PathBuf::from(&started.bin),
        args: Vec::new(),
        env: command
            .get_envs()
            .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
            .collect(),
        extra_dirs: started
            .req
            .additional_dirs
            .iter()
            .map(PathBuf::from)
            .collect(),
        attachments: Vec::new(),
        config: Value::Null,
        identity: Value::Null,
        cleanup: std::mem::take(&mut started.built.cleanup_files),
        req: started.req,
    };
    let ready = match launch.kind {
        EngineKind::Claude => claude_core::prepare(&mut prepared, launch),
        EngineKind::Codex => {
            let command = started.built.command.as_std();
            codex_core::prepare(&mut prepared, launch, command);
            Ok(())
        }
        EngineKind::Acp(flavor) => acp_core::prepare(&mut prepared, launch, flavor).await,
    };
    if let Err(error) = ready {
        super::cleanup_staged_files(&prepared.cleanup);
        return Err(error);
    }
    Ok(prepared)
}

/// The MCP servers can carry a token, so only their hash is in here.
fn fingerprint(launch: &Launch, prepared: &Prepared) -> String {
    let servers = prepared.req.mcp_servers.as_ref().map(Value::to_string);
    json!({
        "bin": prepared.bin,
        "folder": launch.folder,
        "permission": launch.permission,
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "profile": launch.profile_id,
        "cliManage": super::cli_manage::fingerprint_fragment(launch.kind.id()),
        "autoPolicy": auto_policy(&launch.account),
        "tier": prepared.req.service_tier,
        "dirs": prepared.req.additional_dirs,
        "closed": prepared.req.closed_folders.iter().map(|(root, access)| {
            json!([root, *access == misty_core::files::Access::Read])
        }).collect::<Vec<_>>(),
        "mcp": servers.map(|servers| blake3::hash(servers.as_bytes()).to_hex().to_string()),
        "identity": prepared.identity,
        "key": launch.key,
        "caps": launch.caps,
    })
    .to_string()
}

pub(super) fn runtime_store() -> Option<misty_core::storage::store::Store> {
    super::runs::app().and_then(|app| {
        tauri::Manager::try_state::<crate::app::runtime::MistyRuntime>(&app)
            .map(|runtime| runtime.environment.store())
    })
}

fn auto_policy(account: &str) -> Value {
    let Some(db) = runtime_store() else {
        return Value::Null;
    };
    let (config, _) =
        crate::agents::run_control::auto_policy::load_config_and_personal(&db, account);
    serde_json::to_value(config).unwrap_or(Value::Null)
}

fn policy_for(launch: &Launch) -> RuntimePolicy {
    let mut mode = mode_of(&launch.permission);
    if launch.kind == EngineKind::Claude && mode == MistyMode::Auto {
        let use_own = runtime_store().is_some_and(|db| {
            crate::agents::run_control::auto_judge::claude_uses_own_classifier(&db, &launch.account)
        });
        if !use_own {
            // Claude asks for everything then, so that Misty's own judge sees each write and command.
            mode = MistyMode::Supervised;
        }
    }
    RuntimePolicy::of(mode, launch.sandboxed)
}

fn spec_of(launch: &Launch, prepared: &Prepared) -> HostedSpec {
    let mut spec = HostedSpec {
        engine: launch.kind,
        thread: ThreadId::from(launch.thread.as_str()),
        folder: PathBuf::from(&launch.folder),
        extra_dirs: prepared.extra_dirs.clone(),
        binary: prepared.bin.clone(),
        env: run_env(&prepared.env, super::resolve::cli_search_path()),
        resume: launch.resume.clone(),
        selection: Selection::new(
            prepared.req.model.clone(),
            prepared.req.effort.clone(),
            None,
        ),
        policy: policy_for(launch),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: prepared
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect(),
        reported_modes: Vec::new(),
        thread_config: Value::Null,
        writable: Vec::new(),
        observe: Vec::new(),
        caps: launch.caps,
        interrupt_timeout_ms: None,
    };
    match launch.kind {
        EngineKind::Claude => claude_core::tune(&mut spec, launch, prepared),
        EngineKind::Codex => codex_core::tune(&mut spec, launch, prepared),
        EngineKind::Acp(_) => acp_core::tune(&mut spec, launch, prepared),
    }
    spec
}

pub(super) async fn start(launch: &Launch) -> Result<Start, String> {
    let prepared = prepare(launch).await?;
    let mut spec = spec_of(launch, &prepared);
    let overridden = super::cli_manage::apply_launch_overrides(
        launch.kind.id(),
        launch.profile_id.as_deref(),
        &mut spec.args,
        &mut spec.env,
    );
    if let Err(error) = overridden {
        super::cleanup_staged_files(&prepared.cleanup);
        return Err(error);
    }
    Ok(Start {
        fingerprint: fingerprint(launch, &prepared),
        spec,
        skills: skills_for(launch.kind, &prepared.req.prompt, &launch.folder),
        text: prepared.req.prompt,
        attachments: prepared.attachments,
        staged: prepared.cleanup,
    })
}

/// The skills a message names, for an engine that has to be told where they are.
pub(super) fn skills_for(kind: EngineKind, text: &str, folder: &str) -> Vec<(String, String)> {
    if kind == EngineKind::Codex {
        codex_core::skills_for(text, folder)
    } else {
        Vec::new()
    }
}
