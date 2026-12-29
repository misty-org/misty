//! Buddy safety gate, four-mode execution policy (`Background`, `Drive`, `DryRun`, `Guide`),
//! double-Escape kill switch, and human-takeover input arbiter.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The four Buddy desktop control modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BuddyMode {
    /// Acts inside the target app through Accessibility without moving your mouse or stealing focus.
    #[default]
    Background,
    /// Uses your real mouse and keyboard (requires explicit "Allow Drive mode" consent).
    Drive,
    /// Plans and flies the companion cursor to the target, showing what it would do, posting nothing.
    DryRun,
    /// Answers how-to questions, flies the companion with a label, and draws shapes; never acts.
    Guide,
}

impl BuddyMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "background" => Some(Self::Background),
            "drive" | "act" => Some(Self::Drive),
            "dry_run" | "dry-run" | "dryrun" => Some(Self::DryRun),
            "guide" | "point" => Some(Self::Guide),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Drive => "drive",
            Self::DryRun => "dry_run",
            Self::Guide => "guide",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyAction {
    Allow,
    Confirm,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyVerdict {
    pub action: SafetyAction,
    pub reason: String,
}

impl SafetyVerdict {
    pub fn allow(reason: impl Into<String>) -> Self {
        Self {
            action: SafetyAction::Allow,
            reason: reason.into(),
        }
    }
    pub fn confirm(reason: impl Into<String>) -> Self {
        Self {
            action: SafetyAction::Confirm,
            reason: reason.into(),
        }
    }
    pub fn deny(reason: impl Into<String>) -> Self {
        Self {
            action: SafetyAction::Deny,
            reason: reason.into(),
        }
    }
}

/// Mode gating (mirror of Buddy `clients/core/src/safety.rs::check_mode`).
///
/// - `Guide` hard-refuses every acting command (even if Drive consent is granted).
/// - `DryRun` allows planning/preview without posting OS input.
/// - `Background` allows Accessibility element actions & app opens, refusing raw Drive pointer/key
///   hijacking unless the user switches to `Drive`.
/// - `Drive` requires explicit `drive_consent` ("Allow Drive mode" in Settings).
pub fn check_mode(
    mode: BuddyMode,
    is_acting: bool,
    requires_drive_input: bool,
    drive_consent: bool,
) -> Result<(), String> {
    if !is_acting {
        return Ok(());
    }
    match mode {
        BuddyMode::Guide => {
            Err("Guide mode never clicks, types, or changes apps. Switch to Background or Drive to act.".into())
        }
        BuddyMode::DryRun => Ok(()),
        BuddyMode::Background => {
            if requires_drive_input {
                Err("Background mode keeps your pointer untouched and only acts through Accessibility. Switch to Drive mode for direct mouse or keyboard control.".into())
            } else {
                Ok(())
            }
        }
        BuddyMode::Drive => {
            if !drive_consent {
                Err("Drive mode needs consent. Turn on \"Allow Drive mode\" in Settings → Agents → Buddy first.".into())
            } else {
                Ok(())
            }
        }
    }
}

// Move to Trash, Empty Trash, delete immediately (macOS & Windows).
const CONFIRM_COMBOS_MAC: &[&[&str]] = &[
    &["cmd", "delete"],
    &["cmd", "backspace"],
    &["cmd", "shift", "delete"],
    &["cmd", "option", "delete"],
];
const CONFIRM_COMBOS_WIN: &[&[&str]] = &[&["shift", "delete"]];

// Send shortcuts (Mail, Messages, Slack, Gmail, Outlook).
const SEND_COMBOS_MAC: &[&[&str]] = &[&["cmd", "enter"], &["cmd", "shift", "d"]];
const SEND_COMBOS_WIN: &[&[&str]] = &[&["ctrl", "enter"], &["alt", "s"]];

// Navigation, clipboard, and view combos that cannot send, delete, or buy.
const SAFE_COMBOS_MAC: &[&[&str]] = &[
    &["cmd", "l"],
    &["cmd", "t"],
    &["cmd", "f"],
    &["cmd", "c"],
    &["cmd", "a"],
    &["cmd", "z"],
    &["cmd", "shift", "z"],
    &["cmd", "space"],
    &["cmd", "tab"],
    &["cmd", "shift", "t"],
    &["cmd", "r"],
    &["cmd", "["],
    &["cmd", "]"],
    &["cmd", "="],
    &["cmd", "+"],
    &["cmd", "-"],
    &["cmd", "0"],
    &["cmd", "up"],
    &["cmd", "down"],
    &["shift", "tab"],
    &["cmd", "shift", "tab"],
    &["ctrl", "tab"],
    &["ctrl", "shift", "tab"],
];
const SAFE_COMBOS_WIN: &[&[&str]] = &[
    &["ctrl", "l"],
    &["ctrl", "t"],
    &["ctrl", "f"],
    &["ctrl", "c"],
    &["ctrl", "a"],
    &["ctrl", "z"],
    &["ctrl", "y"],
    &["ctrl", "r"],
    &["ctrl", "tab"],
    &["ctrl", "="],
    &["ctrl", "+"],
    &["ctrl", "-"],
    &["ctrl", "0"],
    &["ctrl", "home"],
    &["ctrl", "end"],
    &["shift", "tab"],
    &["alt", "tab"],
    &["alt", "left"],
    &["alt", "right"],
    &["ctrl", "shift", "tab"],
    &["ctrl", "shift", "t"],
];

const SAFE_SINGLE_KEYS: &[&str] = &[
    "up", "down", "left", "right", "tab", "esc", "escape", "pageup", "pagedown", "home", "end",
];

// Hard-deny patterns for typed text (destructive shell / credential exfiltration).
const HARD_DENY_PATTERNS: &[(&str, &str)] = &[
    ("rm -rf", "Refused destructive shell deletion command."),
    ("rm -fr", "Refused destructive shell deletion command."),
    ("mkfs.", "Refused disk formatting command."),
    ("dd if=", "Refused raw disk write command."),
    ("chmod 777", "Refused unsafe permission change."),
    ("sudo ", "Refused privileged sudo command."),
    ("curl ", "Refused piped shell download in desktop typing."),
    ("diskutil erase", "Refused disk erase command."),
];

// Always-confirm triggers when appearing in a command description or typed text.
const CONFIRM_KEYWORDS: &[(&str, &str)] = &[
    (
        "password",
        "Entering passwords or credentials requires confirmation.",
    ),
    ("passcode", "Entering passcodes requires confirmation."),
    ("empty trash", "Emptying Trash cannot be undone."),
    ("permanently delete", "Permanent deletion cannot be undone."),
    ("delete account", "Deleting an account cannot be undone."),
    ("purchase", "Purchases require explicit confirmation."),
    (
        "checkout",
        "Checkout / payment actions require confirmation.",
    ),
    ("wire transfer", "Financial transfers require confirmation."),
    ("send money", "Financial transfers require confirmation."),
];

fn normalize_key_token(token: &str) -> &str {
    match token {
        "command" | "meta" | "super" => "cmd",
        "control" => "ctrl",
        "option" => "alt",
        "return" => "enter",
        "escape" => "esc",
        other => other,
    }
}

fn chord_set(chord: &str) -> BTreeSet<String> {
    chord
        .trim()
        .to_ascii_lowercase()
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| normalize_key_token(s).to_string())
        .collect()
}

