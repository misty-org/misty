//! Cross-platform global hotkey hooks for Buddy (macOS + Windows in lockstep):
//! - Buddy voice/agent shortcut: default **`Ctrl+Option`** (macOS) / **`Ctrl+Alt`** (Windows)
//!   supporting **hold-to-talk** and **double-tap to lock/type**.
//! - Global dictation (voice-typing) shortcut: default **Right Option** (macOS) / **Right Alt**
//!   (Windows) to dictate straight into any focused text box.
//!
//! Because standard hotkey APIs cannot detect modifier-only chords, macOS uses
//! `NSEvent` global `flagsChanged` monitors (+ local monitor when Misty is focused), and Windows
//! uses a low-level `WH_KEYBOARD_LL` hook on a dedicated message-loop thread.

use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(360);
const HOLD_THRESHOLD: Duration = Duration::from_millis(220);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    /// Preset or custom descriptor for Buddy summon/voice (`"ctrl+option"`, `"ctrl+shift"`, `"fn+option"`).
    pub buddy_shortcut: String,
    /// Preset or custom descriptor for voice-typing into any focused field (`"right_option"`, `"right_alt"`, `"off"`).
    pub dictation_shortcut: String,
    /// System-wide chord to raise and focus Misty's main window (`"off"`, `"cmd+option+shift"`, `"ctrl+alt+shift"`, `"cmd+ctrl"`).
    #[serde(default)]
    pub show_app_shortcut: String,
    /// System-wide hold-to-talk key for voice calls while another app is in front.
    #[serde(default)]
    pub call_ptt_shortcut: String,
    /// Whether global hooks are active.
    pub enabled: bool,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            buddy_shortcut: if cfg!(target_os = "macos") {
                "ctrl+option".into()
            } else {
                "ctrl+alt".into()
            },
            dictation_shortcut: if cfg!(target_os = "macos") {
                "right_option".into()
            } else {
                "right_alt".into()
            },
            show_app_shortcut: "off".into(),
            call_ptt_shortcut: "off".into(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyAction {
    /// Hold started past threshold → start live voice capture.
    BuddyHoldStart,
    /// Hold released → end speech and run turn.
    BuddyHoldEnd,
    /// Double-tap detected → toggle locked/typing notch island open.
    BuddyDoubleTapLock,
    /// Dictation hotkey pressed → start voice-typing capture.
    DictationStart,
    /// Dictation hotkey released → transcribe & paste at cursor.
    DictationStop,
    /// Global show-app chord pressed → bring Misty's main window to front.
    ShowApp,
    /// Global call hold-to-talk key pressed → unmute active call mic.
    CallPttStart,
    /// Global call hold-to-talk key released → mute active call mic.
    CallPttStop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModifierSnapshot {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub cmd: bool,
    pub right_alt: bool,
    /// True if a non-modifier key was pressed while holding the chord (aborts trigger).
    pub other_key_pressed: bool,
}

impl ModifierSnapshot {
    pub fn matches_buddy(&self, spec: &str) -> bool {
        let s = spec.trim().to_ascii_lowercase();
        match s.as_str() {
            "ctrl+option" | "ctrl+alt" | "control+option" | "control+alt" => {
                self.ctrl && self.alt && !self.shift && !self.cmd
            }
            "ctrl+shift" | "control+shift" => self.ctrl && self.shift && !self.alt && !self.cmd,
            "cmd+option" | "meta+alt" | "super+alt" => {
                self.cmd && self.alt && !self.ctrl && !self.shift
            }
            "option+shift" | "alt+shift" => self.alt && self.shift && !self.ctrl && !self.cmd,
            "off" | "none" | "" => false,
            _ => self.ctrl && self.alt && !self.shift && !self.cmd,
        }
    }

    pub fn matches_dictation(&self, spec: &str) -> bool {
        let s = spec.trim().to_ascii_lowercase();
        match s.as_str() {
            "right_option" | "right_alt" => {
                self.right_alt && !self.ctrl && !self.shift && !self.cmd
            }
            "ctrl+option+shift" | "ctrl+alt+shift" => self.ctrl && self.alt && self.shift,
            "off" | "none" | "" => false,
            _ => self.right_alt && !self.ctrl && !self.shift && !self.cmd,
        }
    }

    pub fn matches_show_app(&self, spec: &str) -> bool {
        let s = spec.trim().to_ascii_lowercase();
        match s.as_str() {
            "cmd+option+shift" | "meta+alt+shift" | "super+alt+shift" => {
                self.cmd && self.alt && self.shift && !self.ctrl
            }
            "ctrl+alt+shift" | "ctrl+option+shift" => {
                self.ctrl && self.alt && self.shift && !self.cmd
            }
            "cmd+ctrl" | "meta+ctrl" | "super+ctrl" => {
                self.cmd && self.ctrl && !self.alt && !self.shift
            }
            _ => false,
        }
    }

    pub fn matches_call_ptt(&self, spec: &str) -> bool {
        let s = spec.trim().to_ascii_lowercase();
        match s.as_str() {
            "right_option" | "right_alt" => {
                self.right_alt && !self.ctrl && !self.shift && !self.cmd
            }
            "ctrl+shift" | "control+shift" => self.ctrl && self.shift && !self.alt && !self.cmd,
            "option+shift" | "alt+shift" => self.alt && self.shift && !self.ctrl && !self.cmd,
            "ctrl+option" | "ctrl+alt" => self.ctrl && self.alt && !self.shift && !self.cmd,
            _ => false,
        }
    }
}

/// Pure, deterministic state machine for hold-to-talk + double-tap lock + dictation key.
pub struct HotkeyStateMachine {
    buddy_active: bool,
    buddy_holding: bool,
    buddy_pressed_at: Option<Instant>,
    buddy_last_tap_at: Option<Instant>,
    buddy_aborted: bool,
    dictation_active: bool,
    dictation_pressed_at: Option<Instant>,
    show_app_active: bool,
    call_ptt_active: bool,
}

impl Default for HotkeyStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl HotkeyStateMachine {
    pub fn new() -> Self {
        Self {
            buddy_active: false,
            buddy_holding: false,
            buddy_pressed_at: None,
            buddy_last_tap_at: None,
            buddy_aborted: false,
            dictation_active: false,
            dictation_pressed_at: None,
            show_app_active: false,
            call_ptt_active: false,
        }
    }

    pub fn update(
        &mut self,
        mods: ModifierSnapshot,
        config: &HotkeyConfig,
        now: Instant,
    ) -> Vec<HotkeyAction> {
        let mut out = Vec::new();

        if mods.other_key_pressed {
            if config.enabled {
                if self.buddy_active && !self.buddy_holding {
                    self.buddy_aborted = true;
                }
                if self.dictation_active {
                    self.dictation_active = false;
                    self.dictation_pressed_at = None;
                    out.push(HotkeyAction::DictationStop);
                }
            }
            return out;
        }

        // --- Global show-app chord (evaluated independently of Buddy's enabled toggle) ---
        let show_now = mods.matches_show_app(&config.show_app_shortcut);
        if show_now && !self.show_app_active {
            self.show_app_active = true;
            out.push(HotkeyAction::ShowApp);
        } else if !show_now {
            self.show_app_active = false;
        }

        // --- Global call Hold-to-talk key (independent of Buddy's enabled toggle) ---
        let ptt_now = mods.matches_call_ptt(&config.call_ptt_shortcut);
        if ptt_now && !self.call_ptt_active {
            self.call_ptt_active = true;
            out.push(HotkeyAction::CallPttStart);
        } else if !ptt_now && self.call_ptt_active {
            self.call_ptt_active = false;
            out.push(HotkeyAction::CallPttStop);
        }

        if !config.enabled {
            self.buddy_active = false;
            self.buddy_holding = false;
            self.buddy_aborted = false;
            self.buddy_pressed_at = None;
            self.dictation_active = false;
            self.dictation_pressed_at = None;
            return out;
        }

        // --- Buddy chord (default Ctrl+Option / Ctrl+Alt) ---
        let buddy_now = mods.matches_buddy(&config.buddy_shortcut);
        if buddy_now && !self.buddy_active {
            self.buddy_active = true;
            self.buddy_aborted = false;
            self.buddy_pressed_at = Some(now);
            // If pressed again quickly after a short tap, lock open immediately.
            if let Some(last) = self.buddy_last_tap_at {
                if now.saturating_duration_since(last) <= DOUBLE_TAP_WINDOW {
                    self.buddy_last_tap_at = None;
                    self.buddy_holding = false;
                    self.buddy_aborted = true; // prevent emitting HoldStart on this locked tap
                    out.push(HotkeyAction::BuddyDoubleTapLock);
                }
            }
        } else if buddy_now && self.buddy_active && !self.buddy_holding && !self.buddy_aborted {
            if let Some(started) = self.buddy_pressed_at {
                if now.saturating_duration_since(started) >= HOLD_THRESHOLD {
                    self.buddy_holding = true;
                    out.push(HotkeyAction::BuddyHoldStart);
                }
            }
        } else if !buddy_now && self.buddy_active {
            let was_holding = self.buddy_holding;
            let was_aborted = self.buddy_aborted;
            self.buddy_active = false;
            self.buddy_holding = false;
            self.buddy_aborted = false;
            let pressed_at = self.buddy_pressed_at.take();
            if was_holding {
                out.push(HotkeyAction::BuddyHoldEnd);
            } else if !was_aborted {
                if let Some(started) = pressed_at {
                    if now.saturating_duration_since(started) < HOLD_THRESHOLD {
                        self.buddy_last_tap_at = Some(now);
                    }
                }
            }
        }

        // --- Dictation key (default Right Option / Right Alt) ---
        let dict_now = mods.matches_dictation(&config.dictation_shortcut);
        if dict_now && !self.dictation_active {
            self.dictation_active = true;
            self.dictation_pressed_at = Some(now);
            out.push(HotkeyAction::DictationStart);
        } else if !dict_now && self.dictation_active {
            self.dictation_active = false;
            let elapsed = self
                .dictation_pressed_at
                .take()
                .map(|t| now.saturating_duration_since(t))
                .unwrap_or_default();
            if elapsed >= Duration::from_millis(80) {
                out.push(HotkeyAction::DictationStop);
            }
        }

        out
    }

    /// Periodic tick called while the chord is held so `HoldStart` fires promptly even when no
    /// new modifier edge event arrives after pressing `Ctrl+Option`.
    pub fn tick(&mut self, config: &HotkeyConfig, now: Instant) -> Vec<HotkeyAction> {
        let mut out = Vec::new();
        if !config.enabled {
            return out;
        }
        if self.buddy_active && !self.buddy_holding && !self.buddy_aborted {
            if let Some(started) = self.buddy_pressed_at {
                if now.saturating_duration_since(started) >= HOLD_THRESHOLD {
                    self.buddy_holding = true;
                    out.push(HotkeyAction::BuddyHoldStart);
                }
            }
        }
        out
    }
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static CONFIG: LazyLock<Mutex<HotkeyConfig>> =
    LazyLock::new(|| Mutex::new(HotkeyConfig::default()));
static MACHINE: LazyLock<Mutex<HotkeyStateMachine>> =
    LazyLock::new(|| Mutex::new(HotkeyStateMachine::new()));

fn config_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("buddy").join("hotkeys.json"))
}

pub(crate) fn config() -> HotkeyConfig {
    CONFIG.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub(crate) fn set_config(next: HotkeyConfig) -> HotkeyConfig {
    *CONFIG.lock().unwrap_or_else(|p| p.into_inner()) = next.clone();
    if let Some(app) = APP.get() {
        if let Some(path) = config_path(app) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(raw) = serde_json::to_string_pretty(&next) {
                let _ = std::fs::write(path, raw);
            }
        }
    }
    next
}

fn dispatch_actions(actions: Vec<HotkeyAction>) {
    if actions.is_empty() {
        return;
    }
    let Some(app) = APP.get().cloned() else {
        return;
    };
    for action in actions {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            match action {
                HotkeyAction::BuddyHoldStart => {
                    let _ = super::bar::hotkey_hold_start(&handle).await;
                }
                HotkeyAction::BuddyHoldEnd => {
                    let _ = super::bar::hotkey_hold_end(&handle).await;
                }
                HotkeyAction::BuddyDoubleTapLock => {
                    let _ = super::bar::hotkey_double_tap_lock();
                }
                HotkeyAction::DictationStart => {
                    let _ = super::global_dictation::start(&handle);
                }
                HotkeyAction::DictationStop => {
                    let _ = super::global_dictation::stop_and_paste(&handle).await;
                }
                HotkeyAction::ShowApp => {
                    let _ = crate::app::tray::show_main_window(&handle);
                }
                HotkeyAction::CallPttStart => {
                    let _ = handle.emit("misty://call-ptt", serde_json::json!({ "pressed": true }));
                }
                HotkeyAction::CallPttStop => {
                    let _ =
                        handle.emit("misty://call-ptt", serde_json::json!({ "pressed": false }));
                }
            }
        });
    }
}

