pub mod approval_action;
pub mod approvals;
pub mod attached_files;
pub mod bot_lockdown;
pub mod capabilities;
pub mod clean_turn;
pub mod engine;
pub mod gate;
pub mod guard;
pub mod harness;
pub mod history_seed;
pub mod hosted;
pub mod ids;
pub mod item_store;
pub mod items;
pub(crate) mod line_writer;
pub mod memory_brief;
pub mod memory_folder;
pub mod modes;
pub mod outlived;
pub mod output;
pub(crate) mod pictures;
pub mod private_files;
pub mod process;
pub mod providers;
pub mod redact;
pub mod rich_items;
pub use misty_core::run_env;
pub mod shared_seed;
pub mod transport;
pub mod turn_book;
pub mod turn_runner;
pub mod usage;

pub use engine::{AcpFlavor, EngineKind};
pub use harness::{EngineSession, Provider};
pub use ids::{ItemId, NativeRef, RequestId, ThreadId, TurnId};
pub use item_store::ItemStore;
pub use items::{Item, ItemBody, ItemStatus};
pub use output::{EngineOutput, Failure, FailureClass, OutputSink};

/// A lock that another thread's panic leaves usable.
pub(crate) fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The text in a field, if there is any.
pub(crate) fn text<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value[key]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}
