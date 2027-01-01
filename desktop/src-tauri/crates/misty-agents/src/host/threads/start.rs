//! Makes the start of a ticket that was asked for with a request: the agent's real program with the person's own
//! settings, and what its message needs with it. No window has to be open for it.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use super::ticket::{Prepared, Staged, Ticket};
use crate::engine::attached_files::with_attached_files;
use crate::engine::memory_folder;
use crate::host::memory::memory_brief;
use crate::host::remote::remote_control::RemoteControl;
use crate::starts::agent_host::{run_of, MEMORY_FROM};
use crate::starts::run_control::tool_policy::RunFacts;
use crate::starts::run_control::{engine_modes, run_taint, turn_rewind};
use crate::starts::run_prompt::{history_note, instructions, system_text};
use crate::starts::runs::{after_limit, attached, is_fresh, own_servers, word};
use crate::starts::{
    account_profiles, chat_folder, config, engine_by_id, extension_repos, file_grants, kept,
    model_guide, modes, on_page, store, thread_turns, ticket_start,
};
use crate::tools::{Page, ReadSource, RuleValue, TaintState};

/// A chat hardly waits for its memory. Without it, it starts as it is, and its agent can still look with memory_recall.
const MEMORY_WAIT: Duration = Duration::from_millis(500);
/// A start looks up memory, keys and folders. One that takes longer than this never ends.
const START_WAIT: Duration = Duration::from_secs(45);

/// The page that was open when the person sent a message is their own, and what a website says is someone else's.
fn read_on_page(read: &mut TaintState, site: &str) {
    read.read(ReadSource {
        space_id: String::new(),
        name: String::new(),
        page: Page::MyWork,
        place: String::new(),
        private: true,
        share_outside: RuleValue::Ask,
    });
    if !site.is_empty() {
        read.read_outside(site);
    }
}

/// The run's own folder, and those the person lent to its agent.
fn grants_of(folder: &std::path::Path, agent: &str) -> Vec<(PathBuf, bool)> {
    let lent = Some(agent)
        .filter(|agent| !agent.is_empty())
        .and_then(|agent| {
            let connection = kept::store()?.connect().ok()?;
            file_grants::live_on(&connection, agent).ok()
        })
        .unwrap_or_default();
    std::iter::once((folder.to_path_buf(), true))
        .chain(
            lent.into_iter()
                .map(|grant| (grant.root, grant.caps.writes())),
        )
        .collect()
}

impl RemoteControl {
    /// `page` is where the person was when they sent the message. It is private and never saved.
    pub(super) async fn make_start(
        &self,
        ticket: &Ticket,
        page: &Value,
    ) -> Result<Prepared, String> {
        tokio::time::timeout(START_WAIT, self.make(ticket, page))
            .await
            .unwrap_or_else(|_| Err("Starting this agent took too long. Try again.".to_owned()))
    }

