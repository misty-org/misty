use crate::slides::model::properties::{Lexical, token_enum};
use crate::slides::model::timing::EmbeddedSound;

token_enum!(
    SideDirection { Left = "l", Up = "u", Right = "r", Down = "d" }
);
token_enum!(
    CornerDirection {
        LeftUp = "lu",
        RightUp = "ru",
        LeftDown = "ld",
        RightDown = "rd",
    }
);
token_enum!(
    InOutDirection { Out = "out", In = "in" }
);
token_enum!(
    OrientationDirection { Horizontal = "horz", Vertical = "vert" }
);
token_enum!(
    TransitionSpeed { Slow = "slow", Medium = "med", Fast = "fast" }
);
token_enum!(
    MorphOption { ByObject = "byObject", ByWord = "byWord", ByChar = "byChar" }
);
token_enum!(
    TransitionPattern { Diamond = "diamond", Hexagon = "hexagon" }
);
token_enum!(
    CenterDirection { Center = "center" }
);
token_enum!(
    ShredPattern { Strip = "strip", Rectangle = "rectangle" }
);
token_enum!(
    LeftRightDirection { Left = "l", Right = "r" }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EightDirection {
    Side(SideDirection),
    Corner(CornerDirection),
}

impl Lexical for EightDirection {
    fn parse_lexical(s: &str) -> Option<Self> {
        SideDirection::parse_lexical(s)
            .map(Self::Side)
            .or_else(|| CornerDirection::parse_lexical(s).map(Self::Corner))
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Side(value) => value.to_lexical(),
            Self::Corner(value) => value.to_lexical(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CornerOrCenter {
    Corner(CornerDirection),
    Center(CenterDirection),
}

impl Lexical for CornerOrCenter {
    fn parse_lexical(s: &str) -> Option<Self> {
        CornerDirection::parse_lexical(s)
            .map(Self::Corner)
            .or_else(|| CenterDirection::parse_lexical(s).map(Self::Center))
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Corner(value) => value.to_lexical(),
            Self::Center(value) => value.to_lexical(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideDirectionTransition {
    pub dir: Option<SideDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CornerDirectionTransition {
    pub dir: Option<CornerDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EightDirectionTransition {
    pub dir: Option<EightDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrientationTransition {
    pub dir: Option<OrientationDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InOutTransition {
    pub dir: Option<InOutDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OptionalBlackTransition {
    pub thru_blk: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SplitTransition {
    pub orient: Option<OrientationDirection>,
    pub dir: Option<InOutDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WheelTransition {
    pub spokes: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftRightDirectionTransition {
    pub dir: Option<LeftRightDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RippleTransition {
    pub dir: Option<CornerOrCenter>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrismTransition {
    pub dir: Option<SideDirection>,
    pub is_content: Option<bool>,
    pub is_inverted: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GlitterTransition {
    pub dir: Option<SideDirection>,
    pub pattern: Option<TransitionPattern>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlyThroughTransition {
    pub dir: Option<InOutDirection>,
    pub has_bounce: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShredTransition {
    pub pattern: Option<ShredPattern>,
    pub dir: Option<InOutDirection>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RevealTransition {
    pub thru_blk: Option<bool>,
    pub dir: Option<LeftRightDirection>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetTransition {
    pub prst: Option<String>,
    pub inv_x: Option<bool>,
    pub inv_y: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MorphTransition {
    pub option: Option<MorphOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionEffect {
    Blinds(OrientationTransition),
    Checker(OrientationTransition),
    Circle,
    Dissolve,
    Comb(OrientationTransition),
    Cover(EightDirectionTransition),
    Cut(OptionalBlackTransition),
    Diamond,
    Fade(OptionalBlackTransition),
    Newsflash,
    Plus,
    Pull(EightDirectionTransition),
    Push(SideDirectionTransition),
    Random,
    RandomBar(OrientationTransition),
    Split(SplitTransition),
    Strips(CornerDirectionTransition),
    Wedge,
    Wheel(WheelTransition),
    Wipe(SideDirectionTransition),
    Zoom(InOutTransition),
    Vortex(SideDirectionTransition),
    Switch(LeftRightDirectionTransition),
    Flip(LeftRightDirectionTransition),
    Ripple(RippleTransition),
    Honeycomb,
    Prism(PrismTransition),
    Doors(OrientationTransition),
    Window(OrientationTransition),
    Ferris(LeftRightDirectionTransition),
    Gallery(LeftRightDirectionTransition),
    Conveyor(LeftRightDirectionTransition),
    Pan(SideDirectionTransition),
    Glitter(GlitterTransition),
    Warp(InOutTransition),
    Flythrough(FlyThroughTransition),
    Flash,
    Shred(ShredTransition),
    Reveal(RevealTransition),
    WheelReverse(WheelTransition),
    Preset(PresetTransition),
    Morph(MorphTransition),
}

impl TransitionEffect {
    pub fn is_extension(&self) -> bool {
        matches!(
            self,
            Self::Vortex(_)
                | Self::Switch(_)
                | Self::Flip(_)
                | Self::Ripple(_)
                | Self::Honeycomb
                | Self::Prism(_)
                | Self::Doors(_)
                | Self::Window(_)
                | Self::Ferris(_)
                | Self::Gallery(_)
                | Self::Conveyor(_)
                | Self::Pan(_)
                | Self::Glitter(_)
                | Self::Warp(_)
                | Self::Flythrough(_)
                | Self::Flash
                | Self::Shred(_)
                | Self::Reveal(_)
                | Self::WheelReverse(_)
                | Self::Preset(_)
                | Self::Morph(_)
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransitionStartSound {
    pub looping: Option<bool>,
    pub snd: Option<EmbeddedSound>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionSoundAction {
    Empty,
    Start(TransitionStartSound),
    End,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlideTransition {
    pub spd: Option<TransitionSpeed>,
    pub adv_click: Option<bool>,
    pub adv_tm: Option<u32>,
    pub p14_dur: Option<String>,
    pub effect: Option<TransitionEffect>,
    pub snd_ac: Option<TransitionSoundAction>,
}
