use crate::slides::model::shape::PlaceholderType;
use crate::slides::model::text::{TextBody, TextItem};
use crate::slides::model::transition::{SlideTransition, TransitionEffect, TransitionSpeed};

use crate::slides::transaction::animate::{MAX_ADVANCE_MS, tab_view};

use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_TRANSITION_MS: u32 = 60_000;

pub const MAX_NOTES_CHARS: usize = 100_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowSlide {
    pub hidden: bool,
    pub transition: Option<ShowTransition>,
    pub advance_after_ms: Option<u32>,
    pub advance_on_click: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowTransition {
    pub effect: &'static str,
    pub duration_ms: u32,
    pub played_as_is: bool,
    pub direction: String,
}

impl Viewer {
    pub fn show_slide(&self, index: usize) -> Result<ShowSlide, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let Some(part) = self.deck.parts().get(ordinal) else {
            return Ok(ShowSlide {
                hidden: false,
                transition: None,
                advance_after_ms: None,
                advance_on_click: true,
            });
        };
        let transition = part.transition.as_ref().map(|slot| {
            if matches!(slot, crate::slides::model::timing::Slot::Unread) {
                return ShowTransition {
                    effect: "unread",
                    duration_ms: speed_ms(None),
                    played_as_is: false,
                    direction: String::new(),
                };
            }
            if let Some(view) = tab_view(slot)
                && view.effect.as_ref().is_some_and(plays_as_is)
            {
                return transition_of(Some(view));
            }
            let mut shown = transition_of(slot.resolved());
            if let (crate::slides::model::timing::Slot::Alternate(a), Some(r)) =
                (slot, slot.resolved())
                && shown.duration_ms > 0
            {
                let same = |t: &SlideTransition| {
                    core::mem::discriminant(&t.effect) == core::mem::discriminant(&r.effect)
                        && t.effect.as_ref().map(effect_name) == r.effect.as_ref().map(effect_name)
                };
                if let Some(ms) = a
                    .branches
                    .iter()
                    .filter_map(|b| b.value.as_deref())
                    .filter(|t| same(t))
                    .find_map(|t| duration_ms(t.p14_dur.as_deref()))
                {
                    shown.duration_ms = ms;
                }
            }
            shown
        });
        let view = part.transition.as_ref().and_then(tab_view);
        Ok(ShowSlide {
            hidden: part.show == Some(false),
            transition,
            advance_after_ms: view.and_then(|t| t.adv_tm).map(|ms| ms.min(MAX_ADVANCE_MS)),
            advance_on_click: view.is_none_or(|t| t.adv_click != Some(false)),
        })
    }

    pub fn notes_text(&self, index: usize) -> Result<String, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let parts = self.deck.parts();
        let Some(notes) = parts
            .structure
            .entry(ordinal)
            .and_then(|e| e.notes)
            .and_then(|n| parts.get(n))
        else {
            return Ok(String::new());
        };
        let Some(tree) = notes.shape_tree() else {
            return Ok(String::new());
        };
        let mut out = String::new();
        for node in tree.descendants() {
            let is_body = node
                .placeholder()
                .is_some_and(|p| p.placeholder_type == Some(PlaceholderType::Body));
            let Some(body) = node.text_body.as_deref().filter(|_| is_body) else {
                continue;
            };
            if !out.is_empty() {
                out.push('\n');
            }
            push_body(&mut out, body);
            if out.chars().count() > MAX_NOTES_CHARS {
                break;
            }
        }
        if out.chars().count() > MAX_NOTES_CHARS {
            out = out.chars().take(MAX_NOTES_CHARS).collect();
            out.push('\u{2026}');
        }
        Ok(out.trim_end().to_string())
    }
}

fn push_body(out: &mut String, body: &TextBody) {
    for (i, p) in body.paragraphs.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for item in &p.items {
            match item {
                TextItem::Run(r) => out.push_str(r.text.as_deref().unwrap_or("")),
                TextItem::Field(f) => out.push_str(f.text.as_deref().unwrap_or("")),
                TextItem::Break(_) => out.push('\n'),
                TextItem::Math(_) | TextItem::Retained(_) => {}
            }
        }
    }
}

fn speed_ms(speed: Option<TransitionSpeed>) -> u32 {
    match speed {
        Some(TransitionSpeed::Fast) => 500,
        Some(TransitionSpeed::Medium) => 750,
        _ => 1000,
    }
}

