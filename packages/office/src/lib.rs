//! Docs, Sheets and Slides sessions: a file opened, edited, undone and saved. The desktop app calls
//! these from its commands and the phone app through [`phone`], so both edit a file the same way.

pub mod docs;
#[cfg(feature = "phone")]
pub mod phone;
pub mod sheets;
pub mod slides;
