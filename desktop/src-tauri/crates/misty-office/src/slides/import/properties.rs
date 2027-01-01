use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::rc::Rc;

use crate::slides::model::properties::{
    AppProperties, ArrayBaseType, CoreProperties, CustomProperties, CustomProperty, Float32,
    Float64, Keyword, Keywords, Lexical, Variant, VectorBaseType, VtArray, VtVector, W3cDateTime,
    trim_xml,
};
use crate::slides::ooxml::{ElementId, OoxmlError, XmlTree};

use crate::slides::import::schema_names::NAMES;
use crate::slides::import::text::TextLimits;

pub mod ns {
    pub const PML: &[&str] = &[
        "http://schemas.openxmlformats.org/presentationml/2006/main",
        "http://purl.oclc.org/ooxml/presentationml/main",
    ];
    pub const DML: &[&str] = &[
        "http://schemas.openxmlformats.org/drawingml/2006/main",
        "http://purl.oclc.org/ooxml/drawingml/main",
    ];
    pub const REL: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
        "http://purl.oclc.org/ooxml/officeDocument/relationships",
    ];
    pub const EP: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties",
        "http://purl.oclc.org/ooxml/officeDocument/extendedProperties",
    ];
    pub const CP: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties",
        "http://purl.oclc.org/ooxml/officeDocument/customProperties",
    ];
    pub const VT: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes",
        "http://purl.oclc.org/ooxml/officeDocument/docPropsVTypes",
    ];
    pub const CORE: &[&str] =
        &["http://schemas.openxmlformats.org/package/2006/metadata/core-properties"];
    pub const DC: &[&str] = &["http://purl.org/dc/elements/1.1/"];
    pub const DCTERMS: &[&str] = &["http://purl.org/dc/terms/"];
    pub const XSI: &[&str] = &["http://www.w3.org/2001/XMLSchema-instance"];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportLimits {
    pub max_slides: usize,
    pub max_masters: usize,
    pub max_custom_shows: usize,
    pub max_custom_show_slides: usize,
    pub max_embedded_fonts: usize,
    pub max_customer_data: usize,
    pub max_guides: usize,
    pub max_custom_properties: usize,
    pub max_keywords: usize,
    pub max_variant_items: usize,
    pub max_variant_depth: usize,
    pub max_value_bytes: usize,
    pub max_findings: usize,
    pub text: TextLimits,
    pub graphic: crate::slides::import::diagram::GraphicLimits,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            max_slides: 100_000,
            max_masters: 10_000,
            max_custom_shows: 10_000,
            max_custom_show_slides: 500_000,
            max_embedded_fonts: 4_096,
            max_customer_data: 100_000,
            max_guides: 65_536,
            max_custom_properties: 100_000,
            max_keywords: 100_000,
            max_variant_items: 1_000_000,
            max_variant_depth: 16,
            max_value_bytes: 16 << 20,
            max_findings: 10_000,
            text: TextLimits::default(),
            graphic: crate::slides::import::diagram::GraphicLimits::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextBound {
    ParagraphsInBody,
    RunsInParagraph,
    ParagraphsInPart,
    RunsInPart,
    TabStops,
}

impl TextBound {
    pub fn code(self) -> &'static str {
        match self {
            Self::ParagraphsInBody => "SLIDES-TXT-0001",
            Self::RunsInParagraph => "SLIDES-TXT-0002",
            Self::ParagraphsInPart => "SLIDES-TXT-0003",
            Self::RunsInPart => "SLIDES-TXT-0004",
            Self::TabStops => "SLIDES-TXT-0005",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::ParagraphsInBody => "paragraphs in a text body",
            Self::RunsInParagraph => "runs in a paragraph",
            Self::ParagraphsInPart => "paragraphs in the part",
            Self::RunsInPart => "runs in the part",
            Self::TabStops => "tab stops in a list",
        }
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum ImportError {
    Ooxml(OoxmlError),
    TooMany {
        what: &'static str,
        part: String,
        limit: usize,
    },
    ValueTooLong {
        part: String,
        limit: usize,
    },
    WrongRoot {
        part: String,
        expected: &'static str,
    },
    TextBound {
        bound: TextBound,
        part: String,
        limit: usize,
    },
}

impl ImportError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Ooxml(err) => err.code(),
            Self::TooMany { .. } => "SLIDES-IMP-0001",
            Self::ValueTooLong { .. } => "SLIDES-IMP-0002",
            Self::WrongRoot { .. } => "SLIDES-IMP-0003",
            Self::TextBound { bound, .. } => bound.code(),
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ooxml(err) => write!(f, "{err}"),
            Self::TooMany { what, part, limit } => {
                write!(
                    f,
                    "[{}] {part:?}: {what} over the limit {limit}",
                    self.code()
                )
            }
            Self::ValueTooLong { part, limit } => {
                write!(f, "[{}] {part:?}: a value over {limit} bytes", self.code())
            }
            Self::WrongRoot { part, expected } => {
                write!(f, "[{}] {part:?}: root is not {expected}", self.code())
            }
            Self::TextBound { bound, part, limit } => {
                write!(
                    f,
                    "[{}] {part:?}: {} over the limit {limit}",
                    self.code(),
                    bound.what()
                )
            }
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ooxml(err) => Some(err),
            _ => None,
        }
    }
}

