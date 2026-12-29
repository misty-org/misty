//! Pull request and issue commands for a folder on this computer. The project crate does the work,
//! here and on the owner's other computers.

mod working;

#[cfg(test)]
pub(crate) use misty_core::project::forge::run_cli;
pub(crate) use misty_core::project::forge::{
    augmented_cli_path, split_unified_patch, validate_folder, GitCommitItem, GitPatchDiff,
    GitRepoStatus, GitStatusEntry,
};
pub(crate) use working::*;

use std::path::{Path, PathBuf};

use misty_core::project::forge::Caller;
use tauri::{Runtime, Webview};

/// The window that asks, and the folders linked to its account.
struct Window<'a, R: Runtime>(&'a Webview<R>);

impl<R: Runtime> Caller for Window<'_, R> {
    async fn folder(&self, account: &str, folder: &str) -> Result<PathBuf, String> {
        crate::project::workspace_folder(self.0, account, folder).await
    }

    fn window(&self) -> Result<(), String> {
        crate::project::person_window(self.0)
    }

    fn account(&self) -> Option<String> {
        crate::agents::run_control::windows::account_of_window(self.0.label())
    }

    fn at(&self, profile: &str, window: &str, space: Option<&str>) -> bool {
        crate::browser::app_windows::window_state(self.0.label()).is_some_and(|state| {
            let here = state
                .space
                .as_deref()
                .filter(|s| !matches!(*s, "none" | "personal"));
            state.profile == profile && state.window_id == window && here == space
        })
    }
}

macro_rules! commands {
    ($($name:ident [$run:path] ($(@$who:ident)? $($arg:ident: $ty:ty),*) -> $answer:ty;)*) => {
        $(commands!(@one $name [$run] ($($who)?) ($($arg: $ty),*) -> $answer);)*
    };
    (@one $name:ident [$run:path] (caller) ($($arg:ident: $ty:ty),*) -> $answer:ty) => {
        #[tauri::command]
        #[allow(clippy::too_many_arguments, reason = "the page names each of them")]
        pub(crate) async fn $name<R: Runtime>(
            webview: Webview<R>,
            $($arg: $ty),*
        ) -> Result<$answer, String> {
            $run(&Window(&webview), $($arg),*).await
        }
    };
    (@one $name:ident [$run:path] () ($($arg:ident: $ty:ty),*) -> $answer:ty) => {
        #[tauri::command]
        pub(crate) async fn $name($($arg: $ty),*) -> Result<$answer, String> {
            $run($($arg),*).await
        }
    };
}
misty_core::project::forge_commands!(commands);
