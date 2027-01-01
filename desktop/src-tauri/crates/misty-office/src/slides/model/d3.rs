use crate::slides::model::color::{Angle, Color, Percentage};
use crate::slides::model::presentation::Coordinate;
use crate::slides::model::properties::token_enum;

token_enum!(
    PresetCamera {
        LegacyObliqueTopLeft = "legacyObliqueTopLeft",
        LegacyObliqueTop = "legacyObliqueTop",
        LegacyObliqueTopRight = "legacyObliqueTopRight",
        LegacyObliqueLeft = "legacyObliqueLeft",
        LegacyObliqueFront = "legacyObliqueFront",
        LegacyObliqueRight = "legacyObliqueRight",
        LegacyObliqueBottomLeft = "legacyObliqueBottomLeft",
        LegacyObliqueBottom = "legacyObliqueBottom",
        LegacyObliqueBottomRight = "legacyObliqueBottomRight",
        LegacyPerspectiveTopLeft = "legacyPerspectiveTopLeft",
        LegacyPerspectiveTop = "legacyPerspectiveTop",
        LegacyPerspectiveTopRight = "legacyPerspectiveTopRight",
        LegacyPerspectiveLeft = "legacyPerspectiveLeft",
        LegacyPerspectiveFront = "legacyPerspectiveFront",
        LegacyPerspectiveRight = "legacyPerspectiveRight",
        LegacyPerspectiveBottomLeft = "legacyPerspectiveBottomLeft",
        LegacyPerspectiveBottom = "legacyPerspectiveBottom",
        LegacyPerspectiveBottomRight = "legacyPerspectiveBottomRight",
        OrthographicFront = "orthographicFront",
        IsometricTopUp = "isometricTopUp",
        IsometricTopDown = "isometricTopDown",
        IsometricBottomUp = "isometricBottomUp",
        IsometricBottomDown = "isometricBottomDown",
        IsometricLeftUp = "isometricLeftUp",
        IsometricLeftDown = "isometricLeftDown",
        IsometricRightUp = "isometricRightUp",
        IsometricRightDown = "isometricRightDown",
        IsometricOffAxis1Left = "isometricOffAxis1Left",
        IsometricOffAxis1Right = "isometricOffAxis1Right",
        IsometricOffAxis1Top = "isometricOffAxis1Top",
        IsometricOffAxis2Left = "isometricOffAxis2Left",
        IsometricOffAxis2Right = "isometricOffAxis2Right",
        IsometricOffAxis2Top = "isometricOffAxis2Top",
        IsometricOffAxis3Left = "isometricOffAxis3Left",
        IsometricOffAxis3Right = "isometricOffAxis3Right",
        IsometricOffAxis3Bottom = "isometricOffAxis3Bottom",
        IsometricOffAxis4Left = "isometricOffAxis4Left",
        IsometricOffAxis4Right = "isometricOffAxis4Right",
        IsometricOffAxis4Bottom = "isometricOffAxis4Bottom",
        ObliqueTopLeft = "obliqueTopLeft",
        ObliqueTop = "obliqueTop",
        ObliqueTopRight = "obliqueTopRight",
        ObliqueLeft = "obliqueLeft",
        ObliqueRight = "obliqueRight",
        ObliqueBottomLeft = "obliqueBottomLeft",
        ObliqueBottom = "obliqueBottom",
        ObliqueBottomRight = "obliqueBottomRight",
        PerspectiveFront = "perspectiveFront",
        PerspectiveLeft = "perspectiveLeft",
        PerspectiveRight = "perspectiveRight",
        PerspectiveAbove = "perspectiveAbove",
        PerspectiveBelow = "perspectiveBelow",
        PerspectiveAboveLeftFacing = "perspectiveAboveLeftFacing",
        PerspectiveAboveRightFacing = "perspectiveAboveRightFacing",
        PerspectiveContrastingLeftFacing = "perspectiveContrastingLeftFacing",
        PerspectiveContrastingRightFacing = "perspectiveContrastingRightFacing",
        PerspectiveHeroicLeftFacing = "perspectiveHeroicLeftFacing",
        PerspectiveHeroicRightFacing = "perspectiveHeroicRightFacing",
        PerspectiveHeroicExtremeLeftFacing = "perspectiveHeroicExtremeLeftFacing",
        PerspectiveHeroicExtremeRightFacing = "perspectiveHeroicExtremeRightFacing",
        PerspectiveRelaxed = "perspectiveRelaxed",
        PerspectiveRelaxedModerately = "perspectiveRelaxedModerately",
    }
);

