// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) instant command grammar.
//! Zero-latency deterministic local desktop commands:
//! simple navigation requests ("scroll down", "a little more", "again", "open Safari", "new tab",
//! "press cmd+l", "click", "type hello", "clear ink") run in ~1 ms with zero model call, passing
//! through the exact same Freefall mode and safety gate as model-planned commands.

use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use enigo::Button;

use super::annotations;
use super::driver::{action_click, action_key, action_scroll, action_type};
use super::safety_gate::{rule_check_chord, rule_check_text, SafetyVerdict};

const SCROLL_FOLLOWUP_WINDOW: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LocalCommand {
    Scroll { delta_x: i32, delta_y: i32 },
    OpenApp { name: String },
    PressKey { chord: String },
    Click { button: ClickKind },
    TypeText { text: String },
    Label { text: String },
    ClearAnnotations,
}

impl LocalCommand {
    /// True if this command posts OS input or opens an app (refused in Guide mode).
    pub(crate) fn is_acting(&self) -> bool {
        !matches!(self, Self::Label { .. } | Self::ClearAnnotations)
    }

    /// True if this command directly drives the pointer/keyboard (needs Drive mode).
    pub(crate) fn requires_drive_input(&self) -> bool {
        matches!(
            self,
            Self::Scroll { .. }
                | Self::PressKey { .. }
                | Self::Click { .. }
                | Self::TypeText { .. }
        )
    }

    pub(crate) fn safety_verdict(&self) -> SafetyVerdict {
        match self {
            Self::PressKey { chord } => rule_check_chord(chord),
            Self::TypeText { text } => rule_check_text(text),
            _ => SafetyVerdict::allow("Safe instant command."),
        }
    }

