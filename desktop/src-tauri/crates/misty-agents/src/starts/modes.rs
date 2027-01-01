use super::Engine;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeKind {
    Asks,
    Edits,
    Auto,
    Plans,
    NoAsking,
}

impl ModeKind {
    pub fn of_legacy(value: &str) -> Option<Self> {
        match value {
            "ask" | "manual" | "supervised" => Some(Self::Asks),
            "accept-edits" | "auto" => Some(Self::Edits),
            "auto_judge" | "auto-judge" | "judge" => Some(Self::Auto),
            "plan" => Some(Self::Plans),
            "bypass" | "full-access" => Some(Self::NoAsking),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct EngineMode {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: ModeKind,
    #[serde(skip)]
    pub launch: &'static str,
}

pub const fn mode(
    id: &'static str,
    label: &'static str,
    kind: ModeKind,
    launch: &'static str,
) -> EngineMode {
    EngineMode {
        id,
        label,
        kind,
        launch,
    }
}

/// Distinct judge-backed Auto mode. Legacy `"auto"` stays mapped to Accept edits.
pub const AUTO_JUDGE_MODE: EngineMode =
    mode("auto_judge", "Auto (judge)", ModeKind::Auto, "auto_judge");

pub const MISTY_MODES: &[EngineMode] = &[
    mode("ask", "Supervised", ModeKind::Asks, "manual"),
    mode("auto", "Accept edits", ModeKind::Edits, "auto"),
    mode("plan", "Plan", ModeKind::Plans, "plan"),
    AUTO_JUDGE_MODE,
];

pub fn misty_mode(kind: ModeKind) -> crate::engine::modes::MistyMode {
    use crate::engine::modes::MistyMode;
    match kind {
        ModeKind::Asks => MistyMode::Supervised,
        ModeKind::Edits => MistyMode::AcceptEdits,
        ModeKind::Auto => MistyMode::Auto,
        ModeKind::Plans => MistyMode::Plan,
        ModeKind::NoAsking => MistyMode::FullAccess,
    }
}

pub fn enforced(engine_id: &str, modes: &[EngineMode], sandboxed: bool) -> Vec<EngineMode> {
    let Some(kind) = crate::engine::EngineKind::from_id(engine_id) else {
        return modes.to_vec();
    };
    let caps = crate::engine::capabilities::Capabilities::for_engine(kind);
    let support = crate::engine::modes::support(kind, &caps, sandboxed, &[]);
    modes
        .iter()
        .copied()
        .filter(|mode| support.offers(misty_mode(mode.kind)))
        .collect()
}

pub fn offered(engine: &dyn Engine) -> Vec<EngineMode> {
    let mut base = offered_from(engine.modes(), engine.folder_sandbox());
    if !base.iter().any(|mode| mode.kind == ModeKind::Auto) {
        base.push(AUTO_JUDGE_MODE);
    }
    let modes = enforced(engine.id(), &base, engine.folder_sandbox());
    let Some(listed) = reported(engine.id()) else {
        return modes;
    };
    let kept: Vec<EngineMode> = modes
        .iter()
        .copied()
        .filter(|mode| {
            mode.kind == ModeKind::Auto
                || engine
                    .mode_values(mode.id)
                    .iter()
                    .any(|value| listed.iter().any(|id| id == value))
        })
        .collect();
    if kept.is_empty() {
        modes
    } else {
        kept
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedMode {
    pub id: String,
    pub name: Option<String>,
}

pub static REPORTED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, Vec<ListedMode>>>,
> = std::sync::LazyLock::new(Default::default);

pub fn reported(engine_id: &str) -> Option<Vec<String>> {
    listed(engine_id).map(|modes| modes.into_iter().map(|mode| mode.id).collect())
}

pub fn listed(engine_id: &str) -> Option<Vec<ListedMode>> {
    REPORTED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(engine_id)
        .cloned()
}

pub fn learn_listed(engine_id: &str, modes: Vec<ListedMode>) {
    if modes.is_empty() {
        return;
    }
    REPORTED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(engine_id.to_string(), modes);
}

/// Asks an installed engine which modes it knows.
pub async fn learn_reported(engine: &dyn Engine, bin: &str) {
    let Some(flag) = engine.modes_help_flag() else {
        return;
    };
    let Ok(help) = super::models::run_probe(bin, &["--help"], "help").await else {
        return;
    };
    if listed(engine.id()).is_some_and(|modes| modes.iter().any(|mode| mode.name.is_some())) {
        return;
    }
    if let Some(ids) = parse_help_choices(&help, flag) {
        learn_listed(
            engine.id(),
            ids.into_iter()
                .map(|id| ListedMode { id, name: None })
                .collect(),
        );
    }
}

/// Makes sure the modes of an engine are known before it starts. An installed program is asked once.
pub async fn learn_once(engine: &dyn Engine) {
    static ASKED: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, super::BinaryMark>>,
    > = std::sync::LazyLock::new(Default::default);
    if engine.modes_help_flag().is_none() {
        return;
    }
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, engine.id());
    let Some(mark) = super::binary_mark(&bin) else {
        return;
    };
    let before = ASKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(bin.clone(), mark);
    if before != Some(mark) {
        learn_reported(engine, &bin).await;
    }
}

pub fn parse_help_choices(help: &str, flag: &str) -> Option<Vec<String>> {
    let lines: Vec<&str> = help.lines().collect();
    let start = lines.iter().position(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with(flag) && trimmed[flag.len()..].starts_with([' ', '='])
    })?;
    let mut block = lines[start].trim().to_string();
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            break;
        }
        block.push(' ');
        block.push_str(trimmed);
    }
    let at = block.to_ascii_lowercase().find("choices:")? + "choices:".len();
    let rest = &block[at..];
    let end = [
        rest.find(')'),
        rest.find(". "),
        rest.strip_suffix('.').map(str::len),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or(rest.len());
    let ids: Vec<String> = rest[..end]
        .split(',')
        .map(|part| {
            part.trim()
                .trim_matches(|c: char| c == '"' || c == '\'' || c == '.')
        })
        .filter(|id| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .map(str::to_string)
        .collect();
    (!ids.is_empty()).then_some(ids)
}

/// The name a person sees. An agent that does some things without asking isn't called supervised.
pub fn label(engine_id: &str, kind: ModeKind) -> String {
    let asks_about = match crate::engine::EngineKind::from_id(engine_id) {
        Some(crate::engine::EngineKind::HERMES) => Some("Ask before edits"),
        Some(crate::engine::EngineKind::MINIMAX_CODE) => Some("Ask before commands"),
        _ => None,
    };
    match kind {
        ModeKind::Asks if asks_about.is_some() => asks_about.unwrap_or_default().to_owned(),
        ModeKind::Auto => "Auto (judge)".to_owned(),
        _ => misty_mode(kind).label().to_owned(),
    }
}

pub fn offered_from(modes: &[EngineMode], sandboxed: bool) -> Vec<EngineMode> {
    modes
        .iter()
        .copied()
        .filter(|mode| mode.kind != ModeKind::NoAsking || sandboxed)
        .collect()
}

pub fn offered_by_id(engine_id: &str) -> Vec<EngineMode> {
    if engine_id.is_empty() || engine_id == "misty" {
        return MISTY_MODES.to_vec();
    }
    super::engine_by_id(engine_id).map_or_else(Vec::new, |engine| offered(engine.as_ref()))
}

pub fn chosen<'a>(
    modes: &'a [EngineMode],
    id: &str,
    legacy: Option<ModeKind>,
) -> Result<&'a EngineMode, String> {
    let id = id.trim();
    if !id.is_empty() {
        return modes
            .iter()
            .find(|mode| mode.id == id)
            .ok_or_else(|| format!("This engine has no mode called “{id}”."));
    }
    closest(modes, legacy.unwrap_or(ModeKind::Edits))
        .ok_or_else(|| "This engine has no mode to run in here.".to_string())
}

pub fn closest(modes: &[EngineMode], kind: ModeKind) -> Option<&EngineMode> {
    let order: &[ModeKind] = match kind {
        ModeKind::NoAsking => &[
            ModeKind::NoAsking,
            ModeKind::Auto,
            ModeKind::Edits,
            ModeKind::Asks,
        ],
        ModeKind::Auto => &[ModeKind::Auto, ModeKind::Edits, ModeKind::Asks],
        ModeKind::Edits => &[ModeKind::Edits, ModeKind::Asks],
        ModeKind::Plans => &[ModeKind::Plans, ModeKind::Asks],
        ModeKind::Asks => &[ModeKind::Asks],
    };
    order
        .iter()
        .find_map(|kind| modes.iter().find(|mode| mode.kind == *kind))
        .or_else(|| modes.first())
}

pub fn launch_levels(modes: &[EngineMode], sandboxed: bool) -> Vec<&'static str> {
    let mut levels: Vec<&'static str> = Vec::new();
    for mode in offered_from(modes, sandboxed) {
        if !levels.contains(&mode.launch) {
            levels.push(mode.launch);
        }
    }
    levels
}
