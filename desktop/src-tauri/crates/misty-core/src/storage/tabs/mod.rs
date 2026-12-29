#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

pub mod document;
pub mod local;
pub mod recovery;
mod recovery_pending;
pub mod sealed;
pub mod transport;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Invalid data")]
    Invalid,
    #[error("Identity did not match")]
    Identity,
    #[error("Could not open data saved by an older version")]
    Unlock,
    #[error("Data exceeds the supported size")]
    TooLarge,
    #[error("A newer copy was saved first")]
    Sequence,
    #[error("OS-protected key storage is unavailable")]
    SecureStorage,
    #[error("Local recovery files are unavailable")]
    Recovery,
    #[error("Local storage is unavailable")]
    Storage(#[from] rusqlite::Error),
    #[error("Data could not be encoded")]
    Encoding(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

fn has_column(connection: &rusqlite::Connection, table: &str, column: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
        [table, column],
        |row| row.get(0),
    )?)
}
