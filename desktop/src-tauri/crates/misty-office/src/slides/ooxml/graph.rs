use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::slides::package::{Package, PackageError, PartEdits, Salvaged, part_entry_key, salvage};

use crate::slides::ooxml::content_types::{CONTENT_TYPES_PART, ContentTypes};
use crate::slides::ooxml::error::OoxmlError;
use crate::slides::ooxml::limits::OoxmlLimits;
use crate::slides::ooxml::mce::{Compatibility, resolve_compatibility};
use crate::slides::ooxml::namespaces::{to_strict, to_transitional};
use crate::slides::ooxml::part_name::{PartIndex, entry_key, part_name_key};
use crate::slides::ooxml::recovery::Repair;
use crate::slides::ooxml::rels::{
    ExternalKind, Relationship, TargetMode, classify_external, parse_relationships, rels_part_for,
    resolve_internal, source_of_rels,
};
use crate::slides::ooxml::repair::{
    Repaired, STRICT_RELS, TRANSITIONAL_RELS, chain_is_broken, entry_is_good, part_needs_repair,
    repair_package,
};
use crate::slides::ooxml::xml::{XmlTree, walk, wrong_root};

const OFFICE_RELS_2006: &str = "http://schemas.microsoft.com/office/2006/relationships/";
const SIGNATURE_ORIGIN: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin";
const COMPOUND_FILE_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

const PML: &str = "application/vnd.openxmlformats-officedocument.presentationml.";
const PPT_MACRO: &str = "application/vnd.ms-powerpoint.";

const MICROSOFT_MEDIA_RELS: &[&str] = &[
    "http://schemas.microsoft.com/office/2007/relationships/media",
    "http://schemas.microsoft.com/office/2017/04/relationships/track",
];

const MICROSOFT_READ_RELS: &[&str] = &[
    "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing",
    "http://schemas.microsoft.com/office/2014/relationships/chartEx",
    "http://schemas.microsoft.com/office/2011/relationships/chartStyle",
    "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle",
    "http://schemas.microsoft.com/office/2018/10/relationships/comments",
    "http://schemas.microsoft.com/office/2018/10/relationships/authors",
];

