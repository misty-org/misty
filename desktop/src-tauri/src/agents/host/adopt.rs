//! Takes in the terminals that went on while the app was closed.

use std::sync::Arc;

use misty_core::protocol::hub::Hub;
use misty_core::protocol::{ClientMessage, Reply, TerminalInfo};

pub(crate) fn adoptable_terminals(terminals: &[TerminalInfo], account: &str) -> Vec<TerminalInfo> {
    if account.is_empty() {
        return Vec::new();
    }
    terminals
        .iter()
        .filter(|info| info.running && info.account.as_deref() == Some(account))
        .cloned()
        .collect()
}

pub(crate) async fn adopt_terminals(hub: &Arc<Hub>, account: &str) {
    let Ok(Reply::Terminals(terminals)) = hub.request(ClientMessage::TerminalList).await else {
        return;
    };
    let matched = adoptable_terminals(&terminals, account);
    crate::project::terminal::record_adoptable(account, &matched);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adoptable_terminals_keeps_only_running_terminals_for_current_account() {
        let mk = |id: &str, account: Option<&str>, running: bool| TerminalInfo {
            id: id.into(),
            account: account.map(str::to_owned),
            window: "w1".into(),
            folder: "/work".into(),
            seq: 4,
            created: false,
            running,
            title: Some("zsh".into()),
            resume_command: None,
            agent: None,
            state: misty_core::protocol::AgentState::Unknown,
            custom_label: None,
            cwd: None,
        };
        let list = vec![
            mk("t-mine", Some("acct"), true),
            mk("t-stopped", Some("acct"), false),
            mk("t-none", None, true),
            mk("t-empty", Some(""), true),
            mk("t-other", Some("other"), true),
        ];
        let adopted = adoptable_terminals(&list, "acct");
        assert_eq!(adopted.len(), 1);
        assert_eq!(adopted[0].id, "t-mine");
        assert!(adoptable_terminals(&list, "").is_empty());
    }
}