fn feed_snapshot(mods: ModifierSnapshot) {
    let cfg = config();
    let actions =
        MACHINE
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .update(mods, &cfg, Instant::now());
    dispatch_actions(actions);
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if let Some(path) = config_path(app) {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<HotkeyConfig>(&raw) {
                *CONFIG.lock().unwrap_or_else(|p| p.into_inner()) = parsed;
            }
        }
    }

    // Lightweight timer to fire BuddyHoldStart right at HOLD_THRESHOLD even without extra events.
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(45));
        loop {
            interval.tick().await;
            let cfg = config();
            let actions = MACHINE
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .tick(&cfg, Instant::now());
            dispatch_actions(actions);
        }
    });

    start_platform_monitor();
}

#[cfg(target_os = "macos")]
fn start_platform_monitor() {
    use block2::RcBlock;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags};
    use std::ptr::NonNull;

    let handle_event = |event: NonNull<NSEvent>| {
        // SAFETY: AppKit passes a valid NSEvent for the duration of the monitor callback.
        let ev = unsafe { event.as_ref() };
        let flags = ev.modifierFlags();
        let key_code = ev.keyCode();
        // macOS Right Option virtual key code = 61 (0x3D).
        let is_flags_changed = ev.r#type() == objc2_app_kit::NSEventType::FlagsChanged;
        let is_other_key = !is_flags_changed;

        let alt = flags.contains(NSEventModifierFlags::Option);
        // Track right_alt cleanly via NX_DEVICERALTKEYMASK (0x0000_0040) inside raw flags.
        let raw_bits = flags.bits();
        const NX_DEVICERALTKEYMASK: usize = 0x0000_0040;
        let right_alt =
            (raw_bits & NX_DEVICERALTKEYMASK) != 0 || (is_flags_changed && key_code == 61 && alt);

        let snap = ModifierSnapshot {
            ctrl: flags.contains(NSEventModifierFlags::Control),
            alt,
            shift: flags.contains(NSEventModifierFlags::Shift),
            cmd: flags.contains(NSEventModifierFlags::Command),
            right_alt,
            other_key_pressed: is_other_key,
        };
        feed_snapshot(snap);
    };

    if let Some(app) = APP.get().cloned() {
        let _ = app.run_on_main_thread(move || {
            let mask = NSEventMask::FlagsChanged | NSEventMask::KeyDown;
            let global_block = RcBlock::new(move |ev: NonNull<NSEvent>| {
                handle_event(ev);
            });
            let _ = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global_block);
            // Leak intentionally for app lifetime so the global monitor stays registered.
            std::mem::forget(global_block);

            let local_block = RcBlock::new(move |ev: NonNull<NSEvent>| -> *mut NSEvent {
                handle_event(ev);
                ev.as_ptr()
            });
            let _ = unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local_block)
            };
            std::mem::forget(local_block);
        });
    }
}

