use engine::approvals::{Grant, GrantScope, Grants, RequestKind};
use serde::Serialize;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlwaysGrant {
    pub engine: &'static str,
    pub kind: RequestKind,
    pub rule: String,
    pub created_ms: i64,
}

fn stores() -> [&'static Mutex<Grants>; 3] {
    [
        super::claude_core::always_store(),
        super::codex_core::always_store(),
        super::acp_core::always_store(),
    ]
}

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn mine(grant: &Grant, channel: &str, member: &str) -> bool {
    grant.scope == GrantScope::Always
        && grant.channel.as_deref() == Some(channel)
        && grant.member.as_deref() == Some(member)
}

pub(crate) fn list_in(grants: &Grants, channel: &str, member: &str) -> Vec<AlwaysGrant> {
    grants
        .all()
        .iter()
        .filter(|grant| mine(grant, channel, member))
        .map(|grant| AlwaysGrant {
            engine: grant.engine.id(),
            kind: grant.kind,
            rule: grant.rule.clone(),
            created_ms: grant.created_ms,
        })
        .collect()
}

pub(crate) fn remove_in(
    grants: &mut Grants,
    channel: &str,
    member: &str,
    engine: &str,
    kind: RequestKind,
    rule: &str,
) -> bool {
    let found: Vec<Grant> = grants
        .all()
        .iter()
        .filter(|grant| {
            mine(grant, channel, member)
                && grant.engine.id() == engine
                && grant.kind == kind
                && grant.rule == rule
        })
        .cloned()
        .collect();
    let mut removed = false;
    for grant in &found {
        removed |= grants.remove(grant);
    }
    removed
}

pub(crate) fn list(channel: &str, member: &str) -> Vec<AlwaysGrant> {
    let mut all: Vec<AlwaysGrant> = stores()
        .into_iter()
        .flat_map(|store| list_in(&held(store), channel, member))
        .collect();
    all.sort_by_key(|grant| std::cmp::Reverse(grant.created_ms));
    all
}

pub(crate) fn remove(
    channel: &str,
    member: &str,
    engine: &str,
    kind: RequestKind,
    rule: &str,
) -> bool {
    let mut removed = false;
    for store in stores() {
        removed |= remove_in(&mut held(store), channel, member, engine, kind, rule);
    }
    removed
}

#[cfg(test)]
#[path = "always_grants_tests.rs"]
mod tests;
