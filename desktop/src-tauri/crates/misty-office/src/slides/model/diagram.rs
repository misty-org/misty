pub mod schema;

use std::collections::BTreeSet;

use crate::slides::model::drawing::ShapeProperties;
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::Fill;
use crate::slides::model::line::Line;
use crate::slides::model::properties::Lexical;
use crate::slides::model::shape::{BlackWhiteMode, Transform};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmlList<T>(pub Vec<T>);

impl<T: Lexical> Lexical for XmlList<T> {
    fn parse_lexical(s: &str) -> Option<Self> {
        s.split_ascii_whitespace()
            .map(T::parse_lexical)
            .collect::<Option<Vec<_>>>()
            .map(Self)
    }
    fn to_lexical(&self) -> String {
        let tokens: Vec<String> = self.0.iter().map(Lexical::to_lexical).collect();
        tokens.join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeProps {
    pub bw_mode: Option<BlackWhiteMode>,
    pub transform: Option<Transform>,
    pub properties: ShapeProperties,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Formatting {
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub effects: Option<EffectProperties>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawingIdentity {
    pub id: Option<u32>,
    pub name: Option<String>,
    pub descr: Option<String>,
    pub hidden: Option<bool>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NvShapeProps {
    pub tx_box: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NvGroupProps {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extensions {
    pub items: Vec<Extension>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    pub uri: Option<String>,
    pub body: schema::Root,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagramRole {
    Data,
    Layout,
    Style,
    Colors,
    Drawing,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetAside {
    pub part: String,
    pub code: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagram {
    pub data: Option<schema::DataModel>,
    pub layout: Option<schema::DiagramDefinition>,
    pub style: Option<schema::StyleDefinition>,
    pub colors: Option<schema::ColorTransform>,
    pub drawing: Option<schema::DspDrawing>,
    pub parts: Vec<(DiagramRole, String)>,
    pub set_aside: Vec<(DiagramRole, SetAside)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Inconsistency {
    MissingPart(DiagramRole),
    DuplicatePoint,
    DanglingConnection,
    DanglingPresentation,
    DanglingShape,
    DefinitionMismatch(DiagramRole),
}

impl Diagram {
    pub fn part(&self, role: DiagramRole) -> Option<&str> {
        self.parts
            .iter()
            .find(|(r, _)| *r == role)
            .map(|(_, p)| p.as_str())
    }

    pub fn is_set_aside(&self, role: DiagramRole) -> bool {
        self.set_aside.iter().any(|(r, _)| *r == role)
    }

    pub fn points(&self) -> &[schema::Pt] {
        self.data
            .as_ref()
            .and_then(|d| d.pt_lst.as_ref())
            .map_or(&[], |l| l.pt.as_slice())
    }

    pub fn connections(&self) -> &[schema::Cxn] {
        self.data
            .as_ref()
            .and_then(|d| d.cxn_lst.as_ref())
            .map_or(&[], |l| l.cxn.as_slice())
    }

    pub fn drawing_shapes(&self) -> Vec<&schema::DspShape> {
        let mut out = Vec::new();
        if let Some(tree) = self.drawing.as_ref().and_then(|d| d.sp_tree.as_deref()) {
            let mut todo = vec![tree];
            while let Some(group) = todo.pop() {
                for item in group.items.iter().rev() {
                    match item {
                        schema::DspGroupShapeItem::GrpSp(g) => todo.push(g),
                        schema::DspGroupShapeItem::Sp(s) => out.push(&**s),
                    }
                }
            }
        }
        out
    }

    pub fn inconsistencies(&self) -> BTreeSet<Inconsistency> {
        use Inconsistency as I;
        let mut found = BTreeSet::new();
        let held = [
            (DiagramRole::Data, self.data.is_some()),
            (DiagramRole::Layout, self.layout.is_some()),
            (DiagramRole::Style, self.style.is_some()),
            (DiagramRole::Colors, self.colors.is_some()),
            (DiagramRole::Drawing, self.drawing.is_some()),
        ];
        for (role, here) in held {
            if !here {
                found.insert(I::MissingPart(role));
            }
        }
        let mut ids = BTreeSet::new();
        for pt in self.points() {
            if let Some(id) = &pt.model_id
                && !ids.insert(norm_id(id))
            {
                found.insert(I::DuplicatePoint);
            }
        }
        let known = |id: &Option<String>| id.as_ref().is_none_or(|id| ids.contains(&norm_id(id)));
        for cxn in self.connections() {
            if !known(&cxn.src_id)
                || !known(&cxn.dest_id)
                || !known(&cxn.par_trans_id.as_ref().filter(|i| *i != "0").cloned())
                || !known(&cxn.sib_trans_id.as_ref().filter(|i| *i != "0").cloned())
            {
                found.insert(I::DanglingConnection);
            }
        }
        let differs = |id: &Option<String>, def: Option<&String>| {
            id.as_ref()
                .zip(def)
                .is_some_and(|(id, def)| !id.is_empty() && id != def)
        };
        for pt in self.points() {
            if let Some(set) = pt.pr_set.as_deref() {
                let parent = &set.pres_assoc_id;
                if parent.as_ref().is_some_and(|p| !p.is_empty()) && !known(parent) {
                    found.insert(I::DanglingPresentation);
                }
                if differs(
                    &set.lo_type_id,
                    self.layout.as_ref().and_then(|l| l.unique_id.as_ref()),
                ) {
                    found.insert(I::DefinitionMismatch(DiagramRole::Layout));
                }
                if differs(
                    &set.qs_type_id,
                    self.style.as_ref().and_then(|s| s.unique_id.as_ref()),
                ) {
                    found.insert(I::DefinitionMismatch(DiagramRole::Style));
                }
                if differs(
                    &set.cs_type_id,
                    self.colors.as_ref().and_then(|c| c.unique_id.as_ref()),
                ) {
                    found.insert(I::DefinitionMismatch(DiagramRole::Colors));
                }
            }
        }
        if !ids.is_empty() && self.drawing_shapes().iter().any(|s| !known(&s.model_id)) {
            found.insert(I::DanglingShape);
        }
        found
    }
}

fn norm_id(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}