    pub(crate) fn summary(&self) -> String {
        match self {
            Self::Scroll { delta_y, .. } if *delta_y > 0 => "Scroll down".into(),
            Self::Scroll { delta_y, .. } if *delta_y < 0 => "Scroll up".into(),
            Self::Scroll { delta_x, .. } if *delta_x > 0 => "Scroll right".into(),
            Self::Scroll { .. } => "Scroll left".into(),
            Self::OpenApp { name } => format!("Open {name}"),
            Self::PressKey { chord } => format!("Press {chord}"),
            Self::Click { button } => format!("{button:?} click"),
            Self::TypeText { text } => format!("Type \"{}\"", text.chars().take(32).collect::<String>()),
            Self::Label { text } => format!("Label \"{text}\""),
            Self::ClearAnnotations => "Clear drawings".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClickKind {
    Left,
    Double,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppTarget {
    Program {
        canonical: &'static str,
        macos: &'static str,
        windows: &'static str,
    },
    UserFolder(&'static str),
}

const PROGRAMS: &[(&str, &str, &str)] = &[
    ("calendar", "Calendar", "outlookcal:"),
    ("mail", "Mail", "mailto:"),
    ("calculator", "Calculator", "calc.exe"),
    ("notes", "Notes", "notepad.exe"),
    ("files", "Finder", "explorer.exe"),
    ("browser", "Safari", "https://www.google.com"),
    ("settings", "System Settings", "ms-settings:"),
    ("music", "Music", "spotify:"),
    ("camera", "Photo Booth", "microsoft.windows.camera:"),
    ("spotify", "Spotify", "spotify:"),
    ("chrome", "Google Chrome", "chrome.exe"),
    ("slack", "Slack", "slack:"),
    ("terminal", "Terminal", "wt.exe"),
    ("messages", "Messages", "ms-chat:"),
    ("photos", "Photos", "ms-photos:"),
    ("textedit", "TextEdit", "notepad.exe"),
    ("notepad", "TextEdit", "notepad.exe"),
];

const FOLDERS: &[&str] = &["desktop", "downloads", "documents", "pictures", "videos"];

const ALIASES: &[(&str, &str)] = &[
    ("safari", "browser"),
    ("web browser", "browser"),
    ("default browser", "browser"),
    ("google chrome", "chrome"),
    ("finder", "files"),
    ("file explorer", "files"),
    ("system settings", "settings"),
    ("system preferences", "settings"),
    ("photo booth", "camera"),
    ("apple music", "music"),
    ("movies", "videos"),
];

pub(crate) fn allowlisted_app_names() -> Vec<&'static str> {
    PROGRAMS
        .iter()
        .map(|(name, _, _)| *name)
        .chain(FOLDERS.iter().copied())
        .collect()
}

fn resolve_target(raw: &str) -> Option<AppTarget> {
    let cleaned = raw
        .trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let cleaned = cleaned.strip_suffix(".app").unwrap_or(&cleaned);
    let canonical = ALIASES
        .iter()
        .find(|(alias, _)| *alias == cleaned)
        .map(|(_, target)| *target)
        .unwrap_or(cleaned);

    if let Some(&(name, macos, windows)) = PROGRAMS.iter().find(|(k, _, _)| *k == canonical) {
        return Some(AppTarget::Program {
            canonical: name,
            macos,
            windows,
        });
    }
    if let Some(&folder) = FOLDERS.iter().find(|&&f| f == canonical) {
        return Some(AppTarget::UserFolder(folder));
    }
    None
}

fn user_folder_path(folder: &str) -> Option<PathBuf> {
    match folder {
        "desktop" => dirs::desktop_dir(),
        "downloads" => dirs::download_dir(),
        "documents" => dirs::document_dir(),
        "pictures" => dirs::picture_dir(),
        "videos" => dirs::video_dir(),
        _ => None,
    }
}

/// Safely open an allowlisted desktop app or standard user folder without any shell interpolation.
pub(crate) fn open_allowlisted_app(raw: &str) -> Result<String, String> {
    let target = resolve_target(raw).ok_or_else(|| {
        format!(
            "\"{raw}\" isn't in the allowlisted quick-open apps ({}). Use OS search (cmd+space / win) instead.",
            allowlisted_app_names().join(", ")
        )
    })?;

    match target {
        AppTarget::UserFolder(folder) => {
            let path = user_folder_path(folder)
                .ok_or_else(|| format!("Couldn't locate your {folder} folder."))?;
            #[cfg(target_os = "macos")]
            {
                Command::new("open")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Couldn't open {folder}: {e}"))?;
            }
            #[cfg(windows)]
            {
                Command::new("explorer.exe")
                    .arg(&path)
                    .spawn()
                    .map_err(|e| format!("Couldn't open {folder}: {e}"))?;
            }
            #[cfg(not(any(target_os = "macos", windows)))]
            {
                let _ = path;
                return Err("Quick-opening folders is only supported on macOS and Windows.".into());
            }
            Ok(format!("Opened {folder} folder."))
        }
        AppTarget::Program {
            canonical: _,
            macos,
            windows,
        } => {
            #[cfg(target_os = "macos")]
            {
                let _ = windows;
                Command::new("open")
                    .args(["-a", macos])
                    .spawn()
                    .map_err(|e| format!("Couldn't open {macos}: {e}"))?;
                Ok(format!("Opened {macos}."))
            }
            #[cfg(windows)]
            {
                let _ = (canonical, macos);
                Command::new("explorer.exe")
                    .arg(windows)
                    .spawn()
                    .map_err(|e| format!("Couldn't open {windows}: {e}"))?;
                Ok(format!("Opened {windows}."))
            }
            #[cfg(not(any(target_os = "macos", windows)))]
            {
                let _ = (canonical, macos, windows);
                Err("Quick-opening apps is only supported on macOS and Windows.".into())
            }
        }
    }
}

fn primary_chord(suffix: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("cmd+{suffix}")
    } else {
        format!("ctrl+{suffix}")
    }
}

fn normalize_chord(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    let primary = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    trimmed
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| match part {
            "primary" => primary,
            "command" => "cmd",
            "control" => "ctrl",
            "option" => "alt",
            "escape" => "esc",
            "return" => "enter",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn normalize_spoken(input: &str) -> String {
    let mut text = input
        .trim()
        .to_ascii_lowercase()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    for prefix in [
        "hey misty, ",
        "hey misty ",
        "misty, ",
        "misty ",
        "hey buddy, ",
        "hey buddy ",
        "hey freefall, ",
        "hey freefall ",
        "can you ",
        "could you ",
        "please, ",
        "please ",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.trim().to_string();
        }
    }
    if let Some(rest) = text.strip_suffix(", please") {
        text = rest.trim().to_string();
    } else if let Some(rest) = text.strip_suffix(" please") {
        text = rest.trim().to_string();
    }
    text
}

fn is_valid_chord(chord: &str) -> bool {
    !chord.is_empty() && super::driver::parse_key_chord(chord).is_ok()
}

pub(crate) struct LocalCommandMatcher {
    last_scroll: Option<(Instant, i32)>,
}

impl Default for LocalCommandMatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalCommandMatcher {
    pub(crate) fn new() -> Self {
        Self { last_scroll: None }
    }

    pub(crate) fn reset(&mut self) {
        self.last_scroll = None;
    }

    pub(crate) fn match_input(&mut self, raw: &str) -> Option<LocalCommand> {
        self.match_input_at(raw, Instant::now())
    }

    fn match_input_at(&mut self, raw: &str, now: Instant) -> Option<LocalCommand> {
        let previous = self.last_scroll.take();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }

        // Literal `type ...` or `label ...` preserves exact casing & punctuation.
        if let Some(rest) = trimmed
            .strip_prefix("type ")
            .or_else(|| trimmed.strip_prefix("Type "))
        {
            if !rest.is_empty() {
                return Some(LocalCommand::TypeText {
                    text: rest.to_string(),
                });
            }
        }
        if let Some(rest) = trimmed
            .strip_prefix("label ")
            .or_else(|| trimmed.strip_prefix("Label "))
        {
            if !rest.trim().is_empty() {
                return Some(LocalCommand::Label {
                    text: rest.trim().to_string(),
                });
            }
        }

        let spoken = normalize_spoken(trimmed);

        // Short follow-up within 15 seconds of a local scroll ("a little more", "again").
        if let Some((at, dir)) = previous {
            if now.saturating_duration_since(at) < SCROLL_FOLLOWUP_WINDOW
                && matches!(
                    spoken.as_str(),
                    "a little more"
                        | "a bit more"
                        | "scroll a little more"
                        | "scroll more"
                        | "more"
                        | "again"
                        | "keep scrolling"
                )
            {
                return Some(LocalCommand::Scroll {
                    delta_x: 0,
                    delta_y: dir * 4,
                });
            }
        }

        // Direct press chord: "press cmd+l", "press primary+t", "press escape"
        if let Some(rest) = spoken.strip_prefix("press ") {
            let chord = normalize_chord(rest);
            if is_valid_chord(&chord) {
                return Some(LocalCommand::PressKey { chord });
            }
        }

        // Allowlisted app/folder launch: "open slack", "open my downloads folder"
        if let Some(rest) = spoken.strip_prefix("open ") {
            let candidate = rest
                .trim_start_matches("my ")
                .trim_start_matches("the ")
                .trim_end_matches(" folder")
                .trim();
            if resolve_target(candidate).is_some() {
                return Some(LocalCommand::OpenApp {
                    name: candidate.to_string(),
                });
            }
        }

        match spoken.as_str() {
            // Instant scrolling
            "scroll down" | "down" => Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: 6,
            }),
            "scroll up" | "up" => Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: -6,
            }),
            "scroll down a lot" | "scroll way down" => Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: 14,
            }),
            "scroll up a lot" | "scroll way up" => Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: -14,
            }),
            "scroll left" => Some(LocalCommand::Scroll {
                delta_x: -6,
                delta_y: 0,
            }),
            "scroll right" => Some(LocalCommand::Scroll {
                delta_x: 6,
                delta_y: 0,
            }),
            "page down" => Some(LocalCommand::PressKey {
                chord: "pagedown".into(),
            }),
            "page up" => Some(LocalCommand::PressKey {
                chord: "pageup".into(),
            }),
            "scroll to top" | "go to top" | "top of page" => Some(LocalCommand::PressKey {
                chord: if cfg!(target_os = "macos") {
                    "cmd+up".into()
                } else {
                    "ctrl+home".into()
                },
            }),
            "scroll to bottom" | "go to bottom" | "bottom of page" => {
                Some(LocalCommand::PressKey {
                    chord: if cfg!(target_os = "macos") {
                        "cmd+down".into()
                    } else {
                        "ctrl+end".into()
                    },
                })
            }

            // Clicks at current pointer
            "click" | "left click" => Some(LocalCommand::Click {
                button: ClickKind::Left,
            }),
            "double click" => Some(LocalCommand::Click {
                button: ClickKind::Double,
            }),
            "right click" => Some(LocalCommand::Click {
                button: ClickKind::Right,
            }),

            // Non-destructive everyday shortcuts
            "new tab" => Some(LocalCommand::PressKey {
                chord: primary_chord("t"),
            }),
            "close tab" => Some(LocalCommand::PressKey {
                chord: primary_chord("w"),
            }),
            "reopen tab" | "reopen closed tab" => Some(LocalCommand::PressKey {
                chord: primary_chord("shift+t"),
            }),
            "next tab" => Some(LocalCommand::PressKey {
                chord: "ctrl+tab".into(),
            }),
            "previous tab" | "prev tab" => Some(LocalCommand::PressKey {
                chord: "ctrl+shift+tab".into(),
            }),
            "address bar" | "focus address bar" | "focus url" => Some(LocalCommand::PressKey {
                chord: primary_chord("l"),
            }),
            "refresh" | "reload" | "reload page" => Some(LocalCommand::PressKey {
                chord: primary_chord("r"),
            }),
            "go back" | "back" => Some(LocalCommand::PressKey {
                chord: if cfg!(target_os = "macos") {
                    "cmd+[".into()
                } else {
                    "alt+left".into()
                },
            }),
            "go forward" | "forward" => Some(LocalCommand::PressKey {
                chord: if cfg!(target_os = "macos") {
                    "cmd+]".into()
                } else {
                    "alt+right".into()
                },
            }),
            "find" | "search page" => Some(LocalCommand::PressKey {
                chord: primary_chord("f"),
            }),
            "copy" | "copy that" => Some(LocalCommand::PressKey {
                chord: primary_chord("c"),
            }),
            "paste" | "paste that" => Some(LocalCommand::PressKey {
                chord: primary_chord("v"),
            }),
            "undo" => Some(LocalCommand::PressKey {
                chord: primary_chord("z"),
            }),
            "redo" => Some(LocalCommand::PressKey {
                chord: if cfg!(target_os = "macos") {
                    "cmd+shift+z".into()
                } else {
                    "ctrl+y".into()
                },
            }),
            "select all" => Some(LocalCommand::PressKey {
                chord: primary_chord("a"),
            }),
            "save" => Some(LocalCommand::PressKey {
                chord: primary_chord("s"),
            }),
            "zoom in" => Some(LocalCommand::PressKey {
                chord: primary_chord("="),
            }),
            "zoom out" => Some(LocalCommand::PressKey {
                chord: primary_chord("-"),
            }),
            "reset zoom" => Some(LocalCommand::PressKey {
                chord: primary_chord("0"),
            }),
            "switch app" | "next app" => Some(LocalCommand::PressKey {
                chord: if cfg!(target_os = "macos") {
                    "cmd+tab".into()
                } else {
                    "alt+tab".into()
                },
            }),

            // Clear visual annotations / ink
            "clear"
            | "clear ink"
            | "clear drawings"
            | "clear overlay"
            | "clear labels"
            | "hide labels"
            | "clear highlights" => Some(LocalCommand::ClearAnnotations),

            _ => None,
        }
    }

    pub(crate) fn record_completed(&mut self, cmd: &LocalCommand) {
        if let LocalCommand::Scroll { delta_y, .. } = cmd {
            if *delta_y != 0 {
                self.last_scroll = Some((Instant::now(), delta_y.signum()));
            }
        }
    }
}