#[cfg(windows)]
fn start_platform_monitor() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
        VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
        KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    static HOOK_STARTED: AtomicBool = AtomicBool::new(false);
    if HOOK_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    unsafe extern "system" fn ll_keyboard_proc(
        n_code: i32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        if n_code >= 0 {
            let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode as u16;
            let is_modifier = matches!(
                vk,
                VK_CONTROL
                    | VK_LCONTROL
                    | VK_RCONTROL
                    | VK_MENU
                    | VK_LMENU
                    | VK_RMENU
                    | VK_SHIFT
                    | VK_LSHIFT
                    | VK_RSHIFT
                    | VK_LWIN
                    | VK_RWIN
            );
            let msg = w_param as u32;
            let key_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let _key_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
            let is_down = |key: u16| (GetAsyncKeyState(i32::from(key)) as u16 & 0x8000) != 0;

            let snap = ModifierSnapshot {
                ctrl: is_down(VK_CONTROL) || is_down(VK_LCONTROL) || is_down(VK_RCONTROL),
                alt: is_down(VK_MENU) || is_down(VK_LMENU) || is_down(VK_RMENU),
                shift: is_down(VK_SHIFT) || is_down(VK_LSHIFT) || is_down(VK_RSHIFT),
                cmd: is_down(VK_LWIN) || is_down(VK_RWIN),
                right_alt: is_down(VK_RMENU),
                other_key_pressed: !is_modifier && key_down,
            };
            feed_snapshot(snap);
        }
        CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
    }

    std::thread::Builder::new()
        .name("misty-buddy-hotkeys".into())
        .spawn(|| unsafe {
            let hook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(ll_keyboard_proc),
                std::ptr::null_mut(),
                0,
            );
            if hook.is_null() {
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .ok();
}

#[cfg(not(any(target_os = "macos", windows)))]
fn start_platform_monitor() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_to_talk_triggers_after_threshold_and_stops_on_release() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = HotkeyConfig {
            buddy_shortcut: "ctrl+option".into(),
            dictation_shortcut: "right_option".into(),
            show_app_shortcut: "off".into(),
            call_ptt_shortcut: "off".into(),
            enabled: true,
        };
        let t0 = Instant::now();
        let chord = ModifierSnapshot {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert!(sm.update(chord, &cfg, t0).is_empty());
        assert!(sm.tick(&cfg, t0 + Duration::from_millis(100)).is_empty());
        assert_eq!(
            sm.tick(&cfg, t0 + Duration::from_millis(250)),
            vec![HotkeyAction::BuddyHoldStart]
        );
        assert_eq!(
            sm.update(
                ModifierSnapshot::default(),
                &cfg,
                t0 + Duration::from_millis(900)
            ),
            vec![HotkeyAction::BuddyHoldEnd]
        );
    }

    #[test]
    fn double_tap_locks_open() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = HotkeyConfig {
            buddy_shortcut: "ctrl+option".into(),
            dictation_shortcut: "off".into(),
            show_app_shortcut: "off".into(),
            call_ptt_shortcut: "off".into(),
            enabled: true,
        };
        let t0 = Instant::now();
        let chord = ModifierSnapshot {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert!(sm.update(chord, &cfg, t0).is_empty());
        assert!(sm
            .update(
                ModifierSnapshot::default(),
                &cfg,
                t0 + Duration::from_millis(80)
            )
            .is_empty());
        assert_eq!(
            sm.update(chord, &cfg, t0 + Duration::from_millis(220)),
            vec![HotkeyAction::BuddyDoubleTapLock]
        );
    }

    #[test]
    fn dictation_starts_and_stops_cleanly() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = HotkeyConfig::default();
        let t0 = Instant::now();
        let ralt = ModifierSnapshot {
            alt: true,
            right_alt: true,
            ..Default::default()
        };
        assert_eq!(
            sm.update(ralt, &cfg, t0),
            vec![HotkeyAction::DictationStart]
        );
        assert_eq!(
            sm.update(
                ModifierSnapshot::default(),
                &cfg,
                t0 + Duration::from_millis(400)
            ),
            vec![HotkeyAction::DictationStop]
        );
    }

    #[test]
    fn other_key_aborts_pending_buddy_tap() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = HotkeyConfig {
            buddy_shortcut: "ctrl+option".into(),
            dictation_shortcut: "off".into(),
            show_app_shortcut: "off".into(),
            call_ptt_shortcut: "off".into(),
            enabled: true,
        };
        let t0 = Instant::now();
        let chord = ModifierSnapshot {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        sm.update(chord, &cfg, t0);
        sm.update(
            ModifierSnapshot {
                other_key_pressed: true,
                ..chord
            },
            &cfg,
            t0 + Duration::from_millis(40),
        );
        assert!(sm.tick(&cfg, t0 + Duration::from_millis(300)).is_empty());
        assert!(sm
            .update(
                ModifierSnapshot::default(),
                &cfg,
                t0 + Duration::from_millis(320)
            )
            .is_empty());
    }

    #[test]
    fn show_app_shortcut_works_when_buddy_hotkeys_are_disabled() {
        let mut sm = HotkeyStateMachine::new();
        let cfg = HotkeyConfig {
            buddy_shortcut: "ctrl+option".into(),
            dictation_shortcut: "right_option".into(),
            show_app_shortcut: "cmd+option+shift".into(),
            call_ptt_shortcut: "off".into(),
            enabled: false,
        };
        let t0 = Instant::now();
        let show = ModifierSnapshot {
            cmd: true,
            alt: true,
            shift: true,
            ..Default::default()
        };
        assert_eq!(sm.update(show, &cfg, t0), vec![HotkeyAction::ShowApp]);
        // Releasing and pressing Buddy/dictation while Buddy is disabled emits nothing.
        assert!(sm
            .update(
                ModifierSnapshot::default(),
                &cfg,
                t0 + Duration::from_millis(50)
            )
            .is_empty());
        let buddy = ModifierSnapshot {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert!(sm
            .update(buddy, &cfg, t0 + Duration::from_millis(100))
            .is_empty());
        assert!(sm.tick(&cfg, t0 + Duration::from_millis(400)).is_empty());
    }
}
