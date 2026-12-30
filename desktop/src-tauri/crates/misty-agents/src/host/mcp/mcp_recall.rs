//! What `memory_recall` finds. Misty's server answers first. An ordinary chat also gets what this computer keeps itself:
//! what was said in the chats of its project, and its agent's own notes. It works without a window.

use std::path::{Path, PathBuf};

use crate::tools::CallerKind;
use serde_json::{json, Value};

use super::{str_field, PassFailure};
use crate::host::mcp::mcp_call::blocking;
use crate::host::mcp::mcp_server::{DispatchContext, HostMcpRun, HostMcpServer};

/// How many pieces from this computer stand beside what the server finds.
const HITS: usize = 4;
const NOTES: &str = "your agent's notes on this computer";
const CHATS: &str = "earlier chats on this computer";

/// Where this computer keeps the chats of the person who is signed in.
pub(super) struct Here {
    pub account: String,
    pub database: PathBuf,
}

/// Only a chat the person has themselves looks here. A Bot recalls what its card lets it, through the server, and so do
/// the agents that something else started. Nothing here says which Space it is about, so a chat that may only see some
/// Spaces goes without.
fn looks_here(run: &HostMcpRun) -> bool {
    run.caller == CallerKind::OrdinaryChat
        && run.bot_id.is_empty()
        && run.parent_job_id.is_empty()
        && matches!(run.origin_kind.as_str(), "user" | "wake")
        && run.card.allowed_spaces.is_empty()
}

/// The server said that this run may not have it, so it gets nothing from this computer either.
fn said_no(why: &PassFailure) -> bool {
    why.status == 401 || why.stopped() || why.refused()
}

impl HostMcpServer {
    pub(super) async fn exec_memory_recall(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
    ) -> Result<Value, String> {
        // A teammate reads along in a shared workspace, and its turns aren't chats that are tracked here.
        let here = self
            .control_opt()
            .filter(|control| {
                config.caller == CallerKind::OrdinaryChat
                    && control.agent_runs.get(&config.job_id).is_some()
            })
            .and_then(|control| {
                Some(Here {
                    account: control.account_id(),
                    database: crate::recall::app_database()?,
                })
            });
        self.recall_with(config, ctx, args, here).await
    }

    pub(super) async fn recall_with(
        &self,
        config: &HostMcpRun,
        ctx: &DispatchContext<'_>,
        args: &Value,
        here: Option<Here>,
    ) -> Result<Value, String> {
        let base = self.require_server_base(config)?;
        let query = str_field(args, "query");
        let limit = args["limit"].as_i64().unwrap_or(0);
        let kept = self
            .look_on_server(
                config,
                ctx,
                &format!("{base}/me/memory-recall"),
                json!({ "asked": query, "limit": limit }),
            )
            .await;
        if let Err(why) = &kept {
            if said_no(why) {
                return Err(why.to_string());
            }
        }
        let limit = usize::try_from(limit).map_or(HITS, |limit| match limit {
            0 => HITS,
            limit => limit.min(HITS),
        });
        let found = here
            .filter(|here| looks_here(config) && !here.account.is_empty())
            .zip(config.card.allowed_projects.first())
            .map(|(here, folder)| {
                let chat = crate::recall::Chat {
                    account: &here.account,
                    id: &config.session_id,
                    engine: &config.provider,
                    folder: Path::new(folder),
                };
                blocking(|| crate::recall::search(&here.database, &chat, query, limit))
            });
        self.together(config, kept, found)
    }

    /// The server's answer with what is here beside it. One half that failed doesn't hide the other.
    fn together(
        &self,
        config: &HostMcpRun,
        kept: Result<Value, PassFailure>,
        found: Option<Result<crate::recall::Found, String>>,
    ) -> Result<Value, String> {
        let (hits, mut problems) = match found {
            None => (Vec::new(), Vec::new()),
            Some(Ok(found)) => (found.hits, found.problems),
            Some(Err(why)) => {
                tracing::warn!(%why, "the chats and notes on this computer couldn't be searched");
                let told = "The chats and notes on this computer couldn't be searched.";
                (Vec::new(), vec![told.to_owned()])
            }
        };
        let mut answer = match kept {
            Ok(answer) => answer,
            Err(why) if hits.is_empty() => return Err(why.to_string()),
            Err(why) => {
                problems.push(format!("Misty's own memory couldn't be searched: {why}"));
                json!({ "hits": [] })
            }
        };
        for hit in hits.iter().filter(|hit| hit.outside) {
            let label = if hit.from.starts_with("note") {
                NOTES
            } else {
                CHATS
            };
            self.record_outside_read(&config.run_token, label);
        }
        if let Some(fields) = answer.as_object_mut() {
            if !hits.is_empty() {
                let hits: Vec<Value> = hits
                    .into_iter()
                    .map(|hit| {
                        json!({
                            "from": hit.from,
                            "line": crate::engine::redact::redact_secrets(&hit.text),
                            "needs_look": hit.outside,
                        })
                    })
                    .collect();
                fields.insert("on_this_computer".into(), json!(hits));
            }
            if !problems.is_empty() {
                fields.insert("problems".into(), json!(problems));
            }
        }
        Ok(answer)
    }
}

#[cfg(test)]
#[path = "mcp_recall_tests.rs"]
mod tests;
