use crate::slides::model::color::{
    Angle, Color, ColorTransform, ColorValue, Percentage, PresetColor, Rgb, SchemeColor,
    SystemColor, TransformKind, ValueDomain, parse_int, parse_percentage,
};
use crate::slides::ooxml::{ElementId, OoxmlLimits, XmlTree};

use crate::slides::import::properties::reportable_name;

pub const DML_TRANSITIONAL: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub const DML_STRICT: &str = "http://purl.oclc.org/ooxml/drawingml/main";

pub const MAX_LIST_ENTRIES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FindingKind {
    BadColorValue,
    TooManyTransforms,
    BadTransform,
    MalformedAttributes,
    BadValue,
    PercentRounded,
    MissingRequired,
    Duplicate,
    Unmodelled,
    ListCapped,
}

impl FindingKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::BadColorValue => "SLIDES-CLR-0001",
            Self::TooManyTransforms => "SLIDES-CLR-0002",
            Self::BadTransform => "SLIDES-CLR-0003",
            Self::MalformedAttributes => "SLIDES-CLR-0004",
            Self::BadValue => "SLIDES-CLR-0005",
            Self::PercentRounded => "SLIDES-CLR-0006",
            Self::MissingRequired => "SLIDES-CLR-0007",
            Self::Duplicate => "SLIDES-CLR-0008",
            Self::Unmodelled => "SLIDES-CLR-0009",
            Self::ListCapped => "SLIDES-CLR-0010",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub kind: FindingKind,
    pub element: String,
    pub detail: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorBounds {
    pub transforms: usize,
    pub list_entries: usize,
    pub findings: usize,
}

impl Default for ColorBounds {
    fn default() -> Self {
        Self::from(&OoxmlLimits::default())
    }
}

