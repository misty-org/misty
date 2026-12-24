//! What the person's other devices may do with the files on this computer. The background program
//! hands every `files.` request here (`crate::host::app_requests`), and `remote_files` checks it in
//! one order: the operation serves other devices, Files is on, the person here said yes to that
//! device with that key, an agent the request names has a grant here, and then the operation's own
//! gate. The yes comes only from a dialog this app shows; nothing that arrives can give it.
//! `there` is the other direction: this computer asking for files on another one.
mod agents;
mod changes;
pub(crate) mod devices;
mod expected;
mod link;
mod ops;
mod pack;
mod power;
mod receive;
mod send;
pub(crate) mod there;
mod unpack;
mod work;

#[cfg(test)]
mod checks_tests;
#[cfg(all(test, unix))]
mod ops_tests;
#[cfg(all(test, unix))]
mod stand_in;
#[cfg(all(test, unix))]
mod transfer_tests;

use ::files::ops::OpContext;
use serde_json::Value;

pub(crate) use receive::ReceiveJob;
pub(crate) use send::SendJob;
pub(crate) use there::between::BetweenJob;
pub(crate) use work::{leave, stop_for_agent};

/// Why a request wasn't done. The other device shows its own words for the codes it knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl Refusal {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// What the checks need of the running app.
pub(crate) trait Desk {
    fn store(&self) -> Option<storage::store::Store>;
    fn account(&self) -> Option<String>;
    fn membership(&self, device: &str) -> devices::Membership;
    /// Shows the question and returns at once.
    fn ask(&self, question: devices::Question);
}

pub(crate) fn remote_files(
    desk: &dyn Desk,
    op: &str,
    args: Value,
    device: &str,
    jkt: &str,
) -> Result<Value, Refusal> {
    if !::files::ops::serves_peers(op) {
        return Err(Refusal::new(
            "op_not_allowed",
            "Another device can't ask for that.",
        ));
    }
    if !::files::disk::files_allowed() {
        return Err(Refusal::new(
            "files_off",
            "Files is off on that computer. Turn it on in its Settings, under Files.",
        ));
    }
    let (Some(store), Some(account)) = (desk.store(), desk.account()) else {
        return Err(Refusal::new("app_closed", "Misty is still opening there."));
    };
    let _turn = work::Turn::begin(&store);
    // Someone typing in a search, or a list drawing its pictures, isn't someone opening this computer.
    let ask = !matches!(op, "files.find" | "files.thumbnail");
    devices::check(desk, &store, &account, device, jkt, ask)?;
    let agent = agents::check(&store, op, &args)?;
    let mut cx = OpContext::peer(device);
    if let Some(agent) = &agent {
        cx = cx.for_agent(&agent.id);
    }
    let mut answer = ::files::ops::call(op, args, &cx)
        .map_err(|error| Refusal::new(expected::code_of(&error).unwrap_or("failed"), error))?;
    if let Some(agent) = &agent {
        agents::trim(op, agent, &mut answer);
    }
    Ok(answer)
}