pub(crate) fn execute_local_command(cmd: &LocalCommand) -> Result<String, String> {
    match cmd {
        LocalCommand::Scroll { delta_x, delta_y } => {
            action_scroll(None, None, *delta_x, *delta_y, None)
        }
        LocalCommand::OpenApp { name } => open_allowlisted_app(name),
        LocalCommand::PressKey { chord } => action_key(chord),
        LocalCommand::Click { button } => match button {
            ClickKind::Left => action_click(Button::Left, "Left", None, None, 1, None),
            ClickKind::Double => action_click(Button::Left, "Double", None, None, 2, None),
            ClickKind::Right => action_click(Button::Right, "Right", None, None, 1, None),
        },
        LocalCommand::TypeText { text } => action_type(text),
        LocalCommand::Label { text } => annotations::show_centered_label(text, None),
        LocalCommand::ClearAnnotations => {
            annotations::clear();
            Ok("Cleared screen labels.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_scroll_and_short_followup() {
        let mut matcher = LocalCommandMatcher::new();
        let start = Instant::now();
        let first = matcher.match_input_at("Hey Misty, scroll down please!", start);
        assert_eq!(
            first,
            Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: 6
            })
        );
        matcher.last_scroll = Some((start, 1));
        let follow = matcher.match_input_at("a little more", start + Duration::from_secs(3));
        assert_eq!(
            follow,
            Some(LocalCommand::Scroll {
                delta_x: 0,
                delta_y: 4
            })
        );
        // Expired follow-up falls through to the LLM engine.
        matcher.last_scroll = Some((start, 1));
        assert_eq!(
            matcher.match_input_at("a little more", start + Duration::from_secs(20)),
            None
        );
    }

    #[test]
    fn matches_allowlisted_apps_and_rejects_unknown_apps() {
        let mut matcher = LocalCommandMatcher::new();
        assert_eq!(
            matcher.match_input("open Slack"),
            Some(LocalCommand::OpenApp {
                name: "slack".into()
            })
        );
        assert_eq!(
            matcher.match_input("can you open my downloads folder?"),
            Some(LocalCommand::OpenApp {
                name: "downloads".into()
            })
        );
        assert_eq!(matcher.match_input("open some random unknown binary"), None);
    }

    #[test]
    fn preserves_literal_case_for_type_and_label() {
        let mut matcher = LocalCommandMatcher::new();
        assert_eq!(
            matcher.match_input("Type Hello World!"),
            Some(LocalCommand::TypeText {
                text: "Hello World!".into()
            })
        );
        assert_eq!(
            matcher.match_input("label Mute Button"),
            Some(LocalCommand::Label {
                text: "Mute Button".into()
            })
        );
    }

    #[test]
    fn visual_questions_fall_through_to_engine() {
        let mut matcher = LocalCommandMatcher::new();
        assert_eq!(matcher.match_input("Point to the mute button"), None);
        assert_eq!(matcher.match_input("Download the one with the rings"), None);
        assert_eq!(matcher.match_input("What does this warning mean?"), None);
    }

    #[test]
    fn press_chord_normalizes_primary() {
        let mut matcher = LocalCommandMatcher::new();
        let matched = matcher.match_input("press primary+l");
        let expected = if cfg!(target_os = "macos") {
            "cmd+l"
        } else {
            "ctrl+l"
        };
        assert_eq!(
            matched,
            Some(LocalCommand::PressKey {
                chord: expected.into()
            })
        );
    }
}
