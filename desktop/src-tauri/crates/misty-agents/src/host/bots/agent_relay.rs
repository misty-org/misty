//! Cross-computer work-agent message relay (`/v1/me/agent-messages`) and cycle/depth guard.
//!
//! Included from `bot_exchanges.rs` so `bot_exchanges.rs` stays compact and modular.
//! Guarantees:
//! - Same-owner strict isolation (enforced locally and on server RLS + confirmed device ownership).
//! - No silent fallback: messages target one exact confirmed computer; if offline, they stay queued
//!   for up to 24 hours rather than rerouting to a different machine.
//! - Cycle and hop-depth guard prevents synchronous deadlocks (`A -> B -> A`).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::remote::realtime::Realtime;

pub const MAX_AGENT_MESSAGE_HOPS: usize = 4;
pub const RELAY_POLL_INTERVAL: Duration = Duration::from_millis(1_500);
pub const DEFAULT_RELAY_WAIT_SECS: u64 = 60;
pub const MAX_RELAY_WAIT_SECS: u64 = 300;
pub const MIN_RELAY_WAIT_SECS: u64 = 5;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRelayMessage {
    pub id: String,
    #[serde(default)]
    pub owner_user_id: String,
    pub from_device_id: String,
    pub from_conversation_id: String,
    #[serde(default)]
    pub from_label: String,
    pub to_device_id: String,
    pub to_conversation_id: String,
    #[serde(default)]
    pub to_label: String,
    pub body: String,
    #[serde(default)]
    pub reply_to_id: Option<String>,
    #[serde(default)]
    pub wait_for_reply: bool,
    pub status: String,
    #[serde(default)]
    pub reply_body: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub delivered_at: Option<String>,
    #[serde(default)]
    pub replied_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRelaySendParams {
    pub id: String,
    pub from_device_id: String,
    pub from_conversation_id: String,
    pub from_label: String,
    pub to_device_id: String,
    pub to_conversation_id: String,
    pub to_label: String,
    pub body: String,
    pub reply_to_id: Option<String>,
    pub wait_for_reply: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRelaySendOutcome {
    pub message: AgentRelayMessage,
    pub target_online: bool,
}

/// Tracks active in-flight inter-agent message hops across conversations/runs to prevent cycles
/// (`A -> A`, `A -> B -> A`) and runaway chains (`hops > MAX_AGENT_MESSAGE_HOPS`).
#[derive(Default)]
pub struct AgentMessageCycleGuard {
    /// Maps an active conversation/agent ID currently handling a relayed message to the chain
    /// of ancestor senders that called into it.
    active_chains: Mutex<HashMap<String, Vec<String>>>,
}

/// RAII token that removes a target conversation from `AgentMessageCycleGuard` when dropped.
pub struct MessageHopLease<'a> {
    guard: &'a AgentMessageCycleGuard,
    target_key: String,
}

impl Drop for MessageHopLease<'_> {
    fn drop(&mut self) {
        lock(&self.guard.active_chains).remove(&self.target_key);
    }
}

impl AgentMessageCycleGuard {
    /// Enters a message hop `from -> to`, rejecting self-messages, cycles, and depth > `max_hops`.
    pub fn enter<'a>(
        &'a self,
        from_id: &str,
        to_id: &str,
        max_hops: usize,
    ) -> Result<MessageHopLease<'a>, String> {
        let from = from_id.trim();
        let to = to_id.trim();
        if from.is_empty() || to.is_empty() {
            return Err("Both source and target agent identifiers are required.".into());
        }
        if from == to {
            return Err("An agent cannot send a message to itself.".into());
        }
        let limit = max_hops.clamp(1, MAX_AGENT_MESSAGE_HOPS);
        let mut chains = lock(&self.active_chains);
        let mut chain = chains
            .get(from)
            .cloned()
            .unwrap_or_else(|| vec![from.to_owned()]);
        if !chain.iter().any(|entry| entry == from) {
            chain.push(from.to_owned());
        }
        if chain.iter().any(|entry| entry == to) {
            return Err(format!(
                "Message cycle blocked: “{to}” is already waiting earlier in this message chain."
            ));
        }
        if chain.len() > limit {
            return Err(format!(
                "Inter-agent message hop depth limit ({limit}) reached; finish locally or reply instead."
            ));
        }
        chain.push(to.to_owned());
        chains.insert(to.to_owned(), chain);
        Ok(MessageHopLease {
            guard: self,
            target_key: to.to_owned(),
        })
    }
}

