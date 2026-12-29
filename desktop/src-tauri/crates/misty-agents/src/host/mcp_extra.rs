//! Extended host-side MCP tool implementations for Phase 2 & Phase 3:
//! - `permissions.read`
//! - `files.{places,edit,move,trash}` (writes strictly confined inside `scratch_dir/repo`)
//! - `projects.{list,search}`
//! - `command.install` (strict package-manager allowlist + exact registry hosts)
//! - `bots.{update_self,propose,conversation_title,checklist}`
//! - `automations.{trash,run_now}`
//! - `browser.*` via `AppAsk::Browser` + `browser.sign_in`
//! - Remaining catalog tools (`spaces`, `library`, `notebook`, `calendar.undo`, `pages.add_to_library`,
//!   `worktree`, `forge`).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::tools::{
    extract_host, BrowserHostAction, CallerKind, ForgeExtraAction, HostExtraServerAction, Page,
    WindowAction, WorktreeHostAction,
};
use misty_core::protocol::agent_runs::{self, AppAsk, BotSite, SignedCard};
use reqwest::Method;
use serde_json::{json, Value};

use crate::host::bot_card::{canonical_card_payload, BotCardSpec};
use crate::host::bot_jobs::RecordedFact;
use crate::host::bot_powers::raises_powers;
use crate::host::code_work::{
    detect_forge_kind, run_locked_command_until, CodeWorkError, LockedCommandRequest,
};
use crate::host::job_copy::WORKTREES;
use crate::host::mcp_call::{change_sent, note_unreachable};

use super::dispatch::{enc, qs, str_field};
use super::requests::{chat_path, get, send};
use super::{
    report_progress, DispatchContext, DispatchOutput, HostMcpRun, HostMcpServer, ImageAttachment,
    InternalApprovalOutcome, OwnerQuestion, Patience, WINDOW_CLOSED_MESSAGE,
};

/// Wait up to 30 minutes for the owner to sign in to a website themselves.
const SIGN_IN_WAIT: Duration = Duration::from_secs(30 * 60);
const APP_CALL_TIMEOUT: Duration = Duration::from_secs(180);

fn now_iso() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    crate::host::cron::iso(ms)
}

/// Validates a package-install argv and returns the EXACT package registry hostnames
/// temporarily allowed inside Misty's locked sandbox for `command.install`.
pub(super) fn install_registry_hosts(argv: &[String]) -> Result<Vec<String>, String> {
    let Some((raw_prog, rest)) = argv.split_first() else {
        return Err("Missing argv array for command.install.".into());
    };
    let prog = Path::new(raw_prog)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(raw_prog)
        .trim()
        .to_ascii_lowercase();
    if matches!(
        prog.as_str(),
        "sh" | "bash" | "zsh" | "fish" | "dash" | "cmd" | "cmd.exe" | "powershell" | "pwsh"
    ) {
        return Err("Shell wrappers are not allowed in command.install; invoke the package manager directly.".into());
    }
    let hosts: &[&str] = match prog.as_str() {
        "npm" | "npx" | "pnpm" | "yarn" | "bun" => &["registry.npmjs.org", "registry.yarnpkg.com"],
        "cargo" => &["crates.io", "static.crates.io", "index.crates.io"],
        "pip" | "pip3" | "uv" | "poetry" => &["pypi.org", "files.pythonhosted.org"],
        "python" | "python3" => {
            let is_pip = rest.windows(2).any(|w| w[0] == "-m" && w[1] == "pip");
            if !is_pip {
                return Err("Python in command.install may only run `-m pip ...`.".into());
            }
            &["pypi.org", "files.pythonhosted.org"]
        }
        "go" => &[
            "proxy.golang.org",
            "sum.golang.org",
            "storage.googleapis.com",
        ],
        "bundle" | "gem" => &["rubygems.org"],
        "composer" => &["repo.packagist.org", "packagist.org"],
        _ => {
            return Err(format!(
                "command.install only supports known package managers (npm, pnpm, yarn, bun, cargo, pip, uv, poetry, go, bundle, gem, composer), not '{prog}'."
            ));
        }
    };
    Ok(hosts.iter().map(|h| (*h).to_owned()).collect())
}

fn cli_cmd(program: &str) -> std::process::Command {
    let mut cmd = crate::host::terminal::noninteractive_process::command(program);
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.env("PATH", misty_core::project::forge::augmented_cli_path());
    cmd.stdin(Stdio::null());
    cmd
}

/// The branch a new worktree gets, and the one it starts from when the call names one.
fn worktree_branches(args: &Value) -> Result<(&str, &str), String> {
    let (branch, base) = (str_field(args, "branch"), str_field(args, "base"));
    if branch.is_empty() || branch.starts_with('-') || branch.chars().any(char::is_whitespace) {
        return Err("Invalid branch name for worktree.create.".into());
    }
    if base.starts_with('-') {
        return Err("A base branch name can't start with a dash.".into());
    }
    Ok((branch, base))
}

fn worktree_folder(branch: &str) -> String {
    branch
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect()
}

impl HostMcpServer {
    pub(super) async fn exec_permissions_read(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let page_raw = str_field(args, "page");
        if page_raw.is_empty() {
            return Ok(self.permissions_overview_for(config, ctx).await);
        }
        let parsed_page = Page::parse(page_raw)
            .ok_or_else(|| format!("Unknown permissions page '{page_raw}'."))?;
        let space_id = if parsed_page.is_space() {
            str_field(args, "spaceId")
        } else {
            // One of the owner's own pages is the same in every Space.
            ""
        };
        if parsed_page.is_space() && space_id.is_empty() {
            return Err(format!(
                "Page '{page_raw}' belongs to a Space and requires spaceId."
            ));
        }

        if let Ok(base) = self.require_server_base(config) {
            let q = qs(&[("page", parsed_page.as_str()), ("space_id", space_id)]);
            match self
                .run_pass_json_ctx(
                    config,
                    ctx,
                    Method::GET,
                    &format!("{base}/me/runs/document{q}"),
                    None,
                )
                .await
            {
                Ok(doc) => {
                    let version = doc["version"].as_str().unwrap_or("");
                    self.record_read_document(&config.run_token, space_id, parsed_page, version);
                    return Ok(doc);
                }
                Err(why) if parsed_page.is_space() => return Err(why),
                Err(_) => {
                    // Personal pages keep working offline from the sealed local owner document.
                }
            }
        } else if parsed_page.is_space() {
            return Err(
                "Misty can't reach the server to read this Space's permissions document right now."
                    .into(),
            );
        }

        // Offline / local-only personal page fallback: serve the sealed local owner document
        // so personal pages never stall in an unbreakable `read_first` loop.
        let (version, rules) =
            if let (Some(control), Some(trust)) = (self.control_opt(), self.trust.as_ref()) {
                let own = control
                    .permission_docs()
                    .own_doc(&control.realtime, trust, parsed_page)
                    .await;
                (own.version, own.rules)
            } else {
                ("local-0".to_owned(), crate::tools::Rules::defaults(parsed_page))
            };
        let rule_str = |v: crate::tools::RuleValue| match v {
            crate::tools::RuleValue::Yes => "yes",
            crate::tools::RuleValue::Ask => "ask",
            crate::tools::RuleValue::No => "no",
        };
        let change: serde_json::Map<String, Value> = rules
            .change
            .iter()
            .map(|(k, v)| (k.clone(), json!(rule_str(*v))))
            .collect();
        let rules_json = json!({
            "read": rule_str(rules.read),
            "change": change,
            "share_outside": rule_str(rules.share_outside),
            "changes_per_hour": rules.changes_per_hour,
            "notes": rules.notes,
        });
        self.record_read_document(&config.run_token, "", parsed_page, &version);
        Ok(json!({
            "page": parsed_page.as_str(),
            "title": parsed_page.title(),
            "version": version,
            "rules": rules_json,
            "source": "local_sealed",
        }))
    }

