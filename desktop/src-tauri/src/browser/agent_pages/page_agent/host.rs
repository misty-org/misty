use super::*;
use crate::browser::agent_pages::action_confirm as confirm;
use crate::browser::agent_pages::page::{dialogs_held, input};
use misty_page_runtime::{Approval, PageHost};

pub(crate) const CURSOR_GLIDE_MS: u64 = 320;

pub(super) struct TabHost<'a> {
    pub app: &'a AppHandle,
    pub state: &'a BrowserSessionState,
    pub view: &'a AgentPage,
    pub request: &'a BrowserAgentExecuteRequest,
}

fn cursor_script(prepared: &Value) -> Option<String> {
    let (x, y) = (
        prepared["point"]["x"].as_f64()?,
        prepared["point"]["y"].as_f64()?,
    );
    Some(format!(
        "{}\nwindow[Symbol.for('misty.browser.agent.cursor')]?.move({:.4}*innerWidth,{:.4}*innerHeight,{{hold:true}});",
        misty_page_runtime::browser::AGENT_CURSOR,
        x,
        y
    ))
}

impl PageHost for TabHost<'_> {
    async fn call(
        &self,
        frame: Option<u64>,
        operation: &str,
        args: Value,
        semantic: bool,
    ) -> Result<Value, String> {
        let mut held = dialogs_held().subscribe();
        if self.held_dialog().await.is_some() {
            return Err(misty_page_runtime::DIALOG_HELD.to_owned());
        }
        let call = call_at(self.view, frame, operation, args, semantic);
        tokio::pin!(call);
        loop {
            tokio::select! {
                done = &mut call => return done,
                event = held.recv() => {
                    if matches!(event, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                        return call.await;
                    }
                    if self.held_dialog().await.is_some() {
                        return Err(misty_page_runtime::DIALOG_HELD.to_owned());
                    }
                }
            }
        }
    }

    fn holds_dialogs(&self) -> bool {
        true
    }

    async fn held_dialog(&self) -> Option<Value> {
        self.view.held_dialog().await
    }

    async fn answer_dialog(&self, accept: bool, text: Option<String>) -> Option<Value> {
        self.view.answer_dialog(accept, text).await
    }

    async fn native(&self, input: Value, prepared: &Value) -> Result<Option<Value>, String> {
        let (id, _) = resolve_agent_page(self.app, self.state, self.request)?;
        let generation = self
            .state
            .sessions
            .lock()
            .map_err(|_| "Browser state is unavailable.")?
            .get(&id)
            .map(|session| session.snapshot_generation)
            .ok_or("Browser tab is not running.")?;
        let origin = crate::browser::browser_page_origin(&self.view.url()?);
        let observed = json!({"viewport": prepared["viewport"], "editable": prepared["editable"]});
        input::dispatch(
            self.view,
            self.request,
            &input,
            &origin,
            &observed,
            generation,
        )
        .await
        .map(Some)
    }

    async fn approve(&self, kind: &str, control: &str, reason: &str) -> Approval {
        let origin = confirm::page_origin(self.view);
        let rest = kind.is_empty() && !reason.is_empty() && self.request.policy.ask_rest;
        let kind = if rest { confirm::OTHER_KIND } else { kind };
        if !rest
            && (!confirm::asks(self.request, kind) || confirm::covered(self.request, &origin, kind))
        {
            return Approval::Unasked;
        }
        match confirm::ask(self.app, self.view, self.request, kind, control, reason).await {
            confirm::Answer::Allowed => Approval::Allowed,
            confirm::Answer::Refused => Approval::Refused,
            confirm::Answer::Unanswered => Approval::Unanswered,
        }
    }

    fn authorize(&self) -> Result<(), String> {
        crate::agents::task_scopes::authorize_scope(
            self.app,
            &self.request.scope_id,
            &self.request.agent_id,
            self.request.input["__mistyTaskId"].as_str().unwrap_or(""),
        )?;
        resolve_agent_page(self.app, self.state, self.request)?;
        Ok(())
    }

    async fn sleep(&self, ms: u64) {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }

    fn fresh_id(&self) -> String {
        uuid::Uuid::new_v4().to_string()
    }

    async fn capture(
        &self,
        region: [f64; 4],
        image_width: f64,
        lossless: bool,
    ) -> Result<Value, String> {
        self.view.capture(region, image_width, lossless).await
    }

    async fn cookies(&self, request: Value) -> Result<Value, String> {
        self.view
            .cookies(
                request,
                crate::browser::signins::lent_to(self.app, self.view.id()),
            )
            .await
    }

    async fn emulate(&self, request: Value) -> Result<Value, String> {
        self.view.emulate(request).await
    }

    async fn resize(&self, size: Option<(f64, f64)>) -> Result<(), String> {
        self.view.resize(size).await
    }

    async fn pdf(&self) -> Result<Vec<u8>, String> {
        self.view.pdf().await
    }

    fn downloads(&self) -> Vec<Value> {
        let task = self.request.input["__mistyTaskId"]
            .as_str()
            .filter(|task| !task.is_empty());
        let Ok((id, _)) = resolve_agent_page(self.app, self.state, self.request) else {
            return Vec::new();
        };
        let Ok(sessions) = self.state.sessions.lock() else {
            return Vec::new();
        };
        sessions
            .get(&id)
            .map(|session| {
                session
                    .downloads
                    .iter()
                    .filter(|item| task.is_none_or(|task| item.task_id.as_deref() == Some(task)))
                    .filter_map(|item| serde_json::to_value(item).ok())
                    .map(|mut item| {
                        item["sourceScopeId"] = json!(self.request.scope_id);
                        item
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn url(&self) -> Option<String> {
        self.view.url().ok().map(|url| url.to_string())
    }

    fn go(&self, to: misty_page_runtime::Go<'_>) -> Result<(), String> {
        match to {
            misty_page_runtime::Go::Address(address) => self
                .view
                .navigate(&url::Url::parse(address).map_err(|error| error.to_string())?),
            misty_page_runtime::Go::Back => self.view.back(),
            misty_page_runtime::Go::Forward => self.view.forward(),
            misty_page_runtime::Go::Reload => self.view.reload(),
        }
        Ok(())
    }

    async fn before_read(&self) -> Option<String> {
        decline_consent(self.view).await
    }

    fn frame_of(&self, reference: Option<&str>) -> Option<(u64, String)> {
        frame_of(self.view, reference)
    }

    async fn point(&self, prepared: &Value) {
        if let Some(cursor) = cursor_script(prepared) {
            self.view.run(cursor);
            tokio::time::sleep(Duration::from_millis(CURSOR_GLIDE_MS)).await;
        }
    }

    fn open_address(&self, href: &str) -> bool {
        let script = format!(
            "location.assign({})",
            serde_json::to_string(href).unwrap_or_default()
        );
        self.view.run(script);
        true
    }

    async fn frames_show(&self, condition: &Value) -> bool {
        frames::shows(self.view, condition).await
    }

    async fn with_frame_trees(&self, snapshot: &mut Value) {
        with_frame_trees(self.view, snapshot).await;
    }
}
