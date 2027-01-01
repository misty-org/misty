use std::collections::HashSet;

use crate::slides::model::color::{
    Angle, Color, Percentage, ValueDomain, parse_int, parse_percentage,
};
use crate::slides::model::drawing::{HiddenProperties, ShapeProperties};
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::{Blip, BlipFill, Fill};
use crate::slides::model::line::Line;
use crate::slides::model::presentation::{COORDINATE_MIN, Coordinate, POSITIVE_COORDINATE_MAX};
use crate::slides::model::properties::Lexical;
use crate::slides::ooxml::Relationship;

use crate::slides::import::color::{
    Findings as ColorFindings, is_color_element, read_color_choice, read_optional_color,
};
use crate::slides::import::properties::{Elem, ImportError, ImportFindingKind as K, Reader, ns};

pub const A14: &[&str] = &[
    "http://schemas.microsoft.com/office/drawing/2010/main",
    "http://schemas.microsoft.com/office/drawing/2007/7/7/main",
];
pub const ASK: &[&str] = &["http://schemas.microsoft.com/office/drawing/2018/sketchyshapes"];

const FIXED_ANGLE_LIMIT: i32 = 5_400_000;
const FOV_ANGLE_LIMIT: i32 = 10_800_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawingLimits {
    pub max_gradient_stops: usize,
    pub max_dash_stops: usize,
    pub max_effects: usize,
    pub max_effect_depth: usize,
    pub max_picture_effects: usize,
    pub max_guides: usize,
    pub max_handles: usize,
    pub max_sites: usize,
    pub max_paths: usize,
    pub max_path_commands: usize,
    pub max_items_per_property: usize,
}

