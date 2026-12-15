// A request becomes controllable only after the host has checkpointed it on the
// server. Retain delivery receipts until the run ends, including after a provider
// replaces its waiting item with a completed item. Request IDs can repeat in
// later turns, so matching the prompt's message ID is mandatory.
use super::{lock, map_decision, ActiveRun, SpaceRunner, TurnAccumulator};
use engine::adapter::{PlanDecision, RequestAnswer};
use engine::approvals::ApprovalDecision;
use engine::items::PlanReviewState;
use engine::items::{Item, ItemBody, ItemStatus};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::{oneshot, watch};

fn request_key(item: &Item) -> Option<&str> {
    match &item.body {
        ItemBody::ProposedPlan {
            review: PlanReviewState::Waiting { request_id },
            ..
        } => Some(request_id.as_str()),
        body => body.request_id().map(|id| id.as_str()),
    }
}

impl TurnAccumulator {
    // The server also pins the checkpoint digest. Refuse a provider that
    // changes the evidence while a decision for the old action is in flight.
    pub(super) fn verify_request(&self, item: &Item) -> Result<(), String> {
        let Some(id) = request_key(item) else {
            return Ok(());
        };
        let waiting = item.status == ItemStatus::Waiting
            || matches!(item.body, ItemBody::ProposedPlan { .. });
        if id.is_empty()
            || self.index.get(item.id.as_str()).is_some_and(|index| {
                let prior = &self.items[*index];
                request_key(prior).is_some_and(|old| old != id)
            })
            || self.items.iter().any(|prior| {
                request_key(prior) == Some(id)
                    && (prior.id != item.id
                        || prior.turn_id != item.turn_id
                        || prior.thread_id != item.thread_id
                        || (waiting && (prior.body != item.body || prior.status != item.status)))
            })
        {
            return Err(
                "The engine changed an existing request. Start a new turn to review it.".into(),
            );
        }
        Ok(())
    }
}

pub(super) enum PendingRequest {
    Approval { reviewable: bool },
    Input(Vec<String>),
    Plan,
    Sending(String, oneshot::Receiver<()>),
    Delivered(String),
    Unknown,
}

impl ActiveRun {
    fn permits(&self, frame: &Value) -> bool {
        !self.message_id.is_empty()
            && !self.sender.is_empty()
            && frame["message_id"] == self.message_id
            && frame["by_user_id"] == self.sender
    }

    pub(super) fn checkpoint(&mut self, item: &Item) {
        if let ItemBody::ProposedPlan {
            review: PlanReviewState::Waiting { request_id },
            ..
        } = &item.body
        {
            self.requests
                .entry(request_id.as_str().to_owned())
                .or_insert(PendingRequest::Plan);
            return;
        }
        let Some(id) = item.body.request_id().map(|r| r.as_str()) else {
            return;
        };

        if item.status != ItemStatus::Waiting {
            if matches!(
                self.requests.get(id),
                Some(PendingRequest::Approval { .. } | PendingRequest::Input(_))
            ) {
                self.requests.remove(id);
            }
            return;
        }
        let pending = match &item.body {
            ItemBody::ApprovalRequest {
                answer: None,
                action,
                kind,
                ..
            } => PendingRequest::Approval {
                reviewable: action
                    .as_ref()
                    .is_some_and(|action| action.reviewable(*kind)),
            },
            ItemBody::InputRequest {
                questions,
                answers: None,
                ..
            } => PendingRequest::Input(questions.iter().map(|q| q.question.clone()).collect()),
            _ => return,
        };
        self.requests.entry(id.to_owned()).or_insert(pending);
    }
}

fn remaining(expires_at_ms: u64) -> Option<std::time::Duration> {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    std::time::Duration::from_millis(expires_at_ms)
        .checked_sub(elapsed)
        .filter(|remaining| !remaining.is_zero())
}

