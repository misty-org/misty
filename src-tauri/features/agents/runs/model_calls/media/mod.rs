mod embedding;
mod google_embedding;
mod http;
mod openai_embedding;

pub use embedding::{
    embed_many, resolve_embedding_model, EmbedManyResult, EmbedResponse, EmbeddingModel,
};
