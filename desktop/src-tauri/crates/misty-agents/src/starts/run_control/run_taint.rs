//! What a run read before its agent said a word, noted for the rules on what may leave it. Misty's own tools in the app
//! read the same notes.

use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::params;

pub const PRIVATE: &str = "private";

/// Outside text that was read in the app.
pub const FROM_OUTSIDE: &str = "from_outside";

pub const NAME_PREFIX: &str = "outside:";

pub fn mark(store: &Store, runs: &[String], kind: &str) -> rusqlite::Result<()> {
    let connection = store.connect()?;
    for run in runs {
        connection.execute(
            "INSERT OR REPLACE INTO agent_run_taint (run_id, kind, updated_at) VALUES (?1, ?2, ?3)",
            params![run, kind, now_ms()],
        )?;
    }
    Ok(())
}

pub fn note_outside(store: &Store, family: &[String], from: &str) {
    let _ = mark(store, family, FROM_OUTSIDE);
    let _ = mark(store, family, &format!("{NAME_PREFIX}{from}"));
}

/// The person's own memory, notes or earlier chats were read into the run.
pub fn note_memory(store: &Store, family: &[String]) {
    let _ = mark(store, family, PRIVATE);
}

/// The page the person has open was read into the run. It is theirs, and what a website says is someone else's.
pub fn note_on_page(store: &Store, family: &[String], site: &str) {
    let _ = mark(store, family, PRIVATE);
    if !site.is_empty() {
        note_outside(store, family, site);
    }
}
