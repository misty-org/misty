//! What adds to a Bot's power. The server and the screens compare cards the same way.
//!
//! A card that adds nothing may be signed with a device's background key. Anything more needs the key that Touch ID
//! guards. A Bot's name, job, manner, engine and model are not powers, and neither is anything taken away.

use crate::tools::{BotCardScope, PermissionMode};
use serde_json::Value;

use crate::host::bots::bot_card::{
    canonicalize_value, parse_permission_mode, scope_from_spec, BotCardSpec,
};

/// The parts of a card this computer understands. A part it doesn't know could be a power.
const KNOWN_KEYS: &[&str] = &[
    "job",
    "manner",
    "provider",
    "model",
    "usual_space_id",
    "allowed_spaces",
    "allowed_projects",
    "sites",
    "open_web_enabled",
    "open_web_search_engine",
    "command_line_enabled",
    "allowed_network_hosts",
    "approved_actions",
    "permission_mode",
    "daily_minutes_limit",
    "daily_usd_limit_cents",
    "default_device_id",
    "automations_summary",
    "allowed_mcp_servers",
    "own_computer",
];

/// What a new Bot is held against: Full access on one computer, with no folder, command or website on its card yet.
fn starting_card(device: Option<String>) -> BotCardSpec {
    BotCardSpec {
        permission_mode: "bypass".into(),
        daily_minutes_limit: 60,
        daily_usd_limit_cents: 500,
        default_device_id: device,
        ..BotCardSpec::default()
    }
}

fn mode_rank(mode: &str) -> u8 {
    match parse_permission_mode(mode) {
        PermissionMode::Ask => 1,
        PermissionMode::ApprovedAhead => 2,
        PermissionMode::Bypass => 3,
    }
}

/// No limit is the most a Bot can have, and it is written as 0.
fn limit_allowed(limit: i64) -> i64 {
    if limit <= 0 {
        i64::MAX
    } else {
        limit
    }
}

fn adds(next: &[String], before: &[String]) -> bool {
    next.iter().any(|item| !before.contains(item))
}

fn limits_teams(spec: &BotCardSpec) -> bool {
    BotCardScope::limits_teams(&scope_from_spec(spec))
}

fn has_new_unknown_part(next: &Value, before: &Value) -> bool {
    next.as_object().is_none_or(|parts| {
        parts.iter().any(|(key, value)| {
            !KNOWN_KEYS.contains(&key.as_str())
                && before
                    .get(key)
                    .is_none_or(|old| canonicalize_value(old) != canonicalize_value(value))
        })
    })
}