/// Sends a cross-computer work-agent message via `POST /me/agent-messages`.
pub(crate) async fn send_via_relay(
    realtime: &Realtime,
    params: &AgentRelaySendParams,
) -> Result<AgentRelaySendOutcome, String> {
    let mut payload = json!({
        "id": params.id,
        "from_device_id": params.from_device_id,
        "from_conversation_id": params.from_conversation_id,
        "from_label": params.from_label,
        "to_device_id": params.to_device_id,
        "to_conversation_id": params.to_conversation_id,
        "to_label": params.to_label,
        "body": params.body,
        "wait_for_reply": params.wait_for_reply,
    });
    if let Some(reply_to) = params.reply_to_id.as_deref().filter(|s| !s.is_empty()) {
        payload["reply_to_id"] = json!(reply_to);
    }
    let raw = realtime
        .call("/me/agent-messages", payload)
        .await
        .map_err(|err| {
            format!(
                "Could not relay message to computer {}: {err}",
                params.to_device_id
            )
        })?;
    let target_online = raw["target_online"].as_bool().unwrap_or(false);
    let msg_val = raw.get("message").unwrap_or(&raw);
    let message: AgentRelayMessage = serde_json::from_value(msg_val.clone())
        .map_err(|err| format!("Unexpected server relay response: {err}"))?;
    Ok(AgentRelaySendOutcome {
        message,
        target_online,
    })
}

/// Polls `GET /me/agent-messages?id=<id>` until the remote computer replies, fails, expires, or timeout elapses.
pub(crate) async fn poll_relay_reply(
    realtime: &Realtime,
    message_id: &str,
    timeout: Duration,
) -> Result<AgentRelayMessage, String> {
    let deadline = Instant::now() + timeout;
    let encoded_id: String = url::form_urlencoded::byte_serialize(message_id.as_bytes()).collect();
    let path = format!("/me/agent-messages?id={encoded_id}&limit=1");
    let mut latest: Option<AgentRelayMessage> = None;

    loop {
        if let Ok(raw) = realtime.get(&path).await {
            if let Some(first) = raw["messages"].as_array().and_then(|arr| arr.first()) {
                if let Ok(msg) = serde_json::from_value::<AgentRelayMessage>(first.clone()) {
                    let terminal = matches!(msg.status.as_str(), "replied" | "failed" | "expired");
                    latest = Some(msg);
                    if terminal {
                        return Ok(latest.expect("just set"));
                    }
                }
            }
        }
        let now = Instant::now();
        if now >= deadline {
            return match latest {
                Some(msg) => Ok(msg),
                None => Err(format!(
                    "Timed out waiting for a reply to relayed message “{message_id}”."
                )),
            };
        }
        let sleep_for = (deadline - now).min(RELAY_POLL_INTERVAL);
        tokio::time::sleep(sleep_for).await;
    }
}

/// Claims pending queued messages targeted to this computer (`GET /me/agent-messages?to_device_id=...&pending=1&claim=1`).
pub(crate) async fn poll_pending_for_device(
    realtime: &Realtime,
    own_device_id: &str,
    limit: usize,
) -> Result<Vec<AgentRelayMessage>, String> {
    let device = own_device_id.trim().to_ascii_lowercase();
    if device.is_empty() {
        return Ok(Vec::new());
    }
    let enc_device: String = url::form_urlencoded::byte_serialize(device.as_bytes()).collect();
    let path = format!(
        "/me/agent-messages?to_device_id={enc_device}&pending=1&claim=1&limit={}",
        limit.clamp(1, 50)
    );
    let raw = realtime
        .get(&path)
        .await
        .map_err(|err| format!("Could not poll pending agent messages: {err}"))?;
    let Some(items) = raw["messages"].as_array() else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|item| serde_json::from_value::<AgentRelayMessage>(item.clone()).ok())
        .collect())
}

