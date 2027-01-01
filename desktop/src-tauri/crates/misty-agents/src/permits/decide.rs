use super::{
    group_of, Answer, Call, Cause, Facts, Given, Group, Kind, Layer, Mode, Permit, Rule,
    RulesChange, Verdict, RIGHTS,
};

const YES: Verdict = Verdict {
    answer: Answer::Yes,
    by: None,
    not_found: false,
    over: false,
};

fn no(by: Cause) -> Verdict {
    Verdict {
        answer: Answer::No,
        by: Some(by),
        ..YES
    }
}

/// The only place that answers. First what the person may do there. For an agent, then everything that holds agents
/// back, where the strictest wins. Facts are `None` when nobody could look them up.
///
/// The guard against losing data comes after a yes and knows nothing of permits.
pub fn decide(permit: &Permit, facts: Option<&Facts>, rules: &[Rule], call: &Call) -> Verdict {
    let (Some(group), false) = (group_of(&call.right), call.chain.is_empty()) else {
        return no(Cause::Unknown);
    };
    if permit.runs.iter().any(|run| run.over) {
        return Verdict {
            over: true,
            ..no(Cause::Run)
        };
    }
    let Some(facts) = facts else {
        return no(Cause::Offline);
    };
    let verdict = person(permit, facts, rules, call, group);
    if verdict != YES || permit.runs.is_empty() {
        return verdict;
    }
    let verdict = agent(permit, rules, call, group);
    let agreed = call
        .yes
        .as_ref()
        .is_some_and(|yes| yes.by == "person" && !call.hash.is_empty() && yes.hash == call.hash);
    if verdict.answer == Answer::Ask && agreed {
        return YES;
    }
    verdict
}

/// Answers for the one who has the rights. It is only ever yes or no, because nobody could answer a question.
fn person(permit: &Permit, facts: &Facts, rules: &[Rule], call: &Call, group: Group) -> Verdict {
    let refused = no(Cause::Layer(Layer::Place));
    let hidden = Verdict {
        not_found: true,
        ..refused.clone()
    };
    let who = [
        vec![format!("person:{}", permit.person)],
        facts
            .roles
            .iter()
            .map(|role| format!("role:{role}"))
            .collect(),
        vec!["everyone".to_owned()],
    ];
    let says = |right: &str, chain: &[String]| {
        said(Layer::Place, rules, chain, &who, right) == Answer::Yes
    };

    if !facts.confirmed && (facts.mine || !permit.runs.is_empty()) {
        return no(Cause::Device);
    }
    // Having made something in a Space doesn't help after leaving it, and owning the Space doesn't open a list of people.
    let in_space = kind_of(&call.chain[0]) == "space";
    if in_space && !facts.member || !facts.mine && (!in_space || facts.private && !facts.listed) {
        return hidden;
    }
    let chief = !facts.private && (facts.owner || says("administrator", &call.chain[..1]));
    if !facts.mine && !chief && in_channel(&call.chain) && !says("messages.read", &call.chain) {
        return hidden;
    }
    // Someone kept out of a category brings nothing along from there. What opens a channel in it has to give it all.
    let closed = (1..call.chain.len() - 1).rfind(|&at| !says("messages.read", &call.chain[..=at]));
    let chain = &call.chain[closed.map_or(0, |at| at + 1)..];
    if call.right == "space.leave" && !facts.owner {
        return YES; // also in a timeout
    }
    if facts.outranked
        || facts.only_look && group != Group::See
        || facts.frozen && matches!(group, Group::Make | Group::Change | Group::Share)
    {
        return refused;
    }
    let holds = |right: &str| match right {
        "space.leave" => false, // the owner hands the Space over first, and nobody gives this away
        "space.delete" | "space.transfer" => facts.owner,
        _ => facts.mine || chief || says(right, chain),
    };
    // Nobody gives what they don't hold.
    if !holds(&call.right) || !call.gives.iter().all(|right| holds(right)) {
        return refused;
    }
    YES
}