    async fn make(&self, ticket: &Ticket, page: &Value) -> Result<Prepared, String> {
        let body = &ticket.setup.request;
        let engine = ticket.engine.as_str();
        let kind = ticket_start::kind_of(engine).ok_or("That engine has no adapter.")?;
        let engine_impl = engine_by_id(engine).ok_or("That engine has no adapter.")?;
        let db = kept::store().ok_or_else(crate::starts::not_ready)?;
        let places = db.clone();
        let (opened, ()) = tokio::join!(
            tokio::task::spawn_blocking(move || crate::starts::places::refresh(&places)),
            modes::learn_once(engine_impl.as_ref()),
        );
        opened.map_err(|error| error.to_string())??;
        let permission = engine_modes::launch_for(engine_impl.as_ref(), body)?.to_owned();
        let mut facts = RunFacts::of_request(&ticket.id, body);
        facts.account.clone_from(&ticket.account);
        let conversation = word(body, "conversation_id").to_owned();
        let folder = PathBuf::from(&ticket.folder);
        if !misty_core::files::fs::is_dir(&folder) {
            return Err("This chat's folder is gone.".into());
        }
        let is_own = facts.parent_run_id.is_empty();
        let fresh = is_fresh(body);

        let typed = body["prompt"].as_str().unwrap_or("");
        let is_command = typed.trim_start().starts_with('/');
        let extensions: Option<Vec<String>> =
            body["enabled_extension_ids"].as_array().map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .collect()
            });

        // What is there now is kept first, so the person can go back to it. They may be going back right now, so what
        // that leaves to go on with is read after it.
        let keep = async {
            let kept = turn_rewind::before_run(&db, &ticket.id, body).await;
            if is_own && !conversation.is_empty() {
                let account = &facts.account;
                thread_turns::begin(&db, &ticket.id, account, &conversation, &folder, kept).await;
            }
            let (db, account, conversation, engine, folder) = (
                db.clone(),
                facts.account.clone(),
                conversation.clone(),
                engine.to_owned(),
                ticket.folder.clone(),
            );
            tokio::task::spawn_blocking(move || {
                if fresh {
                    thread_turns::clear_pending_resume(&db, &conversation);
                    return (None, false);
                }
                let pending = thread_turns::peek_pending_resume(
                    &db,
                    &account,
                    &conversation,
                    &engine,
                    &folder,
                );
                let has_session = pending.is_some()
                    || store::session(&db, &account, &conversation, &engine, &folder).is_some();
                (pending, has_session)
            })
            .await
            .map_err(|error| error.to_string())
        };
        // Memory is looked up by the person's own words, never by what Buddy read on their screen.
        let remember = async {
            let has_session = || {
                let (account, folder) = (&facts.account, &ticket.folder);
                store::session(&db, account, &conversation, engine, folder).is_some()
            };
            if !is_own || facts.is_bot || is_command || (!fresh && has_session()) {
                return None;
            }
            let asked = body["said"].as_str().unwrap_or(typed);
            tokio::time::timeout(
                MEMORY_WAIT,
                memory_brief::fetch(&self.realtime, &facts.conversation_id, asked, None),
            )
            .await
            .ok()?
            .ok()?
        };
        // None of these needs what another one finds, so a start takes as long as the slowest one, not as all of them.
        let (found, memory, mcp_servers) = tokio::join!(
            keep,
            remember,
            own_servers(&db, &facts, engine, extensions.as_deref()),
        );
        let (pending, has_session) = found?;

        let mut read = TaintState::default();
        // Memory goes in front of the first message as marked reference data, never into the instructions, and stays the
        // same for the whole chat. An agent working for another one gets what it needs from that one.
        let starts_with_memory = !has_session && is_own && !facts.is_bot && !is_command;
        let mut first: Vec<String> = Vec::new();
        let mut of_run = body.clone();
        of_run[MEMORY_FROM] = Value::Null;
        if let Some(memory) = memory.filter(|_| starts_with_memory) {
            if memory.from["private"] == true {
                run_taint::note_memory(&db, std::slice::from_ref(&ticket.id));
            }
            of_run[MEMORY_FROM] = memory.from;
            first.push(memory.text);
        }
        // The agent's own notes for the project, which it reads and writes itself. A chat without a project has none,
        // and an agent working for another one leaves them to that one.
        let notes = (is_own && !facts.is_bot)
            .then(|| super::native::notes_of(engine, &folder))
            .flatten();
        if let Some(notes) = notes.as_ref().filter(|_| starts_with_memory) {
            first.push(memory_folder::start(notes));
        }

        let (images, files) = attached(body);
        let mut prompt = with_attached_files(typed.to_owned(), &files);
        // Every message says where the person is now, since they move about between messages.
        if is_own && !is_command {
            if let Some(page) = on_page::read(page) {
                run_taint::note_on_page(&db, std::slice::from_ref(&ticket.id), &page.site);
                read_on_page(&mut read, &page.site);
                prompt = format!("{}\n\n{prompt}", page.text);
            }
        }
        let hub_skills = if facts.is_bot {
            Vec::new()
        } else {
            extension_repos::resolve_enabled_skills(
                &db,
                &facts.account,
                engine,
                extensions.as_deref(),
            )
        };
        if let Some(named) = extension_repos::format_invoked_skills_prompt(&hub_skills, typed) {
            prompt = format!("{named}\n\n{prompt}");
        }
        let skills_key = (!hub_skills.is_empty()).then(|| {
            let ids: Vec<&str> = hub_skills.iter().map(|skill| skill.id.as_str()).collect();
            format!(
                "skills:{}",
                blake3::hash(ids.join("\n").as_bytes()).to_hex()
            )
        });
        let told = instructions(body, !chat_folder::is_scratch(&db, &folder));
        let system = system_text([
            told.clone(),
            model_guide::load_merged_guide_for_folder(&db, &facts.account, Some(&folder)),
            extension_repos::format_skills_system_note(&hub_skills, engine),
        ]);
        let pick = |name: &str| {
            Some(word(&body["engine"], name))
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let key = ["browser", "buddy"]
            .into_iter()
            .filter(|flag| body[*flag].as_bool() == Some(true))
            .map(str::to_owned)
            .chain(skills_key)
            .chain(config::proxy::fingerprint())
            .collect();
        let (resume, rollback_before_turn) = pending
            .map(|pending| (Some(pending.session), pending.rollback_before_turn))
            .unwrap_or_default();
        let launch = ticket_start::Launch {
            kind,
            run_id: ticket.id.clone(),
            account: facts.account.clone(),
            agent: facts.agent_id.clone(),
            thread: ticket.thread.clone(),
            folder: ticket.folder.clone(),
            notes,
            resume,
            rollback_before_turn,
            prompt,
            images: images
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            model: pick("model"),
            effort: pick("effort"),
            profile_id: pick("profile_id")
                .or_else(|| account_profiles::chat_profile(&facts.account, &conversation, engine)),
            permission,
            sandboxed: engine_impl.folder_sandbox(),
            mcp_servers,
            system,
            key,
            caps: serde_json::from_value(body["engine"]["caps"].clone()).unwrap_or_default(),
        };
        let start = ticket_start::start(&launch).await?;
        let grants = grants_of(&folder, &facts.agent_id);
        let history = history_note(&body["history_turns"])
            .map(|earlier| format!("{earlier}\n\n"))
            .unwrap_or_default();
        Ok(Prepared {
            spec: start.spec,
            fingerprint: start.fingerprint,
            text: start.text,
            attachments: start.attachments,
            skills: start.skills,
            grants,
            run: run_of(&facts, &of_run, Some(folder), told.unwrap_or_default()),
            read,
            first: first.join("\n\n"),
            history,
            fresh,
            resume: launch.resume,
            rollback_before_turn: launch.rollback_before_turn,
            after_limit: after_limit(&ticket.started_by, body)
                .and_then(|limit| serde_json::from_value(limit).ok()),
            staged: Staged(start.staged),
        })
    }
}
