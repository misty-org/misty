mod compile;
mod def;
mod diagnostic;
mod eval;
#[rustfmt::skip]
mod generated;
pub mod math;

pub use compile::{
    CompiledGeometry, GeometryError, RawAxis, RawCommand, RawGeometry, RawGuide, RawHandle,
    RawPath, RawPoint, RawRect, RawSite,
};
pub use def::{
    Arg, AxisDef, Cmd, FillMode, GeometryDef, GuideDef, HandleDef, Op, PathDef, PtDef, RectDef,
    SiteDef,
};
pub use diagnostic::{Diagnostic, Diagnostics};
pub use eval::{
    Adjust, AdjustHandle, AdjustValue, Arc, ConnectionSite, Extents, HandleAxis, Point,
    ResolvedGeometry, ResolvedPath, Segment, TextRect, apply,
};

pub mod limits {
    pub const MAX_GUIDES: usize = 4096;
    pub const MAX_PATHS: usize = 1024;
    pub const MAX_PATH_POINTS: usize = 262_144;
    pub const MAX_HANDLES: usize = 256;
    pub const MAX_SITES: usize = 4096;
    pub const MAX_FORMULA_LEN: usize = 1024;
    pub const MAX_NAME_LEN: usize = 256;
}

fn find(table: &'static [GeometryDef], name: &str) -> Option<&'static GeometryDef> {
    let index = table
        .binary_search_by(|def| def.name.as_ref().cmp(name))
        .ok()?;
    table.get(index)
}

pub fn preset_shape(name: &str) -> Option<&'static GeometryDef> {
    find(&generated::PRESET_SHAPES, name)
}

pub fn text_warp(name: &str) -> Option<&'static GeometryDef> {
    find(&generated::TEXT_WARPS, name)
}

pub fn preset_shapes() -> &'static [GeometryDef] {
    &generated::PRESET_SHAPES
}

pub fn text_warps() -> &'static [GeometryDef] {
    &generated::TEXT_WARPS
}

pub fn builtin_guide_names() -> &'static [&'static str] {
    &generated::BUILTIN_ORDER
}
