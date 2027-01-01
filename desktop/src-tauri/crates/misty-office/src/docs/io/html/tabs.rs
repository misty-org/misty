use crate::docs::model::v1::{InlineNode, TabAlignment, TabLeader, TabStop};

use super::css::{Declarations, twips};

#[derive(Debug)]
pub(super) enum TabPlan {
    Grid { degraded: bool },
    Leader { leader: Option<TabLeader>, end: i64 },
    Positioned(Vec<TabStop>),
}

const POSITIONED_MAX_CHARS: usize = 120;

pub(super) fn plan(inlines: &[InlineNode], stops: &[TabStop], indent_start: i64) -> TabPlan {
    let tabs = count_tabs(inlines);
    let mut stops: Vec<TabStop> = stops
        .iter()
        .filter(|stop| !matches!(stop.alignment, TabAlignment::Clear | TabAlignment::Bar))
        .cloned()
        .collect();
    stops.sort_by_key(|stop| stop.position_twips);
    if tabs == 0 || stops.is_empty() {
        return TabPlan::Grid { degraded: false };
    }
    let mapped: Vec<Option<&TabStop>> = (0..tabs).map(|index| stops.get(index)).collect();
    if let Some(Some(last)) = mapped.last()
        && matches!(last.alignment, TabAlignment::End | TabAlignment::Decimal)
        && mapped[..tabs - 1]
            .iter()
            .all(|stop| stop.is_some_and(|stop| stop.alignment == TabAlignment::Start))
    {
        return TabPlan::Leader {
            leader: last.leader,
            end: i64::from(last.position_twips) - indent_start,
        };
    }
    if mapped.iter().all(Option::is_some) && visible_chars(inlines) <= POSITIONED_MAX_CHARS {
        return TabPlan::Positioned(mapped.into_iter().flatten().cloned().collect());
    }
    TabPlan::Grid { degraded: true }
}

pub(super) fn placed(stop: &TabStop, indent_start: i64) -> Declarations {
    let at = i64::from(stop.position_twips) - indent_start;
    let mut css = Declarations::default();
    css.set("position", "absolute");
    css.set("top", "0");
    css.set("white-space", "nowrap");
    match stop.alignment {
        TabAlignment::Center => {
            css.set("left", twips(at));
            css.set("transform", "translateX(-50%)");
        }
        TabAlignment::End | TabAlignment::Decimal => {
            css.set("left", "0");
            css.set("width", twips(at.max(0)));
            css.set("text-align", "right");
        }
        _ => css.set("left", twips(at)),
    }
    css
}

pub(super) fn leader_border(leader: Option<TabLeader>) -> Option<&'static str> {
    Some(match leader? {
        TabLeader::Dot | TabLeader::MiddleDot => "1.5px dotted currentColor",
        TabLeader::Hyphen => "1px dashed currentColor",
        TabLeader::Underscore => "1px solid currentColor",
        TabLeader::Heavy => "2px solid currentColor",
    })
}

pub(super) fn split_at_tabs(inlines: &[InlineNode]) -> Vec<Vec<InlineNode>> {
    let mut segments = vec![Vec::new()];
    for inline in inlines {
        split_into(inline, &mut segments);
    }
    segments
}

fn split_into(inline: &InlineNode, segments: &mut Vec<Vec<InlineNode>>) {
    let children = match inline {
        InlineNode::Tab(_) => {
            segments.push(Vec::new());
            return;
        }
        InlineNode::Hyperlink(link) => &link.inlines,
        InlineNode::Field(field) => &field.inlines,
        InlineNode::Sdt(sdt) => &sdt.inlines,
        InlineNode::Revision(revision) => &revision.inlines,
        other => {
            if let Some(last) = segments.last_mut() {
                last.push(other.clone());
            }
            return;
        }
    };
    if count_tabs(children) == 0 {
        if let Some(last) = segments.last_mut() {
            last.push(inline.clone());
        }
        return;
    }
    for (index, part) in split_at_tabs(children).into_iter().enumerate() {
        if index > 0 {
            segments.push(Vec::new());
        }
        if part.is_empty() {
            continue;
        }
        let mut copy = inline.clone();
        match &mut copy {
            InlineNode::Hyperlink(link) => link.inlines = part,
            InlineNode::Field(field) => field.inlines = part,
            InlineNode::Sdt(sdt) => sdt.inlines = part,
            InlineNode::Revision(revision) => revision.inlines = part,
            _ => {}
        }
        if let Some(last) = segments.last_mut() {
            last.push(copy);
        }
    }
}

pub(super) fn count_tabs(inlines: &[InlineNode]) -> usize {
    inlines
        .iter()
        .map(|inline| match inline {
            InlineNode::Tab(_) => 1,
            InlineNode::Hyperlink(link) => count_tabs(&link.inlines),
            InlineNode::Field(field) => count_tabs(&field.inlines),
            InlineNode::Sdt(sdt) => count_tabs(&sdt.inlines),
            InlineNode::Revision(revision) => count_tabs(&revision.inlines),
            _ => 0,
        })
        .sum()
}

fn visible_chars(inlines: &[InlineNode]) -> usize {
    inlines
        .iter()
        .map(|inline| match inline {
            InlineNode::Run(run) => run.text.chars().count(),
            InlineNode::Hyperlink(link) => visible_chars(&link.inlines),
            InlineNode::Field(field) => visible_chars(&field.inlines),
            InlineNode::Sdt(sdt) => visible_chars(&sdt.inlines),
            InlineNode::Revision(revision) => visible_chars(&revision.inlines),
            _ => 0,
        })
        .sum()
}