const KNOWN_RELS: &[&str] = &[
    "officeDocument",
    "extended-properties",
    "custom-properties",
    "extendedProperties",
    "customProperties",
    "metadata/thumbnail",
    "slide",
    "slideLayout",
    "slideMaster",
    "notesSlide",
    "notesMaster",
    "handoutMaster",
    "presProps",
    "viewProps",
    "tableStyles",
    "tags",
    "theme",
    "themeOverride",
    "comments",
    "commentAuthors",
    "slideUpdateInfo",
    "slideUpdateUrl",
    "image",
    "audio",
    "video",
    "movie",
    "hyperlink",
    "chart",
    "chartUserShapes",
    "diagramData",
    "diagramLayout",
    "diagramQuickStyle",
    "diagramColors",
    "oleObject",
    "package",
    "control",
    "font",
    "customXml",
    "customXmlProps",
    "printerSettings",
    "vmlDrawing",
    "htmlPubSaveAs",
    "attachedTemplate",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conformance {
    Transitional,
    Strict,
}

impl Conformance {
    pub fn spell(self, uri: &str) -> &str {
        match self {
            Self::Transitional => to_transitional(uri),
            Self::Strict => to_strict(uri),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentationKind {
    Presentation,
    Slideshow,
    Template,
    MacroPresentation,
    MacroSlideshow,
    MacroTemplate,
}

impl PresentationKind {
    fn from_content_type(ct: &str) -> Option<Self> {
        Some(
            match ct
                .strip_prefix(PML)
                .or_else(|| ct.strip_prefix(PPT_MACRO))?
            {
                "presentation.main+xml" => Self::Presentation,
                "slideshow.main+xml" => Self::Slideshow,
                "template.main+xml" => Self::Template,
                "presentation.macroEnabled.main+xml" => Self::MacroPresentation,
                "slideshow.macroEnabled.main+xml" => Self::MacroSlideshow,
                "template.macroEnabled.main+xml" => Self::MacroTemplate,
                _ => return None,
            },
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FindingKind {
    ExternalContent(ExternalKind),
    UnsafeLink(ExternalKind),
    TargetEscapesPackage,
    DanglingTarget,
    OrphanPart,
    UndeclaredContentType,
    UnknownRelationshipType,
    MacroProject,
    Signature,
    EmbeddedObject,
    DisguisedPartName,
    MarkupCompatibility,
    /// Damage was repaired ([`RecoveryReport`](crate::slides::ooxml::RecoveryReport)).
    Repaired(Repair),
}

impl FindingKind {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ExternalContent(_) => "SLIDES-FND-0001",
            Self::UnsafeLink(_) => "SLIDES-FND-0002",
            Self::TargetEscapesPackage => "SLIDES-FND-0003",
            Self::DanglingTarget => "SLIDES-FND-0004",
            Self::OrphanPart => "SLIDES-FND-0005",
            Self::UndeclaredContentType => "SLIDES-FND-0006",
            Self::UnknownRelationshipType => "SLIDES-FND-0007",
            Self::MacroProject => "SLIDES-FND-0008",
            Self::Signature => "SLIDES-FND-0009",
            Self::EmbeddedObject => "SLIDES-FND-0010",
            Self::DisguisedPartName => "SLIDES-FND-0011",
            Self::MarkupCompatibility => "SLIDES-FND-0012",
            Self::Repaired(repair) => repair.code(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub kind: FindingKind,
    pub part: String,
    pub rel_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OpenOptions {
    pub limits: OoxmlLimits,
    pub strict: bool,
}

#[derive(Debug)]
pub struct PresentationPackage {
    package: Package,
    original: Arc<[u8]>,
    strict: bool,
    checked: BTreeSet<String>,
    prepared: bool,
    repairs: BTreeSet<Finding>,
    damaged: BTreeSet<String>,
    index: PartIndex,
    limits: OoxmlLimits,
    content_types: ContentTypes,
    main_part: String,
    kind: PresentationKind,
    conformance: Conformance,
    relationships: BTreeMap<String, Vec<Relationship>>,
    findings: Vec<Finding>,
}

impl PresentationPackage {
    pub fn open(bytes: Vec<u8>, limits: OoxmlLimits) -> Result<Self, OoxmlError> {
        Self::open_with(
            bytes,
            OpenOptions {
                limits,
                strict: false,
            },
        )
    }

    pub fn open_strict(bytes: Vec<u8>, limits: OoxmlLimits) -> Result<Self, OoxmlError> {
        Self::open_with(
            bytes,
            OpenOptions {
                limits,
                strict: true,
            },
        )
    }

    pub fn open_with(bytes: Vec<u8>, options: OpenOptions) -> Result<Self, OoxmlError> {
        let OpenOptions { limits, strict } = options;
        if bytes.starts_with(&COMPOUND_FILE_MAGIC) {
            return Err(OoxmlError::CompoundFile);
        }
        let source: Arc<[u8]> = Arc::from(bytes);
        if strict {
            let mut opened = Self::admit(Arc::clone(&source), limits)?;
            opened.strict = true;
            return Ok(opened);
        }
        let size = source.len() as u64;
        if size > limits.package.max_input_bytes {
            return Err(PackageError::InputTooLarge {
                size,
                limit: limits.package.max_input_bytes,
            }
            .into());
        }
        match Self::admit(Arc::clone(&source), limits) {
            Ok(mut opened) => {
                let names = opened.part_names();
                let broken = chain_is_broken(
                    &opened.main_part,
                    &opened.relationships,
                    &names,
                    &opened.content_types,
                );
                if broken {
                    opened.repair_now(&BTreeSet::new())?;
                }
                Ok(opened)
            }
            Err(_) => Self::recover(source, limits),
        }
    }

    fn recover(source: Arc<[u8]>, limits: OoxmlLimits) -> Result<Self, OoxmlError> {
        let mut findings = BTreeSet::new();
        let package = Package::open_shared(Arc::clone(&source), limits.package)
            .ok()
            .and_then(|mut package| package.verify_entries().then_some(package));
        let mut package = match package {
            Some(package) => package,
            None => Self::salvaged(&source, &limits, &mut findings)?,
        };
        let repaired = repair_package(&mut package, &limits, &BTreeSet::new(), usize::MAX)?;
        let mut opened = Self::from_repaired(repaired, limits, &mut findings)?;
        opened.original = source;
        Ok(opened)
    }

    fn salvaged(
        source: &[u8],
        limits: &OoxmlLimits,
        findings: &mut BTreeSet<Finding>,
    ) -> Result<Package, OoxmlError> {
        let Salvaged { image, faults, .. } = salvage(source, limits.package, |name, bytes| {
            entry_is_good(name, bytes, limits)
        })?;
        for fault in faults {
            findings.insert(Finding {
                kind: FindingKind::Repaired(Repair::Container(fault.kind)),
                part: fault.entry,
                rel_id: None,
            });
        }
        Ok(Package::open(image, limits.package)?)
    }

    fn from_repaired(
        repaired: Repaired,
        limits: OoxmlLimits,
        findings: &mut BTreeSet<Finding>,
    ) -> Result<Self, OoxmlError> {
        let Repaired {
            image,
            findings: done,
            damaged,
        } = repaired;
        findings.extend(done);
        let mut opened = Self::admit(Arc::from(image), limits)?;
        opened.prepared = true;
        opened.repairs = std::mem::take(findings);
        opened.findings.extend(opened.repairs.iter().cloned());
        opened.findings.sort();
        opened.damaged = damaged.iter().map(|n| part_entry_key(n)).collect();
        for name in opened.part_names() {
            opened.checked.insert(part_entry_key(&name));
        }
        Ok(opened)
    }

    fn repair_now(&mut self, aside: &BTreeSet<String>) -> Result<(), OoxmlError> {
        self.repair_capped(aside, usize::MAX)
    }

    fn repair_capped(&mut self, aside: &BTreeSet<String>, cap: usize) -> Result<(), OoxmlError> {
        let cancel = self.package.cancel();
        if cancel.as_ref().is_some_and(|stop| stop()) {
            return Err(OoxmlError::Package(PackageError::Cancelled {
                name: String::new(),
            }));
        }
        self.package.set_cancel(None);
        let result = self.repair_unstopped(aside, cap);
        self.package.set_cancel(cancel);
        result
    }

    fn repair_unstopped(&mut self, aside: &BTreeSet<String>, cap: usize) -> Result<(), OoxmlError> {
        let limits = self.limits;
        let mut findings = std::mem::take(&mut self.repairs);
        if !self.package.verify_entries() {
            let source = self.package.source_bytes().to_vec();
            self.package = Self::salvaged(&source, &limits, &mut findings)?;
        }
        let repaired = repair_package(&mut self.package, &limits, aside, cap)?;
        let mut opened = Self::from_repaired(repaired, limits, &mut findings)?;
        opened.original = Arc::clone(&self.original);
        opened.damaged.extend(std::mem::take(&mut self.damaged));
        *self = opened;
        Ok(())
    }

    fn admit(bytes: Arc<[u8]>, limits: OoxmlLimits) -> Result<Self, OoxmlError> {
        let original = Arc::clone(&bytes);
        let mut package = Package::open_shared(bytes, limits.package)?;
        let index = PartIndex::build(package.entry_names())?;
        let ct_name = index
            .find(CONTENT_TYPES_PART)
            .ok_or_else(|| OoxmlError::MissingPart {
                name: CONTENT_TYPES_PART.to_owned(),
            })?
            .to_owned();
        let cap = limits.max_xml_part_bytes as u64;
        let content_types =
            ContentTypes::parse(&package.read_part_capped(&ct_name, cap)?, &limits)?;

        let root_rels = read_rels(&mut package, &index, "", &limits, &mut 0)?;
        let (main_part, conformance) = find_main_part(&root_rels)?;
        let main_part = part_name_key(&main_part)
            .and_then(|key| index.find_key(&key))
            .ok_or(OoxmlError::MissingPart {
                name: main_part.clone(),
            })?
            .to_owned();

        let content_type = content_types.resolve(&main_part).unwrap_or_default();
        let kind = PresentationKind::from_content_type(content_type).ok_or(
            OoxmlError::NotAPresentation {
                part: main_part.clone(),
            },
        )?;
        let main = package.read_part_capped(&main_part, cap)?;
        walk(&main, &main_part, &limits, |e, depth| {
            if depth == 1 && e.local_name().as_ref() != b"presentation" {
                return Err(wrong_root(
                    &main_part,
                    "the root element is not presentation",
                ));
            }
            Ok(())
        })?;
        let compatibility =
            checked_compatibility(&XmlTree::parse(&main, &main_part, &limits)?, &main_part)?;

        let (relationships, mut findings) =
            walk_graph(&mut package, &index, &limits, &content_types)?;
        if !compatibility.nonconformances.is_empty() {
            findings.push(Finding {
                kind: FindingKind::MarkupCompatibility,
                part: main_part.clone(),
                rel_id: None,
            });
            findings.sort();
        }
        Ok(Self {
            package,
            original,
            strict: false,
            checked: BTreeSet::new(),
            prepared: false,
            repairs: BTreeSet::new(),
            damaged: BTreeSet::new(),
            index,
            limits,
            content_types,
            main_part,
            kind,
            conformance,
            relationships,
            findings,
        })
    }

    pub fn main_part(&self) -> &str {
        &self.main_part
    }

    pub fn kind(&self) -> PresentationKind {
        self.kind
    }

    pub fn conformance(&self) -> Conformance {
        self.conformance
    }

    pub fn limits(&self) -> &OoxmlLimits {
        &self.limits
    }

    pub fn content_types(&self) -> &ContentTypes {
        &self.content_types
    }

    pub fn relationships_of(&self, part: &str) -> &[Relationship] {
        self.relationships.get(part).map_or(&[], Vec::as_slice)
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn is_strict(&self) -> bool {
        self.strict
    }

    pub fn is_damaged(&self, part: &str) -> bool {
        self.damaged.contains(&part_entry_key(part))
    }

    pub fn set_part_aside(&mut self, name: &str) -> Result<(), OoxmlError> {
        self.set_parts_aside(&[name.to_owned()], usize::MAX)
    }

    pub fn set_parts_aside(&mut self, names: &[String], list_cap: usize) -> Result<(), OoxmlError> {
        if self.strict {
            return Err(OoxmlError::MissingPart {
                name: names.first().cloned().unwrap_or_default(),
            });
        }
        let mut aside = BTreeSet::new();
        for name in names {
            aside.insert(self.actual_name(name)?);
        }
        self.repair_capped(&aside, list_cap)
    }

    pub fn prepare_for_edit(&mut self) -> Result<(), OoxmlError> {
        if self.strict || self.prepared {
            return Ok(());
        }
        let sound = self.package.verify_entries() && self.xml_is_sound();
        if !sound {
            self.repair_now(&BTreeSet::new())?;
        }
        self.prepared = true;
        Ok(())
    }

    fn xml_is_sound(&mut self) -> bool {
        let limits = self.limits;
        let cap = limits.max_xml_part_bytes as u64;
        for name in self.package.entry_names() {
            let lower = name.to_ascii_lowercase();
            let is_xml = lower.ends_with(".xml") || lower.ends_with(".rels");
            if !is_xml || name.ends_with('/') || self.checked.contains(&part_entry_key(&name)) {
                continue;
            }
            let Ok(bytes) = self.package.read_part_capped(&name, cap) else {
                return false;
            };
            if part_needs_repair(&bytes, &name, &limits) {
                return false;
            }
            self.checked.insert(part_entry_key(&name));
        }
        true
    }

    pub fn base_bytes(&self) -> &[u8] {
        self.package.source_bytes()
    }

    pub fn part_names(&self) -> Vec<String> {
        self.package.entry_names()
    }

    pub fn read_part(&mut self, name: &str) -> Result<Vec<u8>, OoxmlError> {
        let actual = self.actual_name(name)?;
        match self.package.read_part(&actual) {
            Err(PackageError::NotAPackage) if !self.strict => {
                self.repair_now(&BTreeSet::new())?;
                let actual = self.actual_name(name)?;
                Ok(self.package.read_part(&actual)?)
            }
            other => Ok(other?),
        }
    }

    pub fn read_xml_part(&mut self, name: &str) -> Result<Vec<u8>, OoxmlError> {
        let actual = self.actual_name(name)?;
        let cap = self.limits.max_xml_part_bytes as u64;
        if self.strict {
            return Ok(self.package.read_part_capped(&actual, cap)?);
        }
        let key = part_entry_key(&actual);
        let first = self.package.read_part_capped(&actual, cap);
        if let Err(err @ PackageError::Cancelled { .. }) = first {
            return Err(err.into());
        }
        let good = match &first {
            Ok(bytes) => {
                self.checked.contains(&key) || !part_needs_repair(bytes, &actual, &self.limits)
            }
            Err(_) => false,
        };
        if good {
            self.checked.insert(key);
            return Ok(first?);
        }
        if self.checked.contains(&key) {
            return Ok(first?);
        }
        self.repair_now(&BTreeSet::new())?;
        let actual = self.actual_name(name)?;
        Ok(self.package.read_part_capped(&actual, cap)?)
    }

    pub fn read_part_capped(&mut self, name: &str, max: u64) -> Result<Vec<u8>, OoxmlError> {
        let actual = self.actual_name(name)?;
        Ok(self.package.read_part_capped(&actual, max)?)
    }

    pub fn read_resolved(&mut self, name: &str) -> Result<(XmlTree, Compatibility), OoxmlError> {
        let bytes = self.read_xml_part(name)?;
        let actual = self.actual_name(name)?;
        let tree = XmlTree::parse(&bytes, &actual, &self.limits)?;
        let compatibility = checked_compatibility(&tree, &actual)?;
        Ok((tree, compatibility))
    }

    fn actual_name(&self, name: &str) -> Result<String, OoxmlError> {
        self.index
            .find(name)
            .map(str::to_owned)
            .ok_or_else(|| OoxmlError::MissingPart {
                name: name.to_owned(),
            })
    }

    pub fn set_cancel(&mut self, cancel: Option<crate::slides::package::Cancel>) {
        self.package.set_cancel(cancel);
    }

    pub fn save_unedited(&self) -> Vec<u8> {
        self.original.to_vec()
    }

    pub fn save_with(&mut self, edits: &PartEdits) -> Result<Vec<u8>, OoxmlError> {
        if edits.is_empty() {
            return Ok(self.save_unedited());
        }
        self.prepare_for_edit()?;
        Ok(self.package.rewrite(edits)?)
    }
}

fn checked_compatibility(tree: &XmlTree, part: &str) -> Result<Compatibility, OoxmlError> {
    let compatibility = resolve_compatibility(tree);
    match compatibility.must_understand.iter().next() {
        Some(_) => Err(OoxmlError::MustUnderstand {
            part: part.to_owned(),
        }),
        None => Ok(compatibility),
    }
}

fn find_main_part(root: &[Relationship]) -> Result<(String, Conformance), OoxmlError> {
    let missing = || OoxmlError::MissingPart {
        name: "main document relationship".to_owned(),
    };
    let main = root
        .iter()
        .find_map(|r| {
            let conformance = match r.rel_type.strip_suffix("officeDocument")? {
                TRANSITIONAL_RELS => Conformance::Transitional,
                STRICT_RELS => Conformance::Strict,
                _ => return None,
            };
            (r.mode == TargetMode::Internal).then_some((r, conformance))
        })
        .ok_or_else(missing)?;
    let part = resolve_internal("", &main.0.target).ok_or_else(missing)?;
    Ok((part, main.1))
}

fn read_rels(
    package: &mut Package,
    index: &PartIndex,
    part: &str,
    limits: &OoxmlLimits,
    total: &mut usize,
) -> Result<Vec<Relationship>, OoxmlError> {
    let name = rels_part_for(part);
    let Some(actual) = index.find(&name).map(str::to_owned) else {
        return Ok(Vec::new());
    };
    let xml = package.read_part_capped(&actual, limits.max_xml_part_bytes as u64)?;
    let rels = parse_relationships(&xml, &actual, limits)?;
    *total += rels.len();
    if *total > limits.max_total_relationships {
        return Err(OoxmlError::TooManyRelationships {
            limit: limits.max_total_relationships,
        });
    }
    Ok(rels)
}

type Graph = (BTreeMap<String, Vec<Relationship>>, Vec<Finding>);

fn walk_graph(
    package: &mut Package,
    index: &PartIndex,
    limits: &OoxmlLimits,
    content_types: &ContentTypes,
) -> Result<Graph, OoxmlError> {
    let mut relationships = BTreeMap::new();
    let mut findings = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::from([String::new()]);
    let mut total = 0usize;
    let mut note = |kind: FindingKind, part: &str, rel_id: Option<&str>| {
        findings.insert(Finding {
            kind,
            part: part.to_owned(),
            rel_id: rel_id.map(str::to_owned),
        });
    };

    while let Some(part) = queue.pop_front() {
        if !visited.insert(entry_key(&part)) {
            continue;
        }
        let rels = read_rels(package, index, &part, limits, &mut total)?;
        for r in &rels {
            let id = r.reportable_id();
            inspect_type(r, &part, &mut note);
            match r.mode {
                TargetMode::External => {
                    let kind = classify_external(&r.target);
                    if is_link(&r.rel_type) {
                        if !kind.is_openable_link() && kind != ExternalKind::PowerPointAction {
                            note(FindingKind::UnsafeLink(kind), &part, id);
                        }
                    } else {
                        note(FindingKind::ExternalContent(kind), &part, id);
                    }
                }
                TargetMode::Internal => {
                    if r.target.starts_with('#') {
                        continue;
                    }
                    match resolve_internal(&part, &r.target) {
                        None => note(FindingKind::TargetEscapesPackage, &part, id),
                        Some(target) => match part_name_key(&target) {
                            None => note(FindingKind::DisguisedPartName, &part, id),
                            Some(key) => match index.find_key(&key) {
                                None => note(FindingKind::DanglingTarget, &part, id),
                                Some(actual) => queue.push_back(actual.to_owned()),
                            },
                        },
                    }
                }
            }
        }
        if !rels.is_empty() {
            relationships.insert(part, rels);
        }
    }

    let content_types_key = entry_key(CONTENT_TYPES_PART);
    for name in package.entry_names() {
        let key = entry_key(&name);
        if key == content_types_key || name.ends_with('/') {
            continue;
        }
        if part_name_key(&name).is_none() {
            note(FindingKind::DisguisedPartName, &name, None);
        }
        if let Some(source) = source_of_rels(&key) {
            if !visited.contains(&source) {
                note(FindingKind::OrphanPart, &name, None);
            }
            continue;
        }
        if !visited.contains(&key) {
            note(FindingKind::OrphanPart, &name, None);
        }
        if content_types.resolve(&name).is_none() {
            note(FindingKind::UndeclaredContentType, &name, None);
        }
    }
    Ok((relationships, findings.into_iter().collect()))
}

fn suffix(rel_type: &str) -> Option<&str> {
    rel_type
        .strip_prefix(TRANSITIONAL_RELS)
        .or_else(|| rel_type.strip_prefix(STRICT_RELS))
}

fn is_link(rel_type: &str) -> bool {
    suffix(rel_type) == Some("hyperlink")
}

fn inspect_type(
    r: &Relationship,
    part: &str,
    note: &mut impl FnMut(FindingKind, &str, Option<&str>),
) {
    let id = r.reportable_id();
    match suffix(&r.rel_type) {
        Some("oleObject" | "package" | "control") => {
            note(FindingKind::EmbeddedObject, part, id);
        }
        Some(s) if KNOWN_RELS.contains(&s) => {}
        _ if r.rel_type.strip_prefix(OFFICE_RELS_2006) == Some("vbaProject") => {
            note(FindingKind::MacroProject, part, id);
        }
        _ if r.rel_type == SIGNATURE_ORIGIN => note(FindingKind::Signature, part, id),
        _ if r.rel_type.ends_with("/metadata/core-properties") => {}
        _ if r.rel_type.ends_with("/metadata/thumbnail") => {}
        _ if MICROSOFT_MEDIA_RELS.contains(&r.rel_type.as_str()) => {}
        _ if MICROSOFT_READ_RELS.contains(&r.rel_type.as_str()) => {}
        _ => note(FindingKind::UnknownRelationshipType, part, id),
    }
}
