//! Visual AI cursor overlay injected into agent-controlled browser tabs.
//!
//! Renders a lightweight, `pointer-events: none` gliding SVG pointer with a subtle
//! click ripple on `window[Symbol.for('misty.browser.agent.cursor')]`.
//!
//! Supports three pacing modes (`normal`, `fast`, `instant`) controlled by the user.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CursorPacing {
    /// 280 ms smooth glide + click ripple (default).
    Normal = 0,
    /// 80 ms snappy glide + click ripple.
    Fast = 1,
    /// 0 ms jump, no ripple or delay.
    Instant = 2,
}

impl CursorPacing {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Fast => "fast",
            Self::Instant => "instant",
        }
    }

    pub fn from_name(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "normal" => Ok(Self::Normal),
            "fast" => Ok(Self::Fast),
            "instant" => Ok(Self::Instant),
            other => Err(format!(
                "Unknown cursor pacing “{other}” (expected normal, fast, or instant)."
            )),
        }
    }

    pub fn glide_ms(self) -> u64 {
        match self {
            Self::Normal => 280,
            Self::Fast => 80,
            Self::Instant => 0,
        }
    }

    pub fn glide_wait(self) -> Duration {
        Duration::from_millis(self.glide_ms())
    }
}

static PACING: AtomicU8 = AtomicU8::new(CursorPacing::Normal as u8);

pub fn pacing() -> CursorPacing {
    match PACING.load(Ordering::Relaxed) {
        1 => CursorPacing::Fast,
        2 => CursorPacing::Instant,
        _ => CursorPacing::Normal,
    }
}

pub fn set_pacing(next: CursorPacing) {
    PACING.store(next as u8, Ordering::Relaxed);
}

pub(in crate::browser) fn glide_wait() -> Duration {
    pacing().glide_wait()
}

#[tauri::command]
pub fn browser_agent_pacing_get() -> String {
    pacing().as_str().to_owned()
}

#[tauri::command]
pub fn browser_agent_pacing_set(pacing: String) -> Result<String, String> {
    let next = CursorPacing::from_name(&pacing)?;
    set_pacing(next);
    Ok(next.as_str().to_owned())
}

/// Self-contained, idempotent JS script defining `window[Symbol.for('misty.browser.agent.cursor')]`.
///
/// Safe to evaluate repeatedly: returns early if already installed for the current document.
pub(in crate::browser) const CURSOR_SCRIPT: &str = r##"(() => {
  const KEY = Symbol.for('misty.browser.agent.cursor');
  if (window[KEY]) return;
  const root = document.createElement('div');
  root.setAttribute('data-misty-agent-cursor', '');
  root.style.cssText = 'position:fixed;inset:0;z-index:2147483647;pointer-events:none;overflow:hidden;';

  const cursor = document.createElement('div');
  cursor.style.cssText = [
    'position:fixed',
    'left:0',
    'top:0',
    'width:22px',
    'height:22px',
    'pointer-events:none',
    'transform:translate3d(-40px,-40px,0)',
    'transition:transform 280ms cubic-bezier(0.22,1,0.36,1),opacity 180ms ease',
    'opacity:0',
    'will-change:transform,opacity',
    'filter:drop-shadow(0 2px 6px rgba(15,23,42,0.45))',
  ].join(';');
  cursor.innerHTML = '<svg width="22" height="22" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M5 3.5L19.5 11.2L12.6 13.4L9.8 20.5L5 3.5Z" fill="#6366F1" stroke="#FFFFFF" stroke-width="1.8" stroke-linejoin="round"/></svg>';

  const ripple = document.createElement('div');
  ripple.style.cssText = [
    'position:fixed',
    'left:0',
    'top:0',
    'width:28px',
    'height:28px',
    'margin-left:-14px',
    'margin-top:-14px',
    'border-radius:9999px',
    'border:2px solid #818CF8',
    'background:rgba(99,102,241,0.22)',
    'pointer-events:none',
    'transform:translate3d(-40px,-40px,0) scale(0.35)',
    'opacity:0',
  ].join(';');

  root.appendChild(ripple);
  root.appendChild(cursor);
  (document.documentElement || document.body).appendChild(root);

  let hideTimer = null;
  let lastX = -40;
  let lastY = -40;

  const move = (x, y, opts) => {
    const nx = Number.isFinite(x) ? x : lastX;
    const ny = Number.isFinite(y) ? y : lastY;
    const ms = opts && Number.isFinite(opts.ms) ? Math.max(0, opts.ms) : 280;
    lastX = nx;
    lastY = ny;
    cursor.style.transition = ms > 0
      ? `transform ${ms}ms cubic-bezier(0.22,1,0.36,1),opacity 180ms ease`
      : 'none';
    cursor.style.opacity = '1';
    cursor.style.transform = `translate3d(${nx}px,${ny}px,0)`;
    if (hideTimer) {
      clearTimeout(hideTimer);
      hideTimer = null;
    }
    if (!opts || !opts.hold) {
      hideTimer = setTimeout(() => { cursor.style.opacity = '0'; }, 1800);
    }
  };

  const click = (x, y, opts) => {
    const ms = opts && Number.isFinite(opts.ms) ? Math.max(0, opts.ms) : 280;
    move(x, y, { hold: true, ms });
    if (ms === 0) return;
    ripple.style.transition = 'none';
    ripple.style.transform = `translate3d(${lastX}px,${lastY}px,0) scale(0.35)`;
    ripple.style.opacity = '0.95';
    void ripple.offsetWidth;
    const rippleMs = Math.max(180, ms + 80);
    ripple.style.transition = `transform ${rippleMs}ms cubic-bezier(0.22,1,0.36,1),opacity ${rippleMs}ms ease`;
    ripple.style.transform = `translate3d(${lastX}px,${lastY}px,0) scale(1.65)`;
    ripple.style.opacity = '0';
  };

  const hide = () => {
    if (hideTimer) {
      clearTimeout(hideTimer);
      hideTimer = null;
    }
    cursor.style.opacity = '0';
  };

  window[KEY] = { move, click, hide };
})();"##;

/// JS snippet that ensures the cursor overlay exists and glides it to pixel coordinates `(x, y)`
/// using the current pacing mode.
pub(in crate::browser) fn move_script(x: f64, y: f64, hold: bool) -> String {
    let ms = pacing().glide_ms();
    format!(
        "{CURSOR_SCRIPT}\nwindow[Symbol.for('misty.browser.agent.cursor')]?.move({x:.1},{y:.1},{{hold:{hold},ms:{ms}}});"
    )
}

/// JS snippet that ensures the cursor overlay exists, glides to `(x, y)`, and triggers a click
/// ripple (skipped in `instant` mode).
pub(in crate::browser) fn click_script(x: f64, y: f64) -> String {
    let ms = pacing().glide_ms();
    format!(
        "{CURSOR_SCRIPT}\nwindow[Symbol.for('misty.browser.agent.cursor')]?.click({x:.1},{y:.1},{{ms:{ms}}});"
    )
}