impl From<OoxmlError> for ImportError {
    fn from(err: OoxmlError) -> Self {
        Self::Ooxml(err)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImportFindingKind {
    MalformedValue,
    OutOfRange,
    MissingRequired,
    DuplicateElement,
    DuplicateId,
    DanglingRelationship,
    WrongRelationship,
    UnresolvedReference,
    CountMismatch,
    RetainedElement,
    RetainedAttribute,
    UnreadablePart,
    DuplicateRelationship,
    UnusableRelationship,
    FindingsTruncated,
    Drawing(crate::slides::import::drawing::DrawingFinding),
    Table(crate::slides::import::table::TableFinding),
    Media(crate::slides::import::media::MediaFinding),
    Color(crate::slides::import::color::FindingKind),
    Review(crate::slides::import::comment::ReviewFinding),
    Graphic(crate::slides::import::diagram::GraphicFinding),
    Timing(crate::slides::import::timing::TimingFinding),
    Chart(crate::slides::import::chart::ChartFinding),
}

impl ImportFindingKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::MalformedValue => "SLIDES-IMF-0001",
            Self::OutOfRange => "SLIDES-IMF-0002",
            Self::MissingRequired => "SLIDES-IMF-0003",
            Self::DuplicateElement => "SLIDES-IMF-0004",
            Self::DuplicateId => "SLIDES-IMF-0005",
            Self::DanglingRelationship => "SLIDES-IMF-0006",
            Self::WrongRelationship => "SLIDES-IMF-0007",
            Self::UnresolvedReference => "SLIDES-IMF-0008",
            Self::CountMismatch => "SLIDES-IMF-0009",
            Self::RetainedElement => "SLIDES-IMF-0010",
            Self::RetainedAttribute => "SLIDES-IMF-0011",
            Self::UnreadablePart => "SLIDES-IMF-0012",
            Self::DuplicateRelationship => "SLIDES-IMF-0013",
            Self::UnusableRelationship => "SLIDES-IMF-0014",
            Self::FindingsTruncated => "SLIDES-IMF-0015",
            Self::Drawing(finding) => finding.code(),
            Self::Table(finding) => finding.code(),
            Self::Media(finding) => finding.code(),
            Self::Color(finding) => finding.code(),
            Self::Review(finding) => finding.code(),
            Self::Graphic(finding) => finding.code(),
            Self::Timing(finding) => finding.code(),
            Self::Chart(finding) => finding.code(),
        }
    }
}

pub const UNKNOWN_NAME: &str = "(unknown)";

