//! Inline and block body content for the normalized schema v0 model.

use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

/// Inline formatting represented in deterministic enum order.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Bold text.
    Bold,
    /// Italic text.
    Italic,
    /// Underlined text.
    Underline,
    /// Struck-through text.
    Strike,
}