impl From<&OoxmlLimits> for ColorBounds {
    fn from(limits: &OoxmlLimits) -> Self {
        Self {
            transforms: limits.max_color_transforms,
            list_entries: limits.max_theme_list_entries,
            findings: limits.max_color_findings,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Findings {
    pub items: Vec<Finding>,
    pub total: usize,
    pub bounds: ColorBounds,
}

pub const MAX_FINDINGS: usize = 1024;

impl Findings {
    pub fn with_limits(limits: &OoxmlLimits) -> Self {
        Self {
            bounds: limits.into(),
            ..Self::default()
        }
    }

    pub fn push(&mut self, kind: FindingKind, tree: &XmlTree, at: ElementId, detail: &'static str) {
        self.total = self.total.saturating_add(1);
        if self.items.len() < self.bounds.findings {
            let element = reportable_name(tree.qualified_name(at)).to_owned();
            self.items.push(Finding {
                kind,
                element,
                detail,
            });
        }
    }

    pub(crate) fn carry(&mut self, kind: FindingKind, element: &str) {
        self.total = self.total.saturating_add(1);
        if self.items.len() < self.bounds.findings {
            self.items.push(Finding {
                kind,
                element: reportable_name(element).to_owned(),
                detail: "",
            });
        }
    }

    pub fn codes(&self) -> Vec<&'static str> {
        let mut codes: Vec<_> = self.items.iter().map(|f| f.kind.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        codes
    }
}

pub(crate) fn bounded_children(
    tree: &XmlTree,
    el: ElementId,
    findings: &mut Findings,
) -> Vec<ElementId> {
    let mut children = tree.child_elements(el);
    let bound = findings.bounds.list_entries.saturating_add(8);
    if children.len() > bound {
        findings.push(FindingKind::ListCapped, tree, el, "");
        children.truncate(bound);
    }
    children
}

pub fn is_dml(tree: &XmlTree, id: ElementId) -> bool {
    tree.namespace_uri(id)
        .is_some_and(|uri| uri == DML_TRANSITIONAL || uri == DML_STRICT)
}

pub(crate) fn dml_name(tree: &XmlTree, id: ElementId) -> Option<&str> {
    is_dml(tree, id).then(|| tree.local_name(id))
}

pub fn is_color_element(tree: &XmlTree, id: ElementId) -> bool {
    matches!(
        dml_name(tree, id),
        Some("scrgbClr" | "srgbClr" | "hslClr" | "sysClr" | "schemeClr" | "prstClr")
    )
}

pub(crate) fn report_unread_attributes(
    tree: &XmlTree,
    el: ElementId,
    known: &[&str],
    findings: &mut Findings,
) {
    let Ok(attributes) = tree.attributes(el, "") else {
        return;
    };
    for (name, _) in attributes {
        let declaration = name == "xmlns" || name.starts_with("xmlns:");
        if !declaration && !known.contains(&name.as_str()) {
            findings.push(FindingKind::Unmodelled, tree, el, "attribute");
        }
    }
}

pub(crate) fn report_unread_children(tree: &XmlTree, el: ElementId, findings: &mut Findings) {
    for child in bounded_children(tree, el, findings) {
        findings.push(FindingKind::Unmodelled, tree, child, "");
    }
}

pub fn read_color_choice(
    tree: &XmlTree,
    holder: ElementId,
    findings: &mut Findings,
) -> Option<Color> {
    for child in bounded_children(tree, holder, findings) {
        if !is_color_element(tree, child) {
            findings.push(FindingKind::Unmodelled, tree, child, "");
        }
    }
    first_color(tree, holder, findings)
}

fn first_color(tree: &XmlTree, holder: ElementId, findings: &mut Findings) -> Option<Color> {
    let mut found = None;
    let mut any = false;
    for child in bounded_children(tree, holder, findings) {
        if !is_color_element(tree, child) {
            continue;
        }
        if any {
            findings.push(FindingKind::Duplicate, tree, child, "colour");
        } else {
            any = true;
            found = read_color(tree, child, findings);
        }
    }
    if !any {
        findings.push(FindingKind::MissingRequired, tree, holder, "colour");
    }
    found
}

pub fn read_optional_color(
    tree: &XmlTree,
    holder: ElementId,
    findings: &mut Findings,
) -> Option<Color> {
    let has = bounded_children(tree, holder, findings)
        .into_iter()
        .any(|c| is_color_element(tree, c));
    if has {
        first_color(tree, holder, findings)
    } else {
        None
    }
}

pub fn read_color(tree: &XmlTree, el: ElementId, findings: &mut Findings) -> Option<Color> {
    if !tree.attributes_valid(el) {
        findings.push(FindingKind::MalformedAttributes, tree, el, "");
        return None;
    }
    let known: &[&str] = match tree.local_name(el) {
        "scrgbClr" => &["r", "g", "b"],
        "hslClr" => &["hue", "sat", "lum"],
        "sysClr" => &["val", "lastClr"],
        _ => &["val"],
    };
    report_unread_attributes(tree, el, known, findings);
    let value = read_value(tree, el, findings)?;
    let mut transforms = Vec::new();
    let mut seen = 0usize;
    for child in bounded_children(tree, el, findings) {
        let kind = dml_name(tree, child).and_then(TransformKind::from_xml);
        let Some(kind) = kind else {
            findings.push(FindingKind::Unmodelled, tree, child, "");
            continue;
        };
        seen += 1;
        if seen > findings.bounds.transforms {
            findings.push(FindingKind::TooManyTransforms, tree, el, "");
            return None;
        }
        if let Some(t) = read_transform(tree, child, kind, findings) {
            transforms.push(t);
        }
    }
    Some(Color { value, transforms })
}

fn read_value(tree: &XmlTree, el: ElementId, findings: &mut Findings) -> Option<ColorValue> {
    let bad = |findings: &mut Findings, attr| {
        findings.push(FindingKind::BadColorValue, tree, el, attr);
    };
    let attr = |name: &str| tree.plain_attribute(el, name);
    let percent = |findings: &mut Findings, name: &'static str| {
        let Some(read) = attr(name).as_deref().and_then(parse_percentage) else {
            bad(findings, name);
            return None;
        };
        if read.rounded {
            findings.push(FindingKind::PercentRounded, tree, el, name);
        }
        Some(Percentage(read.value))
    };
    match tree.local_name(el) {
        "srgbClr" => {
            let rgb = attr("val").as_deref().and_then(Rgb::from_hex);
            if rgb.is_none() {
                bad(findings, "val");
            }
            Some(ColorValue::Srgb(rgb?))
        }
        "scrgbClr" => {
            let (r, g, b) = (
                percent(findings, "r"),
                percent(findings, "g"),
                percent(findings, "b"),
            );
            Some(ColorValue::ScRgb {
                r: r?,
                g: g?,
                b: b?,
            })
        }
        "hslClr" => {
            let hue = attr("hue")
                .as_deref()
                .and_then(parse_int)
                .filter(|v| ValueDomain::PositiveFixedAngle.contains(*v));
            if hue.is_none() {
                bad(findings, "hue");
            }
            let (sat, lum) = (percent(findings, "sat"), percent(findings, "lum"));
            Some(ColorValue::Hsl {
                hue: Angle(hue?),
                sat: sat?,
                lum: lum?,
            })
        }
        "sysClr" => {
            let val = attr("val").as_deref().and_then(SystemColor::from_xml);
            if val.is_none() {
                bad(findings, "val");
            }
            let last = match attr("lastClr") {
                None => None,
                Some(text) => {
                    let parsed = Rgb::from_hex(&text);
                    if parsed.is_none() {
                        findings.push(FindingKind::BadValue, tree, el, "lastClr");
                    }
                    parsed
                }
            };
            Some(ColorValue::System { val: val?, last })
        }
        "schemeClr" => {
            let val = attr("val").as_deref().and_then(SchemeColor::from_xml);
            if val.is_none() {
                bad(findings, "val");
            }
            Some(ColorValue::Scheme(val?))
        }
        "prstClr" => {
            let val = attr("val").as_deref().and_then(PresetColor::from_xml);
            if val.is_none() {
                bad(findings, "val");
            }
            Some(ColorValue::Preset(val?))
        }
        _ => {
            findings.push(FindingKind::Unmodelled, tree, el, "");
            None
        }
    }
}

fn read_transform(
    tree: &XmlTree,
    el: ElementId,
    kind: TransformKind,
    findings: &mut Findings,
) -> Option<ColorTransform> {
    let domain = kind.domain();
    report_unread_children(tree, el, findings);
    if domain == ValueDomain::None {
        report_unread_attributes(tree, el, &[], findings);
        return Some(ColorTransform::new(kind, 0));
    }
    report_unread_attributes(tree, el, &["val"], findings);
    let bad = |findings: &mut Findings| {
        findings.push(FindingKind::BadTransform, tree, el, "val");
    };
    if !tree.attributes_valid(el) {
        findings.push(FindingKind::MalformedAttributes, tree, el, "");
        return None;
    }
    let text = tree.plain_attribute(el, "val");
    let parsed = if domain.is_percentage() {
        text.as_deref().and_then(parse_percentage).map(|read| {
            if read.rounded {
                findings.push(FindingKind::PercentRounded, tree, el, "val");
            }
            read.value
        })
    } else {
        text.as_deref().and_then(parse_int)
    };
    match parsed.filter(|v| domain.contains(*v)) {
        Some(value) => Some(ColorTransform::new(kind, value)),
        None => {
            bad(findings);
            None
        }
    }
}