fn duration_ms(dur: Option<&str>) -> Option<u32> {
    let ms: u64 = dur?.trim().parse().ok()?;
    Some(u32::try_from(ms.min(u64::from(MAX_TRANSITION_MS))).unwrap_or(MAX_TRANSITION_MS))
}

fn transition_of(t: Option<&SlideTransition>) -> ShowTransition {
    let effect = t.and_then(|t| t.effect.as_ref());
    let name = effect.map_or("", effect_name);
    let instant = matches!(effect, None | Some(TransitionEffect::Cut(_)));
    let duration_ms = if instant {
        0
    } else {
        t.and_then(|t| duration_ms(t.p14_dur.as_deref()))
            .unwrap_or_else(|| speed_ms(t.and_then(|t| t.spd)))
    };
    ShowTransition {
        effect: if name.is_empty() { "none" } else { name },
        duration_ms,
        played_as_is: instant || effect.is_some_and(plays_as_is),
        direction: effect.map_or(String::new(), direction_of),
    }
}

fn plays_as_is(e: &TransitionEffect) -> bool {
    matches!(
        e,
        TransitionEffect::Fade(_)
            | TransitionEffect::Push(_)
            | TransitionEffect::Wipe(_)
            | TransitionEffect::Split(_)
            | TransitionEffect::Cover(_)
            | TransitionEffect::Pull(_)
            | TransitionEffect::Zoom(_)
            | TransitionEffect::Reveal(_)
    )
}

fn direction_of(e: &TransitionEffect) -> String {
    use crate::slides::model::properties::Lexical;
    use crate::slides::model::transition::{
        EightDirection, InOutDirection, LeftRightDirection, OrientationDirection, SideDirection,
    };
    match e {
        TransitionEffect::Fade(t) if t.thru_blk == Some(true) => "black".to_owned(),
        TransitionEffect::Cover(t) | TransitionEffect::Pull(t) => t
            .dir
            .unwrap_or(EightDirection::Side(SideDirection::Left))
            .to_lexical(),
        TransitionEffect::Zoom(t) => t.dir.unwrap_or(InOutDirection::Out).to_lexical(),
        TransitionEffect::Reveal(t) => {
            let d = t.dir.unwrap_or(LeftRightDirection::Left).to_lexical();
            if t.thru_blk == Some(true) {
                format!("{d} black")
            } else {
                d
            }
        }
        TransitionEffect::Push(t) | TransitionEffect::Wipe(t) => {
            t.dir.unwrap_or(SideDirection::Left).to_lexical()
        }
        TransitionEffect::Split(t) => format!(
            "{} {}",
            t.orient
                .unwrap_or(OrientationDirection::Horizontal)
                .to_lexical(),
            t.dir.unwrap_or(InOutDirection::Out).to_lexical()
        ),
        _ => String::new(),
    }
}

fn effect_name(e: &TransitionEffect) -> &'static str {
    use TransitionEffect as E;
    match e {
        E::Blinds(_) => "blinds",
        E::Checker(_) => "checker",
        E::Circle => "circle",
        E::Dissolve => "dissolve",
        E::Comb(_) => "comb",
        E::Cover(_) => "cover",
        E::Cut(_) => "cut",
        E::Diamond => "diamond",
        E::Fade(_) => "fade",
        E::Newsflash => "newsflash",
        E::Plus => "plus",
        E::Pull(_) => "pull",
        E::Push(_) => "push",
        E::Random => "random",
        E::RandomBar(_) => "randomBar",
        E::Split(_) => "split",
        E::Strips(_) => "strips",
        E::Wedge => "wedge",
        E::Wheel(_) => "wheel",
        E::Wipe(_) => "wipe",
        E::Zoom(_) => "zoom",
        E::Vortex(_) => "vortex",
        E::Switch(_) => "switch",
        E::Flip(_) => "flip",
        E::Ripple(_) => "ripple",
        E::Honeycomb => "honeycomb",
        E::Prism(_) => "prism",
        E::Doors(_) => "doors",
        E::Window(_) => "window",
        E::Ferris(_) => "ferris",
        E::Gallery(_) => "gallery",
        E::Conveyor(_) => "conveyor",
        E::Pan(_) => "pan",
        E::Glitter(_) => "glitter",
        E::Warp(_) => "warp",
        E::Flythrough(_) => "flythrough",
        E::Flash => "flash",
        E::Shred(_) => "shred",
        E::Reveal(_) => "reveal",
        E::WheelReverse(_) => "wheelReverse",
        E::Preset(_) => "prstTrans",
        E::Morph(_) => "morph",
    }
}