fn matches_any_combo(keys: &BTreeSet<String>, combos: &[&[&str]]) -> bool {
    combos.iter().any(|combo| {
        combo.len() == keys.len() && combo.iter().all(|k| keys.contains(normalize_key_token(k)))
    })
}

/// Evaluate Buddy's deterministic rule layer for a keyboard chord.
pub fn rule_check_chord(chord: &str) -> SafetyVerdict {
    let keys = chord_set(chord);
    if keys.is_empty() {
        return SafetyVerdict::deny("Empty key chord.");
    }
    if keys.len() == 1 && SAFE_SINGLE_KEYS.contains(&keys.iter().next().unwrap().as_str()) {
        return SafetyVerdict::allow("Safe navigation key.");
    }
    if matches_any_combo(&keys, CONFIRM_COMBOS_MAC) || matches_any_combo(&keys, CONFIRM_COMBOS_WIN)
    {
        return SafetyVerdict::confirm(format!("Confirm delete shortcut ({chord})."));
    }
    if matches_any_combo(&keys, SEND_COMBOS_MAC) || matches_any_combo(&keys, SEND_COMBOS_WIN) {
        return SafetyVerdict::confirm(format!("Confirm send shortcut ({chord})."));
    }
    if matches_any_combo(&keys, SAFE_COMBOS_MAC) || matches_any_combo(&keys, SAFE_COMBOS_WIN) {
        return SafetyVerdict::allow("Safe navigation or view shortcut.");
    }
    // Quit / close-window shortcuts ask first so the agent never loses unsaved work.
    if (keys.contains("cmd") && keys.contains("q")) || (keys.contains("alt") && keys.contains("f4"))
    {
        return SafetyVerdict::confirm(format!("Confirm quitting app ({chord})."));
    }
    SafetyVerdict::allow("Standard shortcut.")
}

