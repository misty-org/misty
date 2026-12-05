pub use readers::text::{kind_of, Kind, MOST_FILE};

use std::future::Future;
use std::pin::Pin;

pub type Reading = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

type Reader = dyn Fn(String, Vec<u8>) -> Reading + Send + Sync;

static READER: std::sync::OnceLock<Box<Reader>> = std::sync::OnceLock::new();

pub fn set_reader(read: impl Fn(String, Vec<u8>) -> Reading + Send + Sync + 'static) {
    let _ = READER.set(Box::new(read));
}

pub async fn extract(name: &str, bytes: Vec<u8>) -> Option<String> {
    if kind_of(name) == Kind::Text {
        return readers::text::extract(name, &bytes);
    }
    match READER.get() {
        Some(read) => read(name.to_owned(), bytes).await,
        None => readers::text::extract(name, &bytes),
    }
}
