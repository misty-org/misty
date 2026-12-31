//! Qoder CLI for China.

use crate::engine::providers::acp::agent::Agent;

pub struct QoderCn;

impl Agent for QoderCn {
    fn id(&self) -> &'static str {
        "qoder-cn"
    }
    fn name(&self) -> &'static str {
        "Qoder CLI China"
    }
    fn binary(&self) -> &'static str {
        "qoderclicn"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn asking_args(&self, asks: bool) -> &'static [&'static str] {
        if asks {
            &["--permission-mode", "default"]
        } else {
            &["--permission-mode", "bypass_permissions"]
        }
    }
}