    /// Answers "where am I?" when `permissions.read` is called with no `page`:
    /// Spaces, this computer, the owner, the pages this run may use, and what will need asking.
    async fn permissions_overview_for(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
    ) -> Value {
        let mut spaces: Vec<Value> = Vec::new();
        if let Ok(base) = self.require_server_base(config) {
            if let Ok(resp) = self
                .run_pass_json_ctx(config, ctx, Method::GET, &format!("{base}/spaces"), None)
                .await
            {
                let items = resp["spaces"]
                    .as_array()
                    .or_else(|| resp.as_array())
                    .cloned()
                    .unwrap_or_default();
                for sp in items {
                    let id = sp["id"].as_str().unwrap_or("").trim();
                    if id.is_empty() {
                        continue;
                    }
                    if !config.card.allowed_spaces.is_empty()
                        && !config
                            .card
                            .allowed_spaces
                            .iter()
                            .any(|allowed| allowed == id)
                    {
                        continue;
                    }
                    spaces.push(json!({
                        "id": id,
                        "name": sp["name"].as_str().unwrap_or(id),
                    }));
                }
            }
        }
        if spaces.is_empty() && !config.card.allowed_spaces.is_empty() {
            spaces = config
                .card
                .allowed_spaces
                .iter()
                .map(|id| json!({ "id": id, "name": id }))
                .collect();
        }

        let hostname = std::env::var("HOSTNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                std::env::var("COMPUTERNAME")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| "this computer".to_owned());
        let device_id = self
            .trust_ref()
            .and_then(|t| {
                let snap = t.snapshot();
                snap["self_device"]["device_id"]
                    .as_str()
                    .or_else(|| snap["self_device"].as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let owner_account = self
            .control_opt()
            .map(|c| c.account_id())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                self.trust_ref()
                    .map(|t| t.account())
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| "owner".to_owned());

        let read_pages = self.read_pages_of(&config.run_token);
        let offered: Vec<&'static crate::tools::ActionSpec> = crate::tools::catalog()
            .iter()
            .filter(|spec| self.run_has_tool(&config.run_token, &spec.full_name()))
            .collect();

        let mut pages = Vec::new();
        for page in Page::ALL {
            let has_page_tool = offered.iter().any(|spec| {
                spec.permission
                    .static_rule()
                    .is_some_and(|(p, _)| p == page)
            });
            if !has_page_tool {
                continue;
            }
            let already_read = read_pages.iter().any(|(_, p)| *p == page);
            pages.push(json!({
                "page": page.as_str(),
                "title": page.title(),
                "scope": if page.is_space() { "space" } else { "owner" },
                "needsSpaceId": page.is_space(),
                "alreadyRead": already_read,
            }));
        }

        let mut always_ask_tools: Vec<String> = offered
            .iter()
            .filter(|spec| spec.fixed_limit == crate::tools::FixedLimit::AlwaysAsk)
            .map(|spec| format!("{}_{}", spec.domain, spec.action))
            .collect();
        always_ask_tools.sort();

        let mut ask_reasons: Vec<String> = Vec::new();
        if !always_ask_tools.is_empty() {
            ask_reasons.push(
                "Sending messages, comments, reactions, or invites to other people, calendar changes, and starting agents always ask the owner first.".to_owned(),
            );
        }
        match config.mode {
            crate::tools::PermissionMode::Ask => {
                ask_reasons.push(
                    "This run is in Ask mode: every write or external action asks the owner first."
                        .to_owned(),
                );
            }
            crate::tools::PermissionMode::ApprovedAhead => {
                ask_reasons.push("This run is in Approved-ahead mode: actions outside pre-approved areas or page documents ask the owner first.".to_owned());
            }
            crate::tools::PermissionMode::Bypass => {
                ask_reasons.push("Page documents marked 'ask', cross-Space transfers, and fixed human-approval limits still ask the owner first.".to_owned());
            }
        }
        if ctx.taint.from_outside {
            ask_reasons.push("This run has read outside content (websites or teammates), so sensitive writes and delegations ask the owner first.".to_owned());
        }
        if ctx.taint.is_private() {
            ask_reasons.push("This run has read private content, so sharing outside the owner's private pages asks first.".to_owned());
        }

        json!({
            "whereAmI": true,
            "owner": {
                "accountId": owner_account,
            },
            "computer": {
                "name": hostname,
                "deviceId": device_id,
            },
            "run": {
                "jobId": config.job_id,
                "botId": config.bot_id,
                "caller": config.caller,
                "mode": config.mode,
            },
            "spaces": spaces,
            "pages": pages,
            "willAsk": {
                "alwaysAskTools": always_ask_tools,
                "summary": ask_reasons,
            },
            "taint": {
                "private": ctx.taint.is_private(),
                "fromOutside": ctx.taint.from_outside,
                "sources": ctx.taint.labels(),
            },
            "cardScope": {
                "allowedSpaces": config.card.allowed_spaces,
                "allowedProjects": config.card.allowed_projects,
                "allowedSites": config.card.allowed_sites,
                "openWebEnabled": config.card.open_web_enabled,
                "hasCommandLine": config.card.has_command_line,
            },
        })
    }

    pub(super) fn exec_files_places(&self, config: &HostMcpRun) -> Result<Value, String> {
        let mut places = Vec::new();
        if let Ok(scratch) = self.job_scratch_dir(config) {
            let repo = scratch.join("repo");
            if repo.is_dir() {
                places.push(json!({
                    "path": repo.to_string_lossy(),
                    "kind": "job_copy",
                    "writable": true,
                }));
            }
            places.push(json!({
                "path": scratch.to_string_lossy(),
                "kind": "scratch",
                "writable": false,
            }));
        }
        let is_chat = config.caller == CallerKind::OrdinaryChat;
        let has_clone = !is_chat && self.run_has_tool(&config.run_token, "command.clone_prepare");
        for proj in &config.card.allowed_projects {
            if Path::new(proj).is_absolute() {
                let mut entry = json!({
                    "path": proj,
                    "kind": if is_chat { "working_folder" } else { "project_read_only" },
                    "writable": is_chat,
                });
                if has_clone {
                    entry["note"] = json!(
                        "Read-only; call command_clone_prepare before editing in this job's own clean copy."
                    );
                } else if is_chat {
                    entry["note"] = json!(
                        "Name a full path to use a place outside it. The person is asked first, in the Misty window."
                    );
                }
                places.push(entry);
            }
        }
        Ok(json!({ "places": places }))
    }

    pub(super) fn exec_files_edit(
        &self,
        config: &HostMcpRun,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        self.files_tool(config, "files.edit", args, owner_approved)
    }

    pub(super) fn exec_files_move(
        &self,
        config: &HostMcpRun,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        self.files_tool(config, "files.move", args, owner_approved)
    }

    pub(super) fn exec_files_trash(
        &self,
        config: &HostMcpRun,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        self.files_tool(config, "files.trash", args, owner_approved)
    }

    pub(super) fn exec_projects_list(&self, config: &HostMcpRun) -> Result<Value, String> {
        let mut seen = BTreeMap::<PathBuf, (String, bool)>::new();
        if let Some(control) = self.control_opt() {
            for folder in control.project_bridge.folders.linked() {
                let name = folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| folder.to_string_lossy().into_owned());
                let on_card = if config.caller == CallerKind::OrdinaryChat {
                    self.resolve_read_path(config, &folder.to_string_lossy())
                        .is_ok()
                } else {
                    config.card.allowed_projects.iter().any(|p| {
                        Path::new(p) == folder
                            || std::fs::canonicalize(p).is_ok_and(|c| c == folder)
                    })
                };
                seen.insert(folder, (name, on_card));
            }
        }
        for proj in &config.card.allowed_projects {
            let path = PathBuf::from(proj);
            if !path.is_absolute() {
                continue;
            }
            let canon = std::fs::canonicalize(&path).unwrap_or(path);
            let name = canon
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| canon.to_string_lossy().into_owned());
            seen.entry(canon).or_insert((name, true));
        }
        let cloned_project = config.active_job.as_ref().and_then(|j| {
            j.lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone_project_id
                .clone()
        });
        let projects: Vec<Value> = seen
            .into_iter()
            .map(|(path, (name, on_card))| {
                let path_str = path.to_string_lossy().into_owned();
                let cloned = cloned_project.as_deref().is_some_and(|cid| cid == path_str);
                json!({
                    "id": path_str,
                    "path": path_str,
                    "name": name,
                    "on_card": on_card,
                    "cloned": cloned,
                })
            })
            .collect();
        Ok(json!({ "projects": projects }))
    }

    pub(super) fn exec_projects_search(
        &self,
        config: &HostMcpRun,
        args: &Value,
        owner_approved: bool,
    ) -> Result<Value, String> {
        let project_id = str_field(args, "projectId");
        let query = str_field(args, "query");
        if project_id.is_empty() || query.is_empty() {
            return Err("Missing projectId or query.".into());
        }
        // If this job already cloned this project, search the Bot's own clean copy.
        let mut search_root: Option<PathBuf> = None;
        if let Some(job) = config.active_job.as_ref() {
            let g = job.lock().unwrap_or_else(|e| e.into_inner());
            let repo = g.scratch_dir.join("repo");
            if repo.is_dir()
                && g.clone_project_id.as_deref().is_some_and(|cid| {
                    cid == project_id
                        || std::fs::canonicalize(cid).ok() == std::fs::canonicalize(project_id).ok()
                })
            {
                search_root = Some(repo);
            }
        }
        let sub_path = str_field(args, "path");
        let root = if let Some(cloned) = search_root {
            cloned
        } else if config.caller == CallerKind::OrdinaryChat {
            match self.resolve_read_path(config, project_id) {
                Ok(own) => own,
                // Any other project is outside the chat, so the person is asked like for every other place.
                Err(_) => {
                    let folder = Path::new(project_id).join(sub_path.trim_matches('/'));
                    let mut asked = json!({ "folder": folder.to_string_lossy(), "query": query });
                    if let Some(limit) = args.get("limit") {
                        asked["limit"] = limit.clone();
                    }
                    let mut found =
                        self.files_tool(config, "files.search_content", &asked, owner_approved)?;
                    found["projectId"] = json!(project_id);
                    return Ok(found);
                }
            }
        } else {
            if !config.card.allowed_projects.iter().any(|p| p == project_id) {
                return Err(format!(
                    "Project '{project_id}' is not on this Bot's signed card."
                ));
            }
            if let Some(control) = self.control_opt() {
                control
                    .project_bridge
                    .folders
                    .open(Path::new(project_id))
                    .map_err(|(_, msg)| msg)?
            } else {
                std::fs::canonicalize(project_id).map_err(|e| e.to_string())?
            }
        };

        let mut opts = misty_core::project::files::ProjectSearchOptions::default();
        if !sub_path.is_empty() {
            let rel = Path::new(sub_path);
            if rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir)) {
                return Err("Search path must be relative to the project without '..'.".into());
            }
            let clean = sub_path.trim_matches('/');
            opts.include = format!("{clean}/**,{clean}");
        }
        let limit = args["limit"]
            .as_u64()
            .map(|n| n.clamp(1, 200) as usize)
            .unwrap_or(50);
        let mut hits =
            misty_core::project::files::search_text(&root, query, opts, misty_core::project::files::Listing::Project)?;
        hits.retain(|hit| !misty_core::files::secrets::closed_to_agents(Path::new(&hit.path)));
        let truncated = hits.len() > limit;
        hits.truncate(limit);
        Ok(json!({
            "projectId": project_id,
            "query": query,
            "hits": hits,
            "truncated": truncated,
        }))
    }

    pub(super) async fn exec_command_install_async(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let argv: Vec<String> = args["argv"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let hosts = install_registry_hosts(&argv)?;
        if !self.job_scratch_dir(config)?.join("repo").is_dir() {
            return Err(self.needs_copy(config));
        }
        let (clone_dir, work_dir) = self.command_place(config, str_field(args, "cwd"))?;
        let baseline = config
            .active_job
            .as_ref()
            .map(|j| {
                j.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .baseline_setup_hashes
                    .clone()
            })
            .unwrap_or_default();

        // It stays on until the command is over.
        let (computer, _used) = self.ready_computer(config).await?.unzip();
        report_progress(format!("Installing packages: {}...", argv.join(" "))).await;
        let req = LockedCommandRequest {
            clone_dir,
            work_dir,
            argv: argv.clone(),
            is_test: false,
            network_hosts: hosts.clone(),
            timeout: Some(Duration::from_secs(300)),
            setup_diff_approved: true,
            baseline_setup_hashes: baseline,
            computer,
        };
        let sent = change_sent(false);
        let stop = super::dispatch::StopOnDrop::default();
        let stopped = std::sync::Arc::clone(&stop.0);
        let mut join =
            tokio::task::spawn_blocking(move || run_locked_command_until(&req, &stopped));
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        ticker.tick().await;
        let outcome = loop {
            tokio::select! {
                res = &mut join => {
                    break res.map_err(|e| format!("Install command task failed: {e}"))?;
                }
                _ = ticker.tick() => {
                    report_progress("Still installing packages...").await;
                }
            }
        };
        if !outcome.as_ref().is_err_and(CodeWorkError::may_have_run) {
            sent.answered();
        }

        match outcome {
            Ok(outcome) => {
                let mut fact = outcome.proof_fact.clone();
                fact.kind = "install".into();
                fact.details = Some(format!("Registries: {}", hosts.join(", ")));
                self.record_fact_public(config, fact);
                Ok(json!({
                    "exit_code": outcome.exit_code,
                    "passed": outcome.passed,
                    "stdout": outcome.stdout,
                    "stderr": outcome.stderr,
                    "allowed_registries": hosts,
                }))
            }
            Err(CodeWorkError::CannotRunHere(why)) => {
                self.record_fact_public(
                    config,
                    RecordedFact {
                        id: String::new(),
                        at: now_iso(),
                        kind: "refused".into(),
                        summary: argv.join(" "),
                        exit_code: None,
                        passed: Some(false),
                        url: None,
                        details: Some(why.clone()),
                        data: None,
                    },
                );
                note_unreachable();
                let mut msg = format!("can't run here: {why}");
                if self.run_has_tool(&config.run_token, "agents.start") {
                    msg.push_str(" Offer to start an ordinary agent with agents_start instead.");
                }
                Err(msg)
            }
            Err(err) => Err(err.to_string()),
        }
    }

    pub(super) async fn exec_bots_update_self(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        if config.caller != CallerKind::Bot || config.bot_id.is_empty() {
            return Err("Only a Bot can update its own name, job, or manner.".into());
        }
        let next_name = str_field(args, "name");
        let next_job = str_field(args, "job");
        let next_manner = str_field(args, "manner");
        if next_name.is_empty() && next_job.is_empty() && next_manner.is_empty() {
            return Err("Provide at least one of name, job, or manner.".into());
        }
        let control = self.control()?;
        let fetched = control
            .realtime
            .get(&format!("/me/bots/{}", enc(&config.bot_id)))
            .await
            .map_err(|e| format!("Could not load current Bot card: {e}"))?;
        let bot = fetched.get("bot").unwrap_or(&fetched);
        let prev_version = bot["card_version"].as_i64().unwrap_or(1).max(1);
        let prev_name = bot["name"].as_str().unwrap_or("").to_owned();
        let mut card_val = bot
            .get("card")
            .filter(|v| v.is_object())
            .cloned()
            .or_else(|| {
                bot.get("card_json").and_then(|v| {
                    v.as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .or_else(|| v.is_object().then(|| v.clone()))
                })
            })
            .ok_or_else(|| "Current Bot card JSON is missing.".to_owned())?;

        let prev_spec: BotCardSpec = serde_json::from_value(card_val.clone())
            .map_err(|e| format!("Could not parse current Bot card spec: {e}"))?;
        let prev_card_json = card_val.clone();

        let prev_job = card_val["job"]
            .as_str()
            .unwrap_or_else(|| bot["instructions"].as_str().unwrap_or(""))
            .to_owned();
        let prev_manner = card_val["manner"].as_str().unwrap_or("").to_owned();

        let mut changed = Vec::new();
        let final_name = if !next_name.is_empty() && next_name != prev_name {
            changed.push(json!({ "field": "name", "from": prev_name, "to": next_name }));
            next_name.to_owned()
        } else {
            prev_name.clone()
        };
        if let Some(obj) = card_val.as_object_mut() {
            if !next_job.is_empty() && next_job != prev_job {
                obj.insert("job".into(), json!(next_job));
                changed.push(json!({ "field": "job", "from": prev_job, "to": next_job }));
            }
            if !next_manner.is_empty() && next_manner != prev_manner {
                obj.insert("manner".into(), json!(next_manner));
                changed.push(json!({ "field": "manner", "from": prev_manner, "to": next_manner }));
            }
        }
        if changed.is_empty() {
            return Ok(json!({
                "unchanged": true,
                "card_version": prev_version,
            }));
        }

        let after_spec: BotCardSpec = serde_json::from_value(card_val.clone())
            .map_err(|e| format!("Could not validate updated Bot card spec: {e}"))?;
        if raises_powers(Some((&prev_spec, &prev_card_json)), &after_spec, &card_val) {
            return Err("Refusing update: a Bot can never increase its own powers.".into());
        }

        let next_version = prev_version + 1;
        let payload_bytes = canonical_card_payload(&config.bot_id, next_version, &card_val);
        let payload_str = String::from_utf8(payload_bytes)
            .map_err(|e| format!("Invalid card payload UTF-8: {e}"))?;

        let ask = AppAsk::SignCard {
            account: control.account_id(),
            payload: payload_str,
            version: next_version,
        };
        let signed_raw = control
            .app_calls()
            .ask(&control.clients, &ask, Duration::from_secs(30))
            .await?;
        let signed: SignedCard = agent_runs::read(&signed_raw)
            .map_err(|e| format!("Could not decode signed card reply: {e}"))?;
        if signed.signature.trim().is_empty() || signed.device_id.trim().is_empty() {
            return Err("App returned an incomplete card signature.".into());
        }

        let final_instructions = card_val["job"]
            .as_str()
            .unwrap_or_else(|| bot["instructions"].as_str().unwrap_or(""))
            .to_owned();
        let put_body = json!({
            "id": config.bot_id,
            "default_device_id": bot["default_device_id"].as_str().unwrap_or(""),
            "usual_space_id": bot["usual_space_id"].as_str().unwrap_or(""),
            "name": final_name,
            "avatar": bot["avatar"].as_str().unwrap_or(""),
            "thread_id": bot["thread_id"].as_str().unwrap_or(""),
            "provider": bot["provider"].as_str().unwrap_or(&config.provider),
            "model": bot["model"].as_str().unwrap_or(""),
            "instructions": final_instructions,
            "permission_mode": bot["permission_mode"].as_str().unwrap_or("ask"),
            "daily_minutes_limit": bot["daily_minutes_limit"].as_i64().unwrap_or(config.daily_minutes_limit),
            "daily_usd_limit_cents": bot["daily_usd_limit_cents"].as_i64().unwrap_or(config.daily_usd_limit_cents),
            "card_version": next_version,
            "card_json": card_val,
            "card_signature": signed.signature,
            "signed_by_device_id": signed.device_id,
            "expected_revision": bot["revision"].as_i64().unwrap_or(0),
        });
        let updated = control
            .realtime
            .put("/me/bots", put_body)
            .await
            .map_err(|e| format!("Could not save updated Bot card: {e}"))?;

        self.record_fact_public(
            config,
            RecordedFact {
                id: String::new(),
                at: now_iso(),
                kind: "bot_changed".into(),
                summary: format!("Updated Bot profile to card v{next_version}"),
                exit_code: None,
                passed: Some(true),
                url: None,
                details: None,
                data: Some(json!({
                    "bot_id": config.bot_id,
                    "changed": changed,
                    "card_version": next_version,
                    "previous_card_version": prev_version,
                })),
            },
        );
        Ok(json!({
            "ok": true,
            "bot_id": config.bot_id,
            "card_version": next_version,
            "previous_card_version": prev_version,
            "bot": updated,
        }))
    }

    pub(super) fn exec_bots_propose(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let name = str_field(args, "name");
        let job = str_field(args, "job");
        let why = str_field(args, "why");
        if name.is_empty() || job.is_empty() || why.is_empty() {
            return Err("name, job, and why are all required for bots.propose.".into());
        }
        self.record_fact_public(
            config,
            RecordedFact {
                id: String::new(),
                at: now_iso(),
                kind: "bot_proposal".into(),
                summary: format!("Proposed new Bot \"{name}\""),
                exit_code: None,
                passed: Some(true),
                url: None,
                details: Some(why.to_owned()),
                data: Some(json!({
                    "name": name,
                    "job": job,
                    "why": why,
                })),
            },
        );
        Ok(json!({
            "proposed": true,
            "name": name,
            "job": job,
            "why": why,
        }))
    }

    pub(super) async fn exec_bots_conversation_title(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let title = str_field(args, "title");
        if title.is_empty() {
            return Err("Conversation title cannot be empty.".into());
        }
        let clipped: String = title.chars().take(80).collect();
        let conv_id = if !config.session_id.trim().is_empty() {
            config.session_id.clone()
        } else if let Some(job) = config.active_job.as_ref() {
            job.lock()
                .unwrap_or_else(|e| e.into_inner())
                .session_id
                .clone()
        } else {
            return Err("No active Bot conversation id is bound to this run.".into());
        };
        let control = self.control()?;
        control
            .realtime
            .patch(
                &format!("/me/bot-conversations/{}", enc(&conv_id)),
                json!({ "title": clipped }),
            )
            .await
            .map_err(|e| format!("Could not rename conversation: {e}"))
    }

    /// Keeps the checklist of the job. An item is done only when facts of this job prove it.
    pub(super) async fn exec_bots_checklist(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let items = args["items"].as_array().ok_or("Missing items.")?;
        let job = config
            .active_job
            .as_ref()
            .ok_or("Only a job of a Bot has a checklist.")?;
        let (answer, done_when) = {
            let mut job = job.lock().unwrap_or_else(|e| e.into_inner());
            (job.update_checklist(items)?, json!(job.done_when))
        };
        // The owner's screens follow along. The list itself is kept here, so nothing is lost when this fails.
        let path = format!(
            "/me/bots/{}/jobs/{}/progress",
            enc(&config.bot_id),
            enc(&config.job_id)
        );
        let told = self
            .control()?
            .realtime
            .patch(&path, json!({ "done_when_json": done_when }))
            .await;
        if let Err(error) = told {
            tracing::warn!(job_id = %config.job_id, %error, "a job's checklist didn't reach the server");
        }
        Ok(answer)
    }

    pub(super) async fn exec_browser_sign_in(
        &self,
        config: &HostMcpRun,
        args: &Value,
    ) -> Result<Value, String> {
        let url = str_field(args, "url");
        let why = str_field(args, "why");
        if url.is_empty() {
            return Err("Missing url for browser.sign_in.".into());
        }
        let host = extract_host(url);
        let label = if host.is_empty() { url } else { host.as_str() };
        let origin = url::Url::parse(url)
            .map(|parsed| parsed.origin().ascii_serialization())
            .unwrap_or_default();
        let call_id = crate::host::remote_control::random_id("qsign_");
        let wait = self.approval_wait_or_sign_in(SIGN_IN_WAIT);
        let outcome = self
            .ask_owner_internal(
                config,
                &call_id,
                &OwnerQuestion {
                    kind: "sign_in".into(),
                    action: "browser.sign_in".into(),
                    summary: format!("Sign in to {label} yourself so the Bot can continue"),
                    details: json!({
                        "url": url,
                        "host": label,
                        "origin": origin,
                        "site": label,
                        "why": why,
                    }),
                    audience: "owner".into(),
                    taint_sources: Vec::new(),
                    page: String::new(),
                    rule: String::new(),
                    space_id: String::new(),
                    place: String::new(),
                },
                Patience { wait, later: None },
            )
            .await;

        match outcome {
            InternalApprovalOutcome::AllowedOnce(_)
            | InternalApprovalOutcome::AllowedRun(_)
            | InternalApprovalOutcome::AllowedAlways(_) => {
                self.record_fact_public(
                    config,
                    RecordedFact {
                        id: String::new(),
                        at: now_iso(),
                        kind: "sign_in".into(),
                        summary: format!("Owner signed in to {label}"),
                        exit_code: None,
                        passed: Some(true),
                        url: Some(url.to_owned()),
                        details: None,
                        data: None,
                    },
                );
                Ok(json!({
                    "signed_in": true,
                    "url": url,
                    "host": label,
                }))
            }
            InternalApprovalOutcome::Refused(reason) => {
                self.record_fact_public(
                    config,
                    RecordedFact {
                        id: String::new(),
                        at: now_iso(),
                        kind: "sign_in".into(),
                        summary: format!("Owner declined sign-in to {label}"),
                        exit_code: None,
                        passed: Some(false),
                        url: Some(url.to_owned()),
                        details: Some(reason.clone()),
                        data: None,
                    },
                );
                Err(format!("Owner declined sign-in to {label} ({reason})."))
            }
            InternalApprovalOutcome::TimedOut { .. } => {
                note_unreachable();
                self.record_fact_public(
                    config,
                    RecordedFact {
                        id: String::new(),
                        at: now_iso(),
                        kind: "sign_in".into(),
                        summary: format!("Timed out waiting for sign-in to {label}"),
                        exit_code: None,
                        passed: Some(false),
                        url: Some(url.to_owned()),
                        details: None,
                        data: None,
                    },
                );
                Err(format!("Timed out waiting for owner sign-in to {label}."))
            }
            InternalApprovalOutcome::Unavailable(why) => {
                note_unreachable();
                Err(format!(
                    "The owner can't be asked to sign in to {label} right now ({why})."
                ))
            }
            InternalApprovalOutcome::Cancelled => {
                self.record_fact_public(
                    config,
                    RecordedFact {
                        id: String::new(),
                        at: now_iso(),
                        kind: "sign_in".into(),
                        summary: format!("Sign-in to {label} was cancelled"),
                        exit_code: None,
                        passed: Some(false),
                        url: Some(url.to_owned()),
                        details: None,
                        data: None,
                    },
                );
                Err(format!("Sign-in to {label} was cancelled."))
            }
        }
    }

    /// Runs a `browser.*` action in Misty's own browser. A Bot's pages open in a hidden Misty when none is open.
    pub(super) async fn exec_browser_via_app(
        &self,
        config: &HostMcpRun,
        action: BrowserHostAction,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        if action == BrowserHostAction::SignIn {
            return self
                .exec_browser_sign_in(config, args)
                .await
                .map(DispatchOutput::json);
        }
        let action_str = action.as_action_str();
        if config.caller == CallerKind::OrdinaryChat
            && self
                .control_opt()
                .is_none_or(|control| control.clients.apps() == 0)
        {
            note_unreachable();
            return Err(WINDOW_CLOSED_MESSAGE.to_owned());
        }
        report_progress(format!("Running browser.{action_str}...")).await;
        let mut parsed_output: Option<DispatchOutput> = None;

        if let Some(control) = self.control_opt() {
            let is_chat = config.caller == CallerKind::OrdinaryChat;
            let folder = if is_chat {
                config
                    .card
                    .allowed_projects
                    .first()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| control.host_dir().join("chats"))
            } else {
                self.job_scratch_dir(config)
                    .unwrap_or_else(|_| control.host_dir().join("bots"))
            };
            // Ordinary chats ALWAYS stay on temporary in-memory Open Web profiles and NEVER
            // touch any Bot's saved sign-in profile (`AGENTS.md` / `SECURITY.md`).
            let (effective_bot_id, sites, open_web) = if is_chat {
                (format!("chat_{}", config.job_id), Vec::new(), true)
            } else {
                let sites: Vec<BotSite> = config
                    .card
                    .allowed_sites
                    .iter()
                    .map(|origin| {
                        let host = extract_host(origin);
                        let click_allowed = config
                            .card
                            .click_allowed_sites
                            .iter()
                            .any(|c| extract_host(c) == host && !host.is_empty());
                        BotSite {
                            origin: origin.clone(),
                            click_allowed,
                        }
                    })
                    .collect();
                (config.bot_id.clone(), sites, config.card.open_web_enabled)
            };
            let ask = AppAsk::Browser {
                account: control.account_id(),
                bot_id: effective_bot_id,
                chat: if is_chat {
                    config.session_id.clone()
                } else {
                    String::new()
                },
                job_id: config.job_id.clone(),
                action: action_str.to_owned(),
                arguments: args.clone(),
                sites,
                open_web,
                folder,
            };

            #[cfg(target_os = "macos")]
            if !is_chat
                && control.clients.apps() == 0
                && super::dispatch::try_spawn_hidden_bot_browser()
            {
                for _ in 0..25 {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    if control.clients.apps() > 0 {
                        break;
                    }
                }
            }

            let structured = control
                .app_calls()
                .ask_structured(&control.clients, &ask, APP_CALL_TIMEOUT)
                .await
                .map_err(|why| {
                    format!(
                        "Misty's Bot browser is unavailable right now ({why}). Open Misty on this computer so the sandboxed CEF browser can run."
                    )
                })?;
            let images = structured
                .images
                .into_iter()
                .map(|img| ImageAttachment {
                    data_base64: img.data_base64,
                    mime_type: img.mime_type,
                })
                .collect();
            parsed_output = Some(DispatchOutput::with_images(structured.data, images));
        }

        let mut output = parsed_output.ok_or_else(|| {
            note_unreachable();
            "Misty's Bot browser is not connected yet. Open Misty on this computer so the sandboxed CEF browser can run."
                .to_owned()
        })?;
        let value = &mut output.data;

        // Track tab URLs for `GateInput.tab_url` (used by `browser.click`) and outside-web taint!
        match action {
            BrowserHostAction::Close => {
                let tid = str_field(args, "tabId");
                if !tid.is_empty() {
                    self.remove_tab_url(&config.run_token, tid);
                }
            }
            BrowserHostAction::Open
            | BrowserHostAction::Read
            | BrowserHostAction::Snapshot
            | BrowserHostAction::Find
            | BrowserHostAction::Scroll
            | BrowserHostAction::Visual
            | BrowserHostAction::Wait
            | BrowserHostAction::Pdf
            | BrowserHostAction::Search
            | BrowserHostAction::Click => {
                let tid = value["tabId"]
                    .as_str()
                    .or_else(|| args["tabId"].as_str())
                    .unwrap_or("")
                    .trim();
                let url = value["url"]
                    .as_str()
                    .or_else(|| args["url"].as_str())
                    .unwrap_or("")
                    .trim();
                if !tid.is_empty() && !url.is_empty() {
                    self.set_tab_url(&config.run_token, tid, url);
                }
                let label = if action == BrowserHostAction::Search {
                    "web search".to_owned()
                } else {
                    let host = extract_host(url);
                    if host.is_empty() {
                        "website".to_owned()
                    } else {
                        host
                    }
                };
                self.record_outside_read(&config.run_token, &label);
            }
            BrowserHostAction::DownloadsList | BrowserHostAction::SignIn => {}
        }

        if matches!(action, BrowserHostAction::Open | BrowserHostAction::Search) {
            let url = value["url"]
                .as_str()
                .or_else(|| args["url"].as_str())
                .map(str::to_owned);
            let summary = if action == BrowserHostAction::Search {
                format!("browser.search: {}", str_field(args, "query"))
            } else {
                format!(
                    "browser.open: {}",
                    url.as_deref().unwrap_or_else(|| str_field(args, "url"))
                )
            };
            self.record_fact_public(
                config,
                RecordedFact {
                    id: String::new(),
                    at: now_iso(),
                    kind: if action == BrowserHostAction::Search {
                        "search".into()
                    } else {
                        "page_open".into()
                    },
                    summary,
                    exit_code: None,
                    passed: Some(true),
                    url,
                    details: None,
                    data: None,
                },
            );
        }

        if value["needsSignIn"].as_bool() == Some(true)
            && self.run_has_tool(&config.run_token, "browser.sign_in")
        {
            if let Some(obj) = value.as_object_mut() {
                obj.insert(
                    "next".into(),
                    json!("This page requires sign-in. Call browser_sign_in with the URL and why; never ask the owner for a password in chat."),
                );
            }
        }
        Ok(output)
    }

    /// The extra server tools that take more than one request.
    pub(super) async fn dispatch_extra_server_action(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        action: HostExtraServerAction,
        args: &Value,
    ) -> Result<Value, String> {
        match action {
            HostExtraServerAction::SpacesMarkRead => self.exec_mark_read(config, ctx, args).await,
            HostExtraServerAction::LibrarySave => self.exec_library_save(config, ctx, args).await,
            HostExtraServerAction::NotebookCreate => {
                self.exec_notebook_create(config, ctx, args).await
            }
            HostExtraServerAction::NotebookRead => self.exec_notebook_read(config, ctx, args).await,
            HostExtraServerAction::NotebookWrite => {
                self.exec_notebook_write(config, ctx, args).await
            }
            HostExtraServerAction::NotebookMove => self.exec_notebook_move(config, ctx, args).await,
            other => Err(format!("{other:?} has no request of its own.")),
        }
    }

    /// Marks a chat as read up to a message, or up to its newest one.
    async fn exec_mark_read(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        let chat = chat_path(args);
        let seq = match args["seq"].as_i64() {
            Some(seq) => seq,
            None => {
                let newest = get(format!("{chat}/messages?limit=1"));
                let newest = self.send_ask(config, ctx, newest).await?;
                let messages = newest["messages"].as_array().cloned().unwrap_or_default();
                let newest = messages
                    .iter()
                    .filter_map(|message| message["seq"].as_i64());
                match newest.max() {
                    Some(seq) => seq,
                    None => return Ok(json!({ "ok": true, "note": "There is nothing to read." })),
                }
            }
        };
        let read = send(Method::POST, format!("{chat}/read"), json!({ "seq": seq }));
        self.send_ask(config, ctx, read).await?;
        Ok(json!({ "ok": true, "seq": seq }))
    }

    /// A Bot's worktrees are in its own copy of the project, where its commands and file tools reach them, and Git makes
    /// them inside the lock its commands run in.
    fn exec_job_worktree(
        &self,
        config: &HostMcpRun,
        action: WorktreeHostAction,
        args: &Value,
    ) -> Result<Value, String> {
        let repo = self.job_scratch_dir(config)?.join("repo");
        if !repo.is_dir() {
            return Err(self.needs_copy(config));
        }
        let copy = crate::host::job_copy::JobCopy::of(&repo);
        let git = |args: &[&str]| {
            let said = copy.theirs(args).map_err(|e| e.to_string())?;
            if said.ok {
                Ok(said.stdout.trim().to_owned())
            } else {
                Err(said.stderr.trim().to_owned())
            }
        };
        let within = || {
            let (_, folder) = self.command_place(config, str_field(args, "path"))?;
            Ok::<_, String>(folder.unwrap_or_else(|| repo.clone()))
        };
        match action {
            WorktreeHostAction::List => {
                Ok(json!({ "worktrees": git(&["worktree", "list", "--porcelain"])? }))
            }
            WorktreeHostAction::Status => {
                let path = within()?;
                let path = path.to_string_lossy();
                let status = git(&["-C", &path, "status", "--porcelain", "--branch"])?;
                Ok(json!({ "path": path, "status": status }))
            }
            WorktreeHostAction::Create => {
                let (branch, base) = worktree_branches(args)?;
                let folder = format!("{WORKTREES}/{}", worktree_folder(branch));
                let mut words = vec!["worktree", "add", "-b", branch, &folder];
                if !base.is_empty() {
                    words.push(base);
                }
                git(&words)?;
                Ok(json!({
                    "path": repo.join(&folder).to_string_lossy(),
                    "branch": branch,
                    "note": "What you do there isn't part of this job's change until you merge it into the copy itself.",
                }))
            }
            WorktreeHostAction::Settle => {
                Err("worktree_settle is for chats that work in the owner's own folder.".into())
            }
            WorktreeHostAction::Remove => {
                if args["force"].as_bool().unwrap_or(false) {
                    return Err("Force-removing a worktree is prohibited for Bots.".into());
                }
                let path = within()?;
                if path == repo {
                    return Err("Say which worktree to remove with path.".into());
                }
                let path = path.to_string_lossy();
                git(&["worktree", "remove", &path])?;
                Ok(json!({ "removed": path }))
            }
        }
    }

    pub(super) fn exec_worktree_action(
        &self,
        config: &HostMcpRun,
        action: WorktreeHostAction,
        args: &Value,
    ) -> Result<Value, String> {
        if config.caller != CallerKind::OrdinaryChat {
            return self.exec_job_worktree(config, action, args);
        }
        match action {
            WorktreeHostAction::List => {
                let repo = self.resolve_forge_repo_dir(config, args)?;
                let out = cli_cmd("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(["worktree", "list", "--porcelain"])
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
                }
                Ok(json!({
                    "worktrees": String::from_utf8_lossy(&out.stdout).trim(),
                }))
            }
            WorktreeHostAction::Status => {
                let path = self.resolve_read_path(config, str_field(args, "path"))?;
                let out = cli_cmd("git")
                    .arg("-C")
                    .arg(&path)
                    .args(["status", "--porcelain", "--branch"])
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
                }
                Ok(json!({
                    "path": path.to_string_lossy(),
                    "status": String::from_utf8_lossy(&out.stdout).trim(),
                }))
            }
            WorktreeHostAction::Create => {
                let repo = self.resolve_forge_repo_dir(config, args)?;
                let (branch, base) = worktree_branches(args)?;
                let slug = worktree_folder(branch);
                let raw_path = str_field(args, "path");
                let dest = if raw_path.is_empty() {
                    self.resolve_write_path(
                        config,
                        &repo.join(WORKTREES).join(slug).to_string_lossy(),
                    )?
                } else {
                    self.resolve_write_path(config, raw_path)?
                };
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut cmd = cli_cmd("git");
                cmd.arg("-C")
                    .arg(&repo)
                    .args(["worktree", "add", "-b", branch])
                    .arg(&dest);
                if !base.is_empty() {
                    cmd.arg(base);
                }
                let out = cmd.output().map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
                }
                let hooks = misty_core::project::repo_scripts::apply_worktree_create_hooks(&repo, &dest).ok();
                Ok(json!({
                    "path": dest.to_string_lossy(),
                    "branch": branch,
                    "hooks": hooks,
                }))
            }
            WorktreeHostAction::Settle => {
                let repo = self.resolve_forge_repo_dir(config, args)?;
                let target = self.resolve_write_path(config, str_field(args, "path"))?;
                let hooks = misty_core::project::repo_scripts::apply_worktree_settle_hooks(&repo, &target)?;
                Ok(json!({
                    "ok": true,
                    "path": target.to_string_lossy(),
                    "hooks": hooks,
                }))
            }
            WorktreeHostAction::Remove => {
                let force = args["force"].as_bool().unwrap_or(false);
                let target = self.resolve_write_path(config, str_field(args, "path"))?;
                let repo = self.resolve_forge_repo_dir(config, args)?;
                let mut cmd = cli_cmd("git");
                cmd.arg("-C").arg(&repo).args(["worktree", "remove"]);
                if force {
                    cmd.arg("--force");
                }
                cmd.arg(&target);
                let out = cmd.output().map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
                }
                Ok(json!({ "removed": target.to_string_lossy() }))
            }
        }
    }

    pub(super) fn exec_forge_extra(
        &self,
        config: &HostMcpRun,
        action: ForgeExtraAction,
        args: &Value,
    ) -> Result<Value, String> {
        let repo = self.resolve_forge_repo_dir(config, args)?;
        let forge = detect_forge_kind(&crate::host::job_copy::pushed_to(&repo).unwrap_or_default());
        let is_gitlab = forge == "gitlab";
        let program = if is_gitlab { "glab" } else { "gh" };
        let is_bot = config.caller != CallerKind::OrdinaryChat;
        let argv = crate::host::forge_cli::words(is_gitlab, action, args, is_bot)?;
        let out = cli_cmd(program)
            .args(&argv)
            .current_dir(&repo)
            .output()
            .map_err(|e| format!("Could not run `{program}`: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if !out.status.success() {
            return Err(format!(
                "`{program}` failed: {}",
                if stderr.is_empty() { stdout } else { stderr }
            ));
        }
        Ok(serde_json::from_str::<Value>(&stdout)
            .unwrap_or_else(|_| json!({ "forge": forge, "output": stdout })))
    }

    /// Bridges a window-owned action (`app.*`, `theme.*`, `preview.*`) to the open Misty desktop
    /// window via `AppCalls` (`AppAsk::WindowTool`). Returns `WINDOW_CLOSED_MESSAGE` whenever
    /// Misty isn't open on this computer, and never returns an empty result.
    pub(super) async fn exec_window_tool(
        &self,
        config: &HostMcpRun,
        action: WindowAction,
        args: &Value,
    ) -> Result<DispatchOutput, String> {
        let (domain, action_str) = match action {
            WindowAction::AppUiState => ("app", "ui_state"),
            WindowAction::AppNavigate => ("app", "navigate"),
            WindowAction::AppSettingsGet => ("app", "settings_get"),
            WindowAction::AppSettingsUpdate => ("app", "settings_update"),
            WindowAction::AppNotify => ("app", "notify"),
            WindowAction::ThemeGet => ("theme", "get"),
            WindowAction::ThemeSet => ("theme", "set"),
            WindowAction::PreviewList => ("preview", "list"),
            WindowAction::PreviewOpen => ("preview", "open"),
            WindowAction::BuildListFolders => ("build", "list_folders"),
            WindowAction::BuildAddFolder => ("build", "add_folder"),
            WindowAction::BuildListThreads => ("build", "list_threads"),
            WindowAction::BuildCreateThread => ("build", "create_thread"),
            WindowAction::BuildOpenThread => ("build", "open_thread"),
        };

        let Some(control) = self
            .control_opt()
            .filter(|control| control.clients.apps() > 0)
        else {
            note_unreachable();
            return Err(WINDOW_CLOSED_MESSAGE.to_owned());
        };

        let account = {
            let a = control.account_id();
            if a.trim().is_empty() {
                self.trust_ref().map(|t| t.account()).unwrap_or_default()
            } else {
                a
            }
        };
        let ask = AppAsk::WindowTool {
            account,
            run_id: config.job_id.clone(),
            domain: domain.to_owned(),
            action: action_str.to_owned(),
            arguments: args.clone(),
        };
        let structured = control
            .app_calls
            .ask_structured(&control.clients, &ask, APP_CALL_TIMEOUT)
            .await?;
        let images = structured
            .images
            .into_iter()
            .map(|img| ImageAttachment {
                data_base64: img.data_base64,
                mime_type: img.mime_type,
            })
            .collect();
        let data = match structured.data {
            Value::Null => json!({ "ok": true, "action": format!("{domain}.{action_str}") }),
            Value::Object(ref map) if map.is_empty() => {
                json!({ "ok": true, "action": format!("{domain}.{action_str}") })
            }
            other => other,
        };
        Ok(DispatchOutput::with_images(data, images))
    }
}
