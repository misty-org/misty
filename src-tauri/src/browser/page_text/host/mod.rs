#[cfg(test)]
use futures_util::future::BoxFuture;
#[cfg(test)]
use ::documents::page::{
    protocol::{decode_answer, encode_request, ProtocolError, MAX_ANSWER_BYTES},
    readable::{readable_page, ReadableError, ReadablePage},
};

#[cfg(test)]
use protocol::worker::{Priority, Service};

#[cfg(test)]
const TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

#[cfg(all(test, target_os = "macos"))]
#[path = "macos_tests.rs"]
mod tests;

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageReadError {
    NoDocumentElement,
    Reader(String),
}

#[cfg(test)]
pub(crate) trait PageReader: Send + Sync {
    fn read<'a>(
        &'a self,
        html: &'a str,
        content_type: &'a str,
        question: &'a str,
        limit: usize,
    ) -> BoxFuture<'a, Result<ReadablePage, PageReadError>>;
}

#[cfg(test)]
pub(crate) struct InProcessPageReader;

#[cfg(test)]
impl PageReader for InProcessPageReader {
    fn read<'a>(
        &'a self,
        html: &'a str,
        content_type: &'a str,
        question: &'a str,
        limit: usize,
    ) -> BoxFuture<'a, Result<ReadablePage, PageReadError>> {
        Box::pin(async move {
            readable_page(html, content_type, question, limit).map_err(|error| match error {
                ReadableError::NoDocumentElement => PageReadError::NoDocumentElement,
            })
        })
    }
}

#[cfg(test)]
async fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
    crate::app::workers::exchange(
        Service::ReadPage,
        Priority::Normal,
        input,
        MAX_ANSWER_BYTES,
        TIME_LIMIT,
    )
    .await
}

#[cfg(test)]
pub(crate) struct ConfinedPageReader;

#[cfg(test)]
async fn read(
    html: &str,
    content_type: &str,
    question: &str,
    limit: usize,
) -> Result<ReadablePage, PageReadError> {
    let refused = |what: &str| PageReadError::Reader(what.to_owned());
    let input = encode_request(html, content_type, question, limit)
        .map_err(|_| refused("the page is over the reader's limit"))?;
    let output = run(input).await.map_err(PageReadError::Reader)?;
    match decode_answer(&output) {
        Ok(Ok(page)) => Ok(page),
        Ok(Err(ReadableError::NoDocumentElement)) => Err(PageReadError::NoDocumentElement),
        Err(ProtocolError::TooLarge) => Err(refused("the reader's answer is over its limit")),
        Err(ProtocolError::Refused) => Err(refused("the reader refused its input")),
        Err(ProtocolError::Unreadable) => Err(refused("the reader's answer didn't read")),
    }
}

#[cfg(test)]
impl PageReader for ConfinedPageReader {
    fn read<'a>(
        &'a self,
        html: &'a str,
        content_type: &'a str,
        question: &'a str,
        limit: usize,
    ) -> BoxFuture<'a, Result<ReadablePage, PageReadError>> {
        Box::pin(read(html, content_type, question, limit))
    }
}