pub(crate) fn reportable_name(name: &str) -> &str {
    const PREFIXES: [&str; 12] = [
        "a", "c", "cp", "dc", "dcterms", "dgm", "mc", "p", "pic", "r", "vt", "xsi",
    ];
    let (prefix, local) = match name.split_once(':') {
        Some((prefix, local)) => (Some(prefix), local),
        None => (None, name),
    };
    let known = prefix.is_none_or(|p| PREFIXES.contains(&p)) && NAMES.binary_search(&local).is_ok();
    if known || name.is_empty() {
        name
    } else {
        UNKNOWN_NAME
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportFinding {
    pub kind: ImportFindingKind,
    pub part: String,
    pub element: String,
    pub attribute: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Findings {
    items: BTreeSet<ImportFinding>,
    limit: usize,
}

impl Findings {
    pub fn new(limit: usize) -> Self {
        Self {
            items: BTreeSet::new(),
            limit,
        }
    }

    pub fn note(
        &mut self,
        kind: ImportFindingKind,
        part: &str,
        element: &str,
        attribute: Option<&str>,
    ) {
        self.insert(ImportFinding {
            kind,
            part: part.to_owned(),
            element: reportable_name(element).to_owned(),
            attribute: attribute.map(|a| reportable_name(a).to_owned()),
        });
    }

    pub(crate) fn note_role(&mut self, kind: ImportFindingKind, part: &str, role: &str) {
        self.insert(ImportFinding {
            kind,
            part: part.to_owned(),
            element: role.to_owned(),
            attribute: None,
        });
    }

    fn insert(&mut self, finding: ImportFinding) {
        if self.items.len() < self.limit {
            self.items.insert(finding);
        } else if !self.items.contains(&finding) {
            self.items.insert(ImportFinding {
                kind: ImportFindingKind::FindingsTruncated,
                part: String::new(),
                element: String::new(),
                attribute: None,
            });
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &ImportFinding> {
        self.items.iter()
    }

    pub fn has(&self, kind: ImportFindingKind, element: &str) -> bool {
        self.items
            .iter()
            .any(|f| f.kind == kind && f.element == element)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Scope(Rc<Vec<(String, String)>>);

impl Scope {
    pub fn uri(&self, prefix: &str) -> Option<&str> {
        if prefix == "xml" {
            return Some("http://www.w3.org/XML/1998/namespace");
        }
        self.0
            .iter()
            .rev()
            .find(|(p, _)| p == prefix)
            .map(|(_, u)| u.as_str())
            .filter(|u| !u.is_empty())
    }

    pub fn prefix_for(&self, uris: &[&str], for_attribute: bool) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .map(|(p, _)| p.as_str())
            .filter(|p| !(for_attribute && p.is_empty()))
            .find(|p| self.uri(p).is_some_and(|u| uris.contains(&u)))
    }
}

#[derive(Debug, Clone)]
pub struct Elem {
    pub id: ElementId,
    pub local: String,
    pub uri: Option<String>,
    pub scope: Scope,
    attrs: Vec<(String, String)>,
}

impl Elem {
    pub fn read(
        tree: &XmlTree,
        id: ElementId,
        parent: &Scope,
        part: &str,
    ) -> Result<Self, OoxmlError> {
        let attrs = tree.attributes(id, part)?;
        let declared = attrs
            .iter()
            .filter_map(|(k, v)| {
                let prefix = match k.as_str() {
                    "xmlns" => "",
                    other => other.strip_prefix("xmlns:")?,
                };
                Some((prefix.to_owned(), v.clone()))
            })
            .collect::<Vec<_>>();
        let scope = if declared.is_empty() {
            parent.clone()
        } else {
            let mut all = parent.0.as_ref().clone();
            all.extend(declared);
            Scope(Rc::new(all))
        };
        let qualified = tree.qualified_name(id);
        let (prefix, local) = qualified.split_once(':').unwrap_or(("", qualified));
        let uri = scope.uri(prefix).map(str::to_owned);
        let local = local.to_owned();
        Ok(Self {
            id,
            local,
            uri,
            scope,
            attrs,
        })
    }

    pub fn root(tree: &XmlTree, part: &str) -> Result<Self, OoxmlError> {
        Self::read(tree, tree.root(), &Scope::default(), part)
    }

    pub fn children(&self, tree: &XmlTree, part: &str) -> Result<Vec<Self>, OoxmlError> {
        tree.child_elements(self.id)
            .into_iter()
            .map(|c| Self::read(tree, c, &self.scope, part))
            .collect()
    }

    pub fn first_child(
        &self,
        tree: &XmlTree,
        part: &str,
        uris: &[&str],
        local: &str,
    ) -> Result<Option<Self>, OoxmlError> {
        for c in tree.child_elements(self.id) {
            let child = Self::read(tree, c, &self.scope, part)?;
            if child.is(uris, local) {
                return Ok(Some(child));
            }
        }
        Ok(None)
    }

    pub fn is(&self, uris: &[&str], local: &str) -> bool {
        self.local == local && self.in_namespace(uris)
    }

    pub fn in_namespace(&self, uris: &[&str]) -> bool {
        self.uri.as_deref().is_some_and(|u| uris.contains(&u))
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn take(&mut self, name: &str) -> Option<String> {
        let at = self.attrs.iter().position(|(k, _)| k == name)?;
        Some(self.attrs.remove(at).1)
    }

    pub fn take_ns(&mut self, uris: &[&str], local: &str) -> Option<String> {
        let at = self.attrs.iter().position(|(k, _)| {
            k.split_once(':').is_some_and(|(p, l)| {
                p != "xmlns" && l == local && self.scope.uri(p).is_some_and(|u| uris.contains(&u))
            })
        })?;
        Some(self.attrs.remove(at).1)
    }

    pub fn name_of_ns(&self, uris: &[&str], local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| {
                k.split_once(':').is_some_and(|(p, l)| {
                    p != "xmlns"
                        && l == local
                        && self.scope.uri(p).is_some_and(|u| uris.contains(&u))
                })
            })
            .map(|(k, _)| k.as_str())
    }
}

#[derive(Debug)]
pub struct Reader<'a> {
    pub tree: &'a XmlTree,
    pub part: &'a str,
    pub limits: &'a ImportLimits,
    pub findings: &'a mut Findings,
    items: usize,
}

impl<'a> Reader<'a> {
    pub fn new(
        tree: &'a XmlTree,
        part: &'a str,
        limits: &'a ImportLimits,
        findings: &'a mut Findings,
    ) -> Self {
        Self {
            tree,
            part,
            limits,
            findings,
            items: 0,
        }
    }

    pub fn root(&self, uris: &[&str], local: &'static str) -> Result<Elem, ImportError> {
        let root = Elem::root(self.tree, self.part)?;
        if !root.is(uris, local) {
            return Err(ImportError::WrongRoot {
                part: self.part.to_owned(),
                expected: local,
            });
        }
        Ok(root)
    }

    pub fn children(&self, el: &Elem) -> Result<Vec<Elem>, ImportError> {
        Ok(el.children(self.tree, self.part)?)
    }

    pub fn bounded_children(
        &self,
        el: &Elem,
        limit: usize,
        what: &'static str,
    ) -> Result<Vec<Elem>, ImportError> {
        if self.tree.child_elements(el.id).len() > limit {
            return Err(self.too_many(what, limit));
        }
        self.children(el)
    }

    pub fn too_many(&self, what: &'static str, limit: usize) -> ImportError {
        ImportError::TooMany {
            what,
            part: self.part.to_owned(),
            limit,
        }
    }

    pub fn note(&mut self, kind: ImportFindingKind, el: &Elem, attribute: Option<&str>) {
        self.findings.note(kind, self.part, &el.local, attribute);
    }

    fn checked_len(&self, value: &str) -> Result<(), ImportError> {
        if value.len() > self.limits.max_value_bytes {
            return Err(ImportError::ValueTooLong {
                part: self.part.to_owned(),
                limit: self.limits.max_value_bytes,
            });
        }
        Ok(())
    }

    fn parse_attr<T: Lexical>(
        &mut self,
        el: &Elem,
        name: &str,
        raw: Option<String>,
        allowed: impl Fn(&T) -> bool,
    ) -> Result<Option<T>, ImportError> {
        let Some(raw) = raw else { return Ok(None) };
        self.checked_len(&raw)?;
        let Some(value) = T::parse_lexical(&raw) else {
            self.note(ImportFindingKind::MalformedValue, el, Some(name));
            return Ok(None);
        };
        if !allowed(&value) {
            self.note(ImportFindingKind::OutOfRange, el, Some(name));
            return Ok(None);
        }
        Ok(Some(value))
    }

    pub fn attr<T: Lexical>(
        &mut self,
        el: &mut Elem,
        name: &str,
    ) -> Result<Option<T>, ImportError> {
        let raw = el.take(name);
        self.parse_attr(el, name, raw, |_| true)
    }

    pub fn attr_in<T: Lexical>(
        &mut self,
        el: &mut Elem,
        name: &str,
        allowed: impl Fn(&T) -> bool,
    ) -> Result<Option<T>, ImportError> {
        let raw = el.take(name);
        self.parse_attr(el, name, raw, allowed)
    }

    pub fn required<T: Lexical>(
        &mut self,
        el: &mut Elem,
        name: &str,
        allowed: impl Fn(&T) -> bool,
    ) -> Result<Option<T>, ImportError> {
        let raw = el.take(name);
        if raw.is_none() {
            self.note(ImportFindingKind::MissingRequired, el, Some(name));
        }
        self.parse_attr(el, name, raw, allowed)
    }

    pub fn finish(&mut self, el: &Elem) {
        for (name, _) in &el.attrs {
            if name != "xmlns" && !name.starts_with("xmlns:") {
                self.findings.note(
                    ImportFindingKind::RetainedAttribute,
                    self.part,
                    &el.local,
                    Some(name),
                );
            }
        }
    }

    pub fn finish_leaf(&mut self, el: &Elem) -> Result<(), ImportError> {
        self.finish(el);
        for child in self.children(el)? {
            self.retained(&child);
        }
        Ok(())
    }

    pub fn retained(&mut self, el: &Elem) {
        self.note(ImportFindingKind::RetainedElement, el, None);
    }

    pub fn text(&mut self, el: &Elem) -> Result<Option<String>, ImportError> {
        if !self.tree.child_elements(el.id).is_empty() {
            self.note(ImportFindingKind::MalformedValue, el, None);
            return Ok(None);
        }
        let Some(text) = self.tree.own_text(el.id) else {
            self.note(ImportFindingKind::MalformedValue, el, None);
            return Ok(None);
        };
        self.checked_len(&text)?;
        Ok(Some(text))
    }

    pub fn typed_text<T: Lexical>(&mut self, el: &Elem) -> Result<Option<T>, ImportError> {
        let Some(text) = self.text(el)? else {
            return Ok(None);
        };
        let value = T::parse_lexical(&text);
        if value.is_none() {
            self.note(ImportFindingKind::MalformedValue, el, None);
        }
        Ok(value)
    }

    fn charge_items(&mut self, n: usize) -> Result<(), ImportError> {
        self.items = self.items.saturating_add(n);
        if self.items > self.limits.max_variant_items {
            return Err(self.too_many("variant items", self.limits.max_variant_items));
        }
        Ok(())
    }
}

fn first_time(
    r: &mut Reader<'_>,
    seen: &mut HashSet<&'static str>,
    name: &'static str,
    el: &Elem,
) -> bool {
    if seen.insert(name) {
        true
    } else {
        r.note(ImportFindingKind::DuplicateElement, el, None);
        false
    }
}

pub fn import_core_properties(
    tree: &XmlTree,
    part: &str,
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<CoreProperties, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let root = r.root(ns::CORE, "coreProperties")?;
    r.finish(&root);
    let mut core = CoreProperties::default();
    let mut seen = HashSet::new();
    for mut el in r.children(&root)? {
        let name: &'static str = match (
            el.in_namespace(ns::CORE),
            el.in_namespace(ns::DC),
            el.in_namespace(ns::DCTERMS),
            el.local.as_str(),
        ) {
            (true, _, _, "category") => "category",
            (true, _, _, "contentStatus") => "contentStatus",
            (true, _, _, "keywords") => "keywords",
            (true, _, _, "lastModifiedBy") => "lastModifiedBy",
            (true, _, _, "lastPrinted") => "lastPrinted",
            (true, _, _, "revision") => "revision",
            (true, _, _, "version") => "version",
            (_, true, _, "creator") => "creator",
            (_, true, _, "description") => "description",
            (_, true, _, "identifier") => "identifier",
            (_, true, _, "language") => "language",
            (_, true, _, "subject") => "subject",
            (_, true, _, "title") => "title",
            (_, _, true, "created") => "created",
            (_, _, true, "modified") => "modified",
            _ => {
                r.retained(&el);
                continue;
            }
        };
        if !first_time(&mut r, &mut seen, name, &el) {
            continue;
        }
        match name {
            "category" => core.category = r.text(&el)?,
            "contentStatus" => core.content_status = r.text(&el)?,
            "creator" => core.creator = r.text(&el)?,
            "description" => core.description = r.text(&el)?,
            "identifier" => core.identifier = r.text(&el)?,
            "language" => core.language = r.text(&el)?,
            "lastModifiedBy" => core.last_modified_by = r.text(&el)?,
            "revision" => core.revision = r.text(&el)?,
            "subject" => core.subject = r.text(&el)?,
            "title" => core.title = r.text(&el)?,
            "version" => core.version = r.text(&el)?,
            "lastPrinted" => core.last_printed = r.typed_text::<W3cDateTime>(&el)?,
            "created" | "modified" => {
                let declared = el.take_ns(ns::XSI, "type");
                let is_w3cdtf = declared.as_deref().is_some_and(|t| {
                    t.split_once(':').is_some_and(|(p, l)| {
                        l == "W3CDTF" && el.scope.uri(p).is_some_and(|u| ns::DCTERMS.contains(&u))
                    })
                });
                if !is_w3cdtf {
                    r.note(ImportFindingKind::MissingRequired, &el, Some("xsi:type"));
                }
                let value = r.typed_text::<W3cDateTime>(&el)?;
                if name == "created" {
                    core.created = value;
                } else {
                    core.modified = value;
                }
            }
            _ => core.keywords = read_keywords(&mut r, &mut el)?,
        }
        r.finish(&el);
    }
    Ok(core)
}

fn read_keywords(r: &mut Reader<'_>, el: &mut Elem) -> Result<Option<Keywords>, ImportError> {
    let lang = r.attr::<String>(el, "xml:lang")?;
    let Some(text) = r.tree.own_text(el.id) else {
        r.note(ImportFindingKind::MalformedValue, el, None);
        return Ok(None);
    };
    r.checked_len(&text)?;
    let mut values = Vec::new();
    for mut child in r.bounded_children(el, r.limits.max_keywords, "keywords")? {
        if !child.is(ns::CORE, "value") {
            r.retained(&child);
            continue;
        }
        let lang = r.attr::<String>(&mut child, "xml:lang")?;
        let Some(text) = r.text(&child)? else {
            return Ok(None);
        };
        r.finish(&child);
        values.push(Keyword { lang, text });
    }
    Ok(Some(Keywords { lang, text, values }))
}

pub fn import_app_properties(
    tree: &XmlTree,
    part: &str,
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<AppProperties, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let root = r.root(ns::EP, "Properties")?;
    r.finish(&root);
    let mut app = AppProperties::default();
    let mut seen = HashSet::new();
    for el in r.children(&root)? {
        if !el.in_namespace(ns::EP) {
            r.retained(&el);
            continue;
        }
        macro_rules! field {
            ($name:literal, $slot:ident, $t:ty) => {{
                if first_time(&mut r, &mut seen, $name, &el) {
                    app.$slot = r.typed_text::<$t>(&el)?;
                    r.finish(&el);
                }
            }};
        }
        macro_rules! vector {
            ($name:literal, $slot:ident) => {{
                if first_time(&mut r, &mut seen, $name, &el) {
                    app.$slot = read_vector_holder(&mut r, &el)?;
                    r.finish(&el);
                }
            }};
        }
        match el.local.as_str() {
            "Template" => field!("Template", template, String),
            "Manager" => field!("Manager", manager, String),
            "Company" => field!("Company", company, String),
            "Pages" => field!("Pages", pages, i32),
            "Words" => field!("Words", words, i32),
            "Characters" => field!("Characters", characters, i32),
            "PresentationFormat" => field!("PresentationFormat", presentation_format, String),
            "Lines" => field!("Lines", lines, i32),
            "Paragraphs" => field!("Paragraphs", paragraphs, i32),
            "Slides" => field!("Slides", slides, i32),
            "Notes" => field!("Notes", notes, i32),
            "TotalTime" => field!("TotalTime", total_time, i32),
            "HiddenSlides" => field!("HiddenSlides", hidden_slides, i32),
            "MMClips" => field!("MMClips", mm_clips, i32),
            "ScaleCrop" => field!("ScaleCrop", scale_crop, bool),
            "HeadingPairs" => vector!("HeadingPairs", heading_pairs),
            "TitlesOfParts" => vector!("TitlesOfParts", titles_of_parts),
            "LinksUpToDate" => field!("LinksUpToDate", links_up_to_date, bool),
            "CharactersWithSpaces" => field!("CharactersWithSpaces", characters_with_spaces, i32),
            "SharedDoc" => field!("SharedDoc", shared_doc, bool),
            "HyperlinkBase" => field!("HyperlinkBase", hyperlink_base, String),
            "HLinks" => vector!("HLinks", hlinks),
            "HyperlinksChanged" => field!("HyperlinksChanged", hyperlinks_changed, bool),
            "DigSig" => {
                if first_time(&mut r, &mut seen, "DigSig", &el) {
                    app.dig_sig = read_dig_sig(&mut r, &el)?;
                    r.finish(&el);
                }
            }
            "Application" => field!("Application", application, String),
            "AppVersion" => field!("AppVersion", app_version, String),
            "DocSecurity" => field!("DocSecurity", doc_security, i32),
            _ => r.retained(&el),
        }
    }
    Ok(app)
}

fn read_dig_sig(r: &mut Reader<'_>, el: &Elem) -> Result<Option<String>, ImportError> {
    let mut found = None;
    for child in r.children(el)? {
        if found.is_none() && child.is(ns::VT, "blob") {
            found = Some(match read_variant(r, &child, 0)? {
                Some(Variant::Blob(data)) => Some(data),
                _ => None,
            });
        } else {
            r.retained(&child);
        }
    }
    if found.is_none() {
        r.note(ImportFindingKind::MissingRequired, el, None);
    }
    Ok(found.flatten())
}

fn read_vector_holder(r: &mut Reader<'_>, el: &Elem) -> Result<Option<VtVector>, ImportError> {
    let mut found = None;
    for child in r.children(el)? {
        if found.is_none() && child.is(ns::VT, "vector") {
            found = Some(match read_variant(r, &child, 0)? {
                Some(Variant::Vector(v)) => Some(v),
                _ => None,
            });
        } else {
            r.retained(&child);
        }
    }
    if found.is_none() {
        r.note(ImportFindingKind::MissingRequired, el, None);
    }
    Ok(found.flatten())
}

fn is_base64(s: &str) -> bool {
    s.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b' ' | b'\t' | b'\r' | b'\n')
    })
}

fn is_decimal(s: &str) -> bool {
    let s = trim_xml(s);
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (whole, frac) = s.split_once('.').unwrap_or((s, ""));
    (!whole.is_empty() || !frac.is_empty())
        && whole.bytes().all(|b| b.is_ascii_digit())
        && frac.bytes().all(|b| b.is_ascii_digit())
}

fn is_currency(s: &str) -> bool {
    let Some((whole, frac)) = trim_xml(s).split_once('.') else {
        return false;
    };
    frac.len() == 4
        && whole.bytes().all(|b| b.is_ascii_digit())
        && frac.bytes().all(|b| b.is_ascii_digit())
}

fn is_error_code(s: &str) -> bool {
    trim_xml(s)
        .strip_prefix("0x")
        .is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn is_guid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 38
        && b[0] == b'{'
        && b[37] == b'}'
        && b[1..37].iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

pub fn variant_text_is_valid(v: &Variant) -> bool {
    match v {
        Variant::Blob(s)
        | Variant::OBlob(s)
        | Variant::Stream(s)
        | Variant::OStream(s)
        | Variant::Storage(s)
        | Variant::OStorage(s)
        | Variant::Vstream { data: s, .. } => is_base64(s),
        Variant::Decimal(s) => is_decimal(s),
        Variant::Date(s) | Variant::Filetime(s) => W3cDateTime::is_full_date_time(s),
        Variant::Cy(s) => is_currency(s),
        Variant::Error(s) => is_error_code(s),
        Variant::Clsid(s) => is_guid(trim_xml(s)),
        _ => true,
    }
}

pub fn read_variant(
    r: &mut Reader<'_>,
    el: &Elem,
    depth: usize,
) -> Result<Option<Variant>, ImportError> {
    if depth > r.limits.max_variant_depth {
        return Err(r.too_many("variant nesting", r.limits.max_variant_depth));
    }
    if !el.in_namespace(ns::VT) {
        r.retained(el);
        return Ok(None);
    }
    macro_rules! typed {
        ($variant:ident, $t:ty) => {
            r.typed_text::<$t>(el)?.map(Variant::$variant)
        };
    }
    let mut el = el.clone();
    let value = match el.local.as_str() {
        "variant" => {
            let children = r.children(&el)?;
            match children.as_slice() {
                [only] => read_variant(r, only, depth + 1)?.map(|v| Variant::Variant(Box::new(v))),
                _ => {
                    r.note(ImportFindingKind::MalformedValue, &el, None);
                    None
                }
            }
        }
        "vector" => read_vector(r, &mut el, depth)?,
        "array" => read_array(r, &mut el, depth)?,
        "empty" => {
            r.finish_leaf(&el)?;
            Some(Variant::Empty)
        }
        "null" => {
            r.finish_leaf(&el)?;
            Some(Variant::Null)
        }
        "i1" => typed!(I1, i8),
        "i2" => typed!(I2, i16),
        "i4" => typed!(I4, i32),
        "i8" => typed!(I8, i64),
        "int" => typed!(Int, i32),
        "ui1" => typed!(Ui1, u8),
        "ui2" => typed!(Ui2, u16),
        "ui4" => typed!(Ui4, u32),
        "ui8" => typed!(Ui8, u64),
        "uint" => typed!(Uint, u32),
        "r4" => typed!(R4, Float32),
        "r8" => typed!(R8, Float64),
        "bool" => typed!(Bool, bool),
        "lpstr" => typed!(Lpstr, String),
        "lpwstr" => typed!(Lpwstr, String),
        "bstr" => typed!(Bstr, String),
        "blob" => typed!(Blob, String),
        "oblob" => typed!(OBlob, String),
        "stream" => typed!(Stream, String),
        "ostream" => typed!(OStream, String),
        "storage" => typed!(Storage, String),
        "ostorage" => typed!(OStorage, String),
        "decimal" => typed!(Decimal, String),
        "date" => typed!(Date, String),
        "filetime" => typed!(Filetime, String),
        "cy" => typed!(Cy, String),
        "error" => typed!(Error, String),
        "clsid" => typed!(Clsid, String),
        "vstream" => {
            let version = r.attr::<String>(&mut el, "version")?;
            r.text(&el)?.map(|data| Variant::Vstream { version, data })
        }
        _ => {
            r.retained(&el);
            return Ok(None);
        }
    };
    r.finish(&el);
    if value.as_ref().is_some_and(|v| !variant_text_is_valid(v)) {
        r.note(ImportFindingKind::MalformedValue, &el, None);
        return Ok(None);
    }
    Ok(value)
}

fn read_items(
    r: &mut Reader<'_>,
    el: &Elem,
    depth: usize,
) -> Result<Option<Vec<Variant>>, ImportError> {
    let children = r.children(el)?;
    r.charge_items(children.len())?;
    let mut items = Vec::new();
    let mut whole = true;
    for child in &children {
        match read_variant(r, child, depth + 1)? {
            Some(v) => items.push(v),
            None => whole = false,
        }
    }
    Ok(whole.then_some(items))
}

fn read_vector(
    r: &mut Reader<'_>,
    el: &mut Elem,
    depth: usize,
) -> Result<Option<Variant>, ImportError> {
    let base_type = r.required::<VectorBaseType>(el, "baseType", |_| true)?;
    let size = r.required::<u32>(el, "size", |_| true)?;
    let items = read_items(r, el, depth)?;
    if let (Some(size), Some(items)) = (size, &items)
        && usize::try_from(size).ok() != Some(items.len())
    {
        r.note(ImportFindingKind::CountMismatch, el, Some("size"));
    }
    Ok(match (base_type, items) {
        (Some(base_type), Some(items)) => Some(Variant::Vector(VtVector { base_type, items })),
        _ => None,
    })
}

fn read_array(
    r: &mut Reader<'_>,
    el: &mut Elem,
    depth: usize,
) -> Result<Option<Variant>, ImportError> {
    let lower_bound = r.required::<i32>(el, "lBounds", |_| true)?;
    let upper_bound = r.required::<i32>(el, "uBounds", |_| true)?;
    let base_type = r.required::<ArrayBaseType>(el, "baseType", |_| true)?;
    let items = read_items(r, el, depth)?;
    Ok(match (lower_bound, upper_bound, base_type, items) {
        (Some(lower_bound), Some(upper_bound), Some(base_type), Some(items)) => {
            Some(Variant::Array(VtArray {
                lower_bound,
                upper_bound,
                base_type,
                items,
            }))
        }
        _ => None,
    })
}

pub fn read_custom_property(
    r: &mut Reader<'_>,
    el: &Elem,
    pids: Option<&mut HashSet<i32>>,
) -> Result<Option<CustomProperty>, ImportError> {
    let mut el = el.clone();
    let fmtid = r.required::<String>(&mut el, "fmtid", |s| is_guid(trim_xml(s)))?;
    let pid = r.required::<i32>(&mut el, "pid", |_| true)?;
    let name = r.attr::<String>(&mut el, "name")?;
    let link_target = r.attr::<String>(&mut el, "linkTarget")?;
    r.finish(&el);
    let (Some(fmtid), Some(pid)) = (fmtid, pid) else {
        return Ok(None);
    };
    if pid < 2 {
        r.note(ImportFindingKind::OutOfRange, &el, Some("pid"));
    }
    if let Some(pids) = pids
        && !pids.insert(pid)
    {
        r.note(ImportFindingKind::DuplicateId, &el, Some("pid"));
    }
    let children = r.children(&el)?;
    let value = match children.as_slice() {
        [] => {
            r.note(ImportFindingKind::MissingRequired, &el, None);
            None
        }
        [only] => read_variant(r, only, 0)?,
        [first, ..] => {
            r.note(ImportFindingKind::DuplicateElement, &el, None);
            read_variant(r, first, 0)?
        }
    };
    Ok(Some(CustomProperty {
        fmtid,
        pid,
        name,
        link_target,
        value,
    }))
}

pub fn import_custom_properties(
    tree: &XmlTree,
    part: &str,
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<CustomProperties, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let root = r.root(ns::CP, "Properties")?;
    r.finish(&root);
    let mut properties = Vec::new();
    let mut pids = HashSet::new();
    let children = r.bounded_children(&root, limits.max_custom_properties, "custom properties")?;
    for el in &children {
        if !el.is(ns::CP, "property") {
            r.retained(el);
            continue;
        }
        if let Some(p) = read_custom_property(&mut r, el, Some(&mut pids))? {
            properties.push(p);
        }
    }
    Ok(CustomProperties { properties })
}