async fn deliver<T, E>(
    expires_at_ms: u64,
    connection: &mut watch::Receiver<Option<String>>,
    enabled: &mut watch::Receiver<bool>,
    delivery: impl std::future::Future<Output = Result<T, E>>,
) -> bool {
    // The driver future is lazy. Only start it on the original connection,
    // and abandon a blocked write when its grant ends. A dropped write is
    // ambiguous and must never cause an automatic second dispatch.
    let Some(time_left) = remaining(expires_at_ms) else {
        return false;
    };
    if !*enabled.borrow() {
        return false;
    }
    tokio::select! {
        biased;
        _ = connection.changed() => false,
        _ = enabled.changed() => false,
        _ = tokio::time::sleep(time_left) => false,
        result = delivery => result.is_ok(),
    }
}

impl SpaceRunner {
    pub(super) fn control_target(&self, frame: &Value) -> Option<(String, String, String)> {
        let active = lock(&self.active);
        let run = active.get(frame["thread_id"].as_str()?)?;
        run.permits(frame).then(|| {
            (
                run.session_key.clone(),
                run.run_id.clone(),
                run.sender.clone(),
            )
        })
    }

    pub(super) async fn finish_answers(&self, thread: &str) -> Result<(), String> {
        let requests = {
            let mut active = lock(&self.active);
            let Some(run) = active.get_mut(thread) else {
                return Ok(());
            };
            run.message_id.clear();
            std::mem::take(&mut run.requests)
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            for request in requests.into_values() {
                if let PendingRequest::Sending(_, done) = request {
                    let _ = done.await;
                }
            }
        })
        .await
        .map_err(|_| "Could not confirm the engine received the answer".to_owned())
    }

    pub(super) fn handle_answer(self: &Arc<Self>, frame: &Value) {
        let (Some(thread), Some(request), Some(decision)) = (
            frame["thread_id"].as_str(),
            frame["request_id"].as_str().filter(|s| !s.is_empty()),
            frame["decision_id"].as_str().filter(|s| !s.is_empty()),
        ) else {
            return;
        };
        let Some(mut answer) = map_decision(&frame["decision"]) else {
            return;
        };
        let ack = json!({
            "type":"agent_answer_ack", "thread_id":thread, "request_id":request,
            "message_id":frame["message_id"], "decision_id":decision
        })
        .to_string();
        let expires_at_ms = frame["expires_at_ms"].as_u64().unwrap_or_default();
        let mut connection = self.realtime.watch_connection();
        let mut enabled = self.enabled.subscribe();
        let (completed, done) = oneshot::channel();
        let (session, delivery) = {
            let mut active = lock(&self.active);
            let Some(run) = active.get_mut(thread).filter(|r| r.permits(frame)) else {
                return;
            };
            if frame["invocation_id"] != run.run_id {
                return;
            }
            let Some(pending) = run.requests.get_mut(request) else {
                return;
            };
            match (&*pending, &answer) {
                // An acknowledged delivery remains a fact after expiration.
                (PendingRequest::Delivered(id), _) if id == decision => {
                    self.realtime.send_raw(ack);
                    return;
                }
                _ if remaining(expires_at_ms).is_none() => return,
                (PendingRequest::Approval { reviewable }, RequestAnswer::Approval(value))
                    if !value.allows()
                        || (*reviewable && *value == ApprovalDecision::AllowOnce) => {}
                (PendingRequest::Plan, RequestAnswer::Approval(value)) => {
                    answer = RequestAnswer::Plan(match value {
                        ApprovalDecision::AllowOnce => PlanDecision::Approve,
                        ApprovalDecision::Deny | ApprovalDecision::Cancel => {
                            PlanDecision::KeepPlanning { note: None }
                        }
                        ApprovalDecision::DenyWithNote(note) => PlanDecision::KeepPlanning {
                            note: Some(note.clone()),
                        },
                        _ => return,
                    });
                }
                (PendingRequest::Input(keys), RequestAnswer::Input(input))
                    if input.is_null()
                        || input
                            .as_object()
                            .is_some_and(|values| values.keys().all(|k| keys.contains(k))) => {}
                _ => return,
            }
            let Ok(encoded) = serde_json::to_string(&answer) else {
                return;
            };
            let Ok(delivery) = self.engines.answer(
                &run.session_key,
                request.to_owned(),
                &encoded,
                run.sender.clone(),
            ) else {
                return;
            };
            *pending = PendingRequest::Sending(decision.to_owned(), done);
            (run.session_key.clone(), delivery)
        };

        let runner = Arc::clone(self);
        let (thread, request, decision) =
            (thread.to_owned(), request.to_owned(), decision.to_owned());
        self.runtime.spawn(async move {
            let _completed = completed;
            let delivered = deliver(expires_at_ms, &mut connection, &mut enabled, delivery).await;
            if delivered && !connection.has_changed().unwrap_or(true) && !enabled.has_changed().unwrap_or(true) {
                runner.realtime.send_raw(ack);
            } else {
                // Once handed to the driver, a failed write can be ambiguous.
                // Leave this unacknowledged and never invoke the action twice.
                tracing::warn!(event="host.space_runner.answer_unknown", %thread, %request, "engine did not confirm receipt");
            }
            let mut active = lock(&runner.active);
            if let Some(run) = active.get_mut(&thread).filter(|r|r.session_key==session) {
                if matches!(run.requests.get(&request), Some(PendingRequest::Sending(id,_)) if *id == decision) {
                    run.requests.insert(request, if delivered { PendingRequest::Delivered(decision) } else { PendingRequest::Unknown });
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::approval_action::ApprovalAction;
    use engine::approvals::RequestKind;
    use engine::ids::{ItemId, RequestId, ThreadId, TurnId};
    use engine::output::EngineOutput;

    #[test]
    fn waiting_command_cannot_change_or_move_between_items() {
        let mut turns = TurnAccumulator::default();
        let ask = |id: &str, command: &str| {
            Item::new(
                ItemId::from(id),
                ThreadId::from("thread"),
                TurnId::from("turn"),
                1,
                ItemBody::ApprovalRequest {
                    request_id: RequestId::from("same-key"),
                    kind: RequestKind::Command,
                    prompt: "Run command?".into(),
                    reason: None,
                    options: vec![],
                    target_item: None,
                    answer: None,
                    action: Some(ApprovalAction::Command {
                        command: command.into(),
                        cwd: None,
                    }),
                },
            )
        };
        let original = ask("i", "echo one");
        turns.apply(&EngineOutput::upserted(&original));
        assert!(turns.verify_request(&original).is_ok());
        assert!(turns.verify_request(&ask("i", "echo two")).is_err());
        assert!(turns.verify_request(&ask("j", "echo one")).is_err());
        let mut completed = original.clone();
        completed.status = ItemStatus::Completed;
        assert!(turns.verify_request(&completed).is_ok());
        turns.apply(&EngineOutput::upserted(&completed));
        assert!(turns.verify_request(&original).is_err());
    }

    #[tokio::test]
    async fn delivery_rechecks_grant_before_polling_and_abandons_a_blocked_write() {
        let (login, mut connection) = watch::channel(Some("original".to_owned()));
        let (consent, mut enabled) = watch::channel(true);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        async fn forbidden() -> Result<(), ()> {
            panic!("dispatched without a grant")
        }
        assert!(!deliver(1, &mut connection, &mut enabled, forbidden()).await);
        login.send(Some("other".to_owned())).unwrap();
        assert!(!deliver(now + 60000, &mut connection, &mut enabled, forbidden()).await);
        let blocked = async {
            consent.send(false).unwrap();
            std::future::pending::<Result<(), ()>>().await
        };
        assert!(!tokio::time::timeout(
            std::time::Duration::from_secs(1),
            deliver(now + 60000, &mut connection, &mut enabled, blocked)
        )
        .await
        .unwrap());
    }
}
