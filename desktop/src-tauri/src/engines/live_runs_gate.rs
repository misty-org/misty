//! Decides what a live run may do, from the person's mode and rules.

use super::*;

pub(super) struct MistyGate {
    pub(super) live: Arc<OnceLock<Weak<Live>>>,
}

impl Gate for MistyGate {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let live = self.live.get().and_then(Weak::upgrade);
        Box::pin(async move {
            let Some(live) = live else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let chat = held(&live.inner).chat_run.clone().unwrap_or_default();
            let Some(body) = crate::engines::runs::request_of(&chat) else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let facts = RunFacts::of_request(&chat, &body);
            let folder = std::path::Path::new(&live.folder);
            let answers = crate::engines::folder_answers::now(&chat, folder, &live.roots);
            let (reach, roots) = match answers {
                Ok(answers) => answers,
                Err(error) => return GateVerdict::Deny(error),
            };
            let (kind, touches) = match live.kind {
                EngineKind::Claude => claude_core::touches(&ask),
                EngineKind::Codex => codex_core::touches(&ask),
                EngineKind::Acp(_) => acp_core::touches(&ask),
            };
            if let Some(why) =
                crate::engines::folder_answers::refusal(&reach, kind, &touches, folder)
            {
                return GateVerdict::Deny(why);
            }
            if let Some(reason) = control::disabled_mcp_denial(live.kind, &ask) {
                return GateVerdict::Deny(reason);
            }
            let verdict = match live.kind {
                EngineKind::Claude => claude_core::decide(&ask, &facts, &chat),
                EngineKind::Codex => {
                    codex_core::verdict(facts.mode_kind(), facts.planning, &ask, &roots)
                }
                EngineKind::Acp(_) => acp_core::verdict(&ask, &roots, facts.planning),
            };
            if verdict == GateVerdict::Ask && facts.auto_judge && !facts.planning && !facts.is_bot {
                return control::evaluate_auto_gate(&facts, &live.folder, live.kind, &ask, touches)
                    .await;
            }
            verdict
        })
    }
}
