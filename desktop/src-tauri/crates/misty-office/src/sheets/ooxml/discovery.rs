use crate::sheets::package::Package;

use crate::sheets::ooxml::error::OoxmlError;
use crate::sheets::ooxml::limits::OoxmlLimits;
use std::collections::BTreeMap;

use crate::sheets::ooxml::opc::{
    Relationship, attr_value, parse_relationships, parse_sheet_refs, rels_part_for, resolve_target,
};

const ROOT_RELS: &str = "_rels/.rels";
const OFFICE_DOCUMENT_SUFFIX: &str = "/officeDocument";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetEntry {
    pub name: String,
    pub sheet_id: u32,
    pub part: String,
    pub state: String,
}

#[derive(Debug, Clone, Default)]
pub struct ContentTypes {
    overrides: BTreeMap<String, String>,
    defaults: BTreeMap<String, String>,
}

impl ContentTypes {
    pub fn resolve(&self, part: &str) -> Option<&str> {
        if let Some(ct) = self.overrides.get(&normalize_part_name(part)) {
            return Some(ct.as_str());
        }
        self.defaults.get(&extension_of(part)?).map(String::as_str)
    }
}

fn extension_of(part: &str) -> Option<String> {
    let last = part.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    Some(ext.to_ascii_lowercase())
}

fn normalize_part_name(name: &str) -> String {
    name.trim_start_matches('/').to_ascii_lowercase()
}

#[derive(Debug)]
pub struct SpreadsheetPackage {
    package: Package,
    workbook_part: String,
    sheets: Vec<SheetEntry>,
    limits: OoxmlLimits,
}

impl SpreadsheetPackage {
    pub fn open(bytes: Vec<u8>, limits: OoxmlLimits) -> Result<Self, OoxmlError> {
        let mut package = Package::open(bytes, limits.package)?;

        let root_rels = read_required(&mut package, ROOT_RELS)?;
        let relationships = parse_relationships(&root_rels, &limits)?;
        let office = relationships
            .iter()
            .find(|r| r.rel_type.ends_with(OFFICE_DOCUMENT_SUFFIX))
            .ok_or_else(|| OoxmlError::UnresolvableRelationship {
                id: OFFICE_DOCUMENT_SUFFIX.to_owned(),
            })?;
        let workbook_part = resolve_target("", &office.target);

        let workbook_xml = read_required(&mut package, &workbook_part)?;
        let sheet_refs = parse_sheet_refs(&workbook_xml, &limits)?;

        let workbook_rels_part = rels_part_for(&workbook_part);
        let workbook_rels_xml = read_required(&mut package, &workbook_rels_part)?;
        let workbook_rels = parse_relationships(&workbook_rels_xml, &limits)?;

        let mut sheets = Vec::with_capacity(sheet_refs.len());
        for sheet_ref in sheet_refs {
            let rel = workbook_rels
                .iter()
                .find(|r| r.id == sheet_ref.rel_id)
                .ok_or_else(|| OoxmlError::UnresolvableRelationship {
                    id: sheet_ref.rel_id.clone(),
                })?;
            sheets.push(SheetEntry {
                name: sheet_ref.name,
                sheet_id: sheet_ref.sheet_id,
                part: resolve_target(&workbook_part, &rel.target),
                state: sheet_ref.state,
            });
        }

        Ok(Self {
            package,
            workbook_part,
            sheets,
            limits,
        })
    }

    pub fn limits(&self) -> &OoxmlLimits {
        &self.limits
    }

    pub fn workbook_part(&self) -> &str {
        &self.workbook_part
    }

    pub fn sheets(&self) -> &[SheetEntry] {
        &self.sheets
    }

    pub fn contains(&self, name: &str) -> bool {
        self.package.contains(name)
    }

    pub fn read_part(&mut self, name: &str) -> Result<Vec<u8>, OoxmlError> {
        Ok(self.package.read_part(name)?)
    }

    pub fn related_part(
        &mut self,
        part: &str,
        rel_type_suffix: &str,
        limits: &OoxmlLimits,
    ) -> Result<Option<String>, OoxmlError> {
        let rels_part = rels_part_for(part);
        if !self.package.contains(&rels_part) {
            return Ok(None);
        }
        let xml = self.package.read_part(&rels_part)?;
        let target = parse_relationships(&xml, limits)?
            .into_iter()
            .find(|r| r.rel_type.ends_with(rel_type_suffix))
            .map(|r| resolve_target(part, &r.target));
        Ok(target)
    }

    pub fn relationships_of(
        &mut self,
        part: &str,
        limits: &OoxmlLimits,
    ) -> Result<Vec<Relationship>, OoxmlError> {
        let rels_part = rels_part_for(part);
        if !self.package.contains(&rels_part) {
            return Ok(Vec::new());
        }
        let xml = self.package.read_part(&rels_part)?;
        parse_relationships(&xml, limits)
    }

    pub fn content_types(&mut self) -> Result<ContentTypes, OoxmlError> {
        let mut out = ContentTypes::default();
        if !self.package.contains("[Content_Types].xml") {
            return Ok(out);
        }
        let xml = self.package.read_part("[Content_Types].xml")?;
        let mut reader = quick_xml::Reader::from_reader(xml.as_slice());
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(quick_xml::events::Event::Start(ref e))
                | Ok(quick_xml::events::Event::Empty(ref e))
                    if e.local_name().as_ref() == b"Override" =>
                {
                    let name = attr_value(e, b"PartName")?;
                    let ct = attr_value(e, b"ContentType")?;
                    if let (Some(name), Some(ct)) = (name, ct) {
                        out.overrides.insert(normalize_part_name(&name), ct);
                    }
                }
                Ok(quick_xml::events::Event::Start(ref e))
                | Ok(quick_xml::events::Event::Empty(ref e))
                    if e.local_name().as_ref() == b"Default" =>
                {
                    let ext = attr_value(e, b"Extension")?;
                    let ct = attr_value(e, b"ContentType")?;
                    if let (Some(ext), Some(ct)) = (ext, ct) {
                        out.defaults.insert(ext.to_ascii_lowercase(), ct);
                    }
                }
                Ok(quick_xml::events::Event::Eof) | Err(_) => break,
                _ => {}
            }
            buf.clear();
        }
        Ok(out)
    }
}

fn read_required(package: &mut Package, name: &str) -> Result<Vec<u8>, OoxmlError> {
    package
        .read_part(name)
        .map_err(|_| OoxmlError::MissingPart {
            name: name.to_owned(),
        })
}
