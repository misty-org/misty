use chrono::{DateTime, Local};
use serde_json::Value;

/// One report as the terminal shows it. Everything people wrote is cleaned first, and their
/// messages and notes are set behind a bar, so no text can pass for the command's own.
pub(super) fn report(report: &Value, host: Option<&str>) -> String {
    let field = |name: &str| line(text(&report[name]));
    let id = field("id");
    let mut out = format!(
        "{id}\n  {}, reported {} (number {})\n",
        field("status"),
        time(&report["created_at"]),
        report["seq"].as_i64().unwrap_or_default()
    );
    let mut row = |name: &str, value: &str| {
        out.push_str(format!("  {name:<10}{value}").trim_end());
        out.push('\n');
    };
    row("Reason", &field("reason").replace('_', " "));
    row(
        "Space",
        &format!("{} ({})", field("space_name"), field("space_id")),
    );
    if report["private"] == true {
        row("Seen by", "you alone: it's from a direct or group chat");
    } else {
        row("Seen by", "you and the Space's admins");
    }
    row("Reported", &person(&report["reported"]));
    row("By", &person(&report["reporter"]));
    if report["settled_at"].is_string() {
        let who = match report["settled_by"].as_str() {
            Some("operator") => "you",
            _ => "a Space admin",
        };
        row(
            "Settled",
            &format!("by {who}, {}", time(&report["settled_at"])),
        );
    }
    let note = text(&report["note"]);
    if !note.is_empty() {
        row("Note", "");
        out.push_str(&quoted(note));
    }
    let message = &report["message"];
    if message.is_object() {
        let edited = if message["edited_at"].is_string() {
            format!(", edited {}", time(&message["edited_at"]))
        } else {
            String::new()
        };
        out.push_str(&format!(
            "  {:<10}{}{edited}\n",
            "Message",
            time(&message["created_at"])
        ));
        out.push_str(&quoted(&content(&message["content"])));
        for artifact in items(&message["artifacts"]) {
            out.push_str(&format!(
                "  {:<10}{}\n",
                "Artifact",
                file(artifact, "name", "mime", "size")
            ));
        }
    }
    for attached in items(&report["files"]) {
        out.push_str(&format!(
            "  {:<10}{}\n  {:<10}{}\n",
            "File",
            file(attached, "display_name", "mime_type", "size_bytes"),
            "",
            command(
                host,
                &format!(" download {id} {}", line(text(&attached["id"])))
            )
        ));
    }
    if report["status"] == "open" {
        out.push_str(&format!(
            "  {:<10}{}\n",
            "Settle",
            command(host, &format!(" settle {id} actioned|dismissed"))
        ));
    }
    out
}

pub(super) fn command(host: Option<&str>, rest: &str) -> String {
    let ssh = host
        .map(|host| format!(" --ssh {host}"))
        .unwrap_or_default();
    format!("misty dev server reports{ssh}{rest}")
}

/// Text on one line, without what a terminal would act on: control characters, which can move the
/// cursor or change the window, and the marks that reverse the order text is shown in.
pub(super) fn line(value: &str) -> String {
    value
        .chars()
        .filter_map(|character| match character {
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => Some(' '),
            character if character.is_control() || reorders(character) => None,
            character => Some(character),
        })
        .collect()
}

fn reorders(character: char) -> bool {
    matches!(
        character,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

fn quoted(value: &str) -> String {
    value
        .split(['\n', '\u{2028}', '\u{2029}'])
        .map(|part| format!("    │ {}\n", line(part)))
        .collect()
}

fn content(spans: &Value) -> String {
    items(spans)
        .iter()
        .map(|span| match text(&span["type"]) {
            "mention" => format!("@{}", text(&span["label"]).trim_start_matches('@')),
            "link" => format!("{} ({})", text(&span["label"]), text(&span["url"])),
            _ => text(&span["text"]).to_owned(),
        })
        .collect()
}

fn person(person: &Value) -> String {
    if !person.is_object() {
        return "an account that has been deleted".to_owned();
    }
    format!(
        "{} ({})",
        line(text(&person["username"])),
        line(text(&person["user_id"]))
    )
}

fn file(file: &Value, name: &str, kind: &str, bytes: &str) -> String {
    format!(
        "{} ({}, {})",
        line(text(&file[name])),
        line(text(&file[kind])),
        size(file[bytes].as_u64().unwrap_or_default())
    )
}

fn time(value: &Value) -> String {
    DateTime::parse_from_rfc3339(text(value))
        .map(|time| {
            time.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "at an unknown time".to_owned())
}

pub(super) fn size(bytes: u64) -> String {
    match bytes {
        1 => "1 byte".to_owned(),
        0..=999 => format!("{bytes} bytes"),
        1_000..=999_999 => format!("{:.1} KB", bytes as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
