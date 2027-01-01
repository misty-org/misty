use crate::slides::model::color::{Angle, Color, Percentage};
use crate::slides::model::fill::{Fill, RectAlignment};
use crate::slides::model::presentation::Coordinate;
use crate::slides::model::properties::token_enum;

token_enum!(
    PresetShadow {
        Shdw1 = "shdw1",
        Shdw2 = "shdw2",
        Shdw3 = "shdw3",
        Shdw4 = "shdw4",
        Shdw5 = "shdw5",
        Shdw6 = "shdw6",
        Shdw7 = "shdw7",
        Shdw8 = "shdw8",
        Shdw9 = "shdw9",
        Shdw10 = "shdw10",
        Shdw11 = "shdw11",
        Shdw12 = "shdw12",
        Shdw13 = "shdw13",
        Shdw14 = "shdw14",
        Shdw15 = "shdw15",
        Shdw16 = "shdw16",
        Shdw17 = "shdw17",
        Shdw18 = "shdw18",
        Shdw19 = "shdw19",
        Shdw20 = "shdw20",
    }
);

token_enum!(
    BlendMode {
        Over = "over",
        Mult = "mult",
        Screen = "screen",
        Darken = "darken",
        Lighten = "lighten",
    }
);

token_enum!(
    EffectContainerType {
        Sib = "sib",
        Tree = "tree",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectContainer {
    pub container_type: Option<EffectContainerType>,
    pub name: Option<String>,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OuterShadow {
    pub blur_radius: Option<Coordinate>,
    pub distance: Option<Coordinate>,
    pub direction: Option<Angle>,
    pub sx: Option<Percentage>,
    pub sy: Option<Percentage>,
    pub kx: Option<Angle>,
    pub ky: Option<Angle>,
    pub align: Option<RectAlignment>,
    pub rotate_with_shape: Option<bool>,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reflection {
    pub blur_radius: Option<Coordinate>,
    pub start_alpha: Option<Percentage>,
    pub start_position: Option<Percentage>,
    pub end_alpha: Option<Percentage>,
    pub end_position: Option<Percentage>,
    pub distance: Option<Coordinate>,
    pub direction: Option<Angle>,
    pub fade_direction: Option<Angle>,
    pub sx: Option<Percentage>,
    pub sy: Option<Percentage>,
    pub kx: Option<Angle>,
    pub ky: Option<Angle>,
    pub align: Option<RectAlignment>,
    pub rotate_with_shape: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TransformEffect {
    pub sx: Option<Percentage>,
    pub sy: Option<Percentage>,
    pub kx: Option<Angle>,
    pub ky: Option<Angle>,
    pub tx: Option<Coordinate>,
    pub ty: Option<Coordinate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Container(EffectContainer),
    Reference(Option<String>),
    AlphaBiLevel(Option<Percentage>),
    AlphaCeiling,
    AlphaFloor,
    AlphaInverse(Option<Color>),
    AlphaModulate(Option<EffectContainer>),
    AlphaModulateFixed(Option<Percentage>),
    AlphaOutset(Option<Coordinate>),
    AlphaReplace(Option<Percentage>),
    BiLevel(Option<Percentage>),
    Blend {
        blend: Option<BlendMode>,
        container: Option<EffectContainer>,
    },
    Blur {
        radius: Option<Coordinate>,
        grow: Option<bool>,
    },
    ColorChange {
        use_alpha: Option<bool>,
        from: Option<Color>,
        to: Option<Color>,
    },
    ColorReplace(Option<Color>),
    Duotone(Vec<Color>),
    Fill(Option<Fill>),
    FillOverlay {
        blend: Option<BlendMode>,
        fill: Option<Fill>,
    },
    Glow {
        radius: Option<Coordinate>,
        color: Option<Color>,
    },
    Grayscale,
    Hsl {
        hue: Option<Angle>,
        sat: Option<Percentage>,
        lum: Option<Percentage>,
    },
    InnerShadow {
        blur_radius: Option<Coordinate>,
        distance: Option<Coordinate>,
        direction: Option<Angle>,
        color: Option<Color>,
    },
    Luminance {
        bright: Option<Percentage>,
        contrast: Option<Percentage>,
    },
    OuterShadow(Box<OuterShadow>),
    PresetShadow {
        preset: Option<PresetShadow>,
        distance: Option<Coordinate>,
        direction: Option<Angle>,
        color: Option<Color>,
    },
    Reflection(Box<Reflection>),
    RelativeOffset {
        tx: Option<Percentage>,
        ty: Option<Percentage>,
    },
    SoftEdge(Option<Coordinate>),
    Tint {
        hue: Option<Angle>,
        amount: Option<Percentage>,
    },
    Transform(Box<TransformEffect>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectProperties {
    List(Vec<Effect>),
    Dag(EffectContainer),
}

token_enum!(
    ArtisticEffect {
        Blur = "artisticBlur",
        Cement = "artisticCement",
        ChalkSketch = "artisticChalkSketch",
        CrisscrossEtching = "artisticCrisscrossEtching",
        Cutout = "artisticCutout",
        FilmGrain = "artisticFilmGrain",
        Glass = "artisticGlass",
        GlowDiffused = "artisticGlowDiffused",
        GlowEdges = "artisticGlowEdges",
        LightScreen = "artisticLightScreen",
        LineDrawing = "artisticLineDrawing",
        Marker = "artisticMarker",
        MosiaicBubbles = "artisticMosiaicBubbles",
        PaintStrokes = "artisticPaintStrokes",
        PaintBrush = "artisticPaintBrush",
        PastelsSmooth = "artisticPastelsSmooth",
        PencilGrayscale = "artisticPencilGrayscale",
        PencilSketch = "artisticPencilSketch",
        Photocopy = "artisticPhotocopy",
        PlasticWrap = "artisticPlasticWrap",
        Texturizer = "artisticTexturizer",
        WatercolorSponge = "artisticWatercolorSponge",
    }
);

impl ArtisticEffect {
    pub fn parameter(self) -> (&'static str, i32) {
        match self {
            Self::Blur => ("radius", 100),
            Self::Cement => ("crackSpacing", 100),
            Self::ChalkSketch => ("pressure", 4),
            Self::CrisscrossEtching | Self::MosiaicBubbles | Self::PencilSketch => {
                ("pressure", 100)
            }
            Self::Cutout => ("numberOfShades", 6),
            Self::FilmGrain => ("grainSize", 100),
            Self::Glass | Self::PastelsSmooth | Self::Texturizer => ("scaling", 100),
            Self::GlowDiffused | Self::PaintStrokes => ("intensity", 10),
            Self::GlowEdges | Self::PlasticWrap => ("smoothness", 10),
            Self::LightScreen => ("gridSize", 10),
            Self::LineDrawing | Self::PencilGrayscale => ("pencilSize", 100),
            Self::Marker => ("size", 100),
            Self::PaintBrush | Self::WatercolorSponge => ("brushSize", 10),
            Self::Photocopy => ("detail", 10),
        }
    }

    pub fn has_transparency(self) -> bool {
        self != Self::Blur
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemovalMark {
    pub x1: Option<Percentage>,
    pub y1: Option<Percentage>,
    pub x2: Option<Percentage>,
    pub y2: Option<Percentage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackgroundRemoval {
    pub t: Option<Percentage>,
    pub b: Option<Percentage>,
    pub l: Option<Percentage>,
    pub r: Option<Percentage>,
    pub foreground: Vec<RemovalMark>,
    pub background: Vec<RemovalMark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureEffectKind {
    Artistic {
        effect: ArtisticEffect,
        transparency: Option<Percentage>,
        parameter: Option<i32>,
    },
    BackgroundRemoval(BackgroundRemoval),
    BrightnessContrast {
        bright: Option<Percentage>,
        contrast: Option<Percentage>,
    },
    ColorTemperature(Option<i32>),
    Saturation(Option<Percentage>),
    SharpenSoften(Option<Percentage>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PictureEffect {
    pub visible: Option<bool>,
    pub kind: Option<PictureEffectKind>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageLayer {
    pub embed: Option<String>,
    pub effects: Vec<PictureEffect>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageProperties {
    pub layer: Option<ImageLayer>,
}
