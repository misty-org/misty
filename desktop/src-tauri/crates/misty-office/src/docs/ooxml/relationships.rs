use crate::docs::ooxml::discovery::for_each_metadata_element;
use crate::docs::ooxml::error::PackageError;

pub(crate) const OFFICE_DOCUMENT_REL_TRANSITIONAL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
pub(crate) const OFFICE_DOCUMENT_REL_STRICT: &str =
    "http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetMode {
    Internal,
    External,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentRelationship {
    pub id: String,
    pub relationship_type: String,
    pub target: String,
    pub target_mode: TargetMode,
    pub resolved_part: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Relationship {
    pub(crate) id: String,
    pub(crate) rel_type: String,
    pub(crate) target: String,
    pub(crate) external: bool,
}

pub(crate) fn parse_relationships(
    bytes: &[u8],
    part: &'static str,
) -> Result<Vec<Relationship>, PackageError> {
    let mut out = Vec::new();
    for_each_metadata_element(bytes, part, |name, attribute| {
        if name == b"Relationship" {
            let mut id = None;
            let mut rel_type = None;
            let mut target = None;
            let mut external = false;
            attribute(&mut |key, value| match key {
                b"Id" => id = Some(value.to_owned()),
                b"Type" => rel_type = Some(value.to_owned()),
                b"Target" => target = Some(value.to_owned()),
                b"TargetMode" => external = value.eq_ignore_ascii_case("External"),
                _ => {}
            })?;
            if let (Some(rel_type), Some(target)) = (rel_type, target) {
                out.push(Relationship {
                    id: id.unwrap_or_default(),
                    rel_type,
                    target,
                    external,
                });
            }
        }
        Ok(())
    })?;
    Ok(out)
}

pub(crate) fn is_office_document_type(rel_type: &str) -> bool {
    rel_type == OFFICE_DOCUMENT_REL_TRANSITIONAL || rel_type == OFFICE_DOCUMENT_REL_STRICT
}

pub(crate) fn resolve_relative_target(base: &[String], target: &str) -> Option<String> {
    if target.is_empty() || target.contains('\\') || target.contains('\0') {
        return None;
    }
    let (mut segments, body) = match target.strip_prefix('/') {
        Some(absolute) => (Vec::new(), absolute),
        None => (base.to_vec(), target),
    };
    for segment in body.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            other => segments.push(other.to_owned()),
        }
    }
    if segments.is_empty() {
        return None;
    }
    Some(segments.join("/"))
}

pub(crate) fn parent_segments(part: &str) -> Vec<String> {
    match part.rsplit_once('/') {
        Some((directory, _)) => directory.split('/').map(str::to_owned).collect(),
        None => Vec::new(),
    }
}

pub(crate) fn relationship_part_name(part: &str) -> String {
    let (directory, name) = match part.rsplit_once('/') {
        Some((directory, name)) => (Some(directory), name),
        None => (None, part),
    };
    match directory {
        Some(directory) => format!("{directory}/_rels/{name}.rels"),
        None => format!("_rels/{name}.rels"),
    }
}
