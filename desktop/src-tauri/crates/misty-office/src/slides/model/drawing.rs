use crate::slides::model::d3::{Scene3D, Shape3D};
use crate::slides::model::effect::EffectProperties;
use crate::slides::model::fill::{BlipFill, Fill};
use crate::slides::model::geometry::Geometry;
use crate::slides::model::line::Line;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HiddenProperties {
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub effects: Option<EffectProperties>,
    pub scene3d: Option<Scene3D>,
    pub sp3d: Option<Shape3D>,
    pub shadow_obscured: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShapeProperties {
    pub geometry: Option<Geometry>,
    pub fill: Option<Fill>,
    pub line: Option<Box<Line>>,
    pub effects: Option<EffectProperties>,
    pub scene3d: Option<Box<Scene3D>>,
    pub sp3d: Option<Box<Shape3D>>,
    pub hidden: Option<Box<HiddenProperties>>,
    pub picture: Option<Box<BlipFill>>,
}