/// Posts a reply (or failure) for an inbound cross-computer message (`POST /me/agent-messages/{id}/reply`).
pub(crate) async fn post_relay_reply(
    realtime: &Realtime,
    message_id: &str,
    own_device_id: &str,
    reply_body: &str,
    failed: bool,
) -> Result<AgentRelayMessage, String> {
    let enc_id: String = url::form_urlencoded::byte_serialize(message_id.as_bytes()).collect();
    let path = format!("/me/agent-messages/{enc_id}/reply");
    let status = if failed { "failed" } else { "replied" };
    let raw = realtime
        .call(
            &path,
            json!({
                "reply_body": reply_body,
                "status": status,
                "device_id": own_device_id.trim().to_ascii_lowercase(),
            }),
        )
        .await
        .map_err(|err| format!("Could not post reply for message “{message_id}”: {err}"))?;
    let msg_val = raw.get("message").unwrap_or(&raw);
    serde_json::from_value::<AgentRelayMessage>(msg_val.clone())
        .map_err(|err| format!("Unexpected server relay reply response: {err}"))
}

/// Extracts whether a device from `GET /me/devices` belongs to this owner, is confirmed, non-revoked, and online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerDevicePeer {
    pub device_id: String,
    pub name: String,
    pub confirmed: bool,
    pub revoked: bool,
    pub online: bool,
}

pub(crate) fn parse_owner_device_peer(
    devices_response: &Value,
    target_id: &str,
) -> Option<OwnerDevicePeer> {
    let wanted = target_id.trim().to_ascii_lowercase();
    let list = devices_response["devices"].as_array()?;
    for entry in list {
        let id = entry["device_id"]
            .as_str()
            .or_else(|| entry["id"].as_str())
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if id != wanted {
            continue;
        }
        let name = entry["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&id)
            .to_owned();
        let confirmed = entry["confirmed_at"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
            || entry["confirmed"].as_bool() == Some(true);
        let revoked = entry["revoked_at"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
            || entry["revoked"].as_bool() == Some(true);
        let online = entry["online"].as_bool() == Some(true)
            || entry["host_online"].as_bool() == Some(true)
            || entry["connected"].as_bool() == Some(true);
        return Some(OwnerDevicePeer {
            device_id: id,
            name,
            confirmed,
            revoked,
            online,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_guard_rejects_self_cycle_and_releases_on_drop() {
        let guard = AgentMessageCycleGuard::default();
        assert!(guard.enter("conv_a", "conv_a", 4).is_err());

        {
            let _hop1 = guard.enter("conv_a", "conv_b", 4).unwrap();
            let _hop2 = guard.enter("conv_b", "conv_c", 4).unwrap();
            assert!(guard.enter("conv_c", "conv_a", 4).is_err());
            assert!(guard.enter("conv_c", "conv_b", 4).is_err());
        }
        // Once leases drop, conv_c -> conv_a is permitted in a fresh chain.
        assert!(guard.enter("conv_c", "conv_a", 4).is_ok());
    }

    #[test]
    fn cycle_guard_enforces_max_hop_depth() {
        let guard = AgentMessageCycleGuard::default();
        let _h1 = guard.enter("c1", "c2", 2).unwrap();
        let _h2 = guard.enter("c2", "c3", 2).unwrap();
        assert!(guard.enter("c3", "c4", 2).is_err());
    }

    #[test]
    fn parses_owner_device_peer_online_and_trust_state() {
        let resp = json!({
            "devices": [
                {
                    "device_id": "dev_mac_1",
                    "name": "Studio Mac",
                    "confirmed_at": "2026-01-01T00:00:00Z",
                    "revoked_at": null,
                    "online": true
                },
                {
                    "device_id": "dev_mac_2",
                    "name": "Travel Laptop",
                    "confirmed_at": "2026-01-01T00:00:00Z",
                    "revoked_at": null,
                    "online": false
                }
            ]
        });
        let online = parse_owner_device_peer(&resp, "DEV_MAC_1").unwrap();
        assert!(online.confirmed && !online.revoked && online.online);
        assert_eq!(online.name, "Studio Mac");

        let offline = parse_owner_device_peer(&resp, "dev_mac_2").unwrap();
        assert!(offline.confirmed && !offline.revoked && !offline.online);
    }
}
