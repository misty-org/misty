use super::{Given, Kind, Only, Rules};
use std::collections::BTreeSet;

/// What a run gets when it asks for something below another one: what both allow, and never more than `above`. It is
/// also how a person takes something back while a run works.
pub fn narrow(above: &Given, asked: Given) -> Given {
    Given {
        over: above.over || asked.over,
        mode: above.mode.min(asked.mode),
        rules: both_rules(&above.rules, &asked.rules),
        reach: above
            .reach
            .iter()
            .filter_map(|(kind, only)| Some((*kind, both(*kind, only, asked.reach.get(kind)?))))
            .collect(),
        minutes: smaller_limit(above.minutes, asked.minutes),
        cents: smaller_limit(above.cents, asked.cents),
        asked_by: if asked.asked_by.is_empty() {
            above.asked_by.clone()
        } else {
            asked.asked_by
        },
        ..asked
    }
}

/// The stricter answer about every right, where a right counts before its group.
fn both_rules(a: &Rules, b: &Rules) -> Rules {
    let groups: BTreeSet<_> = a.groups.keys().chain(b.groups.keys()).collect();
    let rights: BTreeSet<_> = a.rights.keys().chain(b.rights.keys()).collect();
    Rules {
        groups: groups
            .into_iter()
            .filter_map(|group| {
                Some((
                    *group,
                    a.groups.get(group).max(b.groups.get(group)).copied()?,
                ))
            })
            .collect(),
        rights: rights
            .into_iter()
            .filter_map(|right| Some((right.clone(), a.about(right).max(b.about(right))?)))
            .collect(),
        changes_per_hour: smaller_limit(a.changes_per_hour, b.changes_per_hour),
    }
}

/// What is in both lists. Of two folders, one inside the other, it is the inner one.
fn both(kind: Kind, a: &Only, b: &Only) -> Only {
    if a.any {
        return b.clone();
    }
    if b.any {
        return a.clone();
    }
    let mut these: Vec<String> = Vec::new();
    for (list, other) in [(a, b), (b, a)] {
        for id in &list.these {
            if other.allows(kind, id) && !these.contains(id) {
                these.push(id.clone());
            }
        }
    }
    Only { any: false, these }
}

/// 0 is no limit.
fn smaller_limit(a: u32, b: u32) -> u32 {
    if a == 0 || b == 0 {
        a.max(b)
    } else {
        a.min(b)
    }
}
