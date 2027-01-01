use std::collections::BTreeMap;

use crate::docs::model::v1::{Person, PresenceInfo};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::{attribute_value, is_true};
use crate::docs::import::report::Reporter;

const MAX_TOKEN_BYTES: usize = 64;
const MAX_IDENTITY_BYTES: usize = 255;

pub(crate) struct CommentExtended {
    pub parent_para_id: Option<String>,
    pub done: bool,
}

fn token(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    attribute_value(element, name)
        .filter(|value| !value.is_empty() && value.len() <= MAX_TOKEN_BYTES)
}

fn identity(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    attribute_value(element, name)
        .filter(|value| !value.is_empty() && value.len() <= MAX_IDENTITY_BYTES)
}

fn bump(count: &mut u64, max: u64) -> Result<(), ImportError> {
    *count += 1;
    if *count > max {
        return Err(ImportError::LimitExceeded {
            limit: "xml_elements",
        });
    }
    Ok(())
}

pub(crate) fn scan_comment_para_ids(
    xml: &[u8],
    config: ImportConfig,
) -> Result<BTreeMap<String, String>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut out = BTreeMap::new();
    let mut elements = 0_u64;
    let mut depth = 0_u64;
    let mut current: Option<(String, u64)> = None;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                let level = depth;
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                match element.local_name().as_ref() {
                    b"comment" => {
                        if let Some(id) = attribute_value(&element, b"id") {
                            current = Some((id, level));
                        }
                    }
                    b"p" => record_para(&current, level, &element, &mut out),
                    _ => {}
                }
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                if element.local_name().as_ref() == b"p" {
                    record_para(&current, depth, &element, &mut out);
                }
            }
            Event::End(element) => {
                depth = depth.saturating_sub(1);
                if element.local_name().as_ref() == b"comment" {
                    current = None;
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(out)
}

fn record_para(
    current: &Option<(String, u64)>,
    level: u64,
    element: &BytesStart<'_>,
    out: &mut BTreeMap<String, String>,
) {
    if let Some((id, comment_level)) = current
        && level == comment_level + 1
        && let Some(para_id) = token(element, b"paraId")
    {
        out.insert(id.clone(), para_id);
    }
}

pub(crate) fn parse_comments_extended(
    xml: &[u8],
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<BTreeMap<String, CommentExtended>, ImportError> {
    let mut out = BTreeMap::new();
    each_element(xml, config, |element| {
        match element.local_name().as_ref() {
            b"commentsEx" => {}
            b"commentEx" => match token(element, b"paraId") {
                Some(para_id) => {
                    let parent_para_id = token(element, b"paraIdParent");
                    let done = attribute_value(element, b"done")
                        .map(|value| is_true(Some(value.as_str())))
                        .unwrap_or(false);
                    out.insert(
                        para_id,
                        CommentExtended {
                            parent_para_id,
                            done,
                        },
                    );
                }
                None => reporter.report_invalid(b"commentEx"),
            },
            other => reporter.report(other),
        }
        Ok(())
    })?;
    Ok(out)
}

pub(crate) fn parse_comments_ids(
    xml: &[u8],
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<BTreeMap<String, String>, ImportError> {
    let mut out = BTreeMap::new();
    each_element(xml, config, |element| {
        match element.local_name().as_ref() {
            b"commentsIds" => {}
            b"commentId" => match (token(element, b"paraId"), token(element, b"durableId")) {
                (Some(para_id), Some(durable_id)) => {
                    out.insert(para_id, durable_id);
                }
                _ => reporter.report_invalid(b"commentId"),
            },
            other => reporter.report(other),
        }
        Ok(())
    })?;
    Ok(out)
}

pub(crate) fn parse_people(
    xml: &[u8],
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<Vec<Person>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut people = Vec::new();
    let mut pending: Option<Person> = None;
    let mut elements = 0_u64;
    let mut depth = 0_u64;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                match element.local_name().as_ref() {
                    b"people" => {}
                    b"person" => {
                        pending = identity(&element, b"author").map(|author| Person {
                            author,
                            presence: None,
                        });
                        if pending.is_none() {
                            reporter.report_invalid(b"person");
                        }
                    }
                    b"presenceInfo" => match pending.as_mut() {
                        Some(person) => person.presence = Some(presence(&element)),
                        None => reporter.report_invalid(b"presenceInfo"),
                    },
                    other => reporter.report(other),
                }
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                match element.local_name().as_ref() {
                    b"people" => {}
                    b"person" => match identity(&element, b"author") {
                        Some(author) => people.push(Person {
                            author,
                            presence: None,
                        }),
                        None => reporter.report_invalid(b"person"),
                    },
                    b"presenceInfo" => match pending.as_mut() {
                        Some(person) => person.presence = Some(presence(&element)),
                        None => reporter.report_invalid(b"presenceInfo"),
                    },
                    other => reporter.report(other),
                }
            }
            Event::End(element) => {
                depth = depth.saturating_sub(1);
                if element.local_name().as_ref() == b"person"
                    && let Some(person) = pending.take()
                {
                    people.push(person);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(people)
}

fn presence(element: &BytesStart<'_>) -> PresenceInfo {
    PresenceInfo {
        provider_id: identity(element, b"providerId").unwrap_or_default(),
        user_id: identity(element, b"userId").unwrap_or_default(),
    }
}

fn each_element(
    xml: &[u8],
    config: ImportConfig,
    mut visit: impl FnMut(&BytesStart<'_>) -> Result<(), ImportError>,
) -> Result<(), ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut elements = 0_u64;
    let mut depth = 0_u64;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                visit(&element)?;
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                visit(&element)?;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        buffer.clear();
    }
    Ok(())
}