impl Default for DrawingLimits {
    fn default() -> Self {
        Self {
            max_gradient_stops: 1_024,
            max_dash_stops: 1_024,
            max_effects: 1_024,
            max_effect_depth: 32,
            max_picture_effects: 4_096,
            max_guides: 4_096,
            max_handles: 256,
            max_sites: 4_096,
            max_paths: 1_024,
            max_path_commands: 262_144,
            max_items_per_property: 1_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DrawingFinding {
    OverLimit,
    NonPositiveDashStop,
    DagWithSiblings,
    GeometryRepaired,
    EffectReference,
    PercentRounded,
}

impl DrawingFinding {
    pub fn code(self) -> &'static str {
        match self {
            Self::OverLimit => "SLIDES-DRW-0001",
            Self::NonPositiveDashStop => "SLIDES-DRW-0002",
            Self::DagWithSiblings => "SLIDES-DRW-0003",
            Self::GeometryRepaired => "SLIDES-DRW-0004",
            Self::EffectReference => "SLIDES-DRW-0005",
            Self::PercentRounded => "SLIDES-DRW-0006",
        }
    }
}

#[derive(Debug)]
pub(crate) enum Stop {
    Refused(ImportError),
    Over,
}

impl From<ImportError> for Stop {
    fn from(err: ImportError) -> Self {
        Self::Refused(err)
    }
}

impl From<crate::slides::ooxml::OoxmlError> for Stop {
    fn from(err: crate::slides::ooxml::OoxmlError) -> Self {
        Self::Refused(ImportError::Ooxml(err))
    }
}

pub(crate) type Res<T> = Result<T, Stop>;

pub(crate) struct Ctx<'c, 'r> {
    pub r: &'c mut Reader<'r>,
    pub rels: &'c [Relationship],
    pub limits: DrawingLimits,
    pub color: ColorFindings,
    depth: usize,
    items: usize,
}

impl<'c, 'r> Ctx<'c, 'r> {
    pub fn new(r: &'c mut Reader<'r>, rels: &'c [Relationship], limits: DrawingLimits) -> Self {
        Self {
            r,
            rels,
            limits,
            color: ColorFindings::default(),
            depth: 0,
            items: 0,
        }
    }

    pub fn guard<T>(
        &mut self,
        el: &Elem,
        read: impl FnOnce(&mut Self) -> Res<T>,
    ) -> Result<Option<T>, ImportError> {
        self.depth = 0;
        self.items = 0;
        let out = match read(self) {
            Ok(value) => Some(value),
            Err(Stop::Over) => {
                self.r.note(K::Drawing(DrawingFinding::OverLimit), el, None);
                None
            }
            Err(Stop::Refused(err)) => return Err(err),
        };
        self.drain_color();
        Ok(out)
    }

    fn drain_color(&mut self) {
        let kept = std::mem::take(&mut self.color);
        for f in kept.items {
            let attribute = (!f.detail.is_empty()).then_some(f.detail);
            self.r
                .findings
                .note(K::Color(f.kind), self.r.part, &f.element, attribute);
        }
    }

    pub fn enter(&mut self) -> Res<()> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > self.limits.max_effect_depth {
            return Err(Stop::Over);
        }
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    pub fn kids(&mut self, el: &Elem, limit: usize) -> Res<Vec<Elem>> {
        let count = self.r.tree.child_elements(el.id).len();
        self.items = self.items.saturating_add(count);
        if count > limit || self.items > self.limits.max_items_per_property {
            return Err(Stop::Over);
        }
        Ok(self.r.children(el)?)
    }

    pub fn all_kids(&mut self, el: &Elem) -> Res<Vec<Elem>> {
        self.kids(el, self.limits.max_items_per_property)
    }

    pub fn no_kids(&mut self, el: &Elem) -> Res<()> {
        for kid in self.all_kids(el)? {
            self.r.retained(&kid);
        }
        Ok(())
    }

    pub fn sequence(
        &mut self,
        el: &Elem,
        mut read: impl FnMut(&mut Self, &Elem) -> Res<bool>,
    ) -> Res<()> {
        let mut seen = HashSet::new();
        for kid in self.all_kids(el)? {
            if seen.contains(&kid.local) && kid.in_namespace(ns::DML) {
                self.r.note(K::DuplicateElement, &kid, None);
                continue;
            }
            if read(self, &kid)? {
                seen.insert(kid.local.clone());
            } else {
                self.r.retained(&kid);
            }
        }
        Ok(())
    }

    fn percent_text(&mut self, e: &mut Elem, name: &str, raw: &str) -> Option<Percentage> {
        let Some(read) = parse_percentage(raw) else {
            self.r.note(K::MalformedValue, e, Some(name));
            return None;
        };
        if read.rounded {
            self.r
                .note(K::Drawing(DrawingFinding::PercentRounded), e, Some(name));
        }
        Some(Percentage(read.value))
    }

    pub fn pct(
        &mut self,
        e: &mut Elem,
        name: &str,
        domain: ValueDomain,
    ) -> Res<Option<Percentage>> {
        let Some(raw) = self.r.attr::<String>(e, name)? else {
            return Ok(None);
        };
        let Some(value) = self.percent_text(e, name, &raw) else {
            return Ok(None);
        };
        if domain.contains(value.0) {
            Ok(Some(value))
        } else {
            self.r.note(K::OutOfRange, e, Some(name));
            Ok(None)
        }
    }

    pub fn req_pct(
        &mut self,
        e: &mut Elem,
        name: &str,
        domain: ValueDomain,
    ) -> Res<Option<Percentage>> {
        if e.get(name).is_none() {
            self.r.note(K::MissingRequired, e, Some(name));
        }
        self.pct(e, name, domain)
    }

    pub fn pct_range(
        &mut self,
        e: &mut Elem,
        name: &str,
        range: std::ops::RangeInclusive<i32>,
    ) -> Res<Option<Percentage>> {
        let value = self.pct(e, name, ValueDomain::Percentage)?;
        Ok(value.filter(|v| {
            let ok = range.contains(&v.0);
            if !ok {
                self.r.note(K::OutOfRange, e, Some(name));
            }
            ok
        }))
    }

    fn angle_in(
        &mut self,
        e: &mut Elem,
        name: &str,
        allowed: impl Fn(i32) -> bool,
    ) -> Res<Option<Angle>> {
        let Some(raw) = self.r.attr::<String>(e, name)? else {
            return Ok(None);
        };
        let Some(value) = parse_int(&raw) else {
            self.r.note(K::MalformedValue, e, Some(name));
            return Ok(None);
        };
        if !allowed(value) {
            self.r.note(K::OutOfRange, e, Some(name));
            return Ok(None);
        }
        Ok(Some(Angle(value)))
    }

    pub fn pos_angle(&mut self, e: &mut Elem, name: &str) -> Res<Option<Angle>> {
        self.angle_in(e, name, |v| ValueDomain::PositiveFixedAngle.contains(v))
    }

    pub fn fixed_angle(&mut self, e: &mut Elem, name: &str) -> Res<Option<Angle>> {
        self.angle_in(e, name, |v| v > -FIXED_ANGLE_LIMIT && v < FIXED_ANGLE_LIMIT)
    }

    pub fn fov_angle(&mut self, e: &mut Elem, name: &str) -> Res<Option<Angle>> {
        self.angle_in(e, name, |v| (0..=FOV_ANGLE_LIMIT).contains(&v))
    }

    pub fn coord(&mut self, e: &mut Elem, name: &str) -> Res<Option<Coordinate>> {
        Ok(self.r.attr_in::<Coordinate>(e, name, |c| {
            (COORDINATE_MIN..=POSITIVE_COORDINATE_MAX).contains(&c.0)
        })?)
    }

    pub fn req_coord(&mut self, e: &mut Elem, name: &str) -> Res<Option<Coordinate>> {
        Ok(self.r.required::<Coordinate>(e, name, |c| {
            (COORDINATE_MIN..=POSITIVE_COORDINATE_MAX).contains(&c.0)
        })?)
    }

    pub fn pos_coord(&mut self, e: &mut Elem, name: &str) -> Res<Option<Coordinate>> {
        Ok(self
            .r
            .attr_in::<Coordinate>(e, name, |c| (0..=POSITIVE_COORDINATE_MAX).contains(&c.0))?)
    }

    pub fn attr<T: Lexical>(&mut self, e: &mut Elem, name: &str) -> Res<Option<T>> {
        Ok(self.r.attr(e, name)?)
    }

    pub fn req<T: Lexical>(&mut self, e: &mut Elem, name: &str) -> Res<Option<T>> {
        Ok(self.r.required(e, name, |_| true)?)
    }

    pub fn rel(&mut self, e: &mut Elem, local: &'static str) -> Option<String> {
        let id = e.take_ns(ns::REL, local)?;
        if !id.is_empty() && !self.rels.iter().any(|r| r.id == id) {
            self.r.note(K::DanglingRelationship, e, Some(local));
        }
        Some(id)
    }

    pub fn holder_color(&mut self, el: &Elem, required: bool) -> Res<Option<Color>> {
        let tree = self.r.tree;
        for kid in self.all_kids(el)? {
            if !is_color_element(tree, kid.id) {
                self.r.retained(&kid);
            }
        }
        Ok(if required {
            read_color_choice(tree, el.id, &mut self.color)
        } else {
            read_optional_color(tree, el.id, &mut self.color)
        })
    }

    pub fn extension_items(&mut self, el: &Elem) -> Res<Vec<Elem>> {
        self.r.finish(el);
        let mut items = Vec::new();
        for ext in self.all_kids(el)? {
            if !ext.is(ns::DML, "ext") {
                self.r.retained(&ext);
                continue;
            }
            items.extend(self.all_kids(&ext)?);
        }
        Ok(items)
    }

    pub fn property(
        &mut self,
        el: &Elem,
        props: &mut ShapeProperties,
        group: bool,
        seen: &mut HashSet<&'static str>,
    ) -> Result<bool, ImportError> {
        if !el.in_namespace(ns::DML) {
            return Ok(false);
        }
        let local = el.local.as_str();
        let slot = match local {
            "custGeom" | "prstGeom" if !group => "geometry",
            "ln" if !group => "ln",
            "sp3d" if !group => "sp3d",
            "effectLst" | "effectDag" => "effects",
            "scene3d" => "scene3d",
            "extLst" => "extLst",
            _ if is_fill_name(local) => "fill",
            _ => return Ok(false),
        };
        if !seen.insert(slot) {
            self.r.note(K::DuplicateElement, el, None);
            return Ok(true);
        }
        match slot {
            "geometry" => props.geometry = self.guard(el, |c| c.geometry(el))?,
            "fill" => props.fill = self.guard(el, |c| c.fill(el))?,
            "ln" => props.line = self.guard(el, |c| c.line(el))?.map(Box::new),
            "effects" => props.effects = self.guard(el, |c| c.effect_properties(el))?,
            "scene3d" => props.scene3d = self.guard(el, |c| c.scene3d(el))?.map(Box::new),
            "sp3d" => props.sp3d = self.guard(el, |c| c.sp3d(el))?.map(Box::new),
            _ => props.hidden = self.guard(el, |c| c.hidden(el))?.flatten().map(Box::new),
        }
        Ok(true)
    }

    fn hidden(&mut self, el: &Elem) -> Res<Option<HiddenProperties>> {
        let mut h = HiddenProperties::default();
        let mut any = false;
        let mut seen = HashSet::new();
        for item in self.extension_items(el)? {
            if !item.in_namespace(A14) {
                self.r.retained(&item);
                continue;
            }
            let known = matches!(
                item.local.as_str(),
                "hiddenFill"
                    | "hiddenLine"
                    | "hiddenEffects"
                    | "hiddenScene3d"
                    | "hiddenSp3d"
                    | "shadowObscured"
            );
            if !known {
                self.r.retained(&item);
                continue;
            }
            if !seen.insert(item.local.clone()) {
                self.r.note(K::DuplicateElement, &item, None);
                continue;
            }
            any = true;
            match item.local.as_str() {
                "hiddenFill" => {
                    self.r.finish(&item);
                    for kid in self.all_kids(&item)? {
                        if is_fill_element(&kid) && h.fill.is_none() {
                            h.fill = Some(self.fill(&kid)?);
                        } else {
                            self.r.retained(&kid);
                        }
                    }
                }
                "hiddenLine" => h.line = Some(self.line(&item)?),
                "hiddenEffects" => {
                    self.r.finish(&item);
                    for kid in self.all_kids(&item)? {
                        let known = kid.in_namespace(ns::DML)
                            && matches!(kid.local.as_str(), "effectLst" | "effectDag");
                        if known && h.effects.is_none() {
                            h.effects = Some(self.effect_properties(&kid)?);
                        } else {
                            self.r.retained(&kid);
                        }
                    }
                }
                "hiddenScene3d" => h.scene3d = Some(self.scene3d(&item)?),
                "hiddenSp3d" => h.sp3d = Some(self.sp3d(&item)?),
                _ => {
                    let mut e = item.clone();
                    h.shadow_obscured = self.attr(&mut e, "val")?;
                    self.r.finish(&e);
                }
            }
        }
        Ok(any.then_some(h))
    }
}

pub fn is_fill_name(local: &str) -> bool {
    matches!(
        local,
        "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"
    )
}

pub fn is_fill_element(el: &Elem) -> bool {
    el.in_namespace(ns::DML) && is_fill_name(&el.local)
}

pub fn read_fill(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: DrawingLimits,
    el: &Elem,
) -> Result<Option<Fill>, ImportError> {
    Ctx::new(r, rels, limits).guard(el, |c| c.fill(el))
}

pub fn read_line(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: DrawingLimits,
    el: &Elem,
) -> Result<Option<Line>, ImportError> {
    Ctx::new(r, rels, limits).guard(el, |c| c.line(el))
}

pub fn read_effects(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: DrawingLimits,
    el: &Elem,
) -> Result<Option<EffectProperties>, ImportError> {
    Ctx::new(r, rels, limits).guard(el, |c| c.effect_properties(el))
}

pub fn read_blip_fill(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: DrawingLimits,
    el: &Elem,
) -> Result<Option<BlipFill>, ImportError> {
    Ctx::new(r, rels, limits).guard(el, |c| c.blip_fill(el))
}

pub(crate) fn read_blip(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: DrawingLimits,
    el: &Elem,
) -> Result<Option<Blip>, ImportError> {
    Ctx::new(r, rels, limits).guard(el, |c| c.blip(el))
}

pub(crate) fn note_dag_siblings(r: &mut Reader<'_>, el: &Elem, props: &ShapeProperties) {
    if matches!(props.effects, Some(EffectProperties::Dag(_))) && props.fill.is_some() {
        r.note(K::Drawing(DrawingFinding::DagWithSiblings), el, None);
    }
}