/// Answers what its person may do, held back by everyone who has a say over agents.
fn agent(permit: &Permit, rules: &[Rule], call: &Call, group: Group) -> Verdict {
    let mut out = YES;
    let mut stricter = |answer: Answer, by: Cause| {
        if answer > out.answer {
            out = Verdict {
                answer,
                by: Some(by),
                ..YES
            };
        }
    };
    let mut who = vec![vec!["agents".to_owned()]];
    let mut layers = vec![Layer::PlaceAgents, Layer::Own];
    if !permit.bot.is_empty() {
        who.insert(0, vec![format!("bot:{}", permit.bot)]);
        layers.push(Layer::Card);
    }
    let everywhere = and_everywhere(&call.chain);

    // An agent may hold itself back further. Letting go needs its person.
    if call
        .change
        .as_ref()
        .is_some_and(|change| loosens(rules, change))
    {
        stricter(Answer::No, Cause::Person);
    }
    for &layer in &layers {
        stricter(
            said(layer, rules, &everywhere, &who, &call.right),
            Cause::Layer(layer),
        );
    }
    // Only a person's own chat can be widened while it works.
    let outside = if permit.bot.is_empty() && permit.runs.len() == 1 {
        Answer::Ask
    } else {
        Answer::No
    };
    for run in &permit.runs {
        stricter(
            run.rules.about(&call.right).unwrap_or(Answer::Yes),
            Cause::Run,
        );
        stricter(
            run.mode.says(group, kind_of(&call.chain[0]), call.tells),
            Cause::Mode,
        );
        if !reaches(run, call) {
            stricter(outside, Cause::Reach);
        }
    }
    // What was said in a closed place stays with the people in it, unless the person agrees.
    let for_others = permit.runs.iter().any(|run| !run.asked_by.is_empty());
    let carries = |source: &super::Source| {
        source.closed && (source.others || for_others) && !call.chain.contains(&source.place)
    };
    if call.tells && call.read.iter().any(carries) {
        stricter(Answer::Ask, Cause::Read);
    }
    let used_up = |rule: &Rule| {
        (1..=call.changes).contains(&rule.rules.changes_per_hour)
            && layers.contains(&rule.layer)
            && everywhere.contains(&rule.place)
            && who.iter().flatten().any(|name| *name == rule.holder)
    };
    if group != Group::See && rules.iter().any(used_up) {
        stricter(Answer::No, Cause::Limit);
    }
    out
}

/// What one layer says. The closest place that speaks wins. There the first of `who` counts, and among equals, such as
/// someone's roles, the mildest.
fn said(
    layer: Layer,
    rules: &[Rule],
    chain: &[String],
    who: &[Vec<String>],
    right: &str,
) -> Answer {
    for place in chain.iter().rev() {
        for equals in who {
            let mildest = rules
                .iter()
                .filter(|rule| {
                    rule.layer == layer && rule.place == *place && equals.contains(&rule.holder)
                })
                .filter_map(|rule| rule.rules.about(right))
                .min();
            if let Some(answer) = mildest {
                return answer;
            }
        }
    }
    layer.silence()
}

impl Mode {
    /// What a mode adds to work on the computer and in a Space. A person's own pages, such as their calendar, only wait
    /// while planning. An edit is no message to other people.
    pub(crate) fn says(self, group: Group, place: &str, tells: bool) -> Answer {
        match self {
            Mode::Full | Mode::Auto => Answer::Yes,
            _ if group == Group::See => Answer::Yes,
            Mode::Plan => Answer::No,
            _ if !matches!(place, "computer" | "space") => Answer::Yes,
            Mode::Edits if !tells && matches!(group, Group::Make | Group::Change) => Answer::Yes,
            Mode::Edits | Mode::Ask => Answer::Ask,
        }
    }
}

/// The Space a call is in counts too, so nobody has to remember it.
fn reaches(run: &Given, call: &Call) -> bool {
    let allows = |kind: Kind, id: &str| {
        run.reach
            .get(&kind)
            .is_some_and(|only| only.allows(kind, id))
    };
    let space = call.chain[0].strip_prefix("space:");
    space.is_none_or(|id| allows(Kind::Space, id))
        && call.uses.iter().all(|one| allows(one.kind, &one.id))
}

fn kind_of(place: &str) -> &str {
    place.split(':').next().unwrap_or_default()
}

fn in_channel(chain: &[String]) -> bool {
    chain
        .last()
        .is_some_and(|place| matches!(kind_of(place), "category" | "channel" | "thread"))
}

fn and_everywhere(chain: &[String]) -> Vec<String> {
    [&[String::new()], chain].concat()
}

/// Whether agents could do more once a rule is in place. It looks at what holds there, not only at the rule it replaces,
/// because a new rule close by wins over an older one further out.
pub fn loosens(rules: &[Rule], change: &RulesChange) -> bool {
    let (next, chain) = (&change.rule, and_everywhere(&change.chain));
    if chain.last() != Some(&next.place) {
        return true; // it can't be compared
    }
    let after = replaced(rules, next);
    let who = [vec![next.holder.clone()], vec!["agents".to_owned()]];
    let answer = |rules: &[Rule], right: &str| said(next.layer, rules, &chain, &who, right);
    let limit = next.rules.changes_per_hour;
    RIGHTS
        .iter()
        .any(|(right, _)| answer(&after, right) < answer(rules, right))
        || rules.iter().any(|rule| {
            let was = rule.rules.changes_per_hour;
            same_rule(rule, next) && was > 0 && (limit == 0 || limit > was)
        })
}

/// The rules that hold after one came in. A looser one needs the person's signature, so a server that someone broke into
/// can't widen anything.
pub fn accept(rules: &[Rule], change: &RulesChange, signed: bool) -> Vec<Rule> {
    if !signed && loosens(rules, change) {
        return rules.to_vec();
    }
    replaced(rules, &change.rule)
}

fn same_rule(a: &Rule, b: &Rule) -> bool {
    a.layer == b.layer && a.place == b.place && a.holder == b.holder
}

fn replaced(rules: &[Rule], next: &Rule) -> Vec<Rule> {
    let others = rules.iter().filter(|rule| !same_rule(rule, next));
    others.chain([next]).cloned().collect()
}