/// Whether `next` lets the Bot do more than `before`. None is a new Bot.
pub(crate) fn raises_powers(
    before: Option<(&BotCardSpec, &Value)>,
    next: &BotCardSpec,
    next_card: &Value,
) -> bool {
    let starting;
    let nothing = Value::Null;
    let (before, before_card) = match before {
        Some(before) => before,
        None => {
            starting = starting_card(next.default_device_id.clone());
            (&starting, &nothing)
        }
    };
    if next
        .default_device_id
        .as_ref()
        .is_some_and(|id| !id.is_empty())
        && next.default_device_id != before.default_device_id
    {
        return true;
    }
    if mode_rank(&next.permission_mode) > mode_rank(&before.permission_mode)
        || limit_allowed(next.daily_minutes_limit) > limit_allowed(before.daily_minutes_limit)
        || limit_allowed(next.daily_usd_limit_cents) > limit_allowed(before.daily_usd_limit_cents)
        || (next.open_web_enabled && !before.open_web_enabled)
        || (next.command_line_enabled && !before.command_line_enabled)
        // On, it gives the Bot a screen and apps. Off, its commands run on the owner's computer again.
        || next.own_computer != before.own_computer
    {
        return true;
    }
    // A card without Spaces on it reaches every Space the permits allow.
    if !before.allowed_spaces.is_empty()
        && (next.allowed_spaces.is_empty() || adds(&next.allowed_spaces, &before.allowed_spaces))
    {
        return true;
    }
    if adds(&next.allowed_projects, &before.allowed_projects)
        // A card without teams on it leaves a Bot every team of its Spaces.
        || (limits_teams(before) && !limits_teams(next))
        || adds(&next.allowed_network_hosts, &before.allowed_network_hosts)
        || adds(&next.approved_actions, &before.approved_actions)
        || adds(&next.allowed_mcp_servers, &before.allowed_mcp_servers)
    {
        return true;
    }
    let new_site = next.sites.iter().any(|site| {
        !before.sites.iter().any(|old| {
            old.origin.eq_ignore_ascii_case(&site.origin)
                && (old.click_allowed || !site.click_allowed)
        })
    });
    new_site || has_new_unknown_part(next_card, before_card)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn spec(card: &Value) -> BotCardSpec {
        serde_json::from_value(card.clone()).unwrap()
    }

    fn raises(before: Option<&Value>, next: &Value) -> bool {
        let old = before.map(|card| (spec(card), card));
        raises_powers(
            old.as_ref().map(|(spec, card)| (spec, *card)),
            &spec(next),
            next,
        )
    }

    fn with(card: &Value, key: &str, value: Value) -> Value {
        let mut card = card.clone();
        card[key] = value;
        card
    }

    #[test]
    fn a_new_bot_with_no_more_than_the_starting_card_adds_nothing() {
        let first = json!({
            "job": "Help", "manner": "Short", "provider": "codex", "model": "x", "permission_mode": "bypass",
            "daily_minutes_limit": 60, "daily_usd_limit_cents": 500, "default_device_id": "mac",
            "allowed_spaces": [], "allowed_projects": [], "sites": [],
        });
        assert!(!raises(None, &first));
        for mode in ["ask", "approved_ahead"] {
            assert!(!raises(None, &with(&first, "permission_mode", json!(mode))));
        }
        for (key, value) in [
            ("daily_minutes_limit", json!(61)),
            // 0 is no limit for both minutes and cents.
            ("daily_minutes_limit", json!(0)),
            ("daily_usd_limit_cents", json!(501)),
            ("daily_usd_limit_cents", json!(0)),
            ("open_web_enabled", json!(true)),
            ("command_line_enabled", json!(true)),
            ("own_computer", json!(true)),
            ("allowed_projects", json!(["/work/shop"])),
            ("allowed_network_hosts", json!(["a.example"])),
            ("approved_actions", json!(["command.run"])),
            ("allowed_mcp_servers", json!(["remote:linear"])),
            ("sites", json!([{ "origin": "https://a.example" }])),
            ("something_new", json!(true)),
        ] {
            assert!(raises(None, &with(&first, key, value)), "{key}");
        }
    }

    #[test]
    fn words_engines_and_less_power_need_no_more_than_the_background_key() {
        let card = json!({
            "job": "Help", "provider": "claude", "model": "a", "permission_mode": "approved_ahead",
            "daily_minutes_limit": 90, "daily_usd_limit_cents": 400, "default_device_id": "mac",
            "usual_space_id": "sp_1", "allowed_spaces": ["sp_1", "sp_2"],
            "allowed_projects": ["/work/shop", "team_web"], "command_line_enabled": true,
            "sites": [{ "origin": "https://a.example", "click_allowed": true }],
        });
        for (key, value) in [
            ("job", json!("Something else")),
            ("manner", json!("Friendly")),
            ("provider", json!("codex")),
            ("model", json!("b")),
            ("usual_space_id", json!("sp_9")),
            ("automations_summary", json!(["Every day"])),
            ("permission_mode", json!("ask")),
            ("daily_minutes_limit", json!(30)),
            ("daily_usd_limit_cents", json!(100)),
            ("allowed_spaces", json!(["sp_1"])),
            ("allowed_projects", json!(["team_web"])),
            ("command_line_enabled", json!(false)),
            ("sites", json!([{ "origin": "https://A.example" }])),
        ] {
            assert!(!raises(Some(&card), &with(&card, key, value)), "{key}");
        }
        for (key, value) in [
            ("permission_mode", json!("bypass")),
            ("daily_usd_limit_cents", json!(0)),
            ("default_device_id", json!("other")),
            ("allowed_spaces", json!([])),
            ("allowed_spaces", json!(["sp_1", "sp_3"])),
            // Without a team it would have every team.
            ("allowed_projects", json!(["/work/shop"])),
            (
                "allowed_projects",
                json!(["/work/shop", "team_web", "/work/b"]),
            ),
        ] {
            assert!(raises(Some(&card), &with(&card, key, value)), "{key}");
        }
    }

    #[test]
    fn turning_a_bots_own_computer_off_is_confirmed_too() {
        let card =
            json!({ "permission_mode": "ask", "daily_minutes_limit": 60, "own_computer": true });
        assert!(!raises(Some(&card), &with(&card, "job", json!("Help"))));
        assert!(raises(
            Some(&card),
            &with(&card, "own_computer", json!(false))
        ));
        let mut without = card.clone();
        without.as_object_mut().unwrap().remove("own_computer");
        assert!(raises(Some(&card), &without));
        // A card signed before there was one says the same as one with it off.
        assert!(!raises(
            Some(&without),
            &with(&without, "own_computer", json!(false))
        ));
        assert!(!serde_json::to_string(&spec(&without))
            .unwrap()
            .contains("own_computer"));
    }

    #[test]
    fn a_limit_where_there_was_none_is_less() {
        let card = json!({ "permission_mode": "ask", "daily_minutes_limit": 0, "daily_usd_limit_cents": 0 });
        for cents in [0, 1, 90_000] {
            assert!(!raises(
                Some(&card),
                &with(&card, "daily_usd_limit_cents", json!(cents))
            ));
        }
        for minutes in [0, 1, 1_440] {
            assert!(!raises(
                Some(&card),
                &with(&card, "daily_minutes_limit", json!(minutes))
            ));
        }
        let limited = json!({ "permission_mode": "ask", "daily_minutes_limit": 60, "daily_usd_limit_cents": 500 });
        assert!(raises(
            Some(&limited),
            &with(&limited, "daily_minutes_limit", json!(0))
        ));
    }
}
