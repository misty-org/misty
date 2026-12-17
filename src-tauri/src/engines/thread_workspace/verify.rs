//! Resolve the actual Personal membership and private channel on the server.
//! Only IDs cross the network. The destination path stays on this computer.
use super::*;
use reqwest::Method;

pub(super) fn unique<'a>(rows: &'a Value, id: &str) -> Result<&'a Value, String> {
    let mut matches = rows
        .as_array()
        .ok_or(CHANGED)?
        .iter()
        .filter(|row| row["id"] == id);
    let row = matches.next().ok_or(CHANGED)?;
    if matches.next().is_some() {
        return Err(CHANGED.into());
    }
    Ok(row)
}

impl Owner {
    pub(super) fn private(&self, spaces: &Value, conversations: &Value) -> Result<(), String> {
        let space = unique(&spaces["spaces"], &self.space_id)?;
        let channel = unique(&conversations["conversations"], &self.channel_id)?;
        if space["owner_user_id"] != self.account
            || space["is_personal"] != true
            || channel["created_by_user_id"] != self.account
            || channel["space_id"] != self.space_id
            || channel["kind"] != "agent"
            || channel["agent_id"] != self.agent_id
            || channel["audience"] != "single"
            || channel["readable"] != true
            || !channel["archived_at"].is_null()
            || channel["project_member"] == false
            || !channel["agent_unavailable"].is_null()
            || !channel["permissions"]
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p == "messages.write"))
            || !channel["participants"].as_array().is_some_and(|a| {
                a.iter().all(|p| {
                    p["user_id"].is_null() || p["user_id"] == "" || p["user_id"] == self.account
                })
            })
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub(super) fn thread(&self, rows: &Value, prompt: Option<&str>) -> Result<(), String> {
        let thread = unique(&rows["threads"], &self.thread_id)?;
        if thread["space_id"] != self.space_id
            || thread["conversation_id"] != self.channel_id
            || thread["maker_user_id"] != self.account
            || thread["imported"] != false
            || thread["importing"] != false
            || thread["environment_revision"] != 0
            || !thread["members"]
                .as_array()
                .is_some_and(|a| a.iter().all(|id| id == &self.account))
        {
            return Err(CHANGED.into());
        }
        if let Some(prompt) = prompt {
            if thread["lease_user_id"] != self.account
                || thread["run_sender_user_id"] != self.account
                || !app_windows::valid_key(prompt)
                || thread["run_message_id"] != prompt
            {
                return Err(CHANGED.into());
            }
        } else {
            if thread["queued"] != 0
                || !thread["run_message_id"].is_null()
                || !thread["lease_user_id"].is_null()
                || !thread["active_turn_id"].is_null()
                || !thread["run_sender_user_id"].is_null()
            {
                return Err(BUSY.into());
            }
            if thread["last_seq"] != self.last_seq
                || thread["session_version"] != self.session_version
            {
                return Err(CHANGED.into());
            }
        }
        Ok(())
    }

    pub(super) fn matches_launch(&self, body: &Value, label: &str) -> bool {
        body["execution_mode"] == "user"
            && body["trigger"] == "message"
            && body["hosted"] != true
            && body["window_label"] == label
            && body["account"] == self.account
            && body["agent_id"] == self.agent_id
            && body["conversation_id"] == self.thread_id
            && body["profile"] == self.profile
            && body["space_id"] == self.space_id
            && body["engine"]["space"] == self.space_id
            && body["engine"]["channel"] == self.channel_id
            && body["origin_device_id"]
                .as_str()
                .is_some_and(app_windows::valid_key)
            && [
                "worker_worktree",
                "private_attachments",
                "private_worktree",
                "private_scratch",
                "parent_run_id",
                "delegated_from",
                "resumed_from",
                "task_id",
            ]
            .iter()
            .all(|name| body[*name].is_null())
    }
}

impl Context {
    pub(super) async fn verify(
        &self,
        target: Option<&Target>,
        prompt: Option<&str>,
    ) -> Result<(), String> {
        self.check()?;
        let server = crate::server_api::active_for_scope(&self.scope)?;
        self.fetch(&server, target, prompt).await?;
        self.check()
    }

    pub(super) async fn fetch(
        &self,
        server: &crate::server_api::Server,
        target: Option<&Target>,
        prompt: Option<&str>,
    ) -> Result<(), String> {
        let o = &self.owner;
        let base = format!("/spaces/{}", o.space_id);
        let spaces: Value = server
            .json(Method::GET, "/spaces", None)
            .await
            .map_err(|_| CHANGED)?;
        let channels: Value = server
            .json(Method::GET, &format!("{base}/conversations"), None)
            .await
            .map_err(|_| CHANGED)?;
        o.private(&spaces, &channels)?;
        if let Some(Target::Project { project_id, .. }) = target {
            let projects: Value = server
                .json(Method::GET, &format!("{base}/projects"), None)
                .await
                .map_err(|_| CHANGED)?;
            let project = unique(&projects["projects"], project_id)?;
            if project["space_id"] != o.space_id
                || !project["archived_at"].is_null()
                || project["owner_user_id"] != o.account
                || !matches!(project["role"].as_str(), Some("member" | "admin"))
            {
                return Err(GRANT.into());
            }
        }
        let rows: Value = server
            .json(
                Method::GET,
                &format!("{base}/conversations/{}/agent-threads", o.channel_id),
                None,
            )
            .await
            .map_err(|_| CHANGED)?;
        o.thread(&rows, prompt)
    }
}
