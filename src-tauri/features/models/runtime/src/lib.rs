//! Open models on this computer: embeddings for text and for pictures and the words that find them,
//! a picture's caption, and a voice that speaks text, run in `misty-models`, a helper confined to its model folder with no network. Each model comes
//! with its [`Recipe`] from the registry, so any model that fits one runs without a new Misty. The
//! app talks to the helper through [`ModelsClient`]; the helper reads [`protocol`] frames.

pub mod protocol;
pub mod recipe;

pub use recipe::{CaptionRecipe, PictureRecipe, Pooling, Recipe, SpeechRecipe, TextRecipe, Voice};

#[cfg(feature = "client")]
mod client;

#[cfg(feature = "client")]
pub use client::{use_helper, Locate, ModelsClient};

pub fn reason(code: &str) -> String {
    match code {
        "missing" => "The models helper isn't installed with this copy of Misty.".into(),
        "model" => "The model couldn't be opened. Download it again in Explore.".into(),
        "not_open" => "No model is open in the models helper.".into(),
        "picture" => "That picture couldn't be read.".into(),
        "text" => "That text couldn't be read by the model.".into(),
        "voice" => "That isn't one of this voice model's voices.".into(),
        "kind" => "This model can't do that.".into(),
        _ => "The models helper stopped before it finished.".into(),
    }
}
