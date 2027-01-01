#[path = "claude_denials.rs"]
mod denials;

use denials::looks_like_permission_denial;

#[path = "claude_control.rs"]
pub(crate) mod control;

#[path = "claude_tasks.rs"]
mod tasks;

use tasks::{record_background_tasks, record_task_update};

#[path = "claude_core_launch.rs"]
mod core_launch;
pub(crate) use core_launch::{is_denial, note_frame};