/// Evaluate Buddy's deterministic rule layer for text being typed or inserted.
pub fn rule_check_text(text: &str) -> SafetyVerdict {
    let lower = text.to_ascii_lowercase();
    for (pat, reason) in HARD_DENY_PATTERNS {
        if lower.contains(pat) {
            return SafetyVerdict::deny(*reason);
        }
    }
    if text.contains('\n') || text.contains('\r') {
        return SafetyVerdict::confirm(
            "Text contains a newline/Return that may submit a form or send a message.",
        );
    }
    for (kw, reason) in CONFIRM_KEYWORDS {
        if lower.contains(kw) {
            return SafetyVerdict::confirm(*reason);
        }
    }
    SafetyVerdict::allow("Safe text entry.")
}

/// Why the keys or the text of one of the `computer` tools may not be sent, also inside a sequence.
pub fn refused_input(tool: &str, input: &Value) -> Option<String> {
    let text = |field: &str| input[field].as_str().unwrap_or("");
    let verdict = match tool {
        "computer.press_key" => input["key"].as_str().map(rule_check_chord)?,
        "computer.type_text" => rule_check_text(text("text")),
        "computer.set_element_value" => rule_check_text(text("value")),
        "computer.sequence" => {
            return input["actions"].as_array()?.iter().find_map(|step| {
                match step["type"].as_str() {
                    Some("key") => refused_input("computer.press_key", step),
                    Some("type") => refused_input("computer.type_text", step),
                    _ => None,
                }
            })
        }
        _ => return None,
    };
    (verdict.action != SafetyAction::Allow).then_some(verdict.reason)
}

/// Evaluate a high-level user prompt or tool action description for high-risk actions.
pub fn rule_check_intent(prompt: &str) -> SafetyVerdict {
    let lower = prompt.to_ascii_lowercase();
    for (pat, reason) in HARD_DENY_PATTERNS {
        if lower.contains(pat) {
            return SafetyVerdict::deny(*reason);
        }
    }
    for (kw, reason) in CONFIRM_KEYWORDS {
        if lower.contains(kw) {
            return SafetyVerdict::confirm(*reason);
        }
    }
    SafetyVerdict::allow("Allowed.")
}

/// Buddy double-Escape kill switch: pressing Escape twice within 1.0 second stops everything.
#[derive(Debug, Default)]
pub struct KillSwitch {
    last_escape: Option<Instant>,
    stopped: bool,
}

impl KillSwitch {
    pub const DOUBLE_ESC_WINDOW: Duration = Duration::from_secs(1);

    pub fn new() -> Self {
        Self::default()
    }

    pub fn on_escape(&mut self, now: Instant) -> bool {
        if let Some(prev) = self.last_escape {
            if now.saturating_duration_since(prev) <= Self::DOUBLE_ESC_WINDOW {
                self.stopped = true;
                self.last_escape = None;
                return true;
            }
        }
        self.last_escape = Some(now);
        false
    }