token_enum!(
    LightRigDirection {
        Tl = "tl",
        T = "t",
        Tr = "tr",
        L = "l",
        R = "r",
        Bl = "bl",
        B = "b",
        Br = "br",
    }
);

token_enum!(
    LightRigType {
        LegacyFlat1 = "legacyFlat1",
        LegacyFlat2 = "legacyFlat2",
        LegacyFlat3 = "legacyFlat3",
        LegacyFlat4 = "legacyFlat4",
        LegacyNormal1 = "legacyNormal1",
        LegacyNormal2 = "legacyNormal2",
        LegacyNormal3 = "legacyNormal3",
        LegacyNormal4 = "legacyNormal4",
        LegacyHarsh1 = "legacyHarsh1",
        LegacyHarsh2 = "legacyHarsh2",
        LegacyHarsh3 = "legacyHarsh3",
        LegacyHarsh4 = "legacyHarsh4",
        ThreePt = "threePt",
        Balanced = "balanced",
        Soft = "soft",
        Harsh = "harsh",
        Flood = "flood",
        Contrasting = "contrasting",
        Morning = "morning",
        Sunrise = "sunrise",
        Sunset = "sunset",
        Chilly = "chilly",
        Freezing = "freezing",
        Flat = "flat",
        TwoPt = "twoPt",
        Glow = "glow",
        BrightRoom = "brightRoom",
    }
);

token_enum!(
    BevelPreset {
        RelaxedInset = "relaxedInset",
        Circle = "circle",
        Slope = "slope",
        Cross = "cross",
        Angle = "angle",
        SoftRound = "softRound",
        Convex = "convex",
        CoolSlant = "coolSlant",
        Divot = "divot",
        Riblet = "riblet",
        HardEdge = "hardEdge",
        ArtDeco = "artDeco",
    }
);

token_enum!(
    PresetMaterial {
        LegacyMatte = "legacyMatte",
        LegacyPlastic = "legacyPlastic",
        LegacyMetal = "legacyMetal",
        LegacyWireframe = "legacyWireframe",
        Matte = "matte",
        Plastic = "plastic",
        Metal = "metal",
        WarmMatte = "warmMatte",
        TranslucentPowder = "translucentPowder",
        Powder = "powder",
        DkEdge = "dkEdge",
        SoftEdge = "softEdge",
        Clear = "clear",
        Flat = "flat",
        Softmetal = "softmetal",
    }
);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SphereCoords {
    pub latitude: Option<Angle>,
    pub longitude: Option<Angle>,
    pub revolution: Option<Angle>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Point3D {
    pub x: Option<Coordinate>,
    pub y: Option<Coordinate>,
    pub z: Option<Coordinate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Vector3D {
    pub dx: Option<Coordinate>,
    pub dy: Option<Coordinate>,
    pub dz: Option<Coordinate>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Camera {
    pub preset: Option<PresetCamera>,
    pub field_of_view: Option<Angle>,
    pub zoom: Option<Percentage>,
    pub rotation: Option<SphereCoords>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LightRig {
    pub rig: Option<LightRigType>,
    pub direction: Option<LightRigDirection>,
    pub rotation: Option<SphereCoords>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Backdrop {
    pub anchor: Option<Point3D>,
    pub normal: Option<Vector3D>,
    pub up: Option<Vector3D>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scene3D {
    pub camera: Option<Camera>,
    pub light_rig: Option<LightRig>,
    pub backdrop: Option<Backdrop>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bevel {
    pub width: Option<Coordinate>,
    pub height: Option<Coordinate>,
    pub preset: Option<BevelPreset>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shape3D {
    pub z: Option<Coordinate>,
    pub extrusion_height: Option<Coordinate>,
    pub contour_width: Option<Coordinate>,
    pub material: Option<PresetMaterial>,
    pub bevel_top: Option<Bevel>,
    pub bevel_bottom: Option<Bevel>,
    pub extrusion_color: Option<Color>,
    pub contour_color: Option<Color>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlatText {
    pub z: Option<Coordinate>,
}
