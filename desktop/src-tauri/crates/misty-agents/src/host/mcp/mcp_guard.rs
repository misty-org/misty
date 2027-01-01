//! Puts Misty's own tools in front of the guard. What a tool deletes or overwrites for good waits for the person,
//! whatever the permits, the mode or an earlier answer say. What goes to a trash, or keeps its earlier version, isn't
//! held.
//!
//! Not seen here: what a workflow does, what a request to an outside service deletes there, and what a click on a
//! website does. The page itself is asked about that.

use std::path::Path;

use serde_json::{json, Value};

use super::{CallerKind, HostMcpRun, HostMcpServer};
use crate::engine::approvals::RequestKind;
use crate::engine::guard::{act_of, guard, Act, Place};
use crate::tools::ActionSpec;

const CANT_CHECK: &str =
    "Misty couldn't check whether this loses something, so you have to look at it.";

/// What a call does on this computer that could lose something. `folder` is where the run works.
fn act(tool: &str, input: &Value, folder: &Path) -> Option<Act> {
    match tool {
        "command.run" | "command.test" | "proof.run" | "wake.command" => {
            let cwd = folder.join(input["cwd"].as_str().unwrap_or_default().trim());
            let run = json!({ "command": input["argv"], "cwd": cwd });
            act_of(RequestKind::Command, tool, &run)
        }
        "worktree.remove" if input["force"] == true => {
            let run = json!({ "command": ["git", "worktree", "remove", "--force", input["path"]], "cwd": folder });
            act_of(RequestKind::Command, tool, &run)
        }
        "files.delete" => {
            let path = folder.join(input["path"].as_str().unwrap_or_default().trim());
            let paths = vec![path.to_string_lossy().into_owned()];
            Some(Act::Delete { paths })
        }
        _ => None,
    }
}

impl HostMcpServer {
    /// Why a person has to say yes to this call first, when it would lose something for good.
    pub(super) async fn would_lose(
        &self,
        config: &HostMcpRun,
        spec: &ActionSpec,
        input: &Value,
    ) -> Option<String> {
        // The server holds these too, and counts a yes for the one thing the question names.
        if spec.loses() {
            return Some(format!("{}: this can't be brought back.", spec.title));
        }
        let mut place = Place::default();
        place.folders = if config.caller == CallerKind::OrdinaryChat {
            let given = config.card.allowed_projects.iter();
            given
                .filter_map(|folder| std::fs::canonicalize(folder).ok())
                .collect()
        } else {
            self.command_place(config, "")
                .into_iter()
                .map(|(root, _)| root)
                .collect()
        };
        let act = act(&spec.full_name(), input, place.folders.first()?)?;
        // It asks Git, which can take a while.
        match tokio::task::spawn_blocking(move || guard(&act, &place)).await {
            Ok(found) => found.map(|hold| hold.why),
            Err(_) => Some(CANT_CHECK.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::lookup;

    fn git(folder: &Path, words: &[&str]) {
        let ran = std::process::Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
            .args(words)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(ran.status.success(), "{words:?}: {ran:?}");
    }

    /// Why a chat in `folder` has to ask about this.
    async fn held(folder: &Path, tool: &str, input: Value) -> Option<String> {
        let mut run = crate::host::mcp::mcp_server::tests::chat_in(folder);
        run.api_base = None;
        let (domain, action) = tool.split_once('.').unwrap();
        let spec = lookup(domain, action).unwrap();
        HostMcpServer::default()
            .would_lose(&run, spec, &input)
            .await
    }

    #[tokio::test]
    async fn only_what_would_be_lost_waits() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("shop");
        std::fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("till.txt"), "one").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "one"]);
        for tree in ["clean", "dirty"] {
            git(&repo, &["worktree", "add", "-q", "-b", tree, tree]);
        }
        std::fs::write(repo.join("dirty/till.txt"), "two").unwrap();

        let remove = |path: &str, force: bool| json!({ "path": repo.join(path).to_string_lossy(), "force": force });
        assert_eq!(
            held(&repo, "worktree.remove", remove("clean", true)).await,
            None
        );
        // Git itself refuses this one.
        assert_eq!(
            held(&repo, "worktree.remove", remove("dirty", false)).await,
            None
        );
        let why = held(&repo, "worktree.remove", remove("dirty", true)).await;
        assert!(why.unwrap().contains("till.txt"));

        let run = |words: &[&str], cwd: &str| json!({ "argv": words, "cwd": cwd });
        let reset = ["git", "reset", "--hard"];
        for tool in ["proof.run", "wake.command"] {
            assert_eq!(held(&repo, tool, run(&["npm", "test"], "")).await, None);
            assert_eq!(held(&repo, tool, run(&reset, "clean")).await, None);
            assert!(held(&repo, tool, run(&reset, "dirty")).await.is_some());
            assert!(held(&repo, tool, run(&["rm", "-rf", "/Users"], ""))
                .await
                .is_some());
        }
        let trash = json!({ "path": repo.join("till.txt") });
        assert_eq!(held(&repo, "files.trash", trash).await, None);
    }
}