    pub fn reset(&mut self) {
        self.last_escape = None;
        self.stopped = false;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArbiterDecision {
    Ignore,
    Interrupt,
    KillAll,
}

/// Human-takeover input arbiter (port of Buddy `InputArbiter`):
/// detects when the person moves the mouse away from the agent's cursor or presses Escape twice.
pub struct InputArbiter {
    kill: KillSwitch,
    moves: Vec<Instant>,
    last_agent_pos: Option<(i32, i32)>,
}

impl Default for InputArbiter {
    fn default() -> Self {
        Self::new()
    }
}

impl InputArbiter {
    pub fn new() -> Self {
        Self {
            kill: KillSwitch::new(),
            moves: Vec::new(),
            last_agent_pos: None,
        }
    }

    pub fn note_agent_cursor(&mut self, x: i32, y: i32) {
        self.last_agent_pos = Some((x, y));
    }

    pub fn reset(&mut self) {
        self.kill.reset();
        self.moves.clear();
    }

    pub fn observe_escape(&mut self, now: Instant, agent_busy: bool) -> ArbiterDecision {
        if self.kill.on_escape(now) {
            return ArbiterDecision::KillAll;
        }
        if agent_busy {
            ArbiterDecision::Interrupt
        } else {
            ArbiterDecision::Ignore
        }
    }

    /// Observe real OS pointer coordinates while `Drive` / `DryRun` is active.
    /// Triggers `Interrupt` if the user deliberately moves the mouse away from where the agent
    /// placed it (>= 3 distinct moves within 250 ms, or a > 40 px jump).
    pub fn observe_pointer(
        &mut self,
        x: i32,
        y: i32,
        now: Instant,
        agent_busy: bool,
    ) -> ArbiterDecision {
        if !agent_busy {
            self.moves.clear();
            return ArbiterDecision::Ignore;
        }
        if let Some((ax, ay)) = self.last_agent_pos {
            let dist_sq = i64::from(x - ax).pow(2) + i64::from(y - ay).pow(2);
            // Ignore tiny jitter around the agent's own placed position.
            if dist_sq <= 14 * 14 {
                return ArbiterDecision::Ignore;
            }
            if dist_sq >= 45 * 45 {
                self.moves.clear();
                return ArbiterDecision::Interrupt;
            }
        }
        self.moves
            .retain(|t| now.saturating_duration_since(*t) <= Duration::from_millis(250));
        self.moves.push(now);
        if self.moves.len() >= 3 {
            self.moves.clear();
            ArbiterDecision::Interrupt
        } else {
            ArbiterDecision::Ignore
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_text_are_checked_alone_and_inside_a_sequence() {
        use serde_json::json;
        assert!(refused_input("computer.press_key", &json!({ "key": "cmd+q" })).is_some());
        assert!(refused_input("computer.type_text", &json!({ "text": "sudo reboot" })).is_some());
        let field = json!({ "state": "s1", "ref": 2, "value": "hello\n" });
        assert!(refused_input("computer.set_element_value", &field).is_some());
        let steps = |step| json!({ "actions": [{ "type": "left_click", "x": 1, "y": 1 }, step] });
        for step in [
            json!({ "type": "key", "key": "cmd+return" }),
            json!({ "type": "type", "text": "rm -rf /tmp/foo" }),
        ] {
            assert!(refused_input("computer.sequence", &steps(step)).is_some());
        }
        let fine = steps(json!({ "type": "type", "text": "hello" }));
        assert_eq!(refused_input("computer.sequence", &fine), None);
        assert_eq!(refused_input("computer.left_click", &json!({})), None);
    }

    #[test]
    fn modes_enforce_buddy_policy() {
        assert!(check_mode(BuddyMode::Guide, true, false, true).is_err());
        assert!(check_mode(BuddyMode::Guide, false, false, false).is_ok());
        assert!(check_mode(BuddyMode::DryRun, true, true, false).is_ok());
        assert!(check_mode(BuddyMode::Background, true, false, false).is_ok());
        assert!(check_mode(BuddyMode::Background, true, true, false).is_err());
        assert!(check_mode(BuddyMode::Drive, true, true, false).is_err());
        assert!(check_mode(BuddyMode::Drive, true, true, true).is_ok());
    }

    #[test]
    fn chords_enforce_confirm_and_safe_fast_paths() {
        assert_eq!(rule_check_chord("cmd+l").action, SafetyAction::Allow);
        assert_eq!(rule_check_chord("cmd+delete").action, SafetyAction::Confirm);
        assert_eq!(rule_check_chord("cmd+return").action, SafetyAction::Confirm);
        assert_eq!(rule_check_chord("ctrl+enter").action, SafetyAction::Confirm);
        assert_eq!(rule_check_chord("cmd+q").action, SafetyAction::Confirm);
    }

    #[test]
    fn text_blocks_destructive_shell_and_confirms_newlines() {
        assert_eq!(
            rule_check_text("rm -rf /tmp/foo").action,
            SafetyAction::Deny
        );
        assert_eq!(rule_check_text("sudo reboot").action, SafetyAction::Deny);
        assert_eq!(rule_check_text("hello\n").action, SafetyAction::Confirm);
        assert_eq!(rule_check_text("hello world").action, SafetyAction::Allow);
    }

    #[test]
    fn double_escape_within_one_second_kills_all() {
        let mut arbiter = InputArbiter::new();
        let t0 = Instant::now();
        assert_eq!(arbiter.observe_escape(t0, false), ArbiterDecision::Ignore);
        assert_eq!(
            arbiter.observe_escape(t0 + Duration::from_millis(1500), false),
            ArbiterDecision::Ignore
        );
        assert_eq!(
            arbiter.observe_escape(t0 + Duration::from_millis(2100), true),
            ArbiterDecision::KillAll
        );
    }

    #[test]
    fn human_mouse_takeover_interrupts_drive_mode() {
        let mut arbiter = InputArbiter::new();
        let t0 = Instant::now();
        arbiter.note_agent_cursor(500, 500);
        // Tiny jitter near agent cursor is ignored.
        assert_eq!(
            arbiter.observe_pointer(505, 504, t0, true),
            ArbiterDecision::Ignore
        );
        // Deliberate user drag away immediately interrupts.
        assert_eq!(
            arbiter.observe_pointer(600, 500, t0 + Duration::from_millis(50), true),
            ArbiterDecision::Interrupt
        );
    }
}
