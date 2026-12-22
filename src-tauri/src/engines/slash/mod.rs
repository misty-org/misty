use std::path::PathBuf;

use storage::store::Store;

pub mod acp;
pub mod agy;
pub mod claude;
pub mod codex;

#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub name: &'static str,
    pub description: &'static str,
    pub argument_hint: Option<&'static str>,
}

pub const fn turn(name: &'static str, description: &'static str) -> Command {
    Command {
        name,
        description,
        argument_hint: None,
    }
}

impl Command {
    pub const fn hint(mut self, hint: &'static str) -> Self {
        self.argument_hint = Some(hint);
        self
    }
}

pub struct Context {
    pub engine: String,
    pub account: String,
    pub conversation: String,
    pub folder: Option<PathBuf>,
    pub session: Option<String>,
    pub args: String,
    pub db: Store,
}

pub fn commands(engine: &str) -> &'static [Command] {
    match engine {
        "claude" => claude::COMMANDS,
        "codex" => codex::COMMANDS,
        "agy" => agy::COMMANDS,
        "grok" => acp::commands(engine),
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn engines_list_only_their_own_commands() {
        assert!(super::commands("nobody").is_empty());
        for engine in ["claude", "codex", "agy", "grok"] {
            let listed = super::commands(engine);
            assert!(!listed.is_empty(), "{engine} lists commands");
            let mut names: Vec<&str> = listed.iter().map(|command| command.name).collect();
            names.sort();
            let count = names.len();
            names.dedup();
            assert_eq!(names.len(), count, "{engine} lists each command once");
        }
    }
}
